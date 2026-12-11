import { describe as group, expect, it } from 'vitest'
import { describe, formatBytes, lockReason, matches, parseRaw, toRaw } from './form.ts'
import type { SettingEntry } from './types.ts'

const base: SettingEntry = {
  key: 'http.query_queue_timeout_secs',
  section: 'http',
  label: 'Query wait limit',
  help: 'How long a query waits for a free slot.',
  type: 'integer',
  min: 1,
  max: 3600,
  default: 10,
  unit: 'seconds',
  optional: false,
  restart: false,
  secret: false,
  read_only: false,
  advanced: false,
  value: 10,
  source: 'default',
  modified: false,
  is_set: true,
  pending_restart: false,
}
const entry = (over: Partial<SettingEntry>): SettingEntry => ({ ...base, ...over })

group('parseRaw', () => {
  it('checks integers like the server', () => {
    expect(parseRaw(base, '1,200')).toEqual({ value: 1200 })
    expect(parseRaw(base, '0')).toEqual({ error: 'Must be at least 1.' })
    expect(parseRaw(base, '5000')).toEqual({ error: 'Must be at most 3,600.' })
    expect(parseRaw(base, '1.5')).toEqual({ error: 'Must be a whole number.' })
    expect(parseRaw(base, '')).toEqual({ error: 'A value is required.' })
    expect(parseRaw(entry({ optional: true }), ' ')).toEqual({ value: null })
  })
  it('checks addresses', () => {
    const a = entry({ type: 'address' })
    for (const ok of ['0.0.0.0:8080', 'localhost:80', '[::1]:8443']) expect(parseRaw(a, ok)).toEqual({ value: ok })
    for (const bad of ['8080', 'host:', 'host:0', 'host:70000', 'a b:80']) expect(parseRaw(a, bad)).toHaveProperty('error')
  })
  it('parses lists and maps', () => {
    expect(parseRaw(entry({ type: 'list' }), 'c1:9042, c2:9042\n')).toEqual({ value: ['c1:9042', 'c2:9042'] })
    expect(parseRaw(entry({ type: 'map' }), 'dc1 = 3\ndc2: 2')).toEqual({ value: { dc1: 3, dc2: 2 } })
    expect(parseRaw(entry({ type: 'map' }), 'dc1 three')).toHaveProperty('error')
  })
  it('parses option rows, keeping hidden secrets', () => {
    const o = entry({ type: 'options', secret_keys: ['secret_access_key'] })
    const raw = toRaw(o, { region: 'eu-west-1', secret_access_key: null })
    expect(parseRaw(o, raw)).toEqual({ value: { region: 'eu-west-1', secret_access_key: null } })
    expect(parseRaw(o, JSON.stringify([['bad name', 'x']]))).toHaveProperty('error')
    expect(parseRaw(o, JSON.stringify([['a', '1'], ['a', '2']]))).toHaveProperty('error')
    expect(parseRaw(o, JSON.stringify([['', ''], ['endpoint', ' ']]))).toEqual({ value: {} })
  })
  it('round-trips through toRaw', () => {
    const l = entry({ type: 'list' })
    expect(parseRaw(l, toRaw(l, ['a', 'b']))).toEqual({ value: ['a', 'b'] })
    const m = entry({ type: 'map' })
    expect(parseRaw(m, toRaw(m, { dc: 3 }))).toEqual({ value: { dc: 3 } })
    const b = entry({ type: 'bool' })
    expect(parseRaw(b, toRaw(b, true))).toEqual({ value: true })
  })
})

group('describe', () => {
  it('puts values in plain words', () => {
    expect(describe(base, 300)).toBe('300 seconds')
    expect(describe(entry({ unit: 'bytes' }), 10 * 1024 ** 3)).toBe('10 GiB')
    expect(describe(entry({ type: 'bool' }), false)).toBe('Off')
    expect(describe(entry({ default_text: '2 × CPU cores' }), null)).toBe('2 × CPU cores')
    expect(describe(entry({ type: 'choice', options: [{ value: 'os', label: 'Fast (OS)', help: '' }] }), 'os')).toBe(
      'Fast (OS)',
    )
    expect(formatBytes(67108864)).toBe('64 MiB')
    expect(formatBytes(1536)).toBe('1.5 KiB')
  })
})

group('search and locks', () => {
  it('matches every word anywhere', () => {
    expect(matches(base, 'query wait')).toBe(true)
    expect(matches(base, 'timeout_secs')).toBe(true)
    expect(matches(base, 'cassandra')).toBe(false)
    expect(matches(base, 'web', 'Web and API')).toBe(true)
  })
  it('explains locked settings', () => {
    expect(lockReason(base)).toBeNull()
    expect(lockReason(entry({ source: 'env', env: 'KAIROX_LISTEN' }))).toContain('KAIROX_LISTEN')
    expect(lockReason(entry({ read_only: true }))).toContain('config file')
  })
})

import { describe, expect, it } from 'vitest'
import type { Job } from '../api/client.ts'
import { bytes, describeJob, parseMetrics, parseTags, percent } from './util.ts'

const job = (spec: Record<string, unknown>, extra: Partial<Job> = {}): Job =>
  ({
    id: '1',
    spec,
    status: 'running',
    owner: 'admin',
    created: 0,
    progress: { done: 1, total: 4, points: 10 },
    files: [],
    ...extra,
  }) as Job

describe('jobs helpers', () => {
  it('parses tag filters and metric lists', () => {
    expect(parseTags('site=p1, p2\n\nbad\nhost = a\nsite=p3')).toEqual({ site: ['p1', 'p2', 'p3'], host: ['a'] })
    expect(parseMetrics('a.b, c.*\n d ')).toEqual(['a.b', 'c.*', 'd'])
  })

  it('describes jobs', () => {
    expect(describeJob(job({ type: 'export', metrics: ['a', 'b.*'], format: 'csv', compression: 'gzip' }))).toBe(
      'Export a, b.* as csv + gzip',
    )
    expect(describeJob(job({ type: 'export', metrics: ['a'], format: 'parquet', compression: 'none' }))).toBe(
      'Export a as parquet',
    )
    expect(describeJob(job({ type: 'import', dry_run: true, file_name: 'x.jsonl' }))).toBe('Check x.jsonl')
    expect(describeJob(job({ type: 'config_backup' }))).toBe('Configuration and security backup')
  })

  it('computes progress and sizes', () => {
    expect(percent(job({ type: 'export' }))).toBe(25)
    expect(percent(job({ type: 'export' }, { progress: { done: 0, total: 0, points: 0 } }))).toBeNull()
    expect(percent(job({ type: 'export' }, { status: 'succeeded' }))).toBe(100)
    expect(bytes(512)).toBe('512 B')
    expect(bytes(1536)).toBe('1.5 KB')
  })
})

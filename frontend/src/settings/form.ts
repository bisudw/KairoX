// Pure helpers for the Settings page: turn schema values into form inputs and
// back, check inputs the way the server does (the server still decides), and
// describe values in plain words.
import type { SettingEntry } from './types.ts'

/** What a form control holds: text for most settings, a flag for on/off ones. */
export type Raw = string | boolean

export type Parsed = { value: unknown } | { error: string }

const group = (n: number) => n.toLocaleString('en-US')

/** `10737418240` as `10 GiB`. */
export function formatBytes(n: number): string {
  const units = ['bytes', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB']
  let v = n
  let i = 0
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024
    i++
  }
  const text = Number.isInteger(v) ? String(v) : v.toFixed(1)
  return `${text} ${units[i]}`
}

/** A value as the form shows it. */
export function toRaw(e: SettingEntry, v: unknown): Raw {
  if (e.type === 'bool') return v === true
  if (v === null || v === undefined) return ''
  if (e.type === 'list' && Array.isArray(v)) return v.join(', ')
  if (e.type === 'options' && typeof v === 'object') return optionsToRaw(Object.entries(v as Record<string, string | null>))
  if (e.type === 'map' && typeof v === 'object')
    return Object.entries(v as Record<string, number>)
      .map(([k, n]) => `${k} = ${n}`)
      .join('\n')
  return String(v)
}

const ADDRESS = /^(\[[0-9a-fA-F:.]+\]|[^\s:[\]]+):(\d{1,5})$/

/** Check a form input; mirrors `Setting::check` in kairox-core. */
export function parseRaw(e: SettingEntry, raw: Raw): Parsed {
  if (e.type === 'bool') return { value: raw === true }
  const s = String(raw).trim()
  if (s === '') return e.optional ? { value: null } : { error: 'A value is required.' }
  switch (e.type) {
    case 'integer': {
      const clean = s.replace(/[,_\s]/g, '')
      if (!/^-?\d+$/.test(clean)) return { error: 'Must be a whole number.' }
      const n = Number(clean)
      if (e.min !== undefined && n < e.min) return { error: `Must be at least ${group(e.min)}.` }
      if (e.max !== undefined && n > e.max) return { error: `Must be at most ${group(e.max)}.` }
      return { value: n }
    }
    case 'address': {
      const m = ADDRESS.exec(s)
      const port = m ? Number(m[2]) : 0
      if (!m || port < 1 || port > 65535)
        return { error: `'${s}' is not an address like 0.0.0.0:8080 (host or IP, a colon, then a port).` }
      return { value: s }
    }
    case 'choice':
      return e.options?.some((o) => o.value === s)
        ? { value: s }
        : { error: `Must be one of: ${(e.options ?? []).map((o) => o.value).join(', ')}.` }
    case 'list': {
      const items = s
        .split(/[,\n]/)
        .map((x) => x.trim())
        .filter(Boolean)
      if (items.length === 0) return e.optional ? { value: null } : { error: 'Give at least one value.' }
      return { value: items }
    }
    case 'options': {
      const out: Record<string, string | null> = {}
      for (const [name, value] of rawToOptions(s)) {
        const n = name.trim()
        if (!n && (value ?? '') === '') continue
        if (!n || /\s/.test(n)) return { error: `'${n}' is not a valid name (no spaces).` }
        if (n in out) return { error: `${n} is listed twice.` }
        // null keeps a saved secret; an empty value drops the row.
        if (value === null) out[n] = null
        else if (value.trim()) out[n] = value.trim()
      }
      return { value: out }
    }
    case 'map': {
      const out: Record<string, number> = {}
      for (const line of s.split(/[\n,]/).map((l) => l.trim()).filter(Boolean)) {
        const m = /^([^=:]+)[=:]\s*(\d+)$/.exec(line)
        if (!m || !m[1].trim()) return { error: `Write each line as name = number ("${line}").` }
        out[m[1].trim()] = Number(m[2])
      }
      return { value: out }
    }
    default:
      return { value: s }
  }
}

/** A value in plain words, e.g. for "Default: ...". */
export function describe(e: SettingEntry, v: unknown): string {
  if (v === null || v === undefined || (typeof v === 'object' && !Array.isArray(v) && !Object.keys(v).length))
    return e.default_text ?? 'Not set'
  if (e.type === 'bool') return v ? 'On' : 'Off'
  if (e.type === 'choice') return e.options?.find((o) => o.value === v)?.label ?? String(v)
  if (e.type === 'integer' && typeof v === 'number') {
    if (e.unit === 'bytes') return formatBytes(v)
    return e.unit ? `${group(v)} ${e.unit}` : group(v)
  }
  if (Array.isArray(v)) return v.join(', ')
  if (e.type === 'options' && typeof v === 'object') return Object.keys(v as object).join(', ')
  if (typeof v === 'object') return toRaw(e, v).toString().replace(/\n/g, ', ')
  return String(v)
}

/** Rows of an options editor: [name, value]; value null = keep the saved (hidden) secret. */
export type OptionRow = [string, string | null]

export const optionsToRaw = (rows: OptionRow[]) => JSON.stringify(rows)

export function rawToOptions(raw: Raw | null): OptionRow[] {
  if (typeof raw !== 'string' || !raw) return []
  try {
    const rows = JSON.parse(raw) as unknown
    return Array.isArray(rows) ? (rows as OptionRow[]) : []
  } catch {
    return []
  }
}

/** Does a setting match a search? Label, key, help and section all count. */
export function matches(e: SettingEntry, q: string, sectionTitle = ''): boolean {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean)
  const text = `${e.label} ${e.key} ${e.help} ${sectionTitle} ${e.env ?? ''}`.toLowerCase()
  return words.every((w) => text.includes(w))
}

/** Whether the setting can be changed on this page, and if not, why. */
export function lockReason(e: SettingEntry): string | null {
  if (e.source === 'env' && e.env) return `Set by the environment variable ${e.env}. Change it there.`
  if (e.read_only) return 'Change this in the config file (kairox.toml).'
  return null
}

/** Same value? (JSON comparison, enough for setting values.) */
export const same = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)

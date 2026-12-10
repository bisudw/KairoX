// Turns the explorer's form state into a KairosDB query, and query results
// into chart series. Pure functions, unit tested in build.test.ts.

import type { Aggregator, DataPoint, Quality, QueryRequest, QueryResult, RelativeTime } from '../api/client.ts'

export type Unit = RelativeTime['unit']
export const UNITS: Unit[] = ['milliseconds', 'seconds', 'minutes', 'hours', 'days', 'weeks', 'months', 'years']

/** The aggregators KairoX implements, with the extra field each one takes. */
export const AGGREGATORS = {
  avg: 'range',
  count: 'range',
  dev: 'range',
  first: 'range',
  last: 'range',
  least_squares: 'range',
  max: 'range',
  min: 'range',
  percentile: 'percentile',
  sum: 'range',
  diff: 'none',
  div: 'divisor',
  rate: 'unit',
  sampler: 'unit',
  scale: 'factor',
  gaps: 'range',
  sma: 'size',
} as const satisfies Record<string, 'range' | 'percentile' | 'divisor' | 'factor' | 'unit' | 'size' | 'none'>

export type AggName = keyof typeof AGGREGATORS
export type Align = 'none' | 'sampling' | 'start' | 'end'

export interface AggRow {
  name: AggName
  value: number
  unit: Unit
  align: Align
  /** percentile (0..1], divisor or factor, depending on the aggregator. */
  param: number
}

export type Range =
  | { mode: 'relative'; value: number; unit: Unit }
  | { mode: 'absolute'; start: string; end: string } // datetime-local strings, local time

export interface ExplorerState {
  metric: string
  range: Range
  tags: Record<string, string[]>
  groupBy: string[]
  aggregators: AggRow[]
  timeZone: string
}

export const DEFAULT_STATE: ExplorerState = {
  metric: '',
  range: { mode: 'relative', value: 1, unit: 'hours' },
  tags: {},
  groupBy: [],
  aggregators: [],
  timeZone: '',
}

export function newAggregator(name: AggName = 'avg'): AggRow {
  const param = name === 'percentile' ? 0.95 : name === 'div' ? 1 : name === 'scale' ? 1 : name === 'sma' ? 5 : 0
  return { name, value: 1, unit: 'minutes', align: 'sampling', param }
}

function aggregator(row: AggRow, timeZone: string): Aggregator {
  const kind = AGGREGATORS[row.name]
  const a: Aggregator = { name: row.name }
  if (kind === 'range' || kind === 'percentile') {
    a.sampling = { value: row.value, unit: row.unit }
    if (row.align === 'sampling') a.align_sampling = true
    if (row.align === 'start') a.align_start_time = true
    if (row.align === 'end') a.align_end_time = true
    if (timeZone) a.time_zone = timeZone
  }
  if (kind === 'percentile') a.percentile = row.param
  if (kind === 'divisor') a.divisor = row.param
  if (kind === 'factor') a.factor = row.param
  if (kind === 'size') a.size = row.param
  if (kind === 'unit') a.unit = row.unit
  return a
}

export function buildQuery(s: ExplorerState): QueryRequest {
  const tags = Object.fromEntries(Object.entries(s.tags).filter(([, v]) => v.length > 0))
  const metric: QueryRequest['metrics'][number] = { name: s.metric.trim() }
  if (Object.keys(tags).length) metric.tags = tags
  if (s.groupBy.length) metric.group_by = [{ name: 'tag', tags: s.groupBy }]
  if (s.aggregators.length) metric.aggregators = s.aggregators.map((r) => aggregator(r, s.timeZone))
  // Raw values come with their quality; aggregates already leave out bad values.
  else metric.include_quality = true
  const q: QueryRequest = { metrics: [metric] }
  if (s.range.mode === 'relative') {
    q.start_relative = { value: s.range.value, unit: s.range.unit }
  } else {
    q.start_absolute = new Date(s.range.start).getTime()
    if (s.range.end) q.end_absolute = new Date(s.range.end).getTime()
  }
  return q
}

/** Label of one result: its group_by tag values, else its tags. */
export function seriesLabel(r: QueryResult): string {
  const grouped = r.group_by?.find((g) => g.name === 'tag')?.tags ?? []
  const keys = grouped.length ? grouped : Object.keys(r.tags).filter((k) => r.tags[k].length === 1)
  const parts = keys.map((k) => `${k}=${(r.tags[k] ?? []).join('|')}`)
  return parts.length ? `${r.name} {${parts.join(', ')}}` : r.name
}

/** uPlot's aligned format: shared x (seconds), one y array per result. */
export function alignSeries(results: QueryResult[]): [number[], ...(number | null)[][]] {
  const xs = [...new Set(results.flatMap((r) => r.values.map(([t]) => t)))].sort((a, b) => a - b)
  const index = new Map(xs.map((t, i) => [t, i]))
  const ys = results.map((r) => {
    const y: (number | null)[] = new Array<number | null>(xs.length).fill(null)
    for (const [t, v] of r.values as DataPoint[]) y[index.get(t)!] = v
    return y
  })
  return [xs.map((t) => t / 1000), ...ys]
}

/** Per result, the timestamps (ms) of values whose quality is not good. */
export function qualityFlags(results: QueryResult[]): Map<number, Quality>[] {
  return results.map(
    (r) =>
      new Map(
        (r.values as DataPoint[])
          .filter(([, , q]) => q !== undefined && q !== 'good')
          .map(([t, , q]) => [t, q as Quality]),
      ),
  )
}

/** State <-> URL, so a query can be bookmarked and shared. */
export function encodeState(s: ExplorerState): string {
  return JSON.stringify(s)
}

export function decodeState(text: string | null): ExplorerState {
  if (!text) return DEFAULT_STATE
  try {
    const v = JSON.parse(text) as Partial<ExplorerState>
    return { ...DEFAULT_STATE, ...v, aggregators: (v.aggregators ?? []).filter((a) => a.name in AGGREGATORS) }
  } catch {
    return DEFAULT_STATE
  }
}

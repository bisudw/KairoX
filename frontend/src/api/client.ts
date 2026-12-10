// Typed client for the KairoX REST API (KairosDB 1.3 compatible).
// TODO(phase 1): generate these types from the server's OpenAPI spec
// with openapi-typescript.

export type DataPoint = [timestamp: number, value: number]

export interface RelativeTime {
  value: number
  unit: 'milliseconds' | 'seconds' | 'minutes' | 'hours' | 'days' | 'weeks' | 'months' | 'years'
}

export interface Aggregator {
  name: string
  sampling?: RelativeTime
  align_sampling?: boolean
  align_start_time?: boolean
  align_end_time?: boolean
}

export interface MetricQuery {
  name: string
  tags?: Record<string, string | string[]>
  group_by?: { name: 'tag'; tags: string[] }[]
  aggregators?: Aggregator[]
  limit?: number
  order?: 'asc' | 'desc'
}

export interface QueryRequest {
  start_absolute?: number
  start_relative?: RelativeTime
  end_absolute?: number
  end_relative?: RelativeTime
  metrics: MetricQuery[]
}

export interface QueryResult {
  name: string
  tags: Record<string, string[]>
  values: DataPoint[]
}

export interface QueryResponse {
  queries: { sample_size: number; results: QueryResult[] }[]
}

export class ApiError extends Error {
  readonly status: number
  readonly errors: string[]
  constructor(status: number, errors: string[]) {
    super(errors.join('; ') || `HTTP ${status}`)
    this.status = status
    this.errors = errors
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    ...init,
    headers: { 'Content-Type': 'application/json', ...init?.headers },
  })
  if (!res.ok) {
    let errors: string[] = []
    try {
      errors = ((await res.json()) as { errors?: string[] }).errors ?? []
    } catch {
      // body was not JSON
    }
    throw new ApiError(res.status, errors)
  }
  if (res.status === 204) return undefined as T
  return (await res.json()) as T
}

export const api = {
  version: () => request<{ version: string }>('/api/v1/version'),
  metricNames: () => request<{ results: string[] }>('/api/v1/metricnames').then((r) => r.results),
  query: (q: QueryRequest) =>
    request<QueryResponse>('/api/v1/datapoints/query', { method: 'POST', body: JSON.stringify(q) }),
}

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
  time_zone?: string
  percentile?: number
  divisor?: number
  factor?: number
  unit?: RelativeTime['unit']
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

export interface GroupBy {
  name: string
  tags?: string[]
  group?: { group_number: number }
}

export interface QueryResult {
  name: string
  tags: Record<string, string[]>
  group_by?: GroupBy[]
  values: DataPoint[]
}

export interface QueryResponse {
  queries: { sample_size: number; results: QueryResult[] }[]
}

export type AccessMode = 'passwordless' | 'mixed' | 'authenticated'
export type Permission = 'read' | 'write' | 'read_write'

export type Principal =
  | { kind: 'anonymous' }
  | { kind: 'admin' }
  | { kind: 'api_key'; id: string; permission: Permission }

export interface AuthStatus {
  access_mode: AccessMode
  setup_required: boolean
  ready: boolean
  principal: Principal
}

export interface ApiKey {
  id: string
  name: string
  permission: Permission
  /** Milliseconds since the epoch. */
  created: number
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
    credentials: 'same-origin',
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

const post = (body: unknown): RequestInit => ({ method: 'POST', body: JSON.stringify(body) })

export const api = {
  version: () => request<{ version: string }>('/api/v1/version'),
  metricNames: () => request<{ results: string[] }>('/api/v1/metricnames').then((r) => r.results),
  query: (q: QueryRequest) => request<QueryResponse>('/api/v1/datapoints/query', post(q)),
  /** Tag keys and values of the series matching a query. */
  queryTags: (q: QueryRequest) =>
    request<QueryResponse>('/api/v1/datapoints/query/tags', post(q)).then((r) => {
      const tags: Record<string, string[]> = {}
      for (const res of r.queries[0]?.results ?? []) {
        for (const [k, vs] of Object.entries(res.tags)) {
          tags[k] = [...new Set([...(tags[k] ?? []), ...vs])].sort()
        }
      }
      return tags
    }),

  authStatus: () => request<AuthStatus>('/api/v1/auth/status'),
  setup: (token: string, password: string) => request<void>('/api/v1/auth/setup', post({ token, password })),
  login: (password: string) => request<void>('/api/v1/auth/login', post({ username: 'admin', password })),
  logout: () => request<void>('/api/v1/auth/logout', post({})),
  changePassword: (current: string, next: string) =>
    request<void>('/api/v1/auth/password', post({ current, new: next })),

  apiKeys: () => request<{ keys: ApiKey[] }>('/api/v1/apikeys').then((r) => r.keys),
  createApiKey: (name: string, permission: Permission) =>
    request<{ key: ApiKey; secret: string }>('/api/v1/apikeys', post({ name, permission })),
  revokeApiKey: (id: string) => request<void>(`/api/v1/apikeys/${encodeURIComponent(id)}`, { method: 'DELETE' }),
}

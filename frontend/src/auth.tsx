// Who is logged in, shared through react-query under the key ['auth'].

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { api, type AuthStatus } from './api/client.ts'

export function useAuth() {
  const q = useQuery({ queryKey: ['auth'], queryFn: api.authStatus, staleTime: 30_000 })
  const client = useQueryClient()
  const status: AuthStatus | undefined = q.data
  return {
    status,
    loading: q.isLoading,
    error: q.error,
    isAdmin: status?.principal.kind === 'admin',
    /** Data pages need a login: authenticated mode and not logged in. */
    needsLogin: status?.access_mode === 'authenticated' && status.principal.kind === 'anonymous',
    refresh: () => client.invalidateQueries(),
  }
}

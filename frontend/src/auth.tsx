// Who is logged in, shared through react-query under the key ['auth'].

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { api, type AuthStatus } from './api/client.ts'

export function useAuth() {
  const q = useQuery({ queryKey: ['auth'], queryFn: api.authStatus, staleTime: 30_000 })
  const client = useQueryClient()
  const status: AuthStatus | undefined = q.data
  const p = status?.principal
  return {
    status,
    loading: q.isLoading,
    error: q.error,
    /** The built-in admin or an administrator user. */
    isAdmin: p?.kind === 'admin' || (p?.kind === 'user' && p.admin),
    /** Signed in with a user name and password (admin or a local user). */
    signedIn: p?.kind === 'admin' || p?.kind === 'user',
    /** Display name of whoever is signed in. */
    userName: p?.kind === 'admin' ? 'admin' : p?.kind === 'user' ? p.name : undefined,
    /** Data pages need a login: authenticated mode and not logged in. */
    needsLogin: status?.access_mode === 'authenticated' && p?.kind === 'anonymous',
    refresh: () => client.invalidateQueries(),
  }
}

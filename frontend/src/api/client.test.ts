import { afterEach, describe, expect, it, vi } from 'vitest'
import { api, ApiError } from './client.ts'

afterEach(() => vi.unstubAllGlobals())

describe('api client', () => {
  it('unwraps metric names', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify({ results: ['cpu'] }), { status: 200 })))
    await expect(api.metricNames()).resolves.toEqual(['cpu'])
  })

  it('turns KairosDB error bodies into ApiError', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify({ errors: ['bad query'] }), { status: 400 })),
    )
    const err = await api.query({ metrics: [] }).catch((e: unknown) => e)
    expect(err).toBeInstanceOf(ApiError)
    expect((err as ApiError).status).toBe(400)
    expect((err as ApiError).errors).toEqual(['bad query'])
  })
})

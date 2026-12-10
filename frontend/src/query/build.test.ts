import { describe, expect, it } from 'vitest'
import {
  alignSeries,
  buildQuery,
  DEFAULT_STATE,
  decodeState,
  encodeState,
  newAggregator,
  qualityFlags,
  seriesLabel,
} from './build.ts'

describe('buildQuery', () => {
  it('builds a relative raw query', () => {
    expect(buildQuery({ ...DEFAULT_STATE, metric: ' cpu ' })).toEqual({
      start_relative: { value: 1, unit: 'hours' },
      metrics: [{ name: 'cpu', include_quality: true }],
    })
  })

  it('flags values whose quality is not good', () => {
    const flags = qualityFlags([
      { name: 'm', tags: {}, values: [[1000, 1, 'good'], [2000, 2, 'bad'], [3000, 3, 'uncertain'], [4000, 4]] },
    ])
    expect([...flags[0]]).toEqual([
      [2000, 'bad'],
      [3000, 'uncertain'],
    ])
  })

  it('adds tags, group_by and an aggregator chain', () => {
    const q = buildQuery({
      ...DEFAULT_STATE,
      metric: 'cpu',
      tags: { host: ['a', 'b'], dc: [] },
      groupBy: ['host'],
      timeZone: 'Asia/Kolkata',
      aggregators: [
        { ...newAggregator('percentile'), value: 5, align: 'start' },
        { ...newAggregator('rate'), unit: 'seconds' },
        { ...newAggregator('scale'), param: 2 },
      ],
    })
    expect(q.metrics[0]).toEqual({
      name: 'cpu',
      tags: { host: ['a', 'b'] },
      group_by: [{ name: 'tag', tags: ['host'] }],
      aggregators: [
        {
          name: 'percentile',
          sampling: { value: 5, unit: 'minutes' },
          align_start_time: true,
          time_zone: 'Asia/Kolkata',
          percentile: 0.95,
        },
        { name: 'rate', unit: 'seconds' },
        { name: 'scale', factor: 2 },
      ],
    })
  })

  it('converts absolute local times to epoch ms', () => {
    const q = buildQuery({ ...DEFAULT_STATE, metric: 'm', range: { mode: 'absolute', start: '2026-01-02T03:04', end: '' } })
    expect(q.start_absolute).toBe(new Date('2026-01-02T03:04').getTime())
    expect(q.end_absolute).toBeUndefined()
  })
})

describe('results', () => {
  it('labels by group_by tags', () => {
    const r = { name: 'cpu', tags: { host: ['a'], dc: ['x', 'y'] }, group_by: [{ name: 'tag', tags: ['host'] }], values: [] }
    expect(seriesLabel(r)).toBe('cpu {host=a}')
    expect(seriesLabel({ name: 'cpu', tags: { dc: ['x', 'y'] }, values: [] })).toBe('cpu')
  })

  it('aligns series on a shared x axis in seconds', () => {
    const a = { name: 'a', tags: {}, values: [[1000, 1], [3000, 3]] as [number, number][] }
    const b = { name: 'b', tags: {}, values: [[2000, 2], [3000, 4]] as [number, number][] }
    expect(alignSeries([a, b])).toEqual([[1, 2, 3], [1, null, 3], [null, 2, 4]])
  })

  it('round-trips state through the URL and ignores junk', () => {
    const s = { ...DEFAULT_STATE, metric: 'm', aggregators: [newAggregator('sum')] }
    expect(decodeState(encodeState(s))).toEqual(s)
    expect(decodeState('{bad')).toEqual(DEFAULT_STATE)
    expect(decodeState(null)).toEqual(DEFAULT_STATE)
  })
})

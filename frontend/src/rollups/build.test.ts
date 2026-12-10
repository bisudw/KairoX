import { describe, expect, it } from 'vitest'
import { buildTask } from './build.ts'

describe('buildTask', () => {
  it('builds a KairosDB roll-up task', () => {
    const t = buildTask({
      name: ' hourly ',
      intervalValue: 1,
      intervalUnit: 'hours',
      metric: 'cpu',
      saveAs: 'cpu.1h',
      aggregator: 'avg',
      groupTags: 'host, ,site',
    })
    expect(t.name).toBe('hourly')
    expect(t.execution_interval).toEqual({ value: 1, unit: 'hours' })
    expect(t.rollups[0].save_as).toBe('cpu.1h')
    expect(t.rollups[0].query.start_relative).toEqual({
      value: 1,
      unit: 'days',
    })
    expect(t.rollups[0].query.metrics[0]).toEqual({
      name: 'cpu',
      group_by: [{ name: 'tag', tags: ['host', 'site'] }],
      aggregators: [{ name: 'avg', sampling: { value: 1, unit: 'hours' } }],
    })
  })

  it('leaves out group_by without tags', () => {
    const t = buildTask({
      name: 'd',
      intervalValue: 1,
      intervalUnit: 'days',
      metric: 'm',
      saveAs: 'm.1d',
      aggregator: 'sum',
      groupTags: '',
    })
    expect(t.rollups[0].query.metrics[0].group_by).toBeUndefined()
    expect(t.rollups[0].query.start_relative).toEqual({
      value: 1,
      unit: 'days',
    })
  })
})

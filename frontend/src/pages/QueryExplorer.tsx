import { IconArrowDown, IconArrowUp, IconCode, IconPlayerPlay, IconPlus, IconTable, IconX } from '@tabler/icons-react'
import { useMutation, useQuery } from '@tanstack/react-query'
import { useMemo, useState } from 'react'
import { Alert, Badge, Button, ButtonGroup, Card, Col, Form, Row, Table } from 'react-bootstrap'
import { useSearchParams } from 'react-router'
import { api } from '../api/client.ts'
import TimeChart from '../components/TimeChart.tsx'
import {
  AGGREGATORS,
  type AggName,
  type AggRow,
  alignSeries,
  buildQuery,
  decodeState,
  encodeState,
  type ExplorerState,
  newAggregator,
  qualityFlags,
  seriesLabel,
  type Unit,
  UNITS,
} from '../query/build.ts'

const ALIGN = [
  { value: 'sampling', label: 'Align to sampling' },
  { value: 'start', label: 'Bucket start' },
  { value: 'end', label: 'Bucket end' },
  { value: 'none', label: 'First point' },
] as const

const TIME_ZONES: string[] = (() => {
  try {
    return Intl.supportedValuesOf('timeZone')
  } catch {
    return []
  }
})()

function UnitSelect({ value, onChange }: { value: Unit; onChange: (u: Unit) => void }) {
  return (
    <Form.Select value={value} onChange={(e) => onChange(e.target.value as Unit)}>
      {UNITS.map((u) => (
        <option key={u}>{u}</option>
      ))}
    </Form.Select>
  )
}

function AggregatorRow({
  row,
  onChange,
  onRemove,
  onMove,
  first,
  last,
}: {
  row: AggRow
  onChange: (r: AggRow) => void
  onRemove: () => void
  onMove: (delta: number) => void
  first: boolean
  last: boolean
}) {
  const kind = AGGREGATORS[row.name]
  const set = (patch: Partial<AggRow>) => onChange({ ...row, ...patch })
  return (
    <Row className="g-2 align-items-center mb-2">
      <Col md={2}>
        <Form.Select
          value={row.name}
          onChange={(e) => onChange({ ...newAggregator(e.target.value as AggName), value: row.value, unit: row.unit })}
          aria-label="Aggregator"
        >
          {Object.keys(AGGREGATORS).map((n) => (
            <option key={n}>{n}</option>
          ))}
        </Form.Select>
      </Col>
      {(kind === 'range' || kind === 'percentile') && (
        <>
          <Col md={1}>
            <Form.Control
              type="number"
              min={1}
              value={row.value}
              onChange={(e) => set({ value: Number(e.target.value) })}
              aria-label="Sampling value"
            />
          </Col>
          <Col md={2}>
            <UnitSelect value={row.unit} onChange={(unit) => set({ unit })} />
          </Col>
          <Col md={2}>
            <Form.Select value={row.align} onChange={(e) => set({ align: e.target.value as AggRow['align'] })}>
              {ALIGN.map((a) => (
                <option key={a.value} value={a.value}>
                  {a.label}
                </option>
              ))}
            </Form.Select>
          </Col>
        </>
      )}
      {kind === 'unit' && (
        <Col md={2}>
          <UnitSelect value={row.unit} onChange={(unit) => set({ unit })} />
        </Col>
      )}
      {(kind === 'percentile' || kind === 'divisor' || kind === 'factor' || kind === 'size') && (
        <Col md={2}>
          <Form.Control
            type="number"
            step="any"
            value={row.param}
            onChange={(e) => set({ param: Number(e.target.value) })}
            aria-label={kind}
            placeholder={kind}
            title={kind === 'percentile' ? 'Percentile, greater than 0 and at most 1' : kind}
          />
        </Col>
      )}
      <Col className="text-end">
        <ButtonGroup size="sm">
          <Button variant="ghost-secondary" disabled={first} onClick={() => onMove(-1)} aria-label="Move up">
            <IconArrowUp size={16} />
          </Button>
          <Button variant="ghost-secondary" disabled={last} onClick={() => onMove(1)} aria-label="Move down">
            <IconArrowDown size={16} />
          </Button>
          <Button variant="ghost-danger" onClick={onRemove} aria-label="Remove aggregator">
            <IconX size={16} />
          </Button>
        </ButtonGroup>
      </Col>
    </Row>
  )
}

/** Query explorer, replacing KairosDB's index.html. */
export default function QueryExplorer() {
  const [params, setParams] = useSearchParams()
  const [state, setState] = useState<ExplorerState>(() => decodeState(params.get('q')))
  const [showTable, setShowTable] = useState(false)
  const [showJson, setShowJson] = useState(false)
  const update = (patch: Partial<ExplorerState>) => setState((s) => ({ ...s, ...patch }))

  const metrics = useQuery({ queryKey: ['metricnames'], queryFn: api.metricNames })
  const metric = state.metric.trim()
  const tagQuery = useMemo(() => {
    const q = buildQuery({ ...state, tags: {}, groupBy: [], aggregators: [] })
    return q
  }, [state])
  const tags = useQuery({
    queryKey: ['tags', metric, tagQuery.start_relative, tagQuery.start_absolute, tagQuery.end_absolute],
    queryFn: () => api.queryTags(tagQuery),
    enabled: metric.length > 0 && (metrics.data?.includes(metric) ?? false),
  })
  const tagKeys = Object.keys(tags.data ?? {}).sort()

  const query = buildQuery(state)
  const run = useMutation({
    mutationFn: async () => {
      setParams({ q: encodeState(state) }, { replace: true })
      const t0 = performance.now()
      const r = await api.query(query)
      return { response: r, ms: Math.round(performance.now() - t0) }
    },
  })
  const result = run.data?.response.queries[0]
  const results = useMemo(() => result?.results ?? [], [result])
  const chart = useMemo(() => ({ data: alignSeries(results), labels: results.map(seriesLabel) }), [results])
  const hasPoints = chart.data[0].length > 0
  const flags = useMemo(() => qualityFlags(results), [results])
  const flagged = flags.reduce((n, f) => n + f.size, 0)

  const setAgg = (i: number, row: AggRow) => update({ aggregators: state.aggregators.map((r, j) => (j === i ? row : r)) })
  const moveAgg = (i: number, d: number) => {
    const a = [...state.aggregators]
    ;[a[i], a[i + d]] = [a[i + d], a[i]]
    update({ aggregators: a })
  }
  const usesSampling = state.aggregators.some((a) => ['range', 'percentile'].includes(AGGREGATORS[a.name]))

  return (
    <>
      <h2 className="page-title mb-3">Query explorer</h2>
      <Form
        onSubmit={(e) => {
          e.preventDefault()
          run.mutate()
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) run.mutate()
        }}
      >
        <Card className="mb-3">
          <Card.Body>
            <Row className="g-3">
              <Col lg={5}>
                <Form.Label>Metric</Form.Label>
                <Form.Control
                  list="metric-names"
                  value={state.metric}
                  onChange={(e) => update({ metric: e.target.value, tags: {}, groupBy: [] })}
                  onFocus={() => void metrics.refetch()}
                  placeholder={metrics.isLoading ? 'Loading…' : 'metric name'}
                  required
                />
                <datalist id="metric-names">
                  {metrics.data?.map((m) => <option key={m} value={m} />)}
                </datalist>
              </Col>
              <Col lg={7}>
                <Form.Label className="d-flex justify-content-between">
                  <span>Time range</span>
                  <Form.Check
                    type="switch"
                    id="range-absolute"
                    label="absolute"
                    checked={state.range.mode === 'absolute'}
                    onChange={(e) => {
                      const now = new Date()
                      const local = (d: Date) => new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 16)
                      update({
                        range: e.target.checked
                          ? { mode: 'absolute', start: local(new Date(now.getTime() - 3600_000)), end: local(now) }
                          : { mode: 'relative', value: 1, unit: 'hours' },
                      })
                    }}
                  />
                </Form.Label>
                {state.range.mode === 'relative' ? (
                  <div className="d-flex gap-2 align-items-center">
                    <span className="text-secondary">Last</span>
                    <Form.Control
                      type="number"
                      min={1}
                      style={{ maxWidth: 110 }}
                      value={state.range.value}
                      onChange={(e) => update({ range: { mode: 'relative', value: Number(e.target.value), unit: (state.range as { unit: Unit }).unit } })}
                    />
                    <UnitSelect
                      value={state.range.unit}
                      onChange={(unit) => update({ range: { mode: 'relative', value: (state.range as { value: number }).value, unit } })}
                    />
                  </div>
                ) : (
                  <div className="d-flex gap-2 align-items-center">
                    <Form.Control
                      type="datetime-local"
                      value={state.range.start}
                      onChange={(e) => update({ range: { ...(state.range as { start: string; end: string; mode: 'absolute' }), start: e.target.value } })}
                      required
                    />
                    <span className="text-secondary">to</span>
                    <Form.Control
                      type="datetime-local"
                      value={state.range.end}
                      onChange={(e) => update({ range: { ...(state.range as { start: string; end: string; mode: 'absolute' }), end: e.target.value } })}
                    />
                  </div>
                )}
              </Col>
            </Row>

            {tagKeys.length > 0 && (
              <>
                <hr className="my-3" />
                <Form.Label>Tag filters and grouping</Form.Label>
                <Row className="g-3">
                  {tagKeys.map((k) => {
                    const values = tags.data?.[k] ?? []
                    const chosen = state.tags[k] ?? []
                    return (
                      <Col md={4} lg={3} key={k}>
                        <div className="d-flex justify-content-between align-items-center mb-1">
                          <span className="fw-medium">{k}</span>
                          <Form.Check
                            type="checkbox"
                            id={`group-by-${k}`}
                            label="group by"
                            className="small mb-0"
                            checked={state.groupBy.includes(k)}
                            onChange={(e) =>
                              update({ groupBy: e.target.checked ? [...state.groupBy, k] : state.groupBy.filter((g) => g !== k) })
                            }
                          />
                        </div>
                        <Form.Select
                          multiple
                          htmlSize={Math.min(4, Math.max(2, values.length))}
                          value={chosen}
                          onChange={(e) => update({ tags: { ...state.tags, [k]: [...e.target.selectedOptions].map((o) => o.value) } })}
                          aria-label={`Values of ${k}`}
                        >
                          {values.map((v) => (
                            <option key={v}>{v}</option>
                          ))}
                        </Form.Select>
                        <div className="small text-secondary mt-1">
                          {chosen.length ? `${chosen.length} of ${values.length} selected` : `any of ${values.length}`}
                        </div>
                      </Col>
                    )
                  })}
                </Row>
              </>
            )}

            <hr className="my-3" />
            <div className="d-flex justify-content-between align-items-center mb-2">
              <Form.Label className="mb-0">Aggregators (applied in order)</Form.Label>
              <Button
                size="sm"
                variant="outline-primary"
                onClick={() => update({ aggregators: [...state.aggregators, newAggregator()] })}
              >
                <IconPlus size={16} className="me-1" />
                Add aggregator
              </Button>
            </div>
            {state.aggregators.length === 0 && <div className="text-secondary small">None: raw data points.</div>}
            {state.aggregators.map((row, i) => (
              <AggregatorRow
                key={i}
                row={row}
                first={i === 0}
                last={i === state.aggregators.length - 1}
                onChange={(r) => setAgg(i, r)}
                onRemove={() => update({ aggregators: state.aggregators.filter((_, j) => j !== i) })}
                onMove={(d) => moveAgg(i, d)}
              />
            ))}
            {usesSampling && (
              <Row className="g-2 mt-1">
                <Col md={4}>
                  <Form.Control
                    list="time-zones"
                    value={state.timeZone}
                    onChange={(e) => update({ timeZone: e.target.value })}
                    placeholder="Time zone for buckets (default UTC)"
                    aria-label="Time zone"
                  />
                  <datalist id="time-zones">
                    {TIME_ZONES.map((z) => (
                      <option key={z} value={z} />
                    ))}
                  </datalist>
                </Col>
              </Row>
            )}
          </Card.Body>
          <Card.Footer className="d-flex gap-2 align-items-center">
            <Button type="submit" disabled={run.isPending || !metric}>
              <IconPlayerPlay size={16} className="me-1" />
              {run.isPending ? 'Running…' : 'Run query'}
            </Button>
            <span className="text-secondary small">Ctrl+Enter</span>
            <div className="ms-auto d-flex gap-2">
              <Button variant={showJson ? 'secondary' : 'outline-secondary'} onClick={() => setShowJson((v) => !v)}>
                <IconCode size={16} className="me-1" />
                Query JSON
              </Button>
            </div>
          </Card.Footer>
        </Card>
      </Form>

      {showJson && (
        <Card className="mb-3">
          <Card.Body>
            <pre className="mb-2">{JSON.stringify(query, null, 2)}</pre>
            <Button size="sm" variant="outline-secondary" onClick={() => navigator.clipboard.writeText(JSON.stringify(query))}>
              Copy
            </Button>
            <span className="text-secondary small ms-2">POST it to /api/v1/datapoints/query</span>
          </Card.Body>
        </Card>
      )}

      {metrics.isError && <Alert variant="warning">Could not reach the KairoX server: {metrics.error.message}</Alert>}
      {run.isError && <Alert variant="danger">{run.error.message}</Alert>}

      {result && (
        <Card className="mb-3">
          <Card.Header className="d-flex align-items-center">
            <Card.Title className="mb-0">
              {metric}{' '}
              <Badge bg="secondary-lt" className="ms-2">
                {result.sample_size.toLocaleString()} points read
              </Badge>
              <Badge bg="secondary-lt" className="ms-1">
                {results.length} series
              </Badge>
              <Badge bg="secondary-lt" className="ms-1">
                {run.data?.ms} ms
              </Badge>
            </Card.Title>
            <Button
              size="sm"
              className="ms-auto"
              variant={showTable ? 'secondary' : 'outline-secondary'}
              onClick={() => setShowTable((v) => !v)}
            >
              <IconTable size={16} className="me-1" />
              Table
            </Button>
          </Card.Header>
          <Card.Body>
            {hasPoints ? (
              <TimeChart data={chart.data} labels={chart.labels} />
            ) : (
              <div className="text-secondary">No data in this range.</div>
            )}
            {flagged > 0 && (
              <div className="text-secondary small mt-2">
                {flagged} {flagged === 1 ? 'value has' : 'values have'} bad or uncertain quality (marked in the table).
                Aggregates leave out bad values.
              </div>
            )}
          </Card.Body>
          {showTable && hasPoints && (
            <Table responsive size="sm" className="card-table table-vcenter mb-0">
              <thead>
                <tr>
                  <th>Time</th>
                  {chart.labels.map((l) => (
                    <th key={l} className="text-end">
                      {l}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {chart.data[0].slice(0, 1000).map((t, i) => (
                  <tr key={t}>
                    <td>{new Date(t * 1000).toLocaleString()}</td>
                    {chart.data.slice(1).map((ys, j) => (
                      <td key={j} className="text-end font-monospace">
                        {ys[i] ?? ''}
                        {flags[j]?.get(t * 1000) && (
                          <Badge
                            bg={flags[j].get(t * 1000) === 'bad' ? 'danger-lt' : 'warning-lt'}
                            className="ms-2"
                            title="Data quality"
                          >
                            {flags[j].get(t * 1000)}
                          </Badge>
                        )}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </Table>
          )}
          {showTable && chart.data[0].length > 1000 && (
            <Card.Footer className="text-secondary small">Showing the first 1,000 of {chart.data[0].length} rows.</Card.Footer>
          )}
        </Card>
      )}
    </>
  )
}

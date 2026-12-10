import { useMutation, useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { Alert, Button, Card, Col, Form, Row, Table } from 'react-bootstrap'
import { api, type QueryRequest } from '../api/client.ts'

const AGGREGATORS = ['none', 'avg', 'sum', 'min', 'max', 'count'] as const
const UNITS = ['minutes', 'hours', 'days', 'weeks'] as const

/**
 * Query explorer, replacing KairosDB's index.html. Phase 0: metric picker,
 * relative time range, one aggregator and a results table. Phase 1 adds tag
 * filters, group_by, the full aggregator chain and uPlot charts.
 */
export default function QueryExplorer() {
  const metrics = useQuery({ queryKey: ['metricnames'], queryFn: api.metricNames })
  const [metric, setMetric] = useState('')
  const [rangeValue, setRangeValue] = useState(1)
  const [rangeUnit, setRangeUnit] = useState<(typeof UNITS)[number]>('hours')
  const [aggregator, setAggregator] = useState<(typeof AGGREGATORS)[number]>('none')

  const run = useMutation({
    mutationFn: () => {
      const q: QueryRequest = {
        start_relative: { value: rangeValue, unit: rangeUnit },
        metrics: [
          {
            name: metric,
            aggregators:
              aggregator === 'none'
                ? []
                : [{ name: aggregator, sampling: { value: 1, unit: 'minutes' }, align_sampling: true }],
          },
        ],
      }
      return api.query(q)
    },
  })

  const results = run.data?.queries[0]?.results ?? []

  return (
    <>
      <h2 className="page-title mb-3">Query explorer</h2>
      <Card className="mb-3">
        <Card.Body>
          <Form
            onSubmit={(e) => {
              e.preventDefault()
              run.mutate()
            }}
          >
            <Row className="g-3 align-items-end">
              <Col md={4}>
                <Form.Label>Metric</Form.Label>
                <Form.Control
                  list="metric-names"
                  value={metric}
                  onChange={(e) => setMetric(e.target.value)}
                  placeholder={metrics.isLoading ? 'Loading…' : 'metric name'}
                  required
                />
                <datalist id="metric-names">
                  {metrics.data?.map((m) => <option key={m} value={m} />)}
                </datalist>
              </Col>
              <Col md={3}>
                <Form.Label>Last</Form.Label>
                <div className="d-flex gap-2">
                  <Form.Control
                    type="number"
                    min={1}
                    value={rangeValue}
                    onChange={(e) => setRangeValue(Number(e.target.value))}
                  />
                  <Form.Select value={rangeUnit} onChange={(e) => setRangeUnit(e.target.value as typeof rangeUnit)}>
                    {UNITS.map((u) => (
                      <option key={u}>{u}</option>
                    ))}
                  </Form.Select>
                </div>
              </Col>
              <Col md={3}>
                <Form.Label>Aggregator (1 minute)</Form.Label>
                <Form.Select value={aggregator} onChange={(e) => setAggregator(e.target.value as typeof aggregator)}>
                  {AGGREGATORS.map((a) => (
                    <option key={a}>{a}</option>
                  ))}
                </Form.Select>
              </Col>
              <Col md={2}>
                <Button type="submit" className="w-100" disabled={run.isPending || !metric}>
                  {run.isPending ? 'Running…' : 'Run query'}
                </Button>
              </Col>
            </Row>
          </Form>
        </Card.Body>
      </Card>

      {metrics.isError && <Alert variant="warning">Could not reach the KairoX server at /api.</Alert>}
      {run.isError && <Alert variant="danger">{run.error.message}</Alert>}

      {results.map((r, i) => (
        <Card key={i} className="mb-3">
          <Card.Header>
            <Card.Title>
              {r.name}{' '}
              <span className="text-secondary small">
                {Object.entries(r.tags)
                  .map(([k, v]) => `${k}=${v.join('|')}`)
                  .join(', ')}
              </span>
            </Card.Title>
          </Card.Header>
          <Table responsive className="card-table table-vcenter mb-0">
            <thead>
              <tr>
                <th>Time</th>
                <th className="text-end">Value</th>
              </tr>
            </thead>
            <tbody>
              {r.values.length === 0 && (
                <tr>
                  <td colSpan={2} className="text-secondary">
                    No data in this range.
                  </td>
                </tr>
              )}
              {r.values.slice(0, 500).map(([t, v]) => (
                <tr key={t}>
                  <td>{new Date(t).toLocaleString()}</td>
                  <td className="text-end font-monospace">{v}</td>
                </tr>
              ))}
            </tbody>
          </Table>
        </Card>
      ))}
    </>
  )
}

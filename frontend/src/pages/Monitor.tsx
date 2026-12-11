import Placeholder from '../components/Placeholder.tsx'

export default function Monitor() {
  return (
    <Placeholder
      title="Monitor"
      phase={3}
      items={[
        'Alerts on data that stops arriving, flat lines and values out of range',
        'Per-connector health: last value, lag and error count',
        'Slow and failed queries, with the query that caused them',
        'Server log, filterable by level',
      ]}
    />
  )
}

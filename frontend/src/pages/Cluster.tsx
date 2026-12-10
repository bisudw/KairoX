import Placeholder from '../components/Placeholder.tsx'

export default function Cluster() {
  return (
    <Placeholder
      title="Cluster"
      phase={3}
      items={[
        'Every node with role, version, shards, ingest and query rates',
        'WAL buffer depth, oldest unflushed point, replay rate',
        'Approve, add, drain and remove nodes; rebalance shards',
        'Cassandra dc_write / dc_read health and replication',
      ]}
    />
  )
}

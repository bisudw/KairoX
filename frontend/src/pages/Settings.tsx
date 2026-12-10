import Placeholder from '../components/Placeholder.tsx'

export default function Settings() {
  return (
    <Placeholder
      title="Settings"
      phase={2}
      items={[
        'Every server setting, editable from the UI (today they live in /etc/kairox/kairox.toml)',
        'Query slots and the separate UI/admin port (http.max_concurrent_queries, http.admin_listen)',
        'TLS certificates',
        'Connectors and their settings forms',
      ]}
    />
  )
}

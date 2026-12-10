import Placeholder from '../components/Placeholder.tsx'

export default function Security() {
  return (
    <Placeholder
      title="Security"
      phase={1}
      items={[
        'Access mode: passwordless, mixed or authenticated (admin password always required)',
        'API keys: create, show once, revoke',
        'Users and groups (phase 2)',
        'Per-metric ACL rules and audit log (phase 2)',
      ]}
    />
  )
}

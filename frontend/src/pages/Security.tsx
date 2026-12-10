import { IconCopy, IconKey, IconTrash } from '@tabler/icons-react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { Alert, Badge, Button, Card, Col, Form, InputGroup, Row, Table } from 'react-bootstrap'
import { api, type Permission } from '../api/client.ts'
import { useAuth } from '../auth.tsx'
import { Link } from 'react-router'

const MODE_TEXT = {
  passwordless: 'Anyone who can reach the server can read and write data (KairosDB behaviour).',
  mixed: 'Open like passwordless for now; per-metric rules arrive in phase 2.',
  authenticated: 'Every data request needs an API key or the admin password.',
}

const PERMISSIONS: { value: Permission; label: string }[] = [
  { value: 'read', label: 'Read' },
  { value: 'write', label: 'Write' },
  { value: 'read_write', label: 'Read and write' },
]

function ApiKeys() {
  const client = useQueryClient()
  const keys = useQuery({ queryKey: ['apikeys'], queryFn: api.apiKeys })
  const [name, setName] = useState('')
  const [permission, setPermission] = useState<Permission>('write')
  const [secret, setSecret] = useState<{ name: string; value: string } | null>(null)
  const [copied, setCopied] = useState(false)
  const create = useMutation({
    mutationFn: () => api.createApiKey(name.trim(), permission),
    onSuccess: (r) => {
      setSecret({ name: r.key.name, value: r.secret })
      setCopied(false)
      setName('')
      return client.invalidateQueries({ queryKey: ['apikeys'] })
    },
  })
  const revoke = useMutation({
    mutationFn: api.revokeApiKey,
    onSuccess: () => client.invalidateQueries({ queryKey: ['apikeys'] }),
  })

  return (
    <Card className="mb-3">
      <Card.Header>
        <Card.Title>
          <IconKey size={18} className="me-1" />
          API keys
        </Card.Title>
      </Card.Header>
      <Card.Body>
        <p className="text-secondary">
          Send a key as <code>Authorization: Bearer &lt;key&gt;</code> or as the password of HTTP Basic auth.
          KairoX stores only a hash: copy the key when it is shown.
        </p>
        <Form
          onSubmit={(e) => {
            e.preventDefault()
            create.mutate()
          }}
        >
          <Row className="g-2 align-items-end">
            <Col md={5}>
              <Form.Label>Name</Form.Label>
              <Form.Control
                value={name}
                maxLength={100}
                onChange={(e) => setName(e.target.value)}
                placeholder="e.g. collectd on web-01"
                required
              />
            </Col>
            <Col md={4}>
              <Form.Label>Permission</Form.Label>
              <Form.Select value={permission} onChange={(e) => setPermission(e.target.value as Permission)}>
                {PERMISSIONS.map((p) => (
                  <option key={p.value} value={p.value}>
                    {p.label}
                  </option>
                ))}
              </Form.Select>
            </Col>
            <Col md={3}>
              <Button type="submit" className="w-100" disabled={create.isPending || !name.trim()}>
                Create key
              </Button>
            </Col>
          </Row>
        </Form>
        {create.isError && <Alert variant="danger" className="mt-3">{create.error.message}</Alert>}
        {secret && (
          <Alert variant="success" className="mt-3" dismissible onClose={() => setSecret(null)}>
            <div className="mb-2">
              Key <strong>{secret.name}</strong> created. It is shown only once.
            </div>
            <InputGroup>
              <Form.Control readOnly value={secret.value} className="font-monospace" onFocus={(e) => e.target.select()} />
              <Button
                variant="outline-secondary"
                onClick={() => navigator.clipboard.writeText(secret.value).then(() => setCopied(true))}
              >
                <IconCopy size={16} className="me-1" />
                {copied ? 'Copied' : 'Copy'}
              </Button>
            </InputGroup>
          </Alert>
        )}
      </Card.Body>
      <Table responsive className="card-table table-vcenter mb-0">
        <thead>
          <tr>
            <th>Name</th>
            <th>Id</th>
            <th>Permission</th>
            <th>Created</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {keys.data?.length === 0 && (
            <tr>
              <td colSpan={5} className="text-secondary">
                No API keys yet.
              </td>
            </tr>
          )}
          {keys.data?.map((k) => (
            <tr key={k.id}>
              <td>{k.name}</td>
              <td className="font-monospace text-secondary">{k.id}</td>
              <td>
                <Badge bg="secondary-lt">{PERMISSIONS.find((p) => p.value === k.permission)?.label}</Badge>
              </td>
              <td>{new Date(k.created).toLocaleString()}</td>
              <td className="text-end">
                <Button
                  size="sm"
                  variant="ghost-danger"
                  disabled={revoke.isPending}
                  onClick={() => {
                    if (confirm(`Revoke the key "${k.name}"? Clients using it stop working at once.`)) revoke.mutate(k.id)
                  }}
                >
                  <IconTrash size={16} className="me-1" />
                  Revoke
                </Button>
              </td>
            </tr>
          ))}
        </tbody>
      </Table>
    </Card>
  )
}

function ChangePassword() {
  const [current, setCurrent] = useState('')
  const [next, setNext] = useState('')
  const change = useMutation({
    mutationFn: () => api.changePassword(current, next),
    onSuccess: () => {
      setCurrent('')
      setNext('')
    },
  })
  return (
    <Card className="mb-3">
      <Card.Header>
        <Card.Title>Admin password</Card.Title>
      </Card.Header>
      <Card.Body>
        <Form
          onSubmit={(e) => {
            e.preventDefault()
            change.mutate()
          }}
        >
          <Row className="g-2 align-items-end">
            <Col md={5}>
              <Form.Label>Current password</Form.Label>
              <Form.Control
                type="password"
                value={current}
                onChange={(e) => setCurrent(e.target.value)}
                autoComplete="current-password"
                required
              />
            </Col>
            <Col md={4}>
              <Form.Label>New password (12+ characters)</Form.Label>
              <Form.Control
                type="password"
                value={next}
                minLength={12}
                onChange={(e) => setNext(e.target.value)}
                autoComplete="new-password"
                required
              />
            </Col>
            <Col md={3}>
              <Button type="submit" className="w-100" disabled={change.isPending}>
                Change
              </Button>
            </Col>
          </Row>
        </Form>
        {change.isSuccess && (
          <Alert variant="success" className="mt-3">
            Password changed. Other sessions were logged out.
          </Alert>
        )}
        {change.isError && <Alert variant="danger" className="mt-3">{change.error.message}</Alert>}
      </Card.Body>
    </Card>
  )
}

export default function Security() {
  const auth = useAuth()
  if (!auth.status) return null
  if (!auth.isAdmin)
    return (
      <div className="kx-glass kx-panel kx-empty" style={{ flex: 'none', minHeight: 260 }}>
        <div className="fw-semibold" style={{ color: 'var(--kx-text)', fontSize: 16 }}>
          The security settings need the admin password
        </div>
        <Link to="/login" className="btn btn-primary mt-2">
          Sign in as admin
        </Link>
      </div>
    )
  return (
    <>
      <h2 className="page-title mb-3">Security</h2>
      <Card className="mb-3">
        <Card.Body>
          <div className="text-secondary small text-uppercase">Access mode</div>
          <div className="h3 mb-1">{auth.status.access_mode}</div>
          <div className="text-secondary">
            {MODE_TEXT[auth.status.access_mode]} Set it with <code>access_mode</code> in the <code>[security]</code>{' '}
            section of kairox.toml.
          </div>
        </Card.Body>
      </Card>
      <ApiKeys />
      <ChangePassword />
    </>
  )
}

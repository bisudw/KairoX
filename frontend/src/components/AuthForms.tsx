import { useMutation } from '@tanstack/react-query'
import { useState } from 'react'
import { Alert, Button, Card, Form } from 'react-bootstrap'
import { api } from '../api/client.ts'
import { useAuth } from '../auth.tsx'

const MIN_PASSWORD = 12

/** First start: exchange the setup token from the server log for the admin password. */
export function SetupCard() {
  const { refresh } = useAuth()
  const [token, setToken] = useState('')
  const [password, setPassword] = useState('')
  const [confirm, setConfirm] = useState('')
  const setup = useMutation({
    mutationFn: async () => {
      await api.setup(token.trim(), password)
      await api.login(password)
    },
    onSuccess: refresh,
  })
  const mismatch = confirm.length > 0 && confirm !== password
  return (
    <Card className="mx-auto mt-4" style={{ maxWidth: 480 }}>
      <Card.Body>
        <h2 className="card-title">Set the admin password</h2>
        <p className="text-secondary">
          This server has no admin password yet. Find the setup token in the server log (the line that says{' '}
          <code>setup_token=</code>, for example with <code>journalctl -u kairox</code>) and choose a password of at
          least {MIN_PASSWORD} characters.
        </p>
        <Form
          onSubmit={(e) => {
            e.preventDefault()
            setup.mutate()
          }}
        >
          <Form.Group className="mb-3">
            <Form.Label>Setup token</Form.Label>
            <Form.Control value={token} onChange={(e) => setToken(e.target.value)} autoComplete="off" required />
          </Form.Group>
          <Form.Group className="mb-3">
            <Form.Label>Admin password</Form.Label>
            <Form.Control
              type="password"
              value={password}
              minLength={MIN_PASSWORD}
              onChange={(e) => setPassword(e.target.value)}
              autoComplete="new-password"
              required
            />
          </Form.Group>
          <Form.Group className="mb-3">
            <Form.Label>Repeat password</Form.Label>
            <Form.Control
              type="password"
              value={confirm}
              isInvalid={mismatch}
              onChange={(e) => setConfirm(e.target.value)}
              autoComplete="new-password"
              required
            />
            <Form.Control.Feedback type="invalid">The passwords differ.</Form.Control.Feedback>
          </Form.Group>
          {setup.isError && <Alert variant="danger">{setup.error.message}</Alert>}
          <Button type="submit" className="w-100" disabled={setup.isPending || mismatch || password.length < MIN_PASSWORD}>
            {setup.isPending ? 'Saving…' : 'Set password'}
          </Button>
        </Form>
      </Card.Body>
    </Card>
  )
}

export function LoginCard({ reason }: { reason?: string }) {
  const { refresh } = useAuth()
  const [password, setPassword] = useState('')
  const login = useMutation({ mutationFn: () => api.login(password), onSuccess: refresh })
  return (
    <Card className="mx-auto mt-4" style={{ maxWidth: 420 }}>
      <Card.Body>
        <h2 className="card-title">Log in</h2>
        {reason && <p className="text-secondary">{reason}</p>}
        <Form
          onSubmit={(e) => {
            e.preventDefault()
            login.mutate()
          }}
        >
          <Form.Group className="mb-3">
            <Form.Label>User</Form.Label>
            <Form.Control value="admin" readOnly plaintext />
          </Form.Group>
          <Form.Group className="mb-3">
            <Form.Label>Password</Form.Label>
            <Form.Control
              type="password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              autoComplete="current-password"
              autoFocus
              required
            />
          </Form.Group>
          {login.isError && <Alert variant="danger">{login.error.message}</Alert>}
          <Button type="submit" className="w-100" disabled={login.isPending}>
            {login.isPending ? 'Logging in…' : 'Log in'}
          </Button>
        </Form>
      </Card.Body>
    </Card>
  )
}

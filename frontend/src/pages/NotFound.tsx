import { Link } from 'react-router'

export default function NotFound() {
  return (
    <div className="kx-glass kx-panel kx-empty">
      <div className="fw-semibold" style={{ color: 'var(--kx-text)', fontSize: 18 }}>
        Page not found
      </div>
      <Link to="/" className="btn btn-primary mt-2">
        Back to the overview
      </Link>
    </div>
  )
}

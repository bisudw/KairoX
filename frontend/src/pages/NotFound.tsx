import { Link } from 'react-router'

export default function NotFound() {
  return (
    <div className="empty">
      <p className="empty-title">Page not found</p>
      <div className="empty-action">
        <Link to="/" className="btn btn-primary">
          Back to the query explorer
        </Link>
      </div>
    </div>
  )
}

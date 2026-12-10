import { Card } from 'react-bootstrap'

interface Props {
  title: string
  phase: number
  items: string[]
}

/** A page that is planned but not built yet. */
export default function Placeholder({ title, phase, items }: Props) {
  return (
    <>
      <h2 className="page-title mb-3">{title}</h2>
      <Card>
        <Card.Body>
          <p className="text-secondary">Planned for phase {phase}:</p>
          <ul className="mb-0">
            {items.map((i) => (
              <li key={i}>{i}</li>
            ))}
          </ul>
        </Card.Body>
      </Card>
    </>
  )
}

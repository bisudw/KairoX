interface Props {
  title: string
  phase: number
  items: string[]
}

/** A page that is planned but not built yet. */
export default function Placeholder({ title, phase, items }: Props) {
  return (
    <>
      <header className="kx-header">
        <div className="d-flex flex-column gap-1">
          <h1 className="kx-title">{title}</h1>
          <span className="kx-sub">Planned for phase {phase}</span>
        </div>
      </header>
      <div className="kx-glass kx-panel" style={{ maxWidth: 760 }}>
        <ul className="m-0 ps-3 d-flex flex-column gap-2">
          {items.map((i) => (
            <li key={i}>{i}</li>
          ))}
        </ul>
      </div>
    </>
  )
}

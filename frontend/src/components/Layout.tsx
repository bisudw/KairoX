import { IconChartLine, IconMoon, IconRefreshDot, IconServer2, IconSettings, IconShieldLock, IconSun } from '@tabler/icons-react'
import { useQuery } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { Container, Nav, Navbar } from 'react-bootstrap'
import { NavLink, Outlet } from 'react-router'
import { api } from '../api/client.ts'

const NAV = [
  { to: '/', label: 'Query', icon: IconChartLine, end: true },
  { to: '/rollups', label: 'Rollups', icon: IconRefreshDot },
  { to: '/cluster', label: 'Cluster', icon: IconServer2 },
  { to: '/security', label: 'Security', icon: IconShieldLock },
  { to: '/settings', label: 'Settings', icon: IconSettings },
]

type Theme = 'light' | 'dark'

function useTheme(): [Theme, () => void] {
  const [theme, setTheme] = useState<Theme>(() => (localStorage.getItem('kairox-theme') as Theme) ?? 'light')
  useEffect(() => {
    document.documentElement.setAttribute('data-bs-theme', theme)
    localStorage.setItem('kairox-theme', theme)
  }, [theme])
  return [theme, () => setTheme((t) => (t === 'light' ? 'dark' : 'light'))]
}

export default function Layout() {
  const [theme, toggleTheme] = useTheme()
  const version = useQuery({ queryKey: ['version'], queryFn: api.version })

  return (
    <div className="page">
      <Navbar expand="md" className="navbar-expand-md d-print-none" as="header">
        <Container fluid="xl">
          <Navbar.Brand as={NavLink} to="/" className="fw-bold">
            KairoX
          </Navbar.Brand>
          <Navbar.Toggle aria-controls="kairox-nav" />
          <Navbar.Collapse id="kairox-nav">
            <Nav className="me-auto">
              {NAV.map(({ to, label, icon: Icon, end }) => (
                <Nav.Link key={to} as={NavLink} to={to} end={end}>
                  <Icon size={18} className="me-1" stroke={1.75} />
                  {label}
                </Nav.Link>
              ))}
            </Nav>
            <Nav className="align-items-center">
              <Navbar.Text className="me-3 small text-secondary">
                {version.data?.version ?? (version.isError ? 'server offline' : '…')}
              </Navbar.Text>
              <button
                type="button"
                className="btn btn-ghost-secondary btn-icon"
                onClick={toggleTheme}
                aria-label={theme === 'light' ? 'Switch to dark mode' : 'Switch to light mode'}
              >
                {theme === 'light' ? <IconMoon size={18} /> : <IconSun size={18} />}
              </button>
            </Nav>
          </Navbar.Collapse>
        </Container>
      </Navbar>
      <div className="page-wrapper">
        <div className="page-body">
          <Container fluid="xl">
            <Outlet />
          </Container>
        </div>
      </div>
    </div>
  )
}

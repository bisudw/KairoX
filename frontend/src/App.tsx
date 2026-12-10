import type { ReactNode } from 'react'
import { Route, Routes } from 'react-router'
import Layout from './components/Layout.tsx'
import Cluster from './pages/Cluster.tsx'
import Jobs from './pages/Jobs.tsx'
import Monitor from './pages/Monitor.tsx'
import NotFound from './pages/NotFound.tsx'
import Overview from './pages/Overview.tsx'
import QueryExplorer from './pages/QueryExplorer.tsx'
import Rollups from './pages/Rollups.tsx'
import Security from './pages/Security.tsx'
import Settings from './pages/Settings.tsx'

/** Pages that are lists and forms scroll inside the main area; the window itself never scrolls. */
const Scroll = ({ children }: { children: ReactNode }) => <div className="kx-page-scroll">{children}</div>

export default function App() {
  return (
    <Routes>
      <Route element={<Layout />}>
        <Route index element={<Overview />} />
        <Route path="query" element={<QueryExplorer />} />
        <Route path="rollups" element={<Scroll><Rollups /></Scroll>} />
        <Route path="jobs" element={<Scroll><Jobs /></Scroll>} />
        <Route path="cluster" element={<Scroll><Cluster /></Scroll>} />
        <Route path="monitor" element={<Scroll><Monitor /></Scroll>} />
        <Route path="security" element={<Scroll><Security /></Scroll>} />
        <Route path="settings" element={<Scroll><Settings /></Scroll>} />
        <Route path="login" element={null} />
        <Route path="*" element={<Scroll><NotFound /></Scroll>} />
      </Route>
    </Routes>
  )
}

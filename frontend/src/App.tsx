import { Route, Routes } from 'react-router'
import Layout from './components/Layout.tsx'
import Cluster from './pages/Cluster.tsx'
import Jobs from './pages/Jobs.tsx'
import NotFound from './pages/NotFound.tsx'
import QueryExplorer from './pages/QueryExplorer.tsx'
import Rollups from './pages/Rollups.tsx'
import Security from './pages/Security.tsx'
import Settings from './pages/Settings.tsx'

export default function App() {
  return (
    <Routes>
      <Route element={<Layout />}>
        <Route index element={<QueryExplorer />} />
        <Route path="rollups" element={<Rollups />} />
        <Route path="jobs" element={<Jobs />} />
        <Route path="cluster" element={<Cluster />} />
        <Route path="security" element={<Security />} />
        <Route path="settings" element={<Settings />} />
        <Route path="*" element={<NotFound />} />
      </Route>
    </Routes>
  )
}

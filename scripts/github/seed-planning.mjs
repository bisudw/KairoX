#!/usr/bin/env node
// Create GitHub labels, milestones, issues and a Projects board from
// .github/planning/backlog.json. Safe to re-run: existing items (matched by
// name or title) are left alone.
//
// Needs the GitHub CLI, logged in with the `project` scope:
//   gh auth login --scopes project
// Usage (from the repo root):
//   node scripts/github/seed-planning.mjs [--repo owner/name] [--no-project] [--dry-run]

import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'

const args = process.argv.slice(2)
const flag = (f) => args.includes(f)
const opt = (f) => (args.includes(f) ? args[args.indexOf(f) + 1] : undefined)
const dryRun = flag('--dry-run')

function gh(ghArgs, { json = false } = {}) {
  if (dryRun && !ghArgs.includes('list') && !(ghArgs[0] === 'api' && !ghArgs.includes('--method'))) {
    console.log('[dry-run] gh', ghArgs.join(' '))
    return json ? [] : ''
  }
  const out = execFileSync('gh', ghArgs, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] })
  return json ? JSON.parse(out || 'null') : out.trim()
}

const repo = opt('--repo') ?? gh(['repo', 'view', '--json', 'nameWithOwner', '-q', '.nameWithOwner'])
const owner = repo.split('/')[0]
const backlog = JSON.parse(readFileSync(new URL('../../.github/planning/backlog.json', import.meta.url), 'utf8'))
console.log(`Seeding ${repo}: ${backlog.labels.length} labels, ${backlog.milestones.length} milestones, ${backlog.issues.length} issues`)

// Labels
const labels = new Set(gh(['label', 'list', '--repo', repo, '--limit', '500', '--json', 'name'], { json: true }).map((l) => l.name))
for (const l of backlog.labels) {
  if (labels.has(l.name)) continue
  gh(['label', 'create', l.name, '--repo', repo, '--color', l.color, '--description', l.description])
  console.log('label +', l.name)
}

// Milestones
const existingMs = gh(['api', `repos/${repo}/milestones?state=all&per_page=100`], { json: true }) ?? []
const msNumber = new Map(existingMs.map((m) => [m.title, m.number]))
for (const m of backlog.milestones) {
  if (msNumber.has(m.title)) continue
  const created = gh(
    ['api', `repos/${repo}/milestones`, '--method', 'POST', '-f', `title=${m.title}`, '-f', `description=${m.description}`],
    { json: true },
  )
  msNumber.set(m.title, created?.number)
  console.log('milestone +', m.title)
}

// Issues
const existingIssues = new Set(
  gh(['issue', 'list', '--repo', repo, '--state', 'all', '--limit', '1000', '--json', 'title'], { json: true }).map((i) => i.title),
)
const phaseLabel = ['phase-0', 'phase-1', 'phase-2', 'phase-3', 'phase-4', null]
const created = []
for (const i of backlog.issues) {
  if (existingIssues.has(i.title)) continue
  const ms = backlog.milestones[i.m].title
  const lbls = [...i.labels, phaseLabel[i.m]].filter(Boolean)
  const body = `${i.body || ''}\n\n_From the KairoX development plan (docs/plan.md)._`.trim()
  const url = gh(['issue', 'create', '--repo', repo, '--title', i.title, '--body', body, '--milestone', ms, '--label', lbls.join(',')])
  created.push(url)
  console.log('issue +', i.title)
}

// Projects board
if (!flag('--no-project')) {
  const title = 'KairoX Roadmap'
  const projects = gh(['project', 'list', '--owner', owner, '--format', 'json'], { json: true })?.projects ?? []
  let project = projects.find((p) => p.title === title)
  if (!project) {
    project = gh(['project', 'create', '--owner', owner, '--title', title, '--format', 'json'], { json: true })
    console.log('project +', title)
    if (project?.number) gh(['project', 'link', String(project.number), '--owner', owner, '--repo', repo])
  }
  if (project?.number) {
    const issues = gh(['issue', 'list', '--repo', repo, '--state', 'open', '--limit', '1000', '--json', 'url'], { json: true })
    const inProject = new Set(
      (gh(['project', 'item-list', String(project.number), '--owner', owner, '--limit', '1000', '--format', 'json'], { json: true })?.items ?? [])
        .map((it) => it.content?.url)
        .filter(Boolean),
    )
    for (const { url } of issues) {
      if (inProject.has(url)) continue
      gh(['project', 'item-add', String(project.number), '--owner', owner, '--url', url])
    }
    console.log(`project "${title}" has every open issue`)
  }
}

console.log(`Done. ${created.length} new issues.`)

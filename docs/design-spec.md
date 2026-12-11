# KairoX UI design spec (approved 2026-12-10)

Mockup: https://claude.ai/artifact/NzPZmSuJbFHbYpj7KwTjWh

## Layout

- Every page fills the window (100vw x 100vh). No page-level vertical scroll; only inner panels scroll.
- Shell: 16px outer padding, 14px gap. Glass top bar (min 64px, radius 20px): logo, 8 items (Overview, Query, Rollups,
  Jobs, Cluster, Monitor, Security, Settings; icon 18px + label, item 44px tall, radius 13px), then dark/light toggle,
  avatar, sign out. No search, no alerts.
- One-view rule (2026-12-11): every page is a single fixed view. The page never scrolls; only inner elements (a table,
  a list, a card body) may scroll.
- Sections with several parts (Jobs, Rollups, Security, Settings) use `SectionLayout`
  (`frontend/src/components/SectionLayout.tsx`): a 232px glass side menu, one sub-page at a time on the right, each
  sub-page its own route (e.g. `/jobs`, `/jobs/export`, `/jobs/import`). Sub-page header via `SubPageHeader`; cards
  under it shrink to fit and scroll their own body or table (sticky table header). Admin-only items use `adminOnly`.
- Under 900px: page may scroll, nav wraps to its own line and scrolls sideways, grids go to one column.
- Overview: header (title + time-range pills) / 4 KPI tiles / grid 2fr 1fr, rows 1.45fr 1fr: load chart (ingest +
  query rate) top-left, CPU/Memory/Disk rings bottom-left, node health list spans the right column.
- Query: form flex 4 / chart flex 6. Form collapses to a 60px rail (expand, metric, range, counts, Run). Order: Metric
  (searchable), Time range (dropdown presets + custom from/to), Group by (+ rows: Tags/Time/Value + input), Aggregators
  (+ opens popup with searchable grouped list; rows reorder up/down, click to edit, remove), Tags (+ rows: tag =
  values). Only Run query; no Save/JSON/Export.
- Login: full width, hero text left, glass card right (max ~420px), animated blurred orbs + wave line.

## Colours (dark default / light)

| Token | Dark | Light |
| --- | --- | --- |
| background | linear-gradient(135deg,#1B1340,#2B1F68 45%,#45369C) | linear-gradient(135deg,#C7BFF8,#A99CF0 50%,#8C7DE6) |
| text | #F6F4FF | #1C1546 |
| muted | #C3BCEB | #40387A |
| glass | rgba(255,255,255,.08) | rgba(255,255,255,.50) |
| chip | rgba(255,255,255,.07) | rgba(255,255,255,.45) |
| field | rgba(15,8,45,.35) | rgba(255,255,255,.80) |
| border | rgba(255,255,255,.16) | rgba(255,255,255,.80) |
| border-soft | rgba(255,255,255,.08) | rgba(28,21,70,.10) |
| grid / track | rgba(255,255,255,.10) / .12 | rgba(28,21,70,.12) |
| popover | rgba(40,28,96,.94) | rgba(250,248,255,.97) |
| active nav | rgba(255,255,255,.16) | rgba(255,255,255,.85) |
| link | #FFB3C6 | #A3163F |
| series | #FF5C8A, #FFB054, #A89BFF | #D6336C, #C2410C, #5B4BC4 |
| ok / warn | #3DDC97 / #FFC266 | #0F7B4F / #9A5B00 |

- Primary button: linear-gradient(90deg,#FF4D7D,#FF8A4C 70%,#FFB054), white text, shadow 0 10px 26px rgba(255,92,138,.40).
- Logo / avatar: linear-gradient(135deg,#FF5C8A,#FFB054) and linear-gradient(135deg,#8B7CF6,#FF5C8A).
- Focus: border #FF6B8B + 0 0 0 4px rgba(255,92,138,.22).
- Orbs: pink rgba(255,92,138,.35) top-left, orange rgba(255,159,67,.30) bottom-right.

## Glass

- backdrop-filter blur(26px) saturate(160%) (login card 28px); modal scrim rgba(12,6,36,.45) + blur(6px).
- Shadow 0 18px 50px rgba(20,10,60,.25), inset 0 1px 0 rgba(255,255,255,.18).
- Radii: panels 24, top bar 20, KPI 20, inputs/buttons 12-14, rows 12, small buttons 8-9, pills 999.

## Type and spacing

- Inter 400-700 UI; Space Grotesk 600/700 headings, KPI numbers, logo; tabular numbers.
- Title 26, panel title 15-17, body 14, labels 13, meta 11.5-12.5, KPI 30.
- Panel gap 16, padding 14-18, row gap 6, row height 40, main touch targets 44.

## Scrollbars

- WebKit 10px (nav 4px), transparent track, thumb linear-gradient(180deg,rgba(255,92,138,.55),rgba(255,176,84,.55)),
  radius 10, 3px transparent border; hover full #FF5C8A→#FFB054.
- Firefox: scrollbar-width thin; scrollbar-color rgba(255,120,140,.65) transparent, only where ::-webkit-scrollbar is
  unsupported.

## Charts

- Lines 2.2-2.5px, non-scaling-stroke; ingest has area fill (.45→0); secondary series dashed 6 4 on its own right axis.
- 5 y-ticks, 5 x-labels. Rings r=32, stroke 9, pink→orange gradient.
- Status always shown as text + colour dot.

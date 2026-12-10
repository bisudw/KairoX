import { useEffect, useRef } from 'react'
import uPlot from 'uplot'
import 'uplot/dist/uPlot.min.css'

// Tabler's palette, readable in light and dark themes.
const COLORS = ['#206bc4', '#d63939', '#2fb344', '#f76707', '#ae3ec9', '#0ca678', '#f59f00', '#4263eb', '#d6336c', '#17a2b8']

export interface TimeChartProps {
  data: [number[], ...(number | null)[][]]
  labels: string[]
  height?: number
}

/** Line chart of aligned series (x in seconds), resized with its container. */
export default function TimeChart({ data, labels, height = 360 }: TimeChartProps) {
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const el = ref.current
    if (!el) return
    const dark = document.documentElement.getAttribute('data-bs-theme') === 'dark'
    const axis = { stroke: dark ? '#9aa0ac' : '#667382', grid: { stroke: dark ? '#2c3646' : '#e6e7e9' } }
    const opts: uPlot.Options = {
      width: el.clientWidth,
      height,
      series: [
        {},
        ...labels.map((label, i) => ({
          label,
          stroke: COLORS[i % COLORS.length],
          width: 1.5,
          spanGaps: false,
          points: { show: data[0].length < 200 },
        })),
      ],
      axes: [axis, axis],
      scales: { x: { time: true } },
      cursor: { drag: { x: true, y: false } },
      legend: { live: true },
    }
    const plot = new uPlot(opts, data, el)
    const ro = new ResizeObserver(() => plot.setSize({ width: el.clientWidth, height }))
    ro.observe(el)
    return () => {
      ro.disconnect()
      plot.destroy()
    }
  }, [data, labels, height])

  return <div ref={ref} className="kairox-chart" />
}

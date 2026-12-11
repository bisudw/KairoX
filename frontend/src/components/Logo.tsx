import { useId } from 'react'

/** The KairoX mark: a rising trend line on the pink-to-orange tile. */
export default function Logo({ size = 34 }: { size?: number }) {
  const id = useId()
  return (
    <svg width={size} height={size} viewBox="0 0 44 44" aria-hidden="true">
      <defs>
        <linearGradient id={id} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#FF5C8A" />
          <stop offset="1" stopColor="#FFB054" />
        </linearGradient>
      </defs>
      <rect width="44" height="44" rx="13" fill={`url(#${id})`} />
      <path
        d="M12 30 L19 19 L24 25 L32 13"
        fill="none"
        stroke="#fff"
        strokeWidth="3.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  )
}

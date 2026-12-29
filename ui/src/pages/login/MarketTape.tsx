// The market tape on the sign-in brand stage: a price trace drifting left over faint candles and grid lines. It shows
// no figures, tickers or times, so it never passes for real data. The walk is seeded (the same tape every time) and one
// period long; drawn twice side by side, it loops seamlessly by moving the strip half its width (transform only).
// Paused on hover and focus, by its pause button, and still under reduced motion (globals.css).
import { useMemo } from 'react'
import { cn } from '@/lib/utils'

export type Candle = { open: number; close: number; high: number; low: number }

/** Seeded PRNG (mulberry32): the tape is the same on every load. */
function rng(seed: number) {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

/**
 * One period of candles on a 0..1 scale whose last close returns to the first open, so two periods join without a
 * step. Pure, for the test.
 */
export function tapeCandles(n: number, seed = 1): Candle[] {
  const r = rng(seed)
  const steps = Array.from({ length: n }, () => (r() - 0.5) * 0.09 + Math.sin(r() * Math.PI * 2) * 0.01)
  const drift = steps.reduce((a, b) => a + b, 0) / n
  let price = 0.5
  return steps.map((s) => {
    const open = price
    // pull back towards the middle so the trace stays on the stage
    const close = Math.min(0.9, Math.max(0.1, open + (s - drift) + (0.5 - open) * 0.04))
    price = close
    const wick = 0.01 + r() * 0.035
    return { open, close, high: Math.max(open, close) + wick * r(), low: Math.min(open, close) - wick * r() }
  })
}

const W = 1200 // one period, in SVG units
const H = 300

export function MarketTape({ paused, className }: { paused: boolean; className?: string }) {
  const { line, area, candles } = useMemo(() => {
    const cs = tapeCandles(48)
    // close the loop: the period's last close is the next period's first open
    cs[cs.length - 1]!.close = cs[0]!.open
    const step = W / cs.length
    const y = (v: number) => H - v * H
    const pts: string[] = []
    for (const k of [0, 1])
      cs.forEach((c, i) => {
        const x = k * W + i * step
        if (k === 0 && i === 0) pts.push(`M${x},${y(c.open)}`)
        pts.push(`L${x + step},${y(c.close)}`)
      })
    const line = pts.join(' ')
    return { line, area: `${line} L${2 * W},${H} L0,${H} Z`, candles: cs }
  }, [])
  const step = W / candles.length
  const y = (v: number) => H - v * H

  return (
    <div
      aria-hidden="true"
      className={cn(
        'market-tape pointer-events-none overflow-clip mask-[linear-gradient(to_right,transparent,var(--foreground)_14%,var(--foreground)_86%,transparent)]',
        className,
      )}
    >
      {/* grid lines stay still; only the strip moves */}
      <svg className="absolute inset-0 size-full" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none">
        {[0.2, 0.4, 0.6, 0.8].map((v) => (
          <line key={v} x1={0} x2={W} y1={y(v)} y2={y(v)} stroke="var(--border)" strokeWidth={1} vectorEffect="non-scaling-stroke" />
        ))}
      </svg>
      <div
        className={cn(
          'animate-tape absolute inset-y-0 left-0 w-[200%] group-hover/stage:paused group-focus-within/stage:paused',
          paused && 'paused',
        )}
      >
        <svg className="size-full" viewBox={`0 0 ${2 * W} ${H}`} preserveAspectRatio="none">
          <defs>
            <linearGradient id="market-tape-fill" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="var(--info)" stopOpacity={0.22} />
              <stop offset="100%" stopColor="var(--info)" stopOpacity={0} />
            </linearGradient>
          </defs>
          {[0, 1].map((k) =>
            candles.map((c, i) => {
              const x = k * W + i * step + step / 2
              const up = c.close >= c.open
              const tone = up ? 'var(--success)' : 'var(--destructive)'
              return (
                <g key={`${k}-${i}`} opacity={0.5}>
                  <line x1={x} x2={x} y1={y(c.high)} y2={y(c.low)} stroke={tone} strokeWidth={1} vectorEffect="non-scaling-stroke" />
                  <rect x={x - step * 0.28} width={step * 0.56} y={y(Math.max(c.open, c.close))} height={Math.max(2, Math.abs(y(c.open) - y(c.close)))} fill={tone} />
                </g>
              )
            }),
          )}
          <path d={area} fill="url(#market-tape-fill)" />
          <path d={line} fill="none" stroke="var(--info)" strokeWidth={2} strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
        </svg>
      </div>
    </div>
  )
}

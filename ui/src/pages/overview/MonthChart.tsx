// The MTM of every trading day of the month: bars up for a gain and down for a loss, today's as it stands now, and the
// running total as a line on the same scale. A day whose figure is not whole has a star. Each day tells its figures to the
// pointer and to the keyboard: Tab enters at today, the arrows go from day to day. The table has the same figures.
import { useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { fmtDate } from '@/lib/format'
import { cn } from '@/lib/utils'
import { resultIn, shortResultIn, type MoneyUnit } from '@/lib/money'
import { ticks, type Bar } from './rules'

const HEIGHT = 200
const PAD = { top: 12, right: 72, bottom: 24, left: 60 }
const NARROWEST = 280
const LABEL_ROOM = 22

/** Round at the end of the value, square on the zero line. */
function barPath(x: number, width: number, zero: number, end: number): string {
  const height = Math.abs(end - zero)
  if (height < 0.5) return ''
  const inwards = end < zero ? 1 : -1
  const r = Math.min(4, height, width / 2)
  return `M${x},${zero} V${end + inwards * r} Q${x},${end} ${x + r},${end} H${x + width - r} Q${x + width},${end} ${x + width},${end + inwards * r} V${zero} Z`
}

function useWidth() {
  const box = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState(600)
  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const observer = new ResizeObserver(([entry]) => entry && setWidth(Math.max(NARROWEST, entry.contentRect.width)))
    observer.observe(el)
    return () => observer.disconnect()
  }, [])
  return { box, width }
}

/** From one day to the next with the arrows, and to the ends of the month. */
function onArrows(e: KeyboardEvent<SVGSVGElement>) {
  const days = [...e.currentTarget.querySelectorAll<SVGGElement>('[data-day]')]
  const at = days.findIndex((day) => day === document.activeElement)
  const to = new Map([['ArrowLeft', at - 1], ['ArrowRight', at + 1], ['Home', 0], ['End', days.length - 1]]).get(e.key)
  if (at < 0 || to === undefined) return
  e.preventDefault()
  days[to]?.focus()
}

const dayName = ({ day, isToday }: Bar) => (isToday ? `${fmtDate(day)}, now` : fmtDate(day))

function inWords(bar: Bar, unit: MoneyUnit): string {
  const mtm = bar.mtm === null ? '' : `MTM ${resultIn(unit, bar.mtm)}, `
  return `${dayName(bar)}: ${mtm}total ${resultIn(unit, bar.running)}${bar.missing ? `. ${bar.missing}` : ''}`
}

export function MonthChart({ bars, unit }: { bars: readonly Bar[]; unit: MoneyUnit }) {
  const { box, width } = useWidth()
  const [near, setNear] = useState<string | null>(null)
  const [visited, setVisited] = useState<string | null>(null)

  const values = bars.flatMap((b) => [b.mtm ?? 0, b.running])
  const [low, high] = [Math.min(0, ...values), Math.max(0, ...values)]
  const room = (high - low || 1) * 0.08
  const lines = ticks(low < 0 ? low - room : 0, high + room)
  const bottom = Math.min(low, lines[0] ?? low)
  const top = Math.max(high, lines.at(-1) ?? high)
  const plot = { width: width - PAD.left - PAD.right, height: HEIGHT - PAD.top - PAD.bottom }
  const y = (v: number) => PAD.top + ((top - v) / (top - bottom || 1)) * plot.height
  const band = plot.width / bars.length
  const barWidth = Math.min(24, Math.max(4, band - 2))
  const middle = (i: number) => PAD.left + band * (i + 0.5)
  // where the days stand close, only some of them have a number
  const every = Math.ceil(LABEL_ROOM / band)
  const last = bars.at(-1)
  if (!last) return null
  const entry = bars.some((b) => b.day === visited) ? visited : last.day

  return (
    <div ref={box}>
      {/* the days take the focus; the chart only takes the arrows between them */}
      {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions */}
      <svg width={width} height={HEIGHT} role="group" onKeyDown={onArrows} aria-label={`MTM of each trading day of the month, total ${resultIn(unit, last.running)}`} className="block max-w-full">
        {lines.map((v) => (
          <g key={v} aria-hidden="true">
            <line x1={PAD.left} x2={width - PAD.right} y1={y(v)} y2={y(v)} stroke={v === 0 ? 'var(--muted-foreground)' : 'var(--border)'} />
            <text x={PAD.left - 8} y={y(v)} dy="0.32em" textAnchor="end" className="fill-muted-foreground text-[11px]">
              {shortResultIn(unit, v)}
            </text>
          </g>
        ))}
        {bars.map((bar, i) => (
          <Tooltip key={bar.day}>
            <TooltipTrigger
              render={
                <g
                  role="img"
                  data-day={bar.day}
                  tabIndex={bar.day === entry ? 0 : -1}
                  aria-label={inWords(bar, unit)}
                  onPointerEnter={() => setNear(bar.day)}
                  onPointerLeave={() => setNear(null)}
                  onFocus={() => {
                    setNear(bar.day)
                    setVisited(bar.day)
                  }}
                  onBlur={() => setNear(null)}
                  className="outline-none focus-visible:[&>rect]:stroke-ring"
                />
              }
            >
              <rect x={PAD.left + band * i} y={PAD.top} width={band} height={plot.height} fill="transparent" strokeWidth={2} />
              {bar.mtm !== null && (
                <path
                  d={barPath(middle(i) - barWidth / 2, barWidth, y(0), y(bar.mtm))}
                  fill={bar.mtm < 0 ? 'var(--destructive)' : 'var(--success)'}
                  opacity={near === null || near === bar.day ? 1 : 0.45}
                />
              )}
              {(bar.isToday || (bars.length - 1 - i) % every === 0) && (
                <text x={middle(i)} y={HEIGHT - 6} textAnchor="middle" className={cn('text-[11px]', bar.isToday ? 'fill-foreground font-medium' : 'fill-muted-foreground')}>
                  {Number(bar.day.slice(8))}
                  {bar.missing && '*'}
                </text>
              )}
            </TooltipTrigger>
            <TooltipContent className="flex-col items-start gap-0.5">
              <span>{dayName(bar)}</span>
              {bar.mtm !== null && <span className="font-mono">MTM {resultIn(unit, bar.mtm)}</span>}
              <span className="font-mono">Total {resultIn(unit, bar.running)}</span>
              {bar.missing && <span>{bar.missing}</span>}
            </TooltipContent>
          </Tooltip>
        ))}
        <g aria-hidden="true" pointerEvents="none">
          <path d={bars.map((b, i) => `${i ? 'L' : 'M'}${middle(i)},${y(b.running)}`).join(' ')} fill="none" stroke="var(--foreground)" strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" />
          <circle cx={middle(bars.length - 1)} cy={y(last.running)} r={4} fill="var(--foreground)" stroke="var(--card)" strokeWidth={2} />
          <text x={middle(bars.length - 1) + 10} y={y(last.running)} dy="0.32em" className="fill-foreground text-[11px] font-medium">
            {shortResultIn(unit, last.running)}
          </text>
        </g>
      </svg>
    </div>
  )
}

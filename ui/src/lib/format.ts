// One clock: IST. Every timestamp the UI shows goes through these formatters; browser-local time is never shown. IST is
// UTC+05:30 all year, so the zone is fixed, not the viewer's.
export const IST = 'Asia/Kolkata'

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
const IST_OFFSET_MS = 330 * 60_000
const p2 = (n: number) => String(n).padStart(2, '0')

/** Calendar parts of an instant in IST. */
export function istParts(d: Date) {
  const t = new Date(d.getTime() + IST_OFFSET_MS)
  return {
    y: t.getUTCFullYear(),
    mo: t.getUTCMonth(),
    d: t.getUTCDate(),
    h: t.getUTCHours(),
    mi: t.getUTCMinutes(),
    s: t.getUTCSeconds(),
  }
}

const toDate = (v: string | number | Date) => (v instanceof Date ? v : new Date(v))

/** `19-Oct-2026 14:32:07 IST` (the default for any timestamp). */
export function fmtTime(iso: string | number | Date | null | undefined): string {
  if (iso === null || iso === undefined || iso === '') return '—'
  const d = toDate(iso)
  if (Number.isNaN(d.getTime())) return String(iso)
  const x = istParts(d)
  return `${p2(x.d)}-${MONTHS[x.mo]}-${x.y} ${p2(x.h)}:${p2(x.mi)}:${p2(x.s)} IST`
}

/** `14:32:07 IST` (clocks, same-day events). */
export function fmtClock(iso: string | number | Date | null | undefined): string {
  if (iso === null || iso === undefined || iso === '') return '—'
  const d = toDate(iso)
  if (Number.isNaN(d.getTime())) return String(iso)
  const x = istParts(d)
  return `${p2(x.h)}:${p2(x.mi)}:${p2(x.s)} IST`
}

/** The day of a moment in India, YYYY-MM-DD. */
export function istDate(at: string | Date): string {
  const x = istParts(toDate(at))
  return `${x.y}-${p2(x.mo + 1)}-${p2(x.d)}`
}

/** The time of day of a moment in India, HH:MM:SS. */
export function istTime(at: string | Date): string {
  const x = istParts(toDate(at))
  return `${p2(x.h)}:${p2(x.mi)}:${p2(x.s)}`
}

/** Today in India, for date boxes and filters. */
export const istToday = (now: Date = new Date()) => istDate(now)

const nf = new Intl.NumberFormat('en-IN')

/** Indian digit grouping for counts (38,079 → 38,079; 1234567 → 12,34,567). */
export function fmtInt(n: number | null | undefined): string {
  return n === null || n === undefined ? '—' : nf.format(n)
}

const short = new Intl.NumberFormat('en-IN', { maximumFractionDigits: 1 })

/** With at most one decimal place: 92.54 → 92.5, 5 → 5. */
export const fmtShort = (n: number) => short.format(n)

/** A calendar date (YYYY-MM-DD, no time zone): `19-Oct-2026`. */
export function fmtDate(iso: string | null | undefined): string {
  if (!iso) return '—'
  const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso)
  if (!m) return iso
  return `${m[3]}-${MONTHS[Number(m[2]) - 1] ?? m[2]}-${m[1]}`
}

/** The decimals of a price, when they are not the usual two. Currency contracts have four. */
export const priceDecimals = (segment: string | null | undefined) => (segment === 'NSECD' ? 4 : undefined)

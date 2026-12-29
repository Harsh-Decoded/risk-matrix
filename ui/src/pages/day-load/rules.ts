// The rules of the page Day load, as pure functions.
import type { Tone } from '@/components/app/badges'
import { fmtClock, fmtDate } from '@/lib/format'
import type { DayFile, DayWish, EndingKind, FileOutcome, LoadRequest, OpeningCheck, OpeningDifferenceKind, RunResult, SegmentDay, SegmentState } from '@/lib/server/types'
import { capital, segmentName } from '@/lib/words'

type State = { name: string; tone: Tone }

export const OUTCOME: Record<FileOutcome, State> = {
  loaded: { name: 'Loaded', tone: 'success' },
  unchanged: { name: 'Loaded before', tone: 'success' },
  refused: { name: 'Refused', tone: 'destructive' },
  missing: { name: 'Not there', tone: 'warning' },
  waiting: { name: 'Waits', tone: 'info' },
}

export const SEGMENT_STATE: Record<SegmentState, State> = {
  closed: { name: 'closed', tone: 'neutral' },
  not_ready: { name: 'not ready', tone: 'destructive' },
  ready_with_gaps: { name: 'ready with gaps', tone: 'warning' },
  ready: { name: 'ready', tone: 'success' },
}

export const RESULT: Record<RunResult, State> = {
  fine: { name: 'Done', tone: 'success' },
  look: { name: 'Look at it', tone: 'warning' },
  failed: { name: 'Failed', tone: 'destructive' },
}

/** `look`: where the reason is most often. */
export const DIFFERENCE: Record<OpeningDifferenceKind, State & { look: string }> = {
  only_ours: { name: 'Not in the file', tone: 'destructive', look: 'A trade that the broker does not have, a transfer, or a contract that the file names otherwise' },
  only_brokers: { name: 'Only in the file', tone: 'destructive', look: 'A trade that no order system reported, shares that came in, or a new client' },
  quantity: { name: 'Another quantity', tone: 'destructive', look: 'The trades of the day before, a bonus or split, or shares that are delivered later' },
  cost: { name: 'Another cost', tone: 'warning', look: 'A price or charges that the broker counts otherwise' },
}

export const ENDING: Record<EndingKind, State> = {
  money: { name: 'Money', tone: 'neutral' },
  nothing: { name: 'Nothing', tone: 'neutral' },
  delivery: { name: 'Delivery', tone: 'info' },
  unknown: { name: 'Not known', tone: 'destructive' },
}

/** `NSE cash, MCX of 28-Dec-2026`, day by day, because holidays differ. */
export function segmentsInWords(all: readonly SegmentDay[]): string {
  const days = [...new Set(all.map((s) => s.day))]
  return days.map((day) => `${all.filter((s) => s.day === day).map((s) => segmentName(s.segment)).join(', ')} of ${fmtDate(day)}`).join('; ')
}

/** Of segments whose contracts that ended nobody knows yet. */
export function notClosedInWords(segments: readonly string[]): string {
  return `Nobody knows yet what ended in ${segments.map(segmentName).join(', ')}: closing prices are missing, or the day was never loaded.`
}

/** What a person has to know about the opening of the day before looking at the lines. */
export function openingInWords({ opened_by, can_open_from_own, compared, not_closed }: OpeningCheck): string | null {
  if (opened_by === 'own') return 'This day was opened from our own positions, without the broker’s file. The file takes their place as soon as it comes.'
  if (opened_by === null) {
    if (can_open_from_own) return 'The broker’s opening file is not there, so the day has no opening positions. Our own positions of the day before can take its place until it comes.'
    return `The broker’s opening file is not there, so the day has no opening positions.${not_closed.length > 0 ? ` Our own positions cannot take its place, because these are not closed: ${segmentsInWords(not_closed)}.` : ''}`
  }
  return compared === null ? 'There is nothing to compare the broker’s file with, because no segment of the day before is closed.' : null
}

/** Nothing of it is in use yet. */
export const isOpen = (file: DayFile) => file.outcome === 'refused' || file.outcome === 'missing' || file.outcome === 'waiting'

export const isUnderWay = (request: LoadRequest | null) => request !== null && request.ended_at === null

const WISH: Record<DayWish, { asked: string; now: string }> = {
  load: { asked: '', now: 'The files are being loaded.' },
  load_doubtful: { asked: ', with refused files', now: 'The files are being loaded.' },
  open_from_own: { asked: ' to open from our own positions', now: 'The day is being opened.' },
}

/** What became of the last wish, in a sentence. */
export function requestInWords({ asked_at, wish, started_at, answer }: LoadRequest): string {
  const asked = `Asked at ${fmtClock(asked_at)}${WISH[wish].asked}`
  if (answer !== null) return `${asked}. ${capital(answer)}.`
  return `${asked}. ${started_at === null ? 'The server begins within seconds.' : WISH[wish].now}`
}

/** `12 s`, `3 min 5 s` */
export function lasted(from: string, to: string): string {
  const seconds = Math.max(0, Math.round((Date.parse(to) - Date.parse(from)) / 1000))
  return seconds < 60 ? `${seconds} s` : `${Math.floor(seconds / 60)} min ${seconds % 60} s`
}

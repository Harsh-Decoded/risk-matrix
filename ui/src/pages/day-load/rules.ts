// The rules of the page Day load, as pure functions.
import type { Tone } from '@/components/app/badges'
import { fmtClock } from '@/lib/format'
import type { DayFile, FileOutcome, LoadRequest, RunResult, SegmentState } from '@/lib/server/types'
import { capital } from '@/lib/words'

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

/** Nothing of it is in use yet. */
export const isOpen = (file: DayFile) => file.outcome === 'refused' || file.outcome === 'missing' || file.outcome === 'waiting'

export const isUnderWay = (request: LoadRequest | null) => request !== null && request.ended_at === null

/** What became of the last wish, in a sentence. */
export function requestInWords({ asked_at, is_doubtful, started_at, answer }: LoadRequest): string {
  const asked = `Asked at ${fmtClock(asked_at)}${is_doubtful ? ', with refused files' : ''}`
  if (answer !== null) return `${asked}. ${capital(answer)}.`
  return `${asked}. ${started_at === null ? 'The server begins within seconds.' : 'The files are being loaded.'}`
}

/** `12 s`, `3 min 5 s` */
export function lasted(from: string, to: string): string {
  const seconds = Math.max(0, Math.round((Date.parse(to) - Date.parse(from)) / 1000))
  return seconds < 60 ? `${seconds} s` : `${Math.floor(seconds / 60)} min ${seconds % 60} s`
}

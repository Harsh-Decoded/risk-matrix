// Special trading sessions, as lines that the desk enters. Pure.
import { fmtDate } from '@/lib/format'
import type { DeskLine } from '@/lib/server/types'
import { segmentsInWords, weekday } from './rules'

export type Draft = { date: string; segments: string[]; open: string; close: string; occasion: string }

export const NEW_SESSION: Draft = { date: '', segments: [], open: '', close: '', occasion: '' }

export const segmentsOf = (line: DeskLine) => (line.segments ?? '').split(' ').filter(Boolean)

export const draftOf = (line: DeskLine): Draft => ({
  date: line.date ?? '',
  segments: segmentsOf(line),
  open: line.open ?? '',
  close: line.close ?? '',
  occasion: line.occasion ?? '',
})

export const lineOf = ({ segments, ...rest }: Draft): DeskLine => ({ ...rest, segments: segments.join(' ') })

/** No two sessions of a segment are on one day. */
export const sessionKey = (line: DeskLine) => `${line.date} ${segmentsOf(line)[0]}`

/** `the session on 08-Nov-2026` */
export const sessionName = (line: DeskLine) => `the session on ${fmtDate(line.date)}`

/** `Sunday, 08-Nov-2026`, because browsers write a day in different orders */
export const dayInWords = (day = '') => (day === '' ? undefined : `${weekday(day)}, ${fmtDate(day)}`)

/** `Diwali on Sunday, 08-Nov-2026, 18:00 to 19:00: NSE cash, NSE F&O.` */
export const sessionInWords = (line: DeskLine) =>
  `${line.occasion} on ${dayInWords(line.date)}, ${line.open} to ${line.close}: ${segmentsInWords(segmentsOf(line))}.`

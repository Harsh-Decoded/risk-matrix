// The columns of the market calendar: holidays, and special sessions.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { DeskLine } from '@/lib/server/types'
import { CLOSED, segmentsInWords, weekday, type HolidayRow } from './rules'
import { segmentsOf } from './sessions'

export const holidaysSchema: GridColumn<HolidayRow>[] = [
  { id: 'date', header: 'Date', kind: 'date', width: 110, value: (r) => r.date },
  { id: 'day', header: 'Day', width: 100, value: (r) => weekday(r.date) },
  { id: 'occasion', header: 'Holiday', width: 280, value: (r) => r.occasion },
  {
    id: 'closure',
    header: 'Closed',
    width: 120,
    value: (r) => CLOSED[r.closure],
    render: (r) => <StatusBadge tone={r.closure === 'full' ? 'destructive' : 'warning'}>{CLOSED[r.closure]}</StatusBadge>,
  },
  { id: 'segments', header: 'Segments', width: 460, value: (r) => segmentsInWords(r.segments) },
]

export const sessionsSchema: GridColumn<DeskLine>[] = [
  { id: 'date', header: 'Date', kind: 'date', width: 110, value: (r) => r.date },
  { id: 'day', header: 'Day', width: 100, value: (r) => weekday(r.date ?? '') },
  { id: 'occasion', header: 'Occasion', width: 280, value: (r) => r.occasion },
  { id: 'open', header: 'Opens', width: 80, value: (r) => r.open },
  { id: 'close', header: 'Closes', width: 80, value: (r) => r.close },
  { id: 'segments', header: 'Segments', width: 460, value: (r) => segmentsInWords(segmentsOf(r)) },
]

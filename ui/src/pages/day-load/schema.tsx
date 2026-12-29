// The columns of the page Day load: the files of a day, and the runs.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { istDate, istTime } from '@/lib/format'
import type { DayFile, RunLine } from '@/lib/server/types'
import { capital } from '@/lib/words'
import { lasted, OUTCOME, RESULT } from './rules'

export const filesSchema: GridColumn<DayFile>[] = [
  { id: 'what', header: 'What', width: 220, value: (r) => r.what },
  {
    id: 'state',
    header: 'State',
    width: 120,
    value: (r) => OUTCOME[r.outcome].name,
    render: (r) => <StatusBadge tone={OUTCOME[r.outcome].tone}>{OUTCOME[r.outcome].name}</StatusBadge>,
  },
  { id: 'loaded', header: 'Lines in use', kind: 'int', width: 100, value: (r) => r.loaded },
  { id: 'left_out', header: 'Left out', kind: 'int', width: 90, value: (r) => (r.lines === null || r.loaded === null ? null : r.lines - r.loaded) },
  { id: 'notes', header: 'About the file', width: 480, value: (r) => capital(r.notes.join('; ')) || null },
  { id: 'file', header: 'File', width: 320, value: (r) => r.file_name },
]

export const runsSchema: GridColumn<RunLine>[] = [
  { id: 'date', header: 'Date', kind: 'date', width: 110, value: (r) => istDate(r.started_at) },
  { id: 'time', header: 'Began', width: 110, value: (r) => istTime(r.started_at) },
  { id: 'job', header: 'What ran', width: 150, value: (r) => r.job },
  { id: 'day', header: 'Trading day', kind: 'date', width: 110, value: (r) => r.day },
  {
    id: 'result',
    header: 'Result',
    width: 110,
    value: (r) => RESULT[r.result].name,
    render: (r) => <StatusBadge tone={RESULT[r.result].tone}>{RESULT[r.result].name}</StatusBadge>,
  },
  { id: 'lasted', header: 'Took', width: 90, value: (r) => lasted(r.started_at, r.ended_at) },
  { id: 'summary', header: 'What happened', width: 640, value: (r) => capital(r.summary) },
]

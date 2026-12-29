// The columns of the page Day load: the files of a day, its opening positions, contracts that ended, and the runs.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { istDate, istTime } from '@/lib/format'
import type { DayFile, EndingLine, OpeningDifference, RunLine } from '@/lib/server/types'
import { capital, segmentName } from '@/lib/words'
import { DIFFERENCE, ENDING, lasted, OUTCOME, RESULT } from './rules'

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

/** Of a contract that is not in rupees they cannot be added up. */
const cost = (id: string, header: string, value: (r: OpeningDifference) => number): GridColumn<OpeningDifference> => ({
  id,
  header,
  kind: 'number',
  decimals: 2,
  width: 130,
  value,
  hint: 'What was paid since the start of the month less what was received, in the currency of the contract.',
})
export const differencesSchema: GridColumn<OpeningDifference>[] = [
  { id: 'client', header: 'Client', width: 100, frozen: true, value: (r) => r.client },
  { id: 'segment', header: 'Segment', width: 100, value: (r) => r.segment && segmentName(r.segment) },
  { id: 'contract', header: 'Contract', width: 230, value: (r) => r.contract },
  {
    id: 'kind',
    header: 'Difference',
    width: 140,
    value: (r) => DIFFERENCE[r.kind].name,
    render: (r) => <StatusBadge tone={DIFFERENCE[r.kind].tone}>{DIFFERENCE[r.kind].name}</StatusBadge>,
  },
  { id: 'ours', header: 'Our quantity', kind: 'int', width: 110, value: (r) => r.ours },
  { id: 'brokers', header: 'Broker’s quantity', kind: 'int', width: 130, value: (r) => r.brokers },
  cost('our_cost', 'Our cost', (r) => Number(r.our_cost)),
  cost('brokers_cost', 'Broker’s cost', (r) => Number(r.brokers_cost)),
  { id: 'look', header: 'Where to look first', width: 480, value: (r) => DIFFERENCE[r.kind].look },
]

export const endingsSchema: GridColumn<EndingLine>[] = [
  { id: 'client', header: 'Client', width: 100, frozen: true, value: (r) => r.client },
  { id: 'segment', header: 'Segment', width: 100, value: (r) => segmentName(r.segment) },
  { id: 'contract', header: 'Contract', width: 230, value: (r) => r.contract },
  { id: 'quantity', header: 'Held', kind: 'int', width: 90, value: (r) => r.quantity, hint: 'At the close of the day. Below zero when sold.' },
  {
    id: 'becomes',
    header: 'Becomes',
    width: 110,
    value: (r) => ENDING[r.becomes].name,
    render: (r) => <StatusBadge tone={ENDING[r.becomes].tone}>{ENDING[r.becomes].name}</StatusBadge>,
  },
  { id: 'delivered', header: 'Delivered', width: 230, value: (r) => r.delivered },
  { id: 'delivered_quantity', header: 'Quantity', kind: 'int', width: 100, value: (r) => r.delivered_quantity, hint: 'Below zero when the client gives it.' },
  { id: 'price', header: 'Price', kind: 'number', width: 110, value: (r) => (r.price === null ? null : Number(r.price)), hint: 'The final price of the exchange, or the price of the delivery.' },
  { id: 'why', header: 'Why it is not known', width: 320, value: (r) => r.why && capital(r.why) },
]

export const runsSchema: GridColumn<RunLine>[] = [
  { id: 'date', header: 'Date', kind: 'date', width: 110, value: (r) => istDate(r.started_at) },
  { id: 'time', header: 'Began', width: 110, value: (r) => istTime(r.started_at) },
  { id: 'job', header: 'What ran', width: 220, value: (r) => r.job },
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

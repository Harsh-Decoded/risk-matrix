// The columns of the page Alerts, one row for each alert.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { ROWS_TABLE, type SheetBody } from '@/grid/core/sheet'
import { istTime } from '@/lib/format'
import type { DayAlert } from '@/lib/server/types'
import { aboutOf, SEVERITY, stateOf } from './rules'

/** Breaches first. */
export const alertsLook: Partial<SheetBody> = { tables: { [ROWS_TABLE]: { sorting: [{ id: 'severity', desc: false }] } } }

const time = (at: string | null) => (at === null ? null : istTime(at))

export const alertsSchema: GridColumn<DayAlert>[] = [
  { id: 'raised', header: 'Raised', width: 80, value: (r) => time(r.raised_at) },
  {
    id: 'severity',
    header: 'Severity',
    width: 90,
    value: (r) => SEVERITY[r.severity].name,
    render: (r) => <StatusBadge tone={SEVERITY[r.severity].tone}>{SEVERITY[r.severity].name}</StatusBadge>,
  },
  { id: 'who', header: 'Client', width: 90, value: (r) => r.who },
  { id: 'name', header: 'Name', width: 150, value: (r) => r.name },
  { id: 'kind', header: 'Kind', width: 170, value: (r) => r.kind },
  { id: 'about', header: 'About', width: 180, value: aboutOf },
  { id: 'message', header: 'Message', width: 380, value: (r) => r.message },
  {
    id: 'state',
    header: 'State',
    width: 80,
    value: stateOf,
    render: (r) => <StatusBadge tone={r.ended_at === null ? 'accent' : 'neutral'}>{stateOf(r)}</StatusBadge>,
  },
  { id: 'ended', header: 'Ended', width: 80, value: (r) => time(r.ended_at) },
  { id: 'acknowledged_by', header: 'Acknowledged by', width: 130, value: (r) => r.acknowledged_by },
  { id: 'comment', header: 'Comment', width: 200, value: (r) => r.comment },
  { id: 'acknowledged', header: 'Acknowledged', width: 100, defaultHidden: true, value: (r) => time(r.acknowledged_at) },
  { id: 'breached', header: 'Breach since', width: 100, defaultHidden: true, value: (r) => time(r.breached_at) },
  { id: 'segment', header: 'Segment', width: 100, defaultHidden: true, value: (r) => r.segment },
  { id: 'underlying', header: 'Underlying', width: 110, defaultHidden: true, value: (r) => r.underlying },
  { id: 'contract', header: 'Contract', width: 180, defaultHidden: true, value: (r) => r.contract },
  { id: 'number', header: 'Alert', kind: 'id', width: 80, defaultHidden: true, value: (r) => r.number },
]

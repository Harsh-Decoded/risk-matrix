// The columns of the audit log: one row per entry, by day.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { LEVEL_KEY } from '@/grid/core/levelColumns'
import { levelTable, type SheetBody } from '@/grid/core/sheet'
import { istDate, istTime } from '@/lib/format'
import type { AuditEntry } from '@/lib/server/types'
import { changeSummary } from './rules'

export const auditSchema: GridColumn<AuditEntry>[] = [
  { id: 'day', header: 'Date', kind: 'date', width: 100, value: (r) => istDate(r.at) },
  { id: 'time', header: 'Time', width: 80, value: (r) => istTime(r.at) },
  { id: 'user', header: 'User', width: 130, value: (r) => r.user },
  {
    id: 'action',
    header: 'Action',
    width: 170,
    value: (r) => r.action_name,
    render: (r) => (r.action.includes('refused') ? <StatusBadge tone="destructive">{r.action_name}</StatusBadge> : r.action_name),
  },
  { id: 'subject', header: 'What', width: 200, value: (r) => r.subject },
  { id: 'change', header: 'Change', width: 360, value: (r) => changeSummary(r.before, r.after) || null },
  { id: 'address', header: 'Address', width: 130, value: (r) => r.address },
  { id: 'id', header: 'Entry', kind: 'id', width: 80, value: (r) => r.id },
]

/** By day, the newest first. */
export const auditLook: Partial<SheetBody> = { levels: ['day'], tables: { [levelTable('day')]: { sorting: [{ id: LEVEL_KEY, desc: true }] } } }

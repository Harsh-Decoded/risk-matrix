// The columns of the table of checks on the page Health.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { STATE, type CheckRow } from './rules'

export const checksSchema: GridColumn<CheckRow>[] = [
  { id: 'program', header: 'Program', width: 120, value: (r) => r.program },
  { id: 'name', header: 'Check', width: 220, value: (r) => r.name },
  { id: 'state', header: 'State', width: 100, value: (r) => STATE[r.state].word, render: (r) => <StatusBadge tone={STATE[r.state].tone}>{STATE[r.state].word}</StatusBadge> },
  { id: 'detail', header: 'What it says', width: 640, value: (r) => r.detail },
]

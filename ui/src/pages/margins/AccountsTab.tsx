// What the exchange asks of each broker account, and what its clients save by counting as one. Enter shows every step.
import { useCallback, useMemo } from 'react'
import { ListOrderedIcon } from 'lucide-react'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { useBook } from '@/lib/live/live'
import type { AccountRow } from '@/lib/live/rows'
import { useBrokerAccountNames } from '@/lib/server/clients'
import { accountsSchema, LARGEST_MARGIN_FIRST } from './schema'

const rowKey = (a: AccountRow) => a.code

export function AccountsTab({ onSteps }: { onSteps: (code: string) => void }) {
  const { accounts, isKnown } = useBook()
  const names = useBrokerAccountNames().data?.accounts
  const schema = useMemo(() => accountsSchema(new Map(names?.map((n) => [n.code, n.name]))), [names])
  const rows = useMemo(() => [...accounts.values()], [accounts])
  const open = useCallback((a: AccountRow) => onSteps(a.code), [onSteps])
  const rowMenu = useCallback((a: AccountRow): RowAction[] => [{ label: 'Every step of the margin', icon: ListOrderedIcon, onSelect: () => open(a) }], [open])
  return (
    <div className="min-h-0 flex-1">
      <DataGrid
        gridId="margins.accounts"
        label="Broker accounts"
        title="Margins of broker accounts"
        schema={schema}
        data={rows}
        rowKey={rowKey}
        loading={!isKnown}
        builtIn={LARGEST_MARGIN_FIRST}
        onRowClick={open}
        rowMenu={rowMenu}
        empty="No client with positions trades under a broker account"
      />
    </div>
  )
}

// The banned stocks and everybody who holds futures and options in them. Who holds too much comes first. Enter opens the
// client.
import { useCallback, useMemo } from 'react'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import { clientWindow } from '@/lib/clientWindow'
import type { Bans } from '@/lib/server/types'
import { rowsOf, type BanRow } from './rules'
import { bannedSchema, LARGEST_FIRST } from './schema'

const rowKey = (r: BanRow) => r.key

export function BannedTab({ bans }: { bans: Bans | undefined }) {
  const rows = useMemo(() => rowsOf(bans?.stocks ?? []), [bans])
  const open = useCallback(({ holder }: BanRow) => (holder && !holder.is_account ? clientWindow.open(holder.who) : undefined), [])
  return (
    <>
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="bans.banned"
          label="Positions"
          title="Ban period"
          schema={bannedSchema}
          data={rows}
          rowKey={rowKey}
          loading={!bans}
          defaultDensity="normal"
          builtIn={LARGEST_FIRST}
          footer={false}
          onRowClick={open}
          empty={bans?.is_known === false ? 'The ban list of the day is not looked at yet' : 'No stock is banned today'}
        />
      </div>
      <Note>
        Quantities are in futures, options by their delta, and below zero when sold. Allowed is what was held when the ban began, less what was reduced since. The penalty is what the clearing corporation is likely to charge at the end of the day.
      </Note>
    </>
  )
}

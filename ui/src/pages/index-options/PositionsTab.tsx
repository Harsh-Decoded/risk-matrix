// What everybody holds in the options of each index against the limits, the fullest first. Enter opens the client.
import { useCallback, useMemo } from 'react'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import { clientWindow } from '@/lib/clientWindow'
import { useIndexOptions } from './data'
import { rowsOf, type PositionRow } from './rules'
import { MOST_USED_FIRST, positionsSchema } from './schema'

const rowKey = (r: PositionRow) => r.key

export function PositionsTab() {
  const q = useIndexOptions()
  const rows = useMemo(() => rowsOf(q.data?.positions ?? []), [q.data])
  const open = useCallback((r: PositionRow) => (r.is_account ? undefined : clientWindow.open(r.who)), [])
  return (
    <>
      <ErrorState error={q.error} what="The positions in index options are missing" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="index-options.positions"
          label="Positions"
          title="Index options"
          schema={positionsSchema}
          data={rows}
          rowKey={rowKey}
          loading={!q.data}
          builtIn={MOST_USED_FIRST}
          footer={false}
          onRowClick={open}
          empty={q.data?.is_known === false ? 'The positions of the day are not looked at yet' : 'Nobody holds index options'}
        />
      </div>
      <Note>
        Options count by their delta. Long are calls bought and puts sold, short are calls sold and puts bought. At the end of the day the options that end today are left out, and lower limits count.
      </Note>
    </>
  )
}

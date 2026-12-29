// How much of each limit every client uses now, live. The limits that are used most come first. Enter opens the client.
import { useMemo, useState } from 'react'
import { ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { ROWS_TABLE, type SheetBody } from '@/grid/core/sheet'
import { clientWindow } from '@/lib/clientWindow'
import { useBook } from '@/lib/live/live'
import { PageToolbar } from '@/workspace/PageToolbar'
import { usesOf, type UseRow } from './rules'
import { usesSchema } from './schema'

const rowKey = (r: UseRow) => r.key
const openClient = (r: UseRow) => clientWindow.open(r.client.code)
const MOST_USED_FIRST: Partial<SheetBody> = { tables: { [ROWS_TABLE]: { sorting: [{ id: 'share', desc: true }] } } }

export function UsesTab() {
  const book = useBook()
  const [isStrict, setStrict] = useState(false)
  const rows = useMemo(() => usesOf(book.clients).filter((r) => !isStrict || r.usage.severity !== ''), [book.clients, isStrict])
  return (
    <>
      <PageToolbar>
        <ToolbarToggle pressed={isStrict} onPressedChange={setStrict}>
          Only warnings and breaches
        </ToolbarToggle>
      </PageToolbar>
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="risk.uses"
          label="Limits"
          title="Use of limits"
          schema={usesSchema}
          data={rows}
          rowKey={rowKey}
          viewKey={String(isStrict)}
          loading={!book.isKnown}
          builtIn={MOST_USED_FIRST}
          footer={false}
          onRowClick={openClient}
          empty={isStrict ? 'Every client is within the limits' : 'No limit applies to a client with positions or funds'}
        />
      </div>
    </>
  )
}

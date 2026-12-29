// How much of a client's margin stands in one underlying, the most concentrated first. Enter opens the client.
import { useCallback, useMemo, useState } from 'react'
import { AppWindowIcon, ListOrderedIcon } from 'lucide-react'
import { Note } from '@/components/app/text'
import { ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { clientWindow } from '@/lib/clientWindow'
import { useBook } from '@/lib/live/live'
import { PageToolbar } from '@/workspace/PageToolbar'
import { concentrationOf, type Concentration } from './rules'
import { LARGEST_SHARE_FIRST, underlyingsSchema } from './schema'

const rowKey = (r: Concentration) => r.key
const open = (r: Concentration) => clientWindow.open(r.client.code)

export function UnderlyingsTab({ onSteps }: { onSteps: (code: string) => void }) {
  const { clients, underlyings, isKnown } = useBook()
  const [mostOnly, setMostOnly] = useState(false)
  const all = useMemo(() => clients.flatMap((c) => concentrationOf(c, underlyings)), [clients, underlyings])
  const rows = useMemo(() => (mostOnly ? all.filter((r) => r.share > 50) : all), [all, mostOnly])
  const rowMenu = useCallback(
    (r: Concentration): RowAction[] => [
      { label: 'Open client', icon: AppWindowIcon, onSelect: () => open(r) },
      { label: 'Every step of the margin', icon: ListOrderedIcon, onSelect: () => onSteps(r.client.code) },
    ],
    [onSteps],
  )
  return (
    <>
      <PageToolbar>
        <ToolbarToggle pressed={mostOnly} onPressedChange={setMostOnly}>
          Only more than half
        </ToolbarToggle>
      </PageToolbar>
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="margins.underlyings"
          label="Lines"
          title="Margins by underlying"
          schema={underlyingsSchema}
          data={rows}
          rowKey={rowKey}
          viewKey={String(mostOnly)}
          loading={!isKnown}
          builtIn={LARGEST_SHARE_FIRST}
          footer={false}
          onRowClick={open}
          rowMenu={rowMenu}
          empty={all.length > 0 ? 'No client has more than half in one underlying' : 'Nobody has a margin'}
        />
      </div>
      <Note>The percentage is of all the margins that the client’s underlyings need. Those below zero do not count.</Note>
    </>
  )
}

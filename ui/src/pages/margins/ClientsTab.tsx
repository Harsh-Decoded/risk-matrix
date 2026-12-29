// The margin of every client as it is now, against the funds. Enter opens the client.
import { useCallback, useMemo, useState } from 'react'
import { AppWindowIcon, ListOrderedIcon } from 'lucide-react'
import { AlertDescription } from '@/components/ui/alert'
import { WarningAlert } from '@/components/app/surfaces'
import { InlineStat } from '@/components/app/text'
import { ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { clientMark, CLIENT_MARKS } from '@/grid/schemas/clientMarks'
import type { RowAction } from '@/grid/types'
import { clientWindow } from '@/lib/clientWindow'
import { useBook } from '@/lib/live/live'
import type { ClientRow, MarginFile } from '@/lib/live/rows'
import { segmentName } from '@/lib/words'
import { PageToolbar } from '@/workspace/PageToolbar'
import { fileProblems, isShort, needsMargin } from './rules'
import { clientsSchema, MOST_USED_FIRST } from './schema'

const rowKey = (c: ClientRow) => c.code
const open = (c: ClientRow) => clientWindow.open(c.code)

export function ClientsTab({ onSteps }: { onSteps: (code: string) => void }) {
  const book = useBook()
  const [shortOnly, setShortOnly] = useState(false)
  const [gapsOnly, setGapsOnly] = useState(false)
  const all = useMemo(() => book.clients.filter(needsMargin), [book.clients])
  const rows = useMemo(() => all.filter((c) => (!shortOnly || isShort(c)) && (!gapsOnly || c.margin?.isComplete !== true)), [all, shortOnly, gapsOnly])
  const rowMenu = useCallback(
    (c: ClientRow): RowAction[] => [
      { label: 'Open client', icon: AppWindowIcon, onSelect: () => open(c) },
      { label: 'Every step of the margin', icon: ListOrderedIcon, onSelect: () => onSteps(c.code) },
    ],
    [onSteps],
  )
  return (
    <>
      <PageToolbar>
        <ToolbarToggle pressed={shortOnly} onPressedChange={setShortOnly}>
          Only short of funds
        </ToolbarToggle>
        <ToolbarToggle pressed={gapsOnly} onPressedChange={setGapsOnly}>
          Only not complete
        </ToolbarToggle>
      </PageToolbar>
      <Files files={book.marginFiles} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="margins.clients"
          label="Clients"
          title="Margins of clients"
          schema={clientsSchema}
          data={rows}
          rowKey={rowKey}
          viewKey={`${shortOnly} ${gapsOnly}`}
          loading={!book.isKnown}
          builtIn={MOST_USED_FIRST}
          onRowClick={open}
          rowTone={clientMark}
          rowMarkKinds={CLIENT_MARKS}
          rowMenu={rowMenu}
          empty={all.length > 0 ? 'No client is like this' : 'Nobody has positions'}
        />
      </div>
    </>
  )
}

/** The margin files in use, with a warning when one is old or missing. */
function Files({ files }: { files: readonly MarginFile[] }) {
  if (files.length === 0) return null
  const problems = fileProblems(files)
  return (
    <>
      {problems.length > 0 && (
        <WarningAlert>
          <AlertDescription>{problems.join(' ')}</AlertDescription>
        </WarningAlert>
      )}
      <div className="flex flex-wrap gap-x-4 gap-y-1" role="group" aria-label="Margin files in use">
        {files.map(({ segment, name, isOld }) => (
          <InlineStat key={segment} label={segmentName(segment)} tone={name === null ? 'destructive' : isOld ? 'warning' : undefined}>
            {name ?? 'no margin file'}
          </InlineStat>
        ))}
      </div>
    </>
  )
}

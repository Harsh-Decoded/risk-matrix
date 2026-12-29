// Lines that the desk enters, as one part of a page: all of them in a table, a dialog for a new one or a change, and a
// question before one goes away. Enter or a double click changes a line.
import { useCallback, useState, type ComponentType } from 'react'
import { PencilIcon, PlusIcon, Trash2Icon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ConfirmDialog } from '@/components/app/ConfirmDialog'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { RowAction } from '@/grid/types'
import { useDeskLines, useLineChange, type LinesPath } from '@/lib/server/deskLines'
import type { DeskLine } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { capital } from '@/lib/words'
import { PageToolbar } from './PageToolbar'

/** `line` is empty for a new one. `lines` are those that the server has now. */
export type LineDialogProps = { line: DeskLine | null; lines: readonly DeskLine[]; onClose: () => void }

type Props = {
  path: LinesPath
  /** what one of them is called: `line`, `rule` */
  noun: string
  gridId: string
  title: string
  schema: GridColumn<DeskLine>[]
  /** one for each line, also after its amounts have changed */
  keyOf: (line: DeskLine) => string
  /** `the line for C001`, as in the question whether to remove it */
  nameOf: (line: DeskLine) => string
  /** all of it */
  inWords: (line: DeskLine) => string
  /** what follows when a line goes away */
  afterwards: string
  empty: string
  note: string
  canChange: boolean
  dialog: ComponentType<LineDialogProps>
}

const NO_LINES: DeskLine[] = []

export function DeskLinesTab({ path, noun, gridId, title, schema, keyOf, empty, note, canChange, dialog: LineDialog, ...words }: Props) {
  const q = useDeskLines(path)
  const lines = q.data?.lines ?? NO_LINES
  const [editing, setEditing] = useState<{ line: DeskLine | null } | null>(null)
  const [removing, setRemoving] = useState<DeskLine | null>(null)
  const edit = useCallback((line: DeskLine) => setEditing({ line }), [])
  const rowMenu = useCallback(
    (line: DeskLine): RowAction[] => [
      { label: `Change ${noun}`, icon: PencilIcon, onSelect: () => edit(line) },
      { label: `Remove ${noun}`, icon: Trash2Icon, onSelect: () => setRemoving(line), destructive: true },
    ],
    [edit, noun],
  )
  return (
    <>
      <PageToolbar>
        {canChange && (
          <Button variant="ghost" size="sm" onClick={() => setEditing({ line: null })}>
            <PlusIcon data-icon="inline-start" />
            New {noun}
          </Button>
        )}
      </PageToolbar>
      <ErrorState error={q.error} what={`The ${noun}s are missing`} onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId={gridId}
          label={`${capital(noun)}s`}
          title={title}
          schema={schema}
          data={lines}
          rowKey={keyOf}
          loading={!q.data}
          defaultDensity="normal"
          footer={false}
          onRowClick={canChange ? edit : undefined}
          rowMenu={canChange ? rowMenu : undefined}
          empty={empty}
        />
      </div>
      <Note>{note}</Note>
      {editing && <LineDialog line={editing.line} lines={lines} onClose={() => setEditing(null)} />}
      {removing && <RemoveLine path={path} noun={noun} line={removing} onClose={() => setRemoving(null)} {...words} />}
    </>
  )
}

function RemoveLine({ path, noun, line, nameOf, inWords, afterwards, onClose }: Pick<Props, 'path' | 'noun' | 'nameOf' | 'inWords' | 'afterwards'> & { line: DeskLine; onClose: () => void }) {
  const remove = useLineChange(path, () => {
    toast.push({ tone: 'info', title: `Removed ${nameOf(line)}` })
    onClose()
  })
  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={`Remove ${nameOf(line)}?`}
      action={`Remove ${noun}`}
      destructive
      pending={remove.isPending}
      onConfirm={() => remove.mutate({ was: line, now: null })}
    >
      <p>
        {inWords(line)} {afterwards}
      </p>
      <ErrorState error={remove.error} what={`The ${noun} was not removed`} className="mt-2" />
    </ConfirmDialog>
  )
}

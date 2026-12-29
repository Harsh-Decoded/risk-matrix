// The menu of a line (a right-click, Shift F10): its own actions, opening it, the Excel export of the table under a
// group, and copy. The title says which line: a group's path, or the first words of a row.
import { ClipboardCopyIcon, CopyIcon, FileSpreadsheetIcon, ListTreeIcon, PlayIcon, Table2Icon } from 'lucide-react'
import {
  ContextMenuGroup,
  ContextMenuItem,
  ContextMenuLabel,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
} from '@/components/ui/context-menu'
import { pathWords, type LevelRow } from '@/grid/core/levels'
import type { RowAction } from '@/grid/types'
import type { BandItem } from '../core/bands'
import type { Node } from '../core/modes'
import { WITH_BELOW } from './ExportMenu'
import { MENU_TITLE, TRIANGLE_OPEN } from './look'
import type { TableView } from './tableView'

/** The export of the table under a group: the words for that table alone (null: it has no levels below), and doing it. */
export type ExportUnder<T> = { own: (g: LevelRow<T>) => string | null; run: (g: LevelRow<T>, below: boolean) => void }

type RowItem<T> = Extract<BandItem<Node<T>>, { kind: 'row' }>

/** A line in words: a group's path, or the row's first two words (client code, scrip). */
function titleOf<T>({ row: node }: RowItem<T>, table: TableView<T>): string {
  if (node.level) return pathWords(node.level.path).join(' › ')
  return table.cols
    .filter((c) => !c.figure)
    .slice(0, 2)
    .map((c) => table.text(node, c, table.value(node, c)))
    .filter(Boolean)
    .join(' · ')
}

export function LineMenu<T>({
  item,
  table,
  actions,
  exportUnder,
  onToggle,
  onCopy,
}: {
  item: RowItem<T>
  table: TableView<T>
  actions: readonly RowAction[]
  exportUnder: ExportUnder<T>
  onToggle: (key: string) => void
  onCopy: (withCaptions: boolean) => void
}) {
  const title = titleOf(item, table)
  const group = item.row.level
  const own = group ? exportUnder.own(group) : null
  return (
    <>
      {title && (
        <>
          <ContextMenuGroup>
            <ContextMenuLabel className={MENU_TITLE}>{title}</ContextMenuLabel>
          </ContextMenuGroup>
          <ContextMenuSeparator />
        </>
      )}
      {actions.length > 0 && (
        <>
          <ContextMenuGroup>
            {actions.map((a) => (
              <ContextMenuItem key={a.label} onClick={a.onSelect} variant={a.destructive ? 'destructive' : 'default'}>
                {a.icon && <a.icon />}
                {a.label}
              </ContextMenuItem>
            ))}
          </ContextMenuGroup>
          <ContextMenuSeparator />
        </>
      )}
      <ContextMenuGroup>
        {item.canOpen && (
          <ContextMenuItem onClick={() => onToggle(item.key)}>
            <PlayIcon className={item.open ? TRIANGLE_OPEN : undefined} />
            {item.open ? 'Close' : 'Open'}
            <ContextMenuShortcut>Space</ContextMenuShortcut>
          </ContextMenuItem>
        )}
        {group && own === null && (
          <ContextMenuItem onClick={() => exportUnder.run(group, false)}>
            <FileSpreadsheetIcon />
            Export to Excel
          </ContextMenuItem>
        )}
        {group && own !== null && (
          <ContextMenuSub>
            <ContextMenuSubTrigger>
              <FileSpreadsheetIcon />
              Export to Excel
            </ContextMenuSubTrigger>
            <ContextMenuSubContent>
              <ContextMenuItem onClick={() => exportUnder.run(group, false)}>
                <Table2Icon />
                {own}
              </ContextMenuItem>
              <ContextMenuItem onClick={() => exportUnder.run(group, true)}>
                <ListTreeIcon />
                {WITH_BELOW}
              </ContextMenuItem>
            </ContextMenuSubContent>
          </ContextMenuSub>
        )}
        <ContextMenuItem onClick={() => onCopy(false)}>
          <CopyIcon />
          Copy
          <ContextMenuShortcut>Ctrl C</ContextMenuShortcut>
        </ContextMenuItem>
        <ContextMenuItem onClick={() => onCopy(true)}>
          <ClipboardCopyIcon />
          Copy with captions
          <ContextMenuShortcut>Ctrl Shift C</ContextMenuShortcut>
        </ContextMenuItem>
      </ContextMenuGroup>
    </>
  )
}

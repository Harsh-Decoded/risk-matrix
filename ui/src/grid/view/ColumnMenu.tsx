// A column's menu (the chevron on its caption, a right-click on the caption, Alt Down from the keyboard): its sort, its
// place and look in this table, what its total shows, and the table's own columns.
import type { ReactElement } from 'react'
import { ArrowDownWideNarrowIcon, ArrowUpNarrowWideIcon, Columns3CogIcon, EqualIcon, EyeIcon, EyeOffIcon, ListTreeIcon, MoveHorizontalIcon, PaletteIcon, PinIcon, PinOffIcon, SigmaIcon, UnfoldHorizontalIcon, XIcon } from 'lucide-react'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import type { FooterSummary } from '@/grid/core/gridColumn'
import { TOTAL_KINDS, TOTAL_WORDS, totalFits } from '../core/totals'
import { sortWords } from '../core/words'
import type { ColumnActions } from './columnActions'
import { MENU_TITLE } from './look'
import type { AnyCol } from './tableView'

export function ColumnMenu({
  trigger,
  open,
  onOpenChange,
  col,
  name,
  table,
  sorted,
  hidden,
  actions,
  keepFocus,
}: {
  trigger: ReactElement
  open: boolean
  onOpenChange: (open: boolean) => void
  col: AnyCol
  /** the column's name, with the columns drawn in its cells */
  name: string
  table: number
  /** the table is sorted by this column */
  sorted: boolean
  /** the table's hidden columns (shown again from here) */
  hidden: readonly AnyCol[]
  actions: ColumnActions
  /** before a change that may take this column's caption away: afterwards the caption of `target` (none: the caption
   * that takes this column's place) has the focus */
  keepFocus: (target?: string) => void
}) {
  const level = actions.level(table, col.id)
  const [asc, desc] = sortWords(col)
  return (
    <DropdownMenu open={open} onOpenChange={onOpenChange}>
      <DropdownMenuTrigger render={trigger} />
      <DropdownMenuContent align="end" className="w-56">
        <DropdownMenuGroup>
          <DropdownMenuLabel className={MENU_TITLE}>{name}</DropdownMenuLabel>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuLabel>Sort</DropdownMenuLabel>
          <DropdownMenuItem onClick={() => actions.sort(table, col.id, false)}>
            <ArrowUpNarrowWideIcon />
            {asc}
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => actions.sort(table, col.id, true)}>
            <ArrowDownWideNarrowIcon />
            {desc}
          </DropdownMenuItem>
          {sorted && (
            <DropdownMenuItem onClick={() => actions.sort(table, col.id, null)}>
              <XIcon />
              No sort
            </DropdownMenuItem>
          )}
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuLabel>This column</DropdownMenuLabel>
          <DropdownMenuItem onClick={() => actions.format(table, col.id)}>
            <PaletteIcon />
            Format…
          </DropdownMenuItem>
          <DropdownMenuItem
            onClick={() => {
              keepFocus(col.id)
              actions.pin(table, col.id, !col.pinned)
            }}
          >
            {col.pinned ? <PinOffIcon /> : <PinIcon />}
            {col.pinned ? 'Unpin' : 'Pin to the left'}
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => actions.fit(table, col.id)}>
            <MoveHorizontalIcon />
            Fit width
            <DropdownMenuShortcut>Double-click edge</DropdownMenuShortcut>
          </DropdownMenuItem>
          <DropdownMenuItem
            onClick={() => {
              keepFocus()
              actions.hide(table, col.id)
            }}
          >
            <EyeOffIcon />
            Hide in this table
          </DropdownMenuItem>
          <DropdownMenuSub>
            <DropdownMenuSubTrigger>
              <EqualIcon />
              Total shows
            </DropdownMenuSubTrigger>
            <DropdownMenuSubContent>
              <DropdownMenuRadioGroup value={col.summary} onValueChange={(v) => actions.summary(table, col.id, v as FooterSummary)}>
                {TOTAL_KINDS.map((k) => (
                  <DropdownMenuRadioItem key={k} value={k} closeOnClick disabled={!totalFits(col, k)}>
                    {TOTAL_WORDS[k]}
                  </DropdownMenuRadioItem>
                ))}
              </DropdownMenuRadioGroup>
            </DropdownMenuSubContent>
          </DropdownMenuSub>
          {level && (
            <DropdownMenuItem
              onClick={() => {
                keepFocus(col.id)
                actions.toggleLevel(col.id)
              }}
            >
              <ListTreeIcon />
              {level === 'add' ? 'Group by this column' : 'Remove this level'}
            </DropdownMenuItem>
          )}
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuLabel>This table</DropdownMenuLabel>
          {hidden.length > 0 && (
            <DropdownMenuSub>
              <DropdownMenuSubTrigger>
                <EyeIcon />
                Show a column
              </DropdownMenuSubTrigger>
              <DropdownMenuSubContent className="max-h-80 overflow-auto">
                {hidden.map((h) => (
                  <DropdownMenuItem
                    key={h.id}
                    onClick={() => {
                      keepFocus(h.id)
                      actions.show(table, h.id)
                    }}
                  >
                    {h.caption}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuSubContent>
            </DropdownMenuSub>
          )}
          <DropdownMenuItem onClick={() => actions.fitAll(table)}>
            <UnfoldHorizontalIcon />
            Fit all columns
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => actions.columns(table)}>
            <Columns3CogIcon />
            Columns…
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => actions.formulas()}>
            <SigmaIcon />
            Formula columns…
          </DropdownMenuItem>
        </DropdownMenuGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

// The grid's toolbar, the row under the layout tabs: tools as filled buttons with their words (no border). Group by
// (the levels and how they show; a dot while levels are applied, like a filtered column's funnel), Collapse all, Filter
// and Columns (of which table, when there are several), Look (shading, money unit, row marks); Export (to Excel: the
// table alone or with its levels) last, solid green. The page's own controls sit in its toolbar.
import { memo, useRef, useState } from 'react'
import { ChevronDownIcon, ChevronsDownUpIcon, Columns3CogIcon, DownloadIcon, FunnelIcon, ListTreeIcon, PaletteIcon, RotateCcwIcon, SigmaIcon, Table2Icon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { Field, FieldGroup } from '@/components/ui/field'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { Separator } from '@/components/ui/separator'
import { ToolbarExportButton, ToolbarToolButton } from '@/components/app/toolbar'
import { cn } from '@/lib/utils'
import { MODE_WORDS, type SubMode } from '../core/sheet'
import { ExportMenu } from './ExportMenu'
import { IN_USE_DOT, TOOL_ROW } from './look'
import { LookFields, type LookFieldsProps } from './LookFields'
import { ResetLayoutConfirm } from './ResetLayoutConfirm'

export type ToolbarProps = LookFieldsProps & {
  mode: SubMode
  levels: readonly { id: string; header: string }[]
  /** opens the Group by window */
  onGroupBy: () => void
  onCollapseAll: () => void
  /** the grid's tables (the Columns and Filter tools ask which one when there are several) */
  columnTables: readonly { index: number; label: string }[]
  onColumns: (table: number) => void
  /** the formula columns editor */
  onFormulas: () => void
  /** a table's filter editor (conditions in groups, saved filter sets) */
  onFilter: (table: number) => void
  /** some table filters: a dot on the Filter tool */
  filtered: boolean
  /** the open layout back to the built-in layout (the user is asked first) */
  onReset: () => void
  /** the export of the grid's own table, alone or with every level below it */
  onExport: (below: boolean) => void
  exporting: boolean
  /** the page's own controls */
  extra?: React.ReactNode
}

/** Memoised: its inputs stay the same across live ticks, so the toolbar redraws only when the user changes something. */
export const Toolbar = memo(function Toolbar(p: ToolbarProps) {
  const applied = p.levels.length > 0
  const groupWords = applied ? `${p.levels.map((l) => l.header).join(' › ')}, as ${MODE_WORDS[p.mode].toLowerCase()}` : 'no levels'
  return (
    <div className={cn(TOOL_ROW, 'flex min-w-0 flex-wrap items-center gap-1 px-1.5 py-1')}>
      <ToolbarToolButton className="relative" onClick={p.onGroupBy} title={`Group by: ${groupWords}`} aria-label={`Group by: ${groupWords}`}>
        <ListTreeIcon data-icon="inline-start" />
        Group by
        {applied && <span aria-hidden className={IN_USE_DOT} />}
      </ToolbarToolButton>
      <ToolbarToolButton onClick={p.onCollapseAll} title="Close every open row">
        <ChevronsDownUpIcon data-icon="inline-start" />
        Collapse all
      </ToolbarToolButton>
      <TableTool label="Filter" icon={<FunnelIcon data-icon="inline-start" />} dot={p.filtered} tables={p.columnTables} pickLabel="Filter which table" onPick={p.onFilter} />
      <TableTool
        label="Columns"
        icon={<Columns3CogIcon data-icon="inline-start" />}
        tables={p.columnTables}
        pickLabel="Columns of which table"
        onPick={p.onColumns}
        more={
          <DropdownMenuItem onClick={p.onFormulas}>
            <SigmaIcon />
            Formula columns…
          </DropdownMenuItem>
        }
      />
      <LookButton {...p} />
      {p.extra}
      <span className="ml-auto" />
      {applied ? (
        <ExportMenu
          own="This table only"
          onExport={p.onExport}
          trigger={
            <ToolbarExportButton withText disabled={p.exporting} title="Export to Excel">
              <DownloadIcon data-icon="inline-start" />
              Export
              <ChevronDownIcon data-icon="inline-end" />
            </ToolbarExportButton>
          }
        />
      ) : (
        <ToolbarExportButton withText disabled={p.exporting} onClick={() => p.onExport(false)} title="Export the rows shown to Excel">
          <DownloadIcon data-icon="inline-start" />
          Export
        </ToolbarExportButton>
      )}
    </div>
  )
})

/**
 * A tool that works on one table (Filter, Columns): a menu naming the tables when there are several, a button when there
 * is one; `more` adds items under them (Formula columns…), which makes it a menu either way. A dot shows the tool in use.
 */
function TableTool({
  label,
  icon,
  tables,
  pickLabel,
  onPick,
  more,
  dot,
}: {
  label: string
  icon: React.ReactNode
  tables: ToolbarProps['columnTables']
  pickLabel: string
  onPick: (table: number) => void
  more?: React.ReactNode
  dot?: boolean
}) {
  const only = tables.length === 1 ? tables[0] : undefined
  const mark = dot ? <span aria-hidden className={IN_USE_DOT} /> : null
  if ((only || !tables.length) && !more)
    return (
      <ToolbarToolButton className="relative" disabled={!only} onClick={() => only && onPick(only.index)} aria-label={dot ? `${label}, in use` : label}>
        {icon}
        {label}
        {mark}
      </ToolbarToolButton>
    )
  return (
    <DropdownMenu>
      <DropdownMenuTrigger render={<ToolbarToolButton className="relative" aria-label={dot ? `${label}, in use` : label} />}>
        {icon}
        {label}
        <ChevronDownIcon data-icon="inline-end" />
        {mark}
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-56">
        <DropdownMenuGroup>
          <DropdownMenuLabel>{tables.length > 1 ? pickLabel : label}</DropdownMenuLabel>
          {tables.map((t) => (
            <DropdownMenuItem key={t.index} onClick={() => onPick(t.index)}>
              <Table2Icon />
              {tables.length > 1 ? t.label : `${label}…`}
            </DropdownMenuItem>
          ))}
        </DropdownMenuGroup>
        {more && (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuGroup>{more}</DropdownMenuGroup>
          </>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function LookButton(p: ToolbarProps) {
  // going back to the built-in layout is asked first: the popover closes for the question, and the Look button has the
  // focus after it
  const [open, setOpen] = useState(false)
  const [asking, setAsking] = useState(false)
  const button = useRef<HTMLButtonElement>(null)
  return (
    <>
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger render={<ToolbarToolButton ref={button} />}>
          <PaletteIcon data-icon="inline-start" />
          Look
        </PopoverTrigger>
        <PopoverContent align="start" className="w-72">
          <FieldGroup>
            <LookFields look={p.look} onLook={p.onLook} marks={p.marks} onMark={p.onMark} money={p.money} onMoney={p.onMoney} />
            <Separator />
            <Field orientation="horizontal">
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  setOpen(false)
                  setAsking(true)
                }}
              >
                <RotateCcwIcon data-icon="inline-start" />
                Back to the built-in layout
              </Button>
            </Field>
          </FieldGroup>
        </PopoverContent>
      </Popover>
      <ResetLayoutConfirm open={asking} onOpenChange={setAsking} onConfirm={() => p.onReset()} finalFocus={() => button.current ?? true} />
    </>
  )
}

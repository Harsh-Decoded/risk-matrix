// The rest of the grid's tools on a phone, the same as the wide toolbar's, each a line that says how it is set now:
// grouping, the columns of its tables, formula columns, the look (a sheet of its own, as the toolbar's Look window), the
// page's own controls, and the Excel export.
import type { ReactNode } from 'react'
import { ChevronRightIcon, Columns3CogIcon, FileSpreadsheetIcon, ListTreeIcon, PaletteIcon, SigmaIcon, type LucideIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Field, FieldGroup } from '@/components/ui/field'
import { Item, ItemActions, ItemContent, ItemDescription, ItemGroup, ItemMedia, ItemTitle } from '@/components/ui/item'
import { Separator } from '@/components/ui/separator'
import { WITH_BELOW } from '../ExportMenu'
import { TOOL_ARROW } from './look'
import { PhoneSheet } from './PhoneSheet'

function Tool({ icon: Icon, title, about, onClick }: { icon: LucideIcon; title: string; about: string; onClick: () => void }) {
  return (
    <Item size="xs" variant="muted" render={<button type="button" aria-label={`${title}: ${about}`} onClick={onClick} />}>
      <ItemMedia variant="icon">
        <Icon />
      </ItemMedia>
      <ItemContent>
        <ItemTitle>{title}</ItemTitle>
        <ItemDescription className="line-clamp-1">{about}</ItemDescription>
      </ItemContent>
      <ItemActions>
        <ChevronRightIcon className={TOOL_ARROW} />
      </ItemActions>
    </Item>
  )
}

export function ToolsSheet(p: {
  open: boolean
  onClose: () => void
  /** the levels in words, and how they show: "Family › Client, as Sub tables" */
  grouping: string
  onGroupBy: () => void
  /** the tables' columns in words: "17 of 60 shown in the Family table" */
  columns: string
  onColumns: () => void
  /** formula columns in words: "2 formula columns", "None yet" */
  formulas: string
  onFormulas: () => void
  /** the look in words: "Money in lakhs" */
  look: string
  onLook: () => void
  /** the export has levels below it: alone or with them */
  hasLevels: boolean
  exporting: boolean
  onExport: (below: boolean) => void
  extra?: ReactNode
}) {
  return (
    <PhoneSheet open={p.open} onClose={p.onClose} title="Grid tools">
      <FieldGroup>
        <ItemGroup className="gap-1.5 has-data-[size=xs]:gap-1.5">
          <Tool icon={ListTreeIcon} title="Group by" about={p.grouping} onClick={p.onGroupBy} />
          <Tool icon={Columns3CogIcon} title="Columns" about={p.columns} onClick={p.onColumns} />
          <Tool icon={SigmaIcon} title="Formula columns" about={p.formulas} onClick={p.onFormulas} />
          <Tool icon={PaletteIcon} title="Look" about={p.look} onClick={p.onLook} />
        </ItemGroup>
        {p.extra}
        <Separator />
        <Field orientation="horizontal" className="flex-wrap">
          <Button variant="outline" size="lg" disabled={p.exporting} onClick={() => p.onExport(false)}>
            <FileSpreadsheetIcon data-icon="inline-start" />
            {p.hasLevels ? 'Export this table' : 'Export to Excel'}
          </Button>
          {p.hasLevels && (
            <Button variant="outline" size="lg" disabled={p.exporting} onClick={() => p.onExport(true)}>
              <FileSpreadsheetIcon data-icon="inline-start" />
              Export {WITH_BELOW.toLowerCase()}
            </Button>
          )}
        </Field>
      </FieldGroup>
    </PhoneSheet>
  )
}

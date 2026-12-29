// What an export of a table with levels under it takes: the table alone, or every level below it too. The same two
// choices stand under the toolbar's Export, a sub-table's export button and a group line's own menu.
import type { ReactElement } from 'react'
import { ListTreeIcon, Table2Icon } from 'lucide-react'
import { DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuLabel, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'

export const WITH_BELOW = 'With all levels below'

export function ExportMenu({
  trigger,
  own,
  onExport,
  ...root
}: {
  trigger: ReactElement
  /** the words for the table alone */
  own: string
  onExport: (below: boolean) => void
  open?: boolean
  onOpenChange?: (open: boolean) => void
}) {
  return (
    <DropdownMenu {...root}>
      <DropdownMenuTrigger render={trigger} />
      <DropdownMenuContent align="end" className="w-52">
        <DropdownMenuGroup>
          <DropdownMenuLabel>Export to Excel</DropdownMenuLabel>
          <DropdownMenuItem onClick={() => onExport(false)}>
            <Table2Icon />
            {own}
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => onExport(true)}>
            <ListTreeIcon />
            {WITH_BELOW}
          </DropdownMenuItem>
        </DropdownMenuGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

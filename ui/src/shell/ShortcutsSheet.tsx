// The keyboard shortcuts in a sheet from the right, by group, with a filter.
import { useMemo, useState } from 'react'
import { SearchIcon } from 'lucide-react'
import { InputGroup, InputGroupAddon, InputGroupInput } from '@/components/ui/input-group'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { EmptyState } from '@/components/app/states'
import { Keys } from '@/components/app/text'
import { useOverlay } from '@/lib/shellState'
import { KEY_GROUPS, type Command } from './commands'

/** Keys that the parts of the window handle themselves. */
const MORE_KEYS: { label: string; keys: string[]; group: (typeof KEY_GROUPS)[number] }[] = [
  { label: 'Close the top menu, dialog or sheet', keys: ['Esc'], group: 'Anywhere' },
  { label: 'Move between the buttons above the page', keys: ['Left', 'Right', 'Home', 'End'], group: 'Anywhere' },
  { label: 'Move in the page list', keys: ['Up', 'Down', 'Home', 'End'], group: 'Anywhere' },
  { label: 'Move by a cell', keys: ['Up', 'Down', 'Left', 'Right'], group: 'Tables' },
  { label: 'Start or end of the row', keys: ['Home', 'End'], group: 'Tables' },
  { label: 'First or last row', keys: ['Ctrl Home', 'Ctrl End'], group: 'Tables' },
  { label: 'A screen up or down', keys: ['PageUp', 'PageDown'], group: 'Tables' },
  { label: 'Open or close the group, open the row', keys: ['Enter'], group: 'Tables' },
  { label: 'Select more cells', keys: ['Shift Up', 'Shift Down', 'Shift Left', 'Shift Right'], group: 'Tables' },
  { label: 'Select everything', keys: ['Ctrl A'], group: 'Tables' },
  { label: 'Copy, copy with captions', keys: ['Ctrl C', 'Ctrl Shift C'], group: 'Tables' },
  { label: 'Menu of the line', keys: ['Shift F10', 'Menu'], group: 'Tables' },
  { label: 'Menu of the column, on its caption', keys: ['Alt Down'], group: 'Tables' },
  { label: 'Save the form', keys: ['Ctrl S'], group: 'Forms' },
]

export function ShortcutsSheet({ commands }: { commands: readonly Command[] }) {
  const { open, onOpenChange } = useOverlay('shortcuts')
  const [q, setQ] = useState('')
  const rows = useMemo(() => {
    const all = [
      ...commands.filter((c) => c.keys && c.keyGroup).map((c) => ({ label: c.label, keys: [...c.keys!], group: c.keyGroup! })),
      ...MORE_KEYS,
    ]
    const n = q.trim().toLowerCase()
    return n ? all.filter((r) => r.label.toLowerCase().includes(n) || r.keys.some((k) => k.toLowerCase().includes(n))) : all
  }, [commands, q])
  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent className="data-[side=right]:w-[min(36rem,100vw)] data-[side=right]:sm:max-w-none">
        <SheetHeader>
          <SheetTitle>Keyboard shortcuts</SheetTitle>
          <SheetDescription>The browser keeps Ctrl 1 to 9 for its own tabs: use Alt 1 to 9.</SheetDescription>
          <InputGroup>
            <InputGroupAddon>
              <SearchIcon />
            </InputGroupAddon>
            <InputGroupInput autoFocus placeholder="Filter shortcuts" aria-label="Filter shortcuts" value={q} onChange={(e) => setQ(e.target.value)} />
          </InputGroup>
        </SheetHeader>
        <ScrollArea className="min-h-0 flex-1 px-4">
          {rows.length === 0 && <EmptyState title="No shortcut matches" />}
          {KEY_GROUPS.map((g) => {
            const list = rows.filter((r) => r.group === g)
            if (!list.length) return null
            return (
              <Table key={g} className="mb-4">
                <TableHeader>
                  <TableRow>
                    <TableHead>{g}</TableHead>
                    <TableHead className="text-right">Keys</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {list.map((r) => (
                    <TableRow key={r.label}>
                      <TableCell className="whitespace-normal">{r.label}</TableCell>
                      <TableCell className="text-right">
                        <span className="inline-flex flex-wrap justify-end gap-1.5">
                          {r.keys.map((k) => (
                            <Keys key={k} keys={k} />
                          ))}
                        </span>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )
          })}
        </ScrollArea>
      </SheetContent>
    </Sheet>
  )
}

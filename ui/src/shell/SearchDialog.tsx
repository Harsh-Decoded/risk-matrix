// Ctrl K, the search: recent pages while the box is empty, the pages with their keys, the clients as soon as something is
// typed, the actions with their keys (one that cannot run says why), and a line of the keys that work here. Enter opens
// the page in place of the current one, or the window of the client.
import { useState } from 'react'
import { UserIcon } from 'lucide-react'
import { Command, CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandShortcut } from '@/components/ui/command'
import { Separator } from '@/components/ui/separator'
import { Keys } from '@/components/app/text'
import { clientWindow } from '@/lib/clientWindow'
import { useClientNames } from '@/lib/server/clients'
import { overlay, useOverlay } from '@/lib/shellState'
import { workspace } from '@/workspace/controller'
import { NUMBERED, type Page } from '@/workspace/pages'
import type { Command as AppCommand } from './commands'
import { searchScore } from './search'

/** More than these nobody reads: typing one more letter is faster. */
const CLIENTS_SHOWN = 20

export function SearchDialog({ pages, commands }: { pages: readonly Page[]; commands: readonly AppCommand[] }) {
  const { open, onOpenChange } = useOverlay('search')
  const [q, setQ] = useState('')
  // each opening starts with an empty search (adjusted while rendering, not in an effect)
  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) setQ('')
  }
  const names = useClientNames(open)
  const clients = q
    ? (names.data?.clients ?? [])
        .map((c) => ({ ...c, score: searchScore(`${c.code} ${c.name}`, q) }))
        .filter((c) => c.score > 0)
        .sort((a, b) => b.score - a.score)
        .slice(0, CLIENTS_SHOWN)
    : []
  const go = (path: string) => {
    overlay.close()
    workspace.open(path)
  }
  const run = (fn: () => void) => {
    overlay.close()
    fn()
  }
  const byPath = new Map(pages.map((p) => [p.path, p]))
  const recent = q ? [] : workspace.recent().flatMap((p) => byPath.get(p) ?? []).slice(0, 4)
  const actions = commands.filter((c) => !c.id.startsWith('page-'))
  const shortcut = (path: string) => (NUMBERED.includes(path) ? `Ctrl ${NUMBERED.indexOf(path) + 1}` : undefined)

  const pageItem = (p: Page, prefix: string) => (
    <CommandItem
      key={`${prefix}${p.path}`}
      value={`${prefix}${p.label} ${p.keywords} ${p.path}`}
      onSelect={() => go(p.path)}
    >
      <p.icon />
      {p.label}
      {shortcut(p.path) && <CommandShortcut>{shortcut(p.path)}</CommandShortcut>}
    </CommandItem>
  )

  return (
    <CommandDialog open={open} onOpenChange={onOpenChange} title="Search" description="Pages, clients and actions">
      <Command filter={searchScore}>
        <CommandInput placeholder="Search pages, clients and actions" value={q} onValueChange={setQ} />
        <CommandList>
          <CommandEmpty>Nothing matches.</CommandEmpty>
          {recent.length > 0 && <CommandGroup heading="Recent">{recent.map((p) => pageItem(p, 'recent '))}</CommandGroup>}
          <CommandGroup heading="Pages">{pages.map((p) => pageItem(p, ''))}</CommandGroup>
          {clients.length > 0 && (
            <CommandGroup heading="Clients">
              {clients.map((c) => (
                <CommandItem key={c.code} value={`${c.code} ${c.name}`} onSelect={() => run(() => clientWindow.open(c.code))}>
                  <UserIcon />
                  {c.code} <span className="text-muted-foreground">{c.name}</span>
                </CommandItem>
              ))}
            </CommandGroup>
          )}
          <CommandGroup heading="Actions">
            {actions.map((c) => (
              <CommandItem key={c.id} value={`${c.label} ${c.keywords ?? ''}`} disabled={!!c.disabled} onSelect={() => run(c.run)}>
                <span className="flex flex-col">
                  {c.label}
                  {c.disabled && <span className="text-xs text-muted-foreground">{c.disabled}</span>}
                </span>
                {c.keys?.[0] && <CommandShortcut>{c.keys[0]}</CommandShortcut>}
              </CommandItem>
            ))}
          </CommandGroup>
        </CommandList>
        <Separator />
        {/* the keys of this box, always in view */}
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 px-3 py-2 text-xs text-muted-foreground" aria-hidden="true">
          <span className="flex items-center gap-1.5">
            <Keys keys="Up" /> <Keys keys="Down" /> move
          </span>
          <span className="flex items-center gap-1.5">
            <Keys keys="Enter" /> open
          </span>
          <span className="flex items-center gap-1.5">
            <Keys keys="Esc" /> close
          </span>
        </div>
      </Command>
    </CommandDialog>
  )
}

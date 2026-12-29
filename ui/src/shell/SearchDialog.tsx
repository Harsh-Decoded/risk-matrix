// Ctrl K, the search: recent pages while the box is empty, the pages with their keys, the actions with theirs (one that
// cannot run says why), and a line of the keys that work here. Enter opens the page in place of the current one.
import { useState } from 'react'
import { Command, CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandShortcut } from '@/components/ui/command'
import { Separator } from '@/components/ui/separator'
import { Keys } from '@/components/app/text'
import { overlay, useOverlay } from '@/lib/shellState'
import { workspace } from '@/workspace/controller'
import { NUMBERED, type Page } from '@/workspace/pages'
import type { Command as AppCommand } from './commands'
import { searchScore } from './search'

export function SearchDialog({ pages, commands }: { pages: readonly Page[]; commands: readonly AppCommand[] }) {
  const { open, onOpenChange } = useOverlay('search')
  const [q, setQ] = useState('')
  // each opening starts with an empty search (adjusted while rendering, not in an effect)
  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) setQ('')
  }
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
    <CommandDialog open={open} onOpenChange={onOpenChange} title="Search" description="Pages and actions">
      <Command filter={searchScore}>
        <CommandInput placeholder="Search pages and actions" value={q} onValueChange={setQ} />
        <CommandList>
          <CommandEmpty>Nothing matches.</CommandEmpty>
          {recent.length > 0 && <CommandGroup heading="Recent">{recent.map((p) => pageItem(p, 'recent '))}</CommandGroup>}
          <CommandGroup heading="Pages">{pages.map((p) => pageItem(p, ''))}</CommandGroup>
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

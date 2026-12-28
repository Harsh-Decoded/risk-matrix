// Saved filters: the filter of a table, saved and shared apart from its layouts, so one filter works with any of them.
// They are layouts of the table `filters.<gridId>`.
import { useState } from 'react'
import { BookmarkIcon, SaveIcon, Trash2Icon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { may } from '@/lib/server/api'
import type { SignedInUser } from '@/lib/server/types'
import { conditionCount, sanitizeFilter, type Group } from '@/lib/filters'
import { useLayoutMutations, useLayouts } from '../layoutApi'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { ErrorState } from '@/components/app/states'

/** The server takes 64 characters. */
const tableOf = (gridId: string) => `filters.${gridId}`.slice(0, 64)

export function FilterSets({ gridId, filter, onApply, user }: { gridId: string; filter: Group; onApply: (g: Group) => void; user: SignedInUser | null }) {
  const table = tableOf(gridId)
  const sets = useLayouts<{ filter?: unknown }>(table)
  const m = useLayoutMutations<{ filter: Group }>(table)
  const [saving, setSaving] = useState(false)
  const [name, setName] = useState('')
  const [shared, setShared] = useState(false)
  const canPublish = may(user, 'layouts.publish')
  const list = sets.data?.layouts ?? []
  const n = conditionCount(filter)

  const save = () => {
    const nm = name.trim()
    if (!nm) return
    m.create.mutate(
      { table, name: nm, is_shared: canPublish && shared, is_for_everyone: false, body: { filter } },
      { onSuccess: () => (setSaving(false), setName(''), setShared(false)) },
    )
  }

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger render={<Button variant="ghost" size="sm" title="Saved filter sets" />}>
            <BookmarkIcon data-icon="inline-start" />
            Filter sets
          </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="w-64">
          {list.length === 0 && (
            <DropdownMenuGroup>
              <DropdownMenuLabel>No saved filter sets yet</DropdownMenuLabel>
            </DropdownMenuGroup>
          )}
          {[
            { label: 'Mine', items: list.filter((l) => l.is_own) },
            { label: 'Shared', items: list.filter((l) => !l.is_own) },
          ]
            .filter((g) => g.items.length)
            .map((g) => (
              <DropdownMenuGroup key={g.label}>
                <DropdownMenuLabel>{g.label}</DropdownMenuLabel>
                {g.items.map((l) => (
                  <DropdownMenuItem key={l.id} onClick={() => onApply(sanitizeFilter(l.body.filter))}>
                    <span className="min-w-0 flex-1 truncate">{l.name}</span>
                    <span className="text-[11px] text-muted-foreground">{l.is_own ? (l.is_shared ? 'shared' : '') : l.owner}</span>
                    {l.is_own && (
                      <Button
                        variant="ghost"
                        size="icon-xs"
                        aria-label={`Delete filter set ${l.name}`}
                        onClick={(e) => {
                          e.stopPropagation()
                          e.preventDefault()
                          m.remove.mutate(l.id)
                        }}
                      >
                        <Trash2Icon />
                      </Button>
                    )}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuGroup>
            ))}
          <DropdownMenuSeparator />
          <DropdownMenuGroup>
            <DropdownMenuItem disabled={n === 0} onClick={() => setSaving(true)}>
              <SaveIcon />
              Save current filter…
            </DropdownMenuItem>
          </DropdownMenuGroup>
        </DropdownMenuContent>
      </DropdownMenu>
      <Dialog open={saving} onOpenChange={setSaving}>
        <DialogFrame className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>Save filter set</DialogTitle>
            <DialogDescription>
              {n} condition{n === 1 ? '' : 's'}. A filter set is saved apart from layouts, so it applies to any layout of this grid.
            </DialogDescription>
          </DialogHeader>
          <DialogBody>
            <FieldGroup>
              <Field>
                <FieldLabel htmlFor="fs-name">Name</FieldLabel>
                <Input id="fs-name" value={name} maxLength={80} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && save()} placeholder="e.g. Big F&O margins" />
              </Field>
              {canPublish && (
                <Field orientation="horizontal">
                  <Checkbox id="fs-shared" checked={shared} onCheckedChange={(v) => setShared(v === true)} />
                  <FieldLabel htmlFor="fs-shared">Share with every user</FieldLabel>
                </Field>
              )}
            </FieldGroup>
          </DialogBody>
          <ErrorState error={m.create.error} what="The filter was not saved" />
          <DialogFooter>
            <Button variant="outline" onClick={() => setSaving(false)}>
              Cancel
            </Button>
            <Button onClick={save} disabled={!name.trim() || m.create.isPending}>
              Save filter set
            </Button>
          </DialogFooter>
        </DialogFrame>
      </Dialog>
    </>
  )
}

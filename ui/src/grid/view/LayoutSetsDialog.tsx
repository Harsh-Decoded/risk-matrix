// The layout sets window: auto save on or off for every grid, the set every grid opens (switch, Save, Save as,
// Delete), its sharing (with every user, the default for users who have not picked a set), and each grid of the set
// with the layout the set opens there and the one picked by hand (Undo goes back to the set's).
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldContent, FieldDescription, FieldGroup, FieldLabel, FieldLegend, FieldSet } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Item, ItemActions, ItemContent, ItemDescription, ItemGroup, ItemTitle } from '@/components/ui/item'
import { Switch } from '@/components/ui/switch'
import { StatusBadge } from '@/components/app/badges'
import { ConfirmDialog } from '@/components/app/ConfirmDialog'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { SelectField } from '@/components/app/form'
import { EmptyState, ErrorState } from '@/components/app/states'
import { useLayouts } from '@/grid/layoutApi'
import { may } from '@/lib/server/api'
import type { SignedInUser } from '@/lib/server/types'
import { nameNow, type SetGrid } from '../core/layoutSets'
import { useLayoutSets } from '../useLayoutSets'

const NO_SET = '__none'

/** One grid of the set: the layout the set opens there and the one picked by hand, by the names they have now. */
function SetGridItem({ g, onUndo }: { g: SetGrid; onUndo: () => void }) {
  const layouts = useLayouts<unknown>(g.grid).data?.layouts
  const opens = g.pick && nameNow(g.pick, layouts)
  const hand = g.changed && g.picked ? nameNow(g.picked, layouts) : null
  return (
    <Item variant="outline" size="xs">
      <ItemContent>
        <ItemTitle>{g.title}</ItemTitle>
        <ItemDescription>
          {!g.pick ? 'Not in the set' : opens ? `The set opens ${opens}` : `The set's layout ${g.pick.name} is no longer there: the grid opens its own default`}
          {hand ? `; open now: ${hand}` : ''}
        </ItemDescription>
      </ItemContent>
      <ItemActions>
        {g.changed && <StatusBadge tone="warning">Changed</StatusBadge>}
        {g.changed && g.pick && (
          <Button size="xs" variant="outline" onClick={onUndo}>
            Undo
          </Button>
        )}
      </ItemActions>
    </Item>
  )
}

export function LayoutSetsDialog({
  open,
  onOpenChange,
  finalFocus,
  user,
  autoSave,
  onAutoSave,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  finalFocus?: () => HTMLElement | boolean
  user: SignedInUser | null
  autoSave: boolean
  onAutoSave: (on: boolean) => void
}) {
  const s = useLayoutSets()
  const canPublish = may(user, 'layouts.publish')
  const active = s.active
  const canSave = !!active && (s.mine || (active.is_shared && canPublish))
  const [switchTo, setSwitchTo] = useState<number | null | undefined>(undefined)
  const [saveAs, setSaveAs] = useState(false)
  const [deleting, setDeleting] = useState(false)
  const [name, setName] = useState('')
  const [shareNew, setShareNew] = useState(false)
  const [globalNew, setGlobalNew] = useState(false)

  const pick = (v: string) => {
    const id = v === NO_SET ? null : Number(v)
    if (id === (active?.id ?? null)) return
    if (s.changed) setSwitchTo(id)
    else void s.switchTo(id)
  }
  const options = [
    { value: NO_SET, label: "No set: each grid's own default" },
    ...s.layouts.map((l) => ({ value: String(l.id), label: l.is_own ? l.name : `${l.name} (${l.owner})` })),
  ]

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogFrame className="sm:max-w-2xl" finalFocus={finalFocus}>
        <DialogHeader>
          <DialogTitle>Layout sets</DialogTitle>
          <DialogDescription>A set names the layout every grid opens. Switch the set and every page follows.</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <FieldGroup>
            <Field orientation="horizontal">
              <Switch id="grid-sets-autosave" checked={autoSave} onCheckedChange={(on) => onAutoSave(on)} />
              <FieldContent>
                <FieldLabel htmlFor="grid-sets-autosave">Auto save changes</FieldLabel>
                <FieldDescription>On: a change to a layout saves a moment later. Off: it waits, marked Changed, until you save or discard it.</FieldDescription>
              </FieldContent>
            </Field>
            <Field orientation="horizontal" className="flex-wrap gap-1.5">
              <FieldLabel htmlFor="grid-sets-set">Set</FieldLabel>
              <SelectField id="grid-sets-set" size="sm" className="w-64" value={active ? String(active.id) : NO_SET} onValueChange={pick} options={options} />
              <Button size="sm" disabled={!canSave || s.changed === 0 || s.pending} onClick={() => void s.save()}>
                Save{s.changed ? ` (${s.changed})` : ''}
              </Button>
              <Button size="sm" variant="outline" disabled={s.pending} onClick={() => setSaveAs(true)}>
                Save as…
              </Button>
              {s.mine && (
                <Button size="sm" variant="outline" disabled={s.pending} onClick={() => setDeleting(true)}>
                  Delete set…
                </Button>
              )}
            </Field>
            {active && s.mine && canPublish && (
              <FieldSet>
                <FieldLegend variant="label">Sharing</FieldLegend>
                <FieldGroup data-slot="checkbox-group">
                  <Field orientation="horizontal">
                    <Checkbox id="grid-sets-shared" checked={active.is_shared} disabled={s.pending} onCheckedChange={(v) => void s.setSharing(v === true, v === true && active.is_for_everyone)} />
                    <FieldLabel htmlFor="grid-sets-shared">Shared with every user</FieldLabel>
                  </Field>
                  <Field orientation="horizontal">
                    <Checkbox id="grid-sets-global" checked={active.is_for_everyone} disabled={s.pending} onCheckedChange={(v) => void s.setSharing(active.is_shared, v === true)} />
                    <FieldLabel htmlFor="grid-sets-global">Default for users who have not picked a set</FieldLabel>
                  </Field>
                </FieldGroup>
                <FieldDescription>Sharing a set shares your layouts it opens, so everyone can open them.</FieldDescription>
              </FieldSet>
            )}
            {active && !canSave && <FieldDescription>This set is shared by {active.owner}: save your changes as a set of your own.</FieldDescription>}
            {s.grids.length === 0 ? (
              <EmptyState title="No grid in a set yet" hint="Open a layout on a grid: it is listed here, ready to save into a set." />
            ) : (
              <ItemGroup className="gap-1" aria-label="Grids of the set">
                {s.grids.map((g) => (
                  <SetGridItem key={g.grid} g={g} onUndo={() => s.undo(g.grid)} />
                ))}
              </ItemGroup>
            )}
            {s.error ? <ErrorState error={s.error} what="That did not work" /> : null}
          </FieldGroup>
        </DialogBody>
        <DialogFooter>
          <Button variant="outline" disabled={s.changed === 0} onClick={s.undoAll}>
            Undo every change
          </Button>
          <Button onClick={() => onOpenChange(false)}>Done</Button>
        </DialogFooter>
      </DialogFrame>

      <ConfirmDialog
        open={switchTo !== undefined}
        onOpenChange={(o) => !o && setSwitchTo(undefined)}
        title={`Leave ${s.changed} changed grid${s.changed === 1 ? '' : 's'}?`}
        action="Switch set"
        destructive
        pending={s.pending}
        onConfirm={() => {
          if (switchTo !== undefined) void s.switchTo(switchTo)
          setSwitchTo(undefined)
        }}
      >
        Every grid opens the other set&apos;s layouts. The layouts you picked by hand stay as tabs, but the set does not keep them; save the set first to keep them in it.
      </ConfirmDialog>

      <ConfirmDialog
        open={deleting}
        onOpenChange={setDeleting}
        title={`Delete the set ${active?.name ?? ''}?`}
        action="Delete set"
        destructive
        pending={s.pending}
        onConfirm={() => {
          void s.remove()
          setDeleting(false)
        }}
      >
        The set is removed for you and for anyone it is shared with. The layouts it opened stay as tabs on their grids.
      </ConfirmDialog>

      <Dialog open={saveAs} onOpenChange={setSaveAs}>
        <DialogFrame className="sm:max-w-md">
          <form
            id="grid-set-save-as"
            className="contents"
            onSubmit={(e) => {
              e.preventDefault()
              const n = name.trim()
              if (!n) return
              void s.saveAs(n, canPublish && (shareNew || globalNew), canPublish && globalNew).then((ok) => {
                if (!ok) return
                setName('')
                setSaveAs(false)
              })
            }}
          >
            <DialogHeader>
              <DialogTitle>Save the set as</DialogTitle>
              <DialogDescription>The layout every grid opens now, as a set of your own. It becomes the active set.</DialogDescription>
            </DialogHeader>
            <DialogBody>
              <FieldGroup>
                <Field>
                  <FieldLabel htmlFor="grid-set-name">Name</FieldLabel>
                  <Input id="grid-set-name" value={name} maxLength={80} onChange={(e) => setName(e.target.value)} />
                </Field>
                {canPublish && (
                  <FieldSet>
                    <FieldLegend variant="label">Sharing</FieldLegend>
                    <FieldGroup data-slot="checkbox-group">
                      <Field orientation="horizontal">
                        <Checkbox id="grid-set-shared" checked={shareNew} onCheckedChange={(v) => setShareNew(v === true)} />
                        <FieldLabel htmlFor="grid-set-shared">Shared with every user</FieldLabel>
                      </Field>
                      <Field orientation="horizontal">
                        <Checkbox id="grid-set-global" checked={globalNew} onCheckedChange={(v) => setGlobalNew(v === true)} />
                        <FieldLabel htmlFor="grid-set-global">Default for users who have not picked a set</FieldLabel>
                      </Field>
                    </FieldGroup>
                  </FieldSet>
                )}
              </FieldGroup>
            </DialogBody>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setSaveAs(false)}>
                Cancel
              </Button>
              <Button type="submit" form="grid-set-save-as" disabled={name.trim() === '' || s.pending}>
                Save set
              </Button>
            </DialogFooter>
          </form>
        </DialogFrame>
      </Dialog>
    </Dialog>
  )
}

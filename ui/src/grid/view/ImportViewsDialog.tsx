// The review before layouts come in from a file: each layout the file holds, in words (its levels, its rows' columns,
// sort, filters, formats, its own formula columns), with what this grid could not take; tick the ones to add. They come
// in as new layouts, or the one layout replaces the open one.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldContent, FieldDescription, FieldGroup, FieldLabel } from '@/components/ui/field'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { WarningAlert } from '@/components/app/surfaces'
import type { ReadView } from '../core/viewFile'
import { IMPORT_NOTE } from './look'

export function ImportViewsDialog({
  views,
  otherGrid,
  describe,
  onAdd,
  onReplace,
  onClose,
}: {
  views: readonly ReadView[]
  /** the file was made on another grid */
  otherGrid: boolean
  describe: (v: ReadView) => string[]
  onAdd: (views: readonly ReadView[]) => void
  /** only with one layout: it replaces the open layout */
  onReplace?: (view: ReadView) => void
  onClose: () => void
}) {
  const [ticked, setTicked] = useState<ReadonlySet<number>>(() => new Set(views.map((_, i) => i)))
  const chosen = views.filter((_, i) => ticked.has(i))
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogFrame className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Layouts from a file</DialogTitle>
          <DialogDescription>
            {views.length === 1 ? 'The file holds one layout.' : `The file holds ${views.length} layouts.`} Nothing changes until you add them.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          {otherGrid && <WarningAlert>These layouts were made on another screen: the levels and columns this screen has are kept, the rest is listed.</WarningAlert>}
          <FieldGroup>
            {views.map((v, i) => (
              <Field key={i} orientation="horizontal">
                <Checkbox
                  id={`view-${i}`}
                  checked={ticked.has(i)}
                  onCheckedChange={(on) =>
                    setTicked((s) => {
                      const next = new Set(s)
                      if (on === true) next.add(i)
                      else next.delete(i)
                      return next
                    })
                  }
                />
                <FieldContent>
                  <FieldLabel htmlFor={`view-${i}`}>{v.name}</FieldLabel>
                  {describe(v).map((line) => (
                    <FieldDescription key={line}>{line}</FieldDescription>
                  ))}
                  {v.notes.map((n) => (
                    <FieldDescription key={n} className={IMPORT_NOTE}>
                      {n}
                    </FieldDescription>
                  ))}
                </FieldContent>
              </Field>
            ))}
          </FieldGroup>
        </DialogBody>
        <DialogFooter>
          <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
          {onReplace && views.length === 1 && (
            <Button
              variant="outline"
              onClick={() => {
                onReplace(views[0]!)
                onClose()
              }}
            >
              Replace the open layout
            </Button>
          )}
          <Button
            disabled={!chosen.length}
            onClick={() => {
              onAdd(chosen)
              onClose()
            }}
          >
            {chosen.length === 1 ? 'Add as a new layout' : `Add ${chosen.length} layouts`}
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}

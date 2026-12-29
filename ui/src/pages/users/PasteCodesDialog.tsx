// Paste a list of client codes, from a sheet or a mail. The dialog says how many codes it found and how many of them no
// client has; those are kept and marked, because the client may still come.
import { useState, type FormEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field'
import { Textarea } from '@/components/ui/textarea'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { useOpener } from '@/hooks/use-opener'
import { fmtInt } from '@/lib/format'
import type { ClientName } from '@/lib/server/types'
import { inCodes, parseCodes, unknownCodes } from './rules'

const FORM = 'paste-codes'

export function PasteCodesDialog({ clients, onAdd, onClose }: { clients: readonly ClientName[]; onAdd: (codes: string[]) => void; onClose: () => void }) {
  const opener = useOpener(true)
  const [text, setText] = useState('')
  const codes = parseCodes(text)
  const unknown = unknownCodes(codes, clients).length
  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (!codes.length) return
    onAdd(codes)
    onClose()
  }
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogFrame className="sm:max-w-md" finalFocus={opener}>
        <DialogHeader>
          <DialogTitle>Paste client codes</DialogTitle>
          <DialogDescription>The codes get a tick in the list. Nothing is saved before you press Save there.</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <form id={FORM} onSubmit={submit}>
            <Field>
              <FieldLabel htmlFor={`${FORM}-text`}>Client codes</FieldLabel>
              <Textarea id={`${FORM}-text`} autoFocus rows={8} value={text} onChange={(e) => setText(e.target.value)} aria-describedby={`${FORM}-found`} />
              <FieldDescription id={`${FORM}-found`} aria-live="polite">
                {codes.length ? `${inCodes(codes.length)} found${unknown ? `, ${fmtInt(unknown)} not in the client list` : ''}.` : 'Separate the codes with commas, blanks or new lines.'}
              </FieldDescription>
            </Field>
          </form>
        </DialogBody>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" form={FORM} disabled={!codes.length}>
            Tick {codes.length ? inCodes(codes.length) : 'the codes'}
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}

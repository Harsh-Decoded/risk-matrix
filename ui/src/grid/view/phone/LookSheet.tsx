// The grid's look on a phone, as the Look window of the wide toolbar: shading, money unit, row marks, and the way back to
// the built-in layout.
import { useState } from 'react'
import { RotateCcwIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Field, FieldGroup } from '@/components/ui/field'
import { Separator } from '@/components/ui/separator'
import { LookFields, type LookFieldsProps } from '../LookFields'
import { ResetLayoutConfirm } from '../ResetLayoutConfirm'
import { PhoneSheet } from './PhoneSheet'

export function LookSheet(p: {
  open: boolean
  onClose: () => void
  look: LookFieldsProps
  /** the open layout back to the built-in layout (the user is asked first) */
  onReset: () => void
}) {
  const [asking, setAsking] = useState(false)
  return (
    <PhoneSheet open={p.open} onClose={p.onClose} title="Look">
      <FieldGroup>
        <LookFields {...p.look} />
        <Separator />
        <Field orientation="horizontal">
          <Button variant="outline" size="lg" onClick={() => setAsking(true)}>
            <RotateCcwIcon data-icon="inline-start" />
            Back to the built-in layout
          </Button>
        </Field>
      </FieldGroup>
      {/* Cancel gives the focus back to the button; going back closes the sheet, like the sheet's other actions */}
      <ResetLayoutConfirm open={asking} onOpenChange={setAsking} onConfirm={() => p.onReset()} />
    </PhoneSheet>
  )
}

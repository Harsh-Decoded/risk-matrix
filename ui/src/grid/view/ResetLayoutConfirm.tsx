// Asks before a layout goes back to the built-in layout: everything it was given goes, and with auto save on it is saved
// that way at once. The tab menu, the toolbar's Look and the phone's tools ask the same.
import { ConfirmDialog } from '@/components/app/ConfirmDialog'

export function ResetLayoutConfirm({
  open,
  onOpenChange,
  name,
  onConfirm,
  finalFocus,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** the layout's name (none: this layout, the open one) */
  name?: string
  onConfirm: () => void
  finalFocus?: () => HTMLElement | boolean
}) {
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      finalFocus={finalFocus}
      title="Back to the built-in layout?"
      action="Back to the built-in layout"
      destructive
      onConfirm={() => {
        onOpenChange(false)
        onConfirm()
      }}
    >
      {name ?? 'This layout'} loses its own levels, columns, sort, filters, formats, style rules and formula columns, and shows the built-in layout. With
      auto save on, a layout of yours is saved that way at once, also for anyone you share it with.
    </ConfirmDialog>
  )
}

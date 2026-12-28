// A sheet from the bottom of a phone's screen: what it is about on top, its content scrolling under it. Everything the
// grid asks or shows beside its lines on a phone opens in one.
import { useRef, type ReactNode } from 'react'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { SHEET } from './look'

export function PhoneSheet({
  open,
  onClose,
  title,
  about,
  finalFocus,
  children,
}: {
  open: boolean
  onClose: () => void
  title: ReactNode
  about?: ReactNode
  /** where the focus goes as the sheet closes (true: back to what opened it) */
  finalFocus?: () => HTMLElement | boolean | null
  children: ReactNode
}) {
  // the sheet itself takes the focus: a box in it that took it would open the phone's keyboard over the sheet
  const sheet = useRef<HTMLDivElement>(null)
  return (
    <Sheet open={open} onOpenChange={(o) => !o && onClose()}>
      <SheetContent ref={sheet} initialFocus={sheet} finalFocus={finalFocus} side="bottom" className={SHEET}>
        {/* room for the close button at the right */}
        <SheetHeader className="p-4 pr-12 pb-3">
          <SheetTitle className="truncate">{title}</SheetTitle>
          {about && <SheetDescription>{about}</SheetDescription>}
        </SheetHeader>
        <div className="min-h-0 overflow-y-auto px-4 pb-[max(1rem,env(safe-area-inset-bottom))]">{children}</div>
      </SheetContent>
    </Sheet>
  )
}

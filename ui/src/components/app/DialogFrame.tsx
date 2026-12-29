// Dialogs held to the screen. Every dialog is a DialogFrame: the stock DialogContent kept 1 rem from the top and the
// bottom, as it is from the sides; its header, footer and any line outside the body stay in view while the DialogBody
// between them scrolls. The body is the stock ScrollArea, which is a Tab stop exactly while it has more to show (Base
// UI), so the keys scroll it.
import type { ComponentProps, ReactNode } from 'react'
import { DialogContent } from '@/components/ui/dialog'
import { ScrollArea } from '@/components/ui/scroll-area'
import { cn } from '@/lib/utils'

/** The stock DialogContent held to the screen's height: a column in which the DialogBody takes what is left. */
export function DialogFrame({ className, ...props }: ComponentProps<typeof DialogContent>) {
  return <DialogContent className={cn('flex max-h-[calc(100dvh-2rem)] flex-col', className)} {...props} />
}

/**
 * The part of a DialogFrame that scrolls. It reaches into the frame's padding and gaps, so its bar and its focus ring
 * sit beside the content, the rings of the fields inside are not cut off, and the stock controls' enlarged hit areas
 * (a checkbox's reaches 8 px past it) do not make a short body scroll; it stacks its children with the dialog's own
 * gap, and `className` (layout only) changes how they are laid out.
 */
export function DialogBody({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <ScrollArea className="-mx-3 -my-2 flex min-h-0 flex-col">
      <div className={cn('grid gap-4 px-3 py-2', className)}>{children}</div>
    </ScrollArea>
  )
}

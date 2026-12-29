import type { ReactNode } from 'react'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Spinner } from '@/components/ui/spinner'
import { useOpener } from '@/hooks/use-opener'

/**
 * Asks before an action that changes the server's state (stock AlertDialog; never `window.confirm`): what will
 * happen, Cancel, and the action. Focus starts on Cancel and returns to the opener on close, or to `finalFocus` when
 * the action takes the opener away; the action shows a spinner while `pending`.
 */
export function ConfirmDialog({
  open,
  onOpenChange,
  title,
  children,
  action,
  destructive,
  pending,
  onConfirm,
  finalFocus,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  children: ReactNode
  action: string
  destructive?: boolean
  pending?: boolean
  onConfirm: () => void
  finalFocus?: () => HTMLElement | boolean
}) {
  const opener = useOpener(open)
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent finalFocus={finalFocus ?? opener}>
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          {/* a block, not a paragraph: the body may hold lists and tables */}
          <AlertDialogDescription render={<div />}>{children}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
          <AlertDialogAction variant={destructive ? 'destructive' : 'default'} disabled={pending} onClick={onConfirm}>
            {pending && <Spinner data-icon="inline-start" />}
            {action}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}

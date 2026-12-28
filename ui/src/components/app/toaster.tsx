// The app's toaster, composed from the stock shadcn Base UI toast parts (components/ui/toast stays as shadcn ships it).
// It adds what the stock list does not have: an optional second action passed in the toast's data (rule pop-ups:
// Open and Snooze 15 min). Failures are announced assertively, the rest politely; toasts pause while hovered or focused.
// While any shows, the messages are an F6 region ("messages"): F6 lands on the newest one's button (Undo, Open), and a
// message closed from the keyboard (its button, its x, Esc) gives the focus back to where it came from.
import { useEffect, useRef, type FocusEvent, type ReactNode } from 'react'
import { CircleCheckIcon, InfoIcon, OctagonXIcon, TriangleAlertIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import {
  Toast,
  ToastAction,
  ToastClose,
  ToastContent,
  ToastDescription,
  ToastPortal,
  ToastProvider,
  ToastTitle,
  ToastViewport,
  toast,
  useToastManager,
} from '@/components/ui/toast'
import type { ToastData } from '@/lib/toast'

const ICON = { success: CircleCheckIcon, info: InfoIcon, warning: TriangleAlertIcon, error: OctagonXIcon } as const

function AppToastList() {
  const { toasts } = useToastManager()
  // the newest message still showing (Base UI lists the newest first) is where F6 lands: its button, else itself
  const newest = toasts.find((t) => t.transitionStatus !== 'ending')?.id
  return toasts.map((t) => {
    const Icon = ICON[(t.type ?? 'info') as keyof typeof ICON] ?? InfoIcon
    const secondary = (t.data as ToastData | undefined)?.secondary
    const lands = t.id === newest ? (t.actionProps ? 'action' : secondary ? 'secondary' : 'self') : null
    return (
      <Toast key={t.id} toast={t} data-region-focus={lands === 'self' ? '' : undefined}>
        <ToastContent>
          <Icon aria-hidden="true" />
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <ToastTitle />
            <ToastDescription />
          </div>
          <ToastAction data-region-focus={lands === 'action' ? '' : undefined} />
          {secondary && (
            <Button
              variant="ghost"
              size="sm"
              data-region-focus={lands === 'secondary' ? '' : undefined}
              onClick={() => {
                secondary.onClick()
                toast.close(t.id)
              }}
            >
              {secondary.label}
            </Button>
          )}
          <ToastClose />
        </ToastContent>
      </Toast>
    )
  })
}

/**
 * The messages' list: an F6 region while any message shows (named Messages: "Notifications" is the app's own sheet).
 * The focus that came in from outside is kept; when the message holding the focus closes, the focus would fall to the
 * page, and goes back there instead.
 */
function Messages() {
  const { toasts } = useToastManager()
  const from = useRef<HTMLElement | null>(null)
  const onFocus = (e: FocusEvent<HTMLDivElement>) => {
    const was = e.relatedTarget
    if (was instanceof HTMLElement && !e.currentTarget.contains(was)) from.current = was
  }
  // the focus moved on to something else (not lost with a closing message): nothing to give back
  const onBlur = (e: FocusEvent<HTMLDivElement>) => {
    if (e.relatedTarget instanceof HTMLElement && !e.currentTarget.contains(e.relatedTarget)) from.current = null
  }
  useEffect(() => {
    const t = setTimeout(() => {
      const lost = !document.activeElement || document.activeElement === document.body
      if (lost && from.current?.isConnected) from.current.focus()
      if (lost) from.current = null
    })
    return () => clearTimeout(t)
  }, [toasts])
  return (
    <ToastViewport data-region={toasts.length ? 'messages' : undefined} aria-label="Messages" onFocus={onFocus} onBlur={onBlur}>
      <AppToastList />
    </ToastViewport>
  )
}

export function AppToaster({ children }: { children: ReactNode }) {
  return (
    <ToastProvider toastManager={toast}>
      {children}
      <ToastPortal>
        <Messages />
      </ToastPortal>
    </ToastProvider>
  )
}

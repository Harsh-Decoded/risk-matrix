// Messages that appear for a few seconds, through the stock toast of shadcn. One with `href` gets a button Open that
// follows the link inside the app. A failure is announced at once, the rest politely, and the time stands still while the
// pointer or the focus is on one.
import { toast as manager } from '@/components/ui/toast'

/** What a toast carries besides its text (read by `components/app/toaster.tsx`): the second button. */
export type ToastData = { secondary?: { label: string; onClick: () => void } }

export type Toast = {
  tone: 'info' | 'warn' | 'bad'
  title: string
  body?: string
  href?: string
  /** a second button */
  secondary?: { label: string; onClick: () => void }
}

let navigate: ((to: string) => void) | null = null

export const toast = {
  /** The shell hands over the router's navigate, so a link does not load the whole app again. */
  setNavigate(fn: ((to: string) => void) | null) {
    navigate = fn
  },
  push(t: Toast, ms = 8000) {
    const href = t.href
    const data: ToastData | undefined = t.secondary ? { secondary: t.secondary } : undefined
    manager.add({
      title: t.title,
      description: t.body,
      type: t.tone === 'bad' ? 'error' : t.tone === 'warn' ? 'warning' : 'info',
      priority: t.tone === 'bad' ? 'high' : 'low',
      timeout: ms,
      actionProps: href
        ? {
            children: 'Open',
            onClick: () => {
              if (navigate) navigate(href)
              else window.location.assign(href)
            },
          }
        : undefined,
      data,
    })
  },
}

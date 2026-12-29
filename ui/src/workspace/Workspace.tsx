// The page area: the page of the current address with its toolbar row on top. A page that fails shows its error with
// Retry instead of taking the shell down; another address starts clean.
import { Component, Suspense, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Separator } from '@/components/ui/separator'
import { Skeleton } from '@/components/ui/skeleton'
import { EmptyState, ErrorState } from '@/components/app/states'
import type { Page } from './pages'
import { ToolbarSlot } from './PageToolbar'

/** The browser could not load the code of a page: the server has a newer version of the screens. */
const isOldVersion = (error: unknown) => error instanceof TypeError && /module/i.test(error.message)

class PageBoundary extends Component<{ children: ReactNode }, { error: unknown }> {
  state = { error: null as unknown }
  static getDerivedStateFromError(error: unknown) {
    return { error }
  }
  render() {
    const { error } = this.state
    if (isOldVersion(error))
      return <EmptyState title="The server has a new version" hint="This page is from the version before it." action={<Button onClick={() => window.location.reload()}>Load the new version</Button>} />
    if (error) return <ErrorState className="m-3 w-auto" what="This page failed" error={error} onRetry={() => this.setState({ error: null })} />
    return this.props.children
  }
}

export function Workspace({ page }: { page: Page }) {
  const [slot, setSlot] = useState<HTMLElement | null>(null)
  return (
    <main data-region="page" aria-label={page.label} className="flex h-full min-h-0 flex-col bg-background">
      {/* the page's own actions (PageToolbar, which also routes the row's arrow keys); hidden while the page puts nothing
          there. The buttons inside take focus, not the toolbar itself. A narrow row scrolls sideways */}
      {/* oxlint-disable-next-line jsx-a11y/interactive-supports-focus */}
      <div ref={setSlot} role="toolbar" aria-label={`${page.label} actions`} className="peer flex shrink-0 items-center gap-1 overflow-x-auto bg-muted px-2 py-1 empty:hidden" />
      <Separator className="peer-empty:hidden" />
      <div className="min-h-0 flex-1 overflow-auto">
        <ToolbarSlot.Provider value={slot}>
          <PageBoundary key={page.path}>
            <Suspense fallback={<Skeleton className="m-3 h-40" />}>
              <page.component />
            </Suspense>
          </PageBoundary>
        </ToolbarSlot.Provider>
      </div>
    </main>
  )
}

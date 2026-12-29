// The shell: on a computer the page list runs the full height on the left (a rail of page groups, the full list or
// hidden); beside it the top bar, the page and the status bar. On a phone the top bar keeps the brand and the profile, and
// the page groups sit in a bottom bar. One grey ground and no lines: the pages' own cards stand on it.
import { lazy, Suspense, useEffect, useState, type CSSProperties } from 'react'
import { useLocation, useNavigate, useRouter } from '@tanstack/react-router'
import { Button } from '@/components/ui/button'
import { SidebarProvider, useSidebar } from '@/components/ui/sidebar'
import { EmptyState } from '@/components/app/states'
import { PagePanel } from '@/components/app/surfaces'
import { cn } from '@/lib/utils'
import { useLatest } from '@/hooks/use-latest'
import { PRODUCT } from '@/lib/brand'
import { useClientWindow } from '@/lib/clientWindow'
import { useUser } from '@/lib/server/session'
import { isBool, usePref, useSidebarMode } from '@/lib/prefs'
import { toast } from '@/lib/toast'
import { workspace } from '@/workspace/controller'
import { pagesOf } from '@/workspace/pages'
import { Workspace } from '@/workspace/Workspace'
import { AppearanceSheet } from './AppearanceSheet'
import { BottomBar } from './BottomBar'
import { useCommands, type Command } from './commands'
import { chord, isTyping, matches } from './keys'
import { PageSidebar } from './PageSidebar'
import { LiveNotice } from './LiveNotice'
import { cycleRegion } from './regions'
import { SearchDialog } from './SearchDialog'
import { ShortcutsSheet } from './ShortcutsSheet'
import { StatusBar } from './StatusBar'
import { TopBar } from './TopBar'

const ClientWindow = lazy(() => import('@/pages/client/ClientWindow').then((m) => ({ default: m.ClientWindow })))

/** The window of one client is loaded when somebody opens the first one, and stays then. */
function ClientWindowSlot() {
  const isOpen = useClientWindow() !== null
  const [wasOpen, setWasOpen] = useState(isOpen)
  if (isOpen && !wasOpen) setWasOpen(true)
  return (
    <Suspense fallback={null}>
      {wasOpen && <ClientWindow />}
    </Suspense>
  )
}

/**
 * F6 and Shift F6 are taken before anything else sees them: the messages' own list (Base UI) also listens for F6 on the
 * window, would pull the focus to itself after the shell moved it, and cannot be told another key.
 */
function useRegionKeys() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'F6' || e.ctrlKey || e.altKey || e.metaKey) return
      e.preventDefault()
      e.stopImmediatePropagation()
      cycleRegion(e.shiftKey ? -1 : 1)
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [])
}

/** One listener for the keys of every command (while typing, plain keys belong to the field). */
function useCommandKeys(commands: Command[]) {
  const latest = useLatest(commands)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const pressed = chord(e)
      if (!pressed) return
      const plain = !e.ctrlKey && !e.metaKey && !e.altKey && !/^(Shift )?F\d+$/.test(pressed)
      if (plain && isTyping(e.target)) return
      const command = latest.current.find((c) => !c.keysShownOnly && matches(pressed, c.keys))
      if (!command || command.disabled) return
      e.preventDefault()
      e.stopPropagation()
      command.run()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [latest])
}

function ShellBody() {
  const navigate = useNavigate()
  const router = useRouter()
  const { pathname } = useLocation()
  const user = useUser()
  const pages = pagesOf(user)
  const commands = useCommands(pages)
  const [statusBar] = usePref<boolean>('shell.statusbar', true, isBool)
  const { isMobile } = useSidebar()
  const { shown } = useSidebarMode()
  useCommandKeys(commands)
  useRegionKeys()

  useEffect(() => {
    const open = (to: string) => void navigate({ to })
    workspace.connect(open)
    toast.setNavigate(open)
    return () => {
      workspace.connect(null)
      toast.setNavigate(null)
    }
  }, [navigate])

  const first = pages[0]
  const page = pages.find((p) => p.path === pathname)
  // the start address shows the first page that the role has
  const start = pathname === '/' && !page ? first?.path : undefined
  useEffect(() => {
    if (start) void navigate({ to: start, replace: true })
  }, [start, navigate])
  useEffect(() => {
    if (page) workspace.shown(page.path)
    document.title = page ? `${page.label} · ${PRODUCT}` : PRODUCT
  }, [page])
  useEffect(() => {
    if (!user) void navigate({ to: '/login', search: { redirect: router.state.location.pathname }, replace: true })
  }, [user, navigate, router])

  const active = page?.path ?? ''
  return (
    <>
      {!isMobile && <PageSidebar pages={pages} active={active} />}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-sidebar">
        <TopBar />
        <PagePanel className={cn('min-h-0 min-w-0', isMobile ? 'mx-1' : shown ? 'mr-2' : 'mx-2', !isMobile && !statusBar && 'mb-2')}>
          <LiveNotice />
          <div className="min-h-0 flex-1">
            {page ? (
              <Workspace page={page} />
            ) : (
              user &&
              !start && (
                <EmptyState
                  title="There is no such page"
                  hint={first ? 'It does not exist, or your role does not show it.' : 'Your role shows no page yet. Ask an administrator.'}
                  action={first && <Button onClick={() => workspace.open(first.path)}>Open {first.label}</Button>}
                />
              )
            )}
          </div>
        </PagePanel>
        {statusBar && !isMobile && <StatusBar />}
        {isMobile && <BottomBar pages={pages} active={active} />}
      </div>
      <SearchDialog pages={pages} commands={commands} />
      <ShortcutsSheet commands={commands} />
      <AppearanceSheet />
      <ClientWindowSlot />
    </>
  )
}

export function Shell() {
  const [statusBar] = usePref<boolean>('shell.statusbar', true, isBool)
  // the stock sidebar is open (full list) or collapsed, and its collapsible kind picks what collapsed is: the rail of
  // group icons while shown, nothing while hidden. Every toggle the stock parts make (Ctrl B, the top-left button) shows
  // or hides it; the rail / full list switch is the button at its foot.
  const { shown, full, toggleShown } = useSidebarMode()
  return (
    <SidebarProvider
      open={shown && full}
      onOpenChange={toggleShown}
      className="h-svh min-h-0 overflow-hidden"
      // the rail is wide enough for each group's name under its icon, and grows with the text size picked
      style={{ '--header-height': '2.5rem', '--status-height': statusBar ? '1.75rem' : '0px', '--sidebar-width-icon': 'calc(var(--text-xs) * 5.5)' } as CSSProperties}
    >
      <ShellBody />
    </SidebarProvider>
  )
}

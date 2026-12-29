// Every command of the app in one list. The search (Ctrl K), the keys and the sheet of shortcuts all read it, so a
// command, its keys and its words are written once.
import { useSidebar } from '@/components/ui/sidebar'
import { session } from '@/lib/server/api'
import { isBool, useAlertMessages, useDensity, usePref } from '@/lib/prefs'
import { overlay } from '@/lib/shellState'
import { theme, useTheme } from '@/lib/theme'
import { workspace } from '@/workspace/controller'
import { activeRefresh } from '@/workspace/PageToolbar'
import { NUMBERED, type Page } from '@/workspace/pages'
import { cycleRegion } from './regions'

/** Groups of the sheet of shortcuts. */
export const KEY_GROUPS = ['Anywhere', 'Pages', 'Tables', 'Forms'] as const

export type Command = {
  id: string
  label: string
  keys?: readonly string[]
  keyGroup?: (typeof KEY_GROUPS)[number]
  run: () => void
  /** why it cannot run now */
  disabled?: string
  /** the part itself handles the keys (here they are only shown) */
  keysShownOnly?: boolean
  /** more words that the search finds it by */
  keywords?: string
}

export function useCommands(pages: readonly Page[]): Command[] {
  const { toggleSidebar, isMobile } = useSidebar()
  const { resolved } = useTheme()
  const [, setDensity] = useDensity('normal')
  const [statusBar, setStatusBar] = usePref<boolean>('shell.statusbar', true, isBool)
  const [alertMessages, setAlertMessages] = useAlertMessages()

  return [
    { id: 'search', label: 'Search pages and actions', keys: ['Ctrl K'], keyGroup: 'Anywhere', run: () => overlay.open('search') },
    { id: 'refresh', label: 'Read the page again', keys: ['F5'], keyGroup: 'Anywhere', run: () => activeRefresh()?.click(), keywords: 'refresh' },
    { id: 'sidebar', label: 'Show or hide the page list', keys: ['Ctrl B'], keyGroup: 'Anywhere', keysShownOnly: true, run: toggleSidebar, disabled: isMobile ? 'On a phone the pages are in the bottom bar' : undefined },
    { id: 'status-bar', label: statusBar ? 'Hide the status bar' : 'Show the status bar', run: () => setStatusBar(!statusBar) },
    { id: 'alert-messages', label: alertMessages ? 'Show no messages about new alerts' : 'Show messages about new alerts', run: () => setAlertMessages(!alertMessages), keywords: 'pop-up notifications quiet' },
    { id: 'appearance', label: 'Appearance', run: () => overlay.open('appearance'), keywords: 'theme light dark font text size scale zoom row size sidebar' },
    { id: 'theme', label: 'Switch between light and dark', keys: ['Ctrl Shift L'], keyGroup: 'Anywhere', run: () => theme.set(resolved === 'dark' ? 'light' : 'dark'), keywords: 'theme' },
    { id: 'rows-small', label: 'Small rows', keys: ['Ctrl −'], keyGroup: 'Tables', run: () => setDensity('compact'), keywords: 'density compact' },
    { id: 'rows-medium', label: 'Medium rows', keys: ['Ctrl 0'], keyGroup: 'Tables', run: () => setDensity('normal'), keywords: 'density' },
    { id: 'rows-large', label: 'Large rows', keys: ['Ctrl ='], keyGroup: 'Tables', run: () => setDensity('relaxed'), keywords: 'density' },
    { id: 'next-region', label: 'Next part of the window', keys: ['F6'], keyGroup: 'Anywhere', keysShownOnly: true, run: () => cycleRegion(1) },
    { id: 'previous-region', label: 'Previous part of the window', keys: ['Shift F6'], keyGroup: 'Anywhere', keysShownOnly: true, run: () => cycleRegion(-1) },
    ...pages.flatMap((page): Command[] => {
      const n = NUMBERED.indexOf(page.path) + 1
      return n ? [{ id: `page-${n}`, label: page.label, keys: [`Ctrl ${n}`, `Alt ${n}`], keyGroup: 'Pages', run: () => workspace.open(page.path) }] : []
    }),
    { id: 'shortcuts', label: 'Keyboard shortcuts', keys: ['F1', 'Ctrl /'], keyGroup: 'Anywhere', run: () => overlay.open('shortcuts') },
    { id: 'print', label: 'Print', keys: ['Ctrl P'], keyGroup: 'Anywhere', keysShownOnly: true, run: () => window.print() },
    { id: 'sign-out', label: 'Sign out', keys: ['Ctrl Q'], keyGroup: 'Anywhere', run: session.signOut },
  ]
}

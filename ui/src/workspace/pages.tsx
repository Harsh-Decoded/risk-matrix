// The list of pages: the sidebar, the phone's bottom bar, the search and the router all read it. A page is in the list
// when it can be opened, and shows only for a role that has one of its rights.
import { lazy, type ComponentType, type LazyExoticComponent } from 'react'
import { ActivityIcon, FileClockIcon, Settings2Icon, UserCogIcon, type LucideIcon } from 'lucide-react'
import { may } from '@/lib/server/api'
import type { Right, SignedInUser } from '@/lib/server/types'

/** The groups of pages, in this order. */
const GROUPS = [{ id: 'admin', label: 'Admin', icon: Settings2Icon }] as const
type GroupId = (typeof GROUPS)[number]['id']

export type Page = {
  path: string
  label: string
  group: GroupId
  icon: LucideIcon
  /** one of these rights is enough */
  rights: readonly Right[]
  /** more words that the search finds it by */
  keywords: string
  component: LazyExoticComponent<ComponentType>
}

export const PAGES: readonly Page[] = [
  {
    path: '/health',
    label: 'Health',
    group: 'admin',
    icon: ActivityIcon,
    rights: ['health.read'],
    keywords: 'programs status state system',
    component: lazy(() => import('@/pages/health/HealthPage').then((m) => ({ default: m.HealthPage }))),
  },
  {
    path: '/audit',
    label: 'Audit log',
    group: 'admin',
    icon: FileClockIcon,
    rights: ['audit.read'],
    keywords: 'history changes who',
    component: lazy(() => import('@/pages/audit/AuditPage').then((m) => ({ default: m.AuditPage }))),
  },
  {
    path: '/users',
    label: 'Users and roles',
    group: 'admin',
    icon: UserCogIcon,
    rights: ['users.manage'],
    keywords: 'accounts password unlock sign out client codes trader',
    component: lazy(() => import('@/pages/users/UsersPage').then((m) => ({ default: m.UsersPage }))),
  },
]

/** The pages that the user's role shows. */
export const pagesOf = (user: SignedInUser | null): Page[] => PAGES.filter((page) => may(user, page.rights))

export type PageGroup = (typeof GROUPS)[number] & { pages: Page[] }

/** The pages by group; a group without a page is left out. */
export const pagesByGroup = (pages: readonly Page[]): PageGroup[] =>
  GROUPS.map((g) => ({ ...g, pages: pages.filter((p) => p.group === g.id) })).filter((g) => g.pages.length > 0)

/** The pages with a key of their own: Ctrl 1 to 9 and Alt 1 to 9, by their place here. */
export const NUMBERED: readonly string[] = []

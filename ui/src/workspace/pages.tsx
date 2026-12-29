// The list of pages: the sidebar, the phone's bottom bar, the search and the router all read it. A page is in the list
// when it can be opened, and shows only for a role that has one of its rights.
import { lazy, type ComponentType, type LazyExoticComponent } from 'react'
import {
  ActivityIcon,
  ArrowLeftRightIcon,
  BanIcon,
  BriefcaseIcon,
  Building2Icon,
  CalendarDaysIcon,
  ContactRoundIcon,
  EyeIcon,
  FileClockIcon,
  FolderInputIcon,
  GaugeIcon,
  HistoryIcon,
  LandmarkIcon,
  LayersIcon,
  LayoutDashboardIcon,
  ListIcon,
  NetworkIcon,
  ScaleIcon,
  ScrollTextIcon,
  Settings2Icon,
  ShieldAlertIcon,
  SlidersHorizontalIcon,
  SplitIcon,
  TrendingDownIcon,
  UserCogIcon,
  type LucideIcon,
} from 'lucide-react'
import { may } from '@/lib/server/api'
import type { Right, SignedInUser } from '@/lib/server/types'

/** The groups of pages, in this order. */
const GROUPS = [
  { id: 'positions', label: 'Positions', icon: LayersIcon },
  { id: 'risk', label: 'Risk', icon: GaugeIcon },
  { id: 'market', label: 'Market', icon: LandmarkIcon },
  { id: 'admin', label: 'Admin', icon: Settings2Icon },
] as const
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
    path: '/overview',
    label: 'Overview',
    group: 'positions',
    icon: LayoutDashboardIcon,
    rights: ['positions.read.own'],
    keywords: 'dashboard start mtm today month segments largest losses margin used',
    component: lazy(() => import('@/pages/overview/OverviewPage').then((m) => ({ default: m.OverviewPage }))),
  },
  {
    path: '/portfolio',
    label: 'Client portfolio',
    group: 'positions',
    icon: BriefcaseIcon,
    rights: ['positions.read.own'],
    keywords: 'clients margin funds mtm underlying',
    component: lazy(() => import('@/pages/positions/PositionsPage').then((m) => ({ default: m.PortfolioPage }))),
  },
  {
    path: '/positions',
    label: 'All positions',
    group: 'positions',
    icon: ListIcon,
    rights: ['positions.read.own'],
    keywords: 'net quantity contracts scrip greeks delta mtm',
    component: lazy(() => import('@/pages/positions/PositionsPage').then((m) => ({ default: m.AllPositionsPage }))),
  },
  {
    path: '/underlyings',
    label: 'Underlying view',
    group: 'positions',
    icon: NetworkIcon,
    rights: ['positions.read.own'],
    keywords: 'symbols clients net delta value exposure greeks calls puts futures mtm',
    component: lazy(() => import('@/pages/positions/PositionsPage').then((m) => ({ default: m.UnderlyingViewPage }))),
  },
  {
    path: '/trades',
    label: 'Trades',
    group: 'positions',
    icon: ArrowLeftRightIcon,
    rights: ['positions.read.own'],
    keywords: 'order systems oms files bought sold left out opening',
    component: lazy(() => import('@/pages/trades/TradesPage').then((m) => ({ default: m.TradesPage }))),
  },
  {
    path: '/day-history',
    label: 'Day history',
    group: 'positions',
    icon: HistoryIcon,
    rights: ['positions.read.own'],
    keywords: 'past days results mtm profit loss pnl closed eod end of day positions month',
    component: lazy(() => import('@/pages/day-history/DayHistoryPage').then((m) => ({ default: m.DayHistoryPage }))),
  },
  {
    path: '/alerts',
    label: 'Alerts',
    group: 'risk',
    icon: ShieldAlertIcon,
    rights: ['positions.read.own'],
    keywords: 'violations breach warning acknowledge ban review',
    component: lazy(() => import('@/pages/alerts/AlertsPage').then((m) => ({ default: m.AlertsPage }))),
  },
  {
    path: '/risk-control',
    label: 'Risk control',
    group: 'risk',
    icon: SlidersHorizontalIcon,
    rights: ['positions.read.all'],
    keywords: 'limits funds ad hoc loss exposure margin used rules warnings',
    component: lazy(() => import('@/pages/risk/RiskControlPage').then((m) => ({ default: m.RiskControlPage }))),
  },
  {
    path: '/margins',
    label: 'Margins',
    group: 'risk',
    icon: ScaleIcon,
    rights: ['positions.read.own'],
    keywords: 'span exposure peak delivery shortfall funds concentration netting cross margin file sample steps',
    component: lazy(() => import('@/pages/margins/MarginsPage').then((m) => ({ default: m.MarginsPage }))),
  },
  {
    path: '/scenarios',
    label: 'Scenario analysis',
    group: 'risk',
    icon: TrendingDownIcon,
    rights: ['positions.read.own'],
    keywords: 'stress test shock what if crash worst case move volatility',
    component: lazy(() => import('@/pages/scenarios/ScenariosPage').then((m) => ({ default: m.ScenariosPage }))),
  },
  {
    path: '/bans',
    label: 'Ban period',
    group: 'risk',
    icon: BanIcon,
    rights: ['positions.read.own'],
    keywords: 'banned stocks penalty violation market-wide position limit open interest near',
    component: lazy(() => import('@/pages/bans/BansPage').then((m) => ({ default: m.BansPage }))),
  },
  {
    path: '/index-options',
    label: 'Index options',
    group: 'risk',
    icon: SplitIcon,
    rights: ['positions.read.own'],
    keywords: 'position limits net gross long short crore delta end of the day',
    component: lazy(() => import('@/pages/index-options/IndexOptionsPage').then((m) => ({ default: m.IndexOptionsPage }))),
  },
  {
    path: '/market-watch',
    label: 'Market watch',
    group: 'market',
    icon: EyeIcon,
    rights: ['positions.read.own'],
    keywords: 'prices ltp quotes change volatility greeks watch list',
    component: lazy(() => import('@/pages/market-watch/MarketWatchPage').then((m) => ({ default: m.MarketWatchPage }))),
  },
  {
    path: '/contracts',
    label: 'Contracts',
    group: 'market',
    icon: ScrollTextIcon,
    rights: ['positions.read.own'],
    keywords: 'instruments symbol token lot size expiry strike isin close open interest',
    component: lazy(() => import('@/pages/contracts/ContractsPage').then((m) => ({ default: m.ContractsPage }))),
  },
  {
    path: '/calendar',
    label: 'Market calendar',
    group: 'market',
    icon: CalendarDaysIcon,
    rights: ['positions.read.own'],
    keywords: 'holidays closed trading days sessions',
    component: lazy(() => import('@/pages/calendar/CalendarPage').then((m) => ({ default: m.CalendarPage }))),
  },
  {
    path: '/company-actions',
    label: 'Company actions',
    group: 'market',
    icon: Building2Icon,
    rights: ['positions.read.own'],
    keywords: 'corporate actions bonus split rights dividend ex-date strike lot changed adjusted',
    component: lazy(() => import('@/pages/company-actions/CompanyActionsPage').then((m) => ({ default: m.CompanyActionsPage }))),
  },
  {
    path: '/day-load',
    label: 'Day load',
    group: 'market',
    icon: FolderInputIcon,
    rights: ['positions.read.all'],
    keywords: 'files bod eod begin end of day missing refused contracts closing prices bhavcopy runs load now backup restore',
    component: lazy(() => import('@/pages/day-load/DayLoadPage').then((m) => ({ default: m.DayLoadPage }))),
  },
  {
    path: '/clients',
    label: 'Clients',
    group: 'admin',
    icon: ContactRoundIcon,
    rights: ['positions.read.all'],
    keywords: 'client master list pan trade ids unknown broker accounts cross margin',
    component: lazy(() => import('@/pages/clients/ClientsPage').then((m) => ({ default: m.ClientsPage }))),
  },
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
export const NUMBERED: readonly string[] = ['/portfolio', '/positions', '/alerts', '/risk-control', '/trades', '/overview', '/underlyings']

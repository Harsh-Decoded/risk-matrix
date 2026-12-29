// Two routes: sign-in and the shell. Every page lives inside the shell's page area; the URL path names the page, so
// links, toasts, bookmarks and Back / Forward open it. A signed-in user who reaches /login (Back, a bookmark) goes to
// the page in `redirect`, else to the first page of the role. Nothing shows before the server has said who is signed in.
import { createRootRoute, createRoute, createRouter, Outlet, redirect, useRouter, type ErrorComponentProps } from '@tanstack/react-router'
import { ErrorState } from '@/components/app/states'
import { AppToaster } from '@/components/app/toaster'
import { TooltipProvider } from '@/components/ui/tooltip'
import { session } from './lib/server/api'
import { safeRedirect } from './lib/redirect'
import { LoginPage } from './pages/login/LoginPage'
import { Shell } from './shell/Shell'

function NotStarted({ error }: ErrorComponentProps) {
  const router = useRouter()
  return <ErrorState className="mx-auto mt-10 max-w-lg" what="The server cannot be reached" error={error} onRetry={() => void router.invalidate()} />
}

const rootRoute = createRootRoute({
  beforeLoad: () => session.start(),
  errorComponent: NotStarted,
  component: () => (
    <AppToaster>
      <TooltipProvider delay={500}>
        <Outlet />
      </TooltipProvider>
    </AppToaster>
  ),
})

const loginRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/login',
  validateSearch: (s: Record<string, unknown>) => ({ redirect: typeof s.redirect === 'string' ? s.redirect : undefined }),
  beforeLoad: ({ search }) => {
    if (session.get()) throw redirect({ to: safeRedirect(search.redirect), replace: true })
  },
  component: LoginPage,
})

const guard = ({ location }: { location: { pathname: string; searchStr: string } }) => {
  if (!session.get()) throw redirect({ to: '/login', search: { redirect: location.pathname + location.searchStr } })
}

const homeRoute = createRoute({ getParentRoute: () => rootRoute, path: '/', beforeLoad: guard, component: Shell })
const pageRoute = createRoute({ getParentRoute: () => rootRoute, path: '$', beforeLoad: guard, component: Shell })

export const router = createRouter({
  routeTree: rootRoute.addChildren([loginRoute, homeRoute, pageRoute]),
  defaultPreload: false,
})

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router
  }
}

// The top bar, on the shell's grey ground with no line under it. Left: the brand while the sidebar is hidden (with the
// button that shows it again) and on a phone. Right: the search, the alerts, then the profile menu.
import { KeyboardIcon, LogOutIcon, PaletteIcon, SearchIcon } from 'lucide-react'
import { Avatar, AvatarFallback } from '@/components/ui/avatar'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { SidebarTrigger, useSidebar } from '@/components/ui/sidebar'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { Keys } from '@/components/app/text'
import { may, session } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { isBool, useAlertMessages, usePref, useSidebarMode } from '@/lib/prefs'
import { overlay } from '@/lib/shellState'
import { AppBrand } from '@/components/app/brand'
import { AlertBell } from './AlertBell'

const initials = (name: string) =>
  name
    .split(/[\s._-]+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]!.toUpperCase())
    .join('')

function ProfileMenu() {
  const user = useUser()
  const [statusBar, setStatusBar] = usePref<boolean>('shell.statusbar', true, isBool)
  const [alertMessages, setAlertMessages] = useAlertMessages()
  const name = user?.display_name ?? ''
  return (
    <DropdownMenu>
      <Tooltip>
        <TooltipTrigger render={<DropdownMenuTrigger render={<Button variant="ghost" size="icon-lg" aria-label={`Profile, ${name}`} />} />}>
          <Avatar size="sm">
            <AvatarFallback>{initials(name)}</AvatarFallback>
          </Avatar>
        </TooltipTrigger>
        <TooltipContent>{name}</TooltipContent>
      </Tooltip>
      <DropdownMenuContent align="end" className="w-72">
        <DropdownMenuGroup>
          <DropdownMenuLabel className="flex items-center gap-3">
            <Avatar>
              <AvatarFallback>{initials(name)}</AvatarFallback>
            </Avatar>
            <span className="flex min-w-0 flex-col gap-1">
              <span className="truncate">{name}</span>
              <Badge variant="secondary">{user?.role_name}</Badge>
            </span>
          </DropdownMenuLabel>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuItem onClick={() => overlay.open('appearance')}>
            <PaletteIcon />
            Appearance
          </DropdownMenuItem>
          <DropdownMenuCheckboxItem checked={statusBar} onCheckedChange={(v) => setStatusBar(v)}>
            Status bar
          </DropdownMenuCheckboxItem>
          <DropdownMenuCheckboxItem checked={alertMessages} onCheckedChange={(v) => setAlertMessages(v)}>
            Messages about new alerts
          </DropdownMenuCheckboxItem>
          <DropdownMenuItem onClick={() => overlay.open('shortcuts')}>
            <KeyboardIcon />
            Keyboard shortcuts
            <DropdownMenuShortcut>F1</DropdownMenuShortcut>
          </DropdownMenuItem>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuItem variant="destructive" onClick={session.signOut}>
            <LogOutIcon />
            Sign out
            <DropdownMenuShortcut>Ctrl Q</DropdownMenuShortcut>
          </DropdownMenuItem>
        </DropdownMenuGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function TopBar() {
  const { isMobile } = useSidebar()
  const { shown } = useSidebarMode()
  const user = useUser()
  return (
    <header data-region="topbar" className="flex h-(--header-height) shrink-0 items-center gap-2 bg-sidebar px-2">
      {!isMobile && !shown && (
        <Tooltip>
          <TooltipTrigger render={<SidebarTrigger aria-keyshortcuts="Control+B" />} />
          <TooltipContent>
            Show the page list <Keys keys="Ctrl B" />
          </TooltipContent>
        </Tooltip>
      )}
      {(isMobile || !shown) && <AppBrand place="bar" />}
      <div className="ml-auto flex shrink-0 items-center gap-1">
        <Tooltip>
          <TooltipTrigger render={<Button variant="ghost" size="icon-lg" aria-label="Search pages and actions" aria-keyshortcuts="Control+K" onClick={() => overlay.open('search')} />}>
            <SearchIcon />
          </TooltipTrigger>
          <TooltipContent>
            Search pages and actions <Keys keys="Ctrl K" />
          </TooltipContent>
        </Tooltip>
        {may(user, ['positions.read.own']) && <AlertBell />}
        <ProfileMenu />
      </div>
    </header>
  )
}

// One user in a sheet from the right (the whole screen on a phone). Each tab saves its own part, and the table behind
// follows. Esc closes the sheet and gives the focus back.
import { ScrollArea } from '@/components/ui/scroll-area'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { useOpener } from '@/hooks/use-opener'
import type { RoleLine, UserLine } from '@/lib/server/types'
import { ClientCodesTab } from './ClientCodesTab'
import { ProfileTab } from './ProfileTab'
import { RoleTab } from './RoleTab'
import { inCodes, seesAllClients, STATE_LABEL, userState } from './rules'
import { SecurityTab } from './SecurityTab'

export type SheetTab = 'profile' | 'role' | 'codes' | 'security'

type Props = {
  /** null: closed */
  user: UserLine | null
  roles: readonly RoleLine[]
  tab: SheetTab
  onTab: (tab: SheetTab) => void
  onClose: () => void
  /** it is the user who is signed in here */
  isSelf: boolean
}

export function UserSheet({ user, onClose, ...rest }: Props) {
  const opener = useOpener(!!user)
  return (
    <Sheet open={!!user} onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="gap-0 data-[side=right]:w-full data-[side=right]:sm:max-w-none data-[side=right]:md:w-[40rem]" finalFocus={opener}>
        {user && <UserTabs key={user.id} user={user} {...rest} />}
      </SheetContent>
    </Sheet>
  )
}

function UserTabs({ user, roles, tab, onTab, isSelf }: Omit<Props, 'user' | 'onClose'> & { user: UserLine }) {
  const needsClients = !seesAllClients(user.role, roles)
  const shown: SheetTab = tab === 'codes' && !needsClients ? 'profile' : tab
  // every panel starts with a control of its own, so the panel itself is no stop of the Tab key
  const panel = { tabIndex: -1, className: 'min-h-0' }
  return (
    <>
      <SheetHeader>
        <SheetTitle>{user.display_name}</SheetTitle>
        <SheetDescription>
          {user.username}, {user.role_name}, {needsClients ? inCodes(user.clients) : 'every client'}, {STATE_LABEL[userState(user)].toLowerCase()}.
        </SheetDescription>
      </SheetHeader>
      <Tabs value={shown} onValueChange={(v) => onTab(v as SheetTab)} className="min-h-0 flex-1 gap-3 px-3 pb-4">
        <TabsList className="mx-1 w-auto">
          <TabsTrigger value="profile">Profile</TabsTrigger>
          <TabsTrigger value="role">Role</TabsTrigger>
          {needsClients && <TabsTrigger value="codes">Client codes</TabsTrigger>}
          <TabsTrigger value="security">Security</TabsTrigger>
        </TabsList>
        {/* the padding inside leaves room for the focus ring of the boxes at the edges */}
        <TabsContent value="profile" {...panel}>
          <ScrollArea className="h-full">
            <div className="p-1">
              <ProfileTab user={user} />
            </div>
          </ScrollArea>
        </TabsContent>
        <TabsContent value="role" {...panel}>
          <ScrollArea className="h-full">
            <div className="p-1">
              <RoleTab user={user} roles={roles} isSelf={isSelf} onSaved={(needs) => needs && onTab('codes')} />
            </div>
          </ScrollArea>
        </TabsContent>
        {needsClients && (
          <TabsContent value="codes" tabIndex={-1} className="flex min-h-0 flex-col p-1">
            <ClientCodesTab user={user} />
          </TabsContent>
        )}
        <TabsContent value="security" {...panel}>
          <ScrollArea className="h-full">
            <div className="p-1">
              <SecurityTab user={user} isSelf={isSelf} />
            </div>
          </ScrollArea>
        </TabsContent>
      </Tabs>
    </>
  )
}

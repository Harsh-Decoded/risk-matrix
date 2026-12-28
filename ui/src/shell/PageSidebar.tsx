// The page list on a computer, by group. Three forms (`useSidebarMode`): a rail of the groups' icons, the full list with
// the brand and folding headings, or hidden. The button at the foot switches rail and full list; Ctrl B or the button at
// the top left of the top bar shows and hides it. On a phone the bottom bar takes its place.
// In the rail a group opens its pages beside it on a click, never on hover. Up, Down, Home, End or a letter move inside a
// list (`useRovingList`).
import { useRef, useState } from 'react'
import { ChevronDownIcon, PanelLeftCloseIcon, PanelLeftOpenIcon } from 'lucide-react'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from '@/components/ui/popover'
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuItem,
  useSidebar,
} from '@/components/ui/sidebar'
import { AppBrand } from '@/components/app/brand'
import { NavGroupButton, NavMenuButton } from '@/components/app/nav'
import { useFoldedGroups, useRailAlign, useSidebarMode } from '@/lib/prefs'
import { workspace } from '@/workspace/controller'
import { NUMBERED, pagesByGroup, type Page, type PageGroup } from '@/workspace/pages'
import { useRovingList } from '@/hooks/use-roving-list'

const shortcutOf = (path: string) => {
  const n = NUMBERED.indexOf(path)
  return n >= 0 ? `Control+${n + 1}` : undefined
}

/** One page of a list (sidebar, rail group, phone group sheet); `onOpened` closes the list it sits in. */
function PageItem({ page, active, onOpened }: { page: Page; active: boolean; onOpened?: () => void }) {
  return (
    <SidebarMenuItem>
      <NavMenuButton
        isActive={active}
        aria-current={active ? 'page' : undefined}
        aria-keyshortcuts={shortcutOf(page.path)}
        onClick={() => {
          workspace.open(page.path)
          onOpened?.()
        }}
      >
        <page.icon />
        <span>{page.label}</span>
      </NavMenuButton>
    </SidebarMenuItem>
  )
}

/** The pages of one group as a menu list with arrow keys. */
export function GroupPages({ group, active, onOpened }: { group: PageGroup; active: string; onOpened?: () => void }) {
  const ref = useRef<HTMLUListElement>(null)
  const onKey = useRovingList(ref)
  return (
    <SidebarMenu ref={ref} onKeyDownCapture={onKey} aria-label={group.label}>
      {group.pages.map((p) => (
        <PageItem key={p.path} page={p} active={active === p.path} onOpened={onOpened} />
      ))}
    </SidebarMenu>
  )
}

/** Rail: one icon per group, its pages beside the rail on click. */
function RailGroup({ group, active }: { group: PageGroup; active: string }) {
  const [open, setOpen] = useState(false)
  const here = group.pages.some((p) => p.path === active)
  return (
    <SidebarMenuItem>
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger render={<NavGroupButton icon={group.icon} label={group.label} active={here} />} />
        <PopoverContent side="right" align="start" className="w-56 gap-1 p-1">
          <PopoverTitle className="px-2 pt-1 text-xs text-muted-foreground">{group.label}</PopoverTitle>
          <GroupPages group={group} active={active} onOpened={() => setOpen(false)} />
        </PopoverContent>
      </Popover>
    </SidebarMenuItem>
  )
}

function Rail({ groups, active }: { groups: PageGroup[]; active: string }) {
  const ref = useRef<HTMLUListElement>(null)
  const onKey = useRovingList(ref)
  const [align] = useRailAlign()
  return (
    <SidebarContent>
      {/* my-auto centres the list but falls back to the top when the rail is too short for it */}
      <SidebarGroup className={align === 'center' ? 'my-auto px-0' : 'px-0'}>
        <SidebarMenu ref={ref} onKeyDownCapture={onKey} aria-label="Page groups" className="gap-3.5">
          {groups.map((g) => (
            <RailGroup key={g.id} group={g} active={active} />
          ))}
        </SidebarMenu>
      </SidebarGroup>
    </SidebarContent>
  )
}

function FullList({ groups, active }: { groups: PageGroup[]; active: string }) {
  const [folded, setFolded] = useFoldedGroups()
  return (
    <SidebarContent>
      {groups.map((g) => (
        <Collapsible
          key={g.id}
          open={!folded.includes(g.id)}
          onOpenChange={(o) => setFolded(o ? folded.filter((x) => x !== g.id) : [...folded, g.id])}
          className="group/collapsible"
        >
          <SidebarGroup className="py-1">
            <SidebarGroupLabel render={<CollapsibleTrigger />}>
              {g.label}
              <ChevronDownIcon className="ml-auto transition-transform group-data-[closed]/collapsible:-rotate-90" />
            </SidebarGroupLabel>
            <CollapsibleContent>
              <SidebarGroupContent>
                <GroupPages group={g} active={active} />
              </SidebarGroupContent>
            </CollapsibleContent>
          </SidebarGroup>
        </Collapsible>
      ))}
    </SidebarContent>
  )
}

export function PageSidebar({ pages, active }: { pages: readonly Page[]; active: string }) {
  const groups = pagesByGroup(pages)
  const { state } = useSidebar()
  const { shown, toggleFull } = useSidebarMode()
  const rail = state === 'collapsed'
  const footLabel = rail ? 'Show page names' : 'Show icons only'
  return (
    <Sidebar data-region="sidebar" variant="inset" collapsible={shown ? 'icon' : 'offcanvas'} aria-label="Pages">
      <SidebarHeader>
        <AppBrand place="sidebar" />
      </SidebarHeader>
      {rail ? <Rail groups={groups} active={active} /> : <FullList groups={groups} active={active} />}
      <SidebarFooter>
        <SidebarMenu>
          <SidebarMenuItem>
            <NavMenuButton tooltip={footLabel} onClick={toggleFull} className="group-data-[collapsible=icon]:mx-auto">
              {rail ? <PanelLeftOpenIcon /> : <PanelLeftCloseIcon />}
              <span>{footLabel}</span>
            </NavMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarFooter>
    </Sidebar>
  )
}

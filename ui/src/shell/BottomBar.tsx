// The page list on a phone: one button per group in a bar at the bottom; it opens the group's pages in a sheet. The group
// of the page on screen is marked.
import { useState } from 'react'
import { Sheet, SheetContent, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { NavGroupButton } from '@/components/app/nav'
import { pagesByGroup, type Page, type PageGroup } from '@/workspace/pages'
import { GroupPages } from './PageSidebar'

export function BottomBar({ pages, active }: { pages: readonly Page[]; active: string }) {
  const groups = pagesByGroup(pages)
  // the group's id, looked up in this render's groups so the sheet follows a change of the role's pages
  const [openId, setOpenId] = useState<PageGroup['id'] | null>(null)
  const open = groups.find((g) => g.id === openId) ?? null
  return (
    <nav data-region="bottombar" aria-label="Page groups" className="grid shrink-0 auto-cols-fr grid-flow-col gap-1 bg-sidebar px-1 pt-1 pb-[max(0.25rem,env(safe-area-inset-bottom))]">
      {groups.map((g) => {
        const here = g.pages.some((p) => p.path === active)
        return <NavGroupButton key={g.id} icon={g.icon} label={g.label} active={here} onClick={() => setOpenId(g.id)} />
      })}
      <Sheet open={open !== null} onOpenChange={(o) => !o && setOpenId(null)}>
        <SheetContent side="bottom" className="max-h-[80svh]">
          {open && (
            <>
              <SheetHeader>
                <SheetTitle>{open.label}</SheetTitle>
              </SheetHeader>
              <div className="min-h-0 overflow-y-auto px-2 pb-4">
                <GroupPages group={open} active={active} onOpened={() => setOpenId(null)} />
              </div>
            </>
          )}
        </SheetContent>
      </Sheet>
    </nav>
  )
}

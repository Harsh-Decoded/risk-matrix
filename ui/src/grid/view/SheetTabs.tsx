// The layout tabs above the grid: one tab per saved layout, one click to switch. The layouts menu beside them makes a
// copy of the open layout, opens the layout sets window, turns auto save on or off, saves or discards a waiting change,
// writes the open layout or every layout to a file, and reads layouts from a file. A tab's own menu (right-click or the
// menu key) renames, copies, exports, shares (with every user, the default for everyone), resets (asked first) or
// deletes that tab's layout, open or not; a double click renames in place (the name box takes the tab's place: Enter or
// a click elsewhere takes the name, Esc leaves it). A tab with a change that is not saved is marked (a layout shared by
// someone else, any while auto save is off, or one whose last save the server refused); the open one has Discard beside
// the tabs, and Save when it is the user's own.
import { memo, useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { CopyIcon, DownloadIcon, LayersIcon, PencilIcon, PlusIcon, RotateCcwIcon, SaveIcon, Trash2Icon, UndoIcon, UploadIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import {
  ContextMenu,
  ContextMenuCheckboxItem,
  ContextMenuContent,
  ContextMenuGroup,
  ContextMenuItem,
  ContextMenuLabel,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from '@/components/ui/context-menu'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Input } from '@/components/ui/input'
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { StatusBadge } from '@/components/app/badges'
import { ConfirmDialog } from '@/components/app/ConfirmDialog'
import { cn } from '@/lib/utils'
import { nameTaken } from '../core/layoutNames'
import type { NamedTab } from '../core/tabsPref'
import type { Sheets } from '../useSheets'
import { MENU_TITLE, NAME_BOX, SHARED_WORD, TOOL_ROW, UNSAVED_DOT } from './look'
import { ResetLayoutConfirm } from './ResetLayoutConfirm'

const valueOf = (id: number | null) => (id === null ? 'built-in' : String(id))

/** Shift F10 or the menu key on a tab opens its menu (the same menu a right-click opens). */
function openTabMenu(e: KeyboardEvent<HTMLElement>) {
  if (!(e.shiftKey && e.key === 'F10') && e.key !== 'ContextMenu') return
  e.preventDefault()
  const r = e.currentTarget.getBoundingClientRect()
  e.currentTarget.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + 8, clientY: r.bottom, button: 2 }))
}

/** Memoised: the tabs redraw when a layout changes, not on a live tick. */
export const SheetTabs = memo(function SheetTabs({
  sheets,
  onExport,
  onImport,
  onSets,
  canPublish,
}: {
  sheets: Sheets
  /** one layout to a file (`id`: that tab's, else the open one's), or every layout */
  onExport: (all: boolean, id?: number | null) => void
  onImport: (text: string) => void
  /** opens the layout sets window */
  onSets: () => void
  /** the user may share layouts with every user and make one the default for everyone */
  canPublish: boolean
}) {
  // the tab being renamed (id null: the built-in one, which its name makes a layout of the user's)
  const [editing, setEditing] = useState<NamedTab | null>(null)
  const [draft, setDraft] = useState('')
  // the built-in tab became a layout of the user's (its auto save ran) while its name was typed: the name is that layout's
  // (the active layout set may keep the built-in tab listed: the name still goes to the layout its first save made)
  const renamed = editing?.id === null ? sheets.tabNamed(editing) : undefined
  if (editing && typeof renamed === 'number') setEditing(sheets.namedTab(renamed))
  const row = useRef<HTMLDivElement>(null)
  /** A layout's tab, or the open one when that is gone. */
  const tabOf = (value: string | null) => {
    const tab = (which: string) => row.current?.querySelector<HTMLElement>(`[role=tab]${which}`)
    return tab(`[data-tab="${value}"]`) ?? tab('[aria-selected=true]') ?? null
  }
  // the tab (or its name box) that has the focus, '' for another part of the row. When that goes away with the focus in
  // it (the name box closed, Save or Discard done, the built-in tab became a layout, the layout deleted) its tab, else
  // the open one, takes the focus: without this the keyboard would start again at the top of the page
  const held = useRef<string | null>(null)
  useEffect(() => {
    const lost = () => held.current !== null && document.activeElement === document.body
    if (!lost()) return
    // once this draw has settled: a tab that takes the focus before it knows its place in the row leaves the row with
    // no Tab stop
    const t = setTimeout(() => {
      if (lost()) tabOf(held.current)?.focus()
    })
    return () => clearTimeout(t)
  })
  const [deleting, setDeleting] = useState<number | null>(null)
  // the layout last asked about, kept while the question closes
  const asked = useRef<string | null>(null)
  const askDelete = (id: number) => {
    asked.current = valueOf(id)
    setDeleting(id)
  }
  // the tab asked about going back to the built-in layout (its name stays while the question closes)
  const [resetting, setResetting] = useState<{ id: number | null; name?: string; open: boolean }>({ id: null, open: false })
  const askReset = (id: number | null, name: string) => {
    asked.current = valueOf(id)
    setResetting({ id, name: id === null ? undefined : name, open: true })
  }
  const file = useRef<HTMLInputElement>(null)
  const startRename = (id: number | null, name: string) => {
    setEditing(sheets.namedTab(id))
    setDraft(id === null ? '' : name)
  }
  const closeBox = () => setEditing(null)
  /** Takes the typed name (none typed: the old one stays); false when it is refused. */
  const commit = () => !editing || !draft.trim() || sheets.rename(editing.id, draft)
  const deletingName = sheets.tabs.find((t) => t.id === deleting)?.name
  // a change waiting for Save: auto save is off or its save was refused (a shared layout's changes are never saved into it)
  const waiting = sheets.waiting
  // a change of the open tab that is not saved: waiting, or on a layout someone else shared (Discard, never Save)
  const changed = sheets.marked(sheets.active)
  return (
    <div
      ref={row}
      className={cn(TOOL_ROW, 'flex min-w-0 items-center gap-1 px-1.5 pt-1')}
      // the menus and the dialog are children of the row too, though drawn elsewhere: only the row's own parts count
      onFocus={(e) => {
        if (row.current?.contains(e.target)) held.current = e.target.closest<HTMLElement>('[data-tab]')?.dataset.tab ?? ''
      }}
      onBlur={() => {
        held.current = null
      }}
    >
      {/* many tabs scroll sideways; the room under them holds the picked tab's underline, which sits on the row's rule */}
      <div className="min-w-0 overflow-x-auto overflow-y-hidden pb-0.5">
      <Tabs value={valueOf(sheets.active)} onValueChange={(v) => sheets.select(v === 'built-in' ? null : Number(v))}>
        <TabsList variant="line" aria-label="Layouts of this grid">
          {/* the tab being named stays in the row, hidden, and so does its menu: the row keeps its places, and the menu
              closes by itself, leaving the focus in the box (a menu taken away while it closes hands the focus back to
              what had it before, and a box that loses the focus closes) */}
          {sheets.tabs.flatMap((t) => {
            const naming = editing !== null && t.id === editing.id
            return [
              naming && (
                <Input
                  key="name"
                  data-tab={valueOf(t.id)}
                  autoFocus
                  placeholder="Name"
                  onFocus={(e) => e.currentTarget.select()}
                  value={draft}
                  maxLength={80}
                  aria-label="Layout name"
                  aria-invalid={nameTaken(sheets.tabs, t.id, draft) || undefined}
                  className={NAME_BOX}
                  onChange={(e) => setDraft(e.target.value)}
                  onBlur={() => {
                    commit()
                    closeBox()
                  }}
                  onKeyDown={(e) => {
                    e.stopPropagation()
                    if (e.key === 'Escape') closeBox()
                    if (e.key !== 'Enter') return
                    // the tab takes the focus as the box closes: this Enter must not press it too
                    e.preventDefault()
                    if (commit()) closeBox()
                  }}
                />
              ),
              <ContextMenu key={valueOf(t.id)}>
                <ContextMenuTrigger
                  render={
                    <TabsTrigger value={valueOf(t.id)} data-tab={valueOf(t.id)} hidden={naming} onKeyDown={openTabMenu} onDoubleClick={() => t.own && startRename(t.id, t.name)} title={t.id === null ? 'The built-in layout: your first change, or a name (double-click), makes it a layout of your own' : t.own ? `${t.name} (double-click to rename)` : `${t.name}, shared with you`} />
                  }
                >
                  {t.name}
                  {!t.own && <span className={SHARED_WORD}>shared</span>}
                  {sheets.marked(t.id) && (
                    <>
                      <span aria-hidden className={UNSAVED_DOT} />
                      <span className="sr-only">, changed, not saved</span>
                    </>
                  )}
                </ContextMenuTrigger>
                <ContextMenuContent className="w-60">
                  <ContextMenuGroup>
                    <ContextMenuLabel className={MENU_TITLE}>{t.name}</ContextMenuLabel>
                  </ContextMenuGroup>
                  <ContextMenuSeparator />
                  {t.id === sheets.active && changed && (
                    <>
                      <ContextMenuGroup>
                        {waiting && (
                          <ContextMenuItem onClick={sheets.save}>
                            <SaveIcon />
                            Save changes
                          </ContextMenuItem>
                        )}
                        <ContextMenuItem onClick={sheets.discard}>
                          <UndoIcon />
                          Discard changes
                        </ContextMenuItem>
                      </ContextMenuGroup>
                      <ContextMenuSeparator />
                    </>
                  )}
                  <ContextMenuGroup>
                    {t.own && (
                      <ContextMenuItem onClick={() => startRename(t.id, t.name)}>
                        <PencilIcon />
                        {t.id === null ? 'Save with a name' : 'Rename'}
                      </ContextMenuItem>
                    )}
                    {/* each acts on this tab, open or not (a right-click or the menu key does not open it) */}
                    <ContextMenuItem onClick={() => sheets.duplicate(t.id)}>
                      <CopyIcon />
                      {t.own ? 'Copy as a new layout' : 'Save as my copy'}
                    </ContextMenuItem>
                    <ContextMenuItem onClick={() => onExport(false, t.id)}>
                      <DownloadIcon />
                      Export to a file
                    </ContextMenuItem>
                    {t.own && (
                      <ContextMenuItem onClick={() => askReset(t.id, t.name)}>
                        <RotateCcwIcon />
                        Back to the built-in layout
                      </ContextMenuItem>
                    )}
                  </ContextMenuGroup>
                  {t.own && t.id !== null && canPublish && (
                    <>
                      <ContextMenuSeparator />
                      <ContextMenuGroup>
                        <ContextMenuLabel>Sharing</ContextMenuLabel>
                        <ContextMenuCheckboxItem checked={t.shared} onCheckedChange={(on) => t.id !== null && sheets.setSharing(t.id, on, on && t.globalDefault)}>
                          Shared with every user
                        </ContextMenuCheckboxItem>
                        <ContextMenuCheckboxItem checked={t.globalDefault} onCheckedChange={(on) => t.id !== null && sheets.setSharing(t.id, t.shared, on)}>
                          Default for everyone
                        </ContextMenuCheckboxItem>
                      </ContextMenuGroup>
                    </>
                  )}
                  {t.own && t.id !== null && (
                    <>
                      <ContextMenuSeparator />
                      <ContextMenuGroup>
                        <ContextMenuItem variant="destructive" onClick={() => t.id !== null && askDelete(t.id)}>
                          <Trash2Icon />
                          Delete layout
                        </ContextMenuItem>
                      </ContextMenuGroup>
                    </>
                  )}
                </ContextMenuContent>
              </ContextMenu>,
            ]
          })}
        </TabsList>
      </Tabs>
      </div>
      {changed && (
        <span className="mb-0.5 flex shrink-0 items-center gap-1">
          <StatusBadge tone="warning">Layout changed</StatusBadge>
          {waiting && (
            <Button variant="outline" size="xs" onClick={sheets.save}>
              Save
            </Button>
          )}
          <Button variant="ghost" size="xs" onClick={sheets.discard}>
            Discard
          </Button>
        </span>
      )}
      <DropdownMenu>
        {/* the same room below as the tabs have, so the button sits on the tabs' middle */}
        <DropdownMenuTrigger render={<Button variant="ghost" size="icon-xs" className="mb-0.5" aria-label="Layouts" title="Layouts: new, sets, export, import" />}>
          <PlusIcon />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="w-64">
          <DropdownMenuGroup>
            <DropdownMenuItem onClick={() => void sheets.duplicate()}>
              <CopyIcon />
              New layout, a copy of this one
            </DropdownMenuItem>
            <DropdownMenuItem onClick={onSets}>
              <LayersIcon />
              Layout sets…
            </DropdownMenuItem>
          </DropdownMenuGroup>
          <DropdownMenuSeparator />
          <DropdownMenuGroup>
            <DropdownMenuCheckboxItem checked={sheets.autoSave} onCheckedChange={(on) => sheets.setAutoSave(on)}>
              Auto save changes
            </DropdownMenuCheckboxItem>
            {changed && (
              <>
                {waiting && (
                  <DropdownMenuItem onClick={sheets.save}>
                    <SaveIcon />
                    Save changes
                  </DropdownMenuItem>
                )}
                <DropdownMenuItem onClick={sheets.discard}>
                  <UndoIcon />
                  Discard changes
                </DropdownMenuItem>
              </>
            )}
          </DropdownMenuGroup>
          <DropdownMenuSeparator />
          <DropdownMenuGroup>
            <DropdownMenuItem onClick={() => onExport(false)}>
              <DownloadIcon />
              Export this layout to a file
            </DropdownMenuItem>
            <DropdownMenuItem onClick={() => onExport(true)}>
              <DownloadIcon />
              Export every layout to a file
            </DropdownMenuItem>
            <DropdownMenuItem onClick={() => file.current?.click()}>
              <UploadIcon />
              Import layouts from a file…
            </DropdownMenuItem>
          </DropdownMenuGroup>
        </DropdownMenuContent>
      </DropdownMenu>
      <input
        ref={file}
        type="file"
        hidden
        accept=".json,application/json"
        onChange={(e) => {
          const f = e.target.files?.[0]
          e.target.value = ''
          if (f) void f.text().then(onImport)
        }}
      />
      <ConfirmDialog
        open={deleting !== null}
        onOpenChange={(o) => !o && setDeleting(null)}
        finalFocus={() => tabOf(asked.current) ?? true}
        title={`Delete the layout ${deletingName ?? ''}?`}
        action="Delete layout"
        destructive
        onConfirm={() => {
          if (deleting !== null) sheets.remove(deleting)
          setDeleting(null)
        }}
      >
        The layout is removed for you and for anyone it is shared with. Your other layouts and the built-in layout stay.
      </ConfirmDialog>
      <ResetLayoutConfirm
        open={resetting.open}
        onOpenChange={(o) => setResetting((r) => ({ ...r, open: o }))}
        name={resetting.name}
        finalFocus={() => tabOf(asked.current) ?? true}
        onConfirm={() => {
          // the tab opens, so the user sees what it went back to
          sheets.select(resetting.id)
          sheets.reset(resetting.id)
        }}
      />
    </div>
  )
})

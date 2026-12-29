// The grid's look on a phone: what differs from the wide grid (view/look.ts), theme colours only.
import { TOOL_ROW } from '../look'

/** px per sub-table level: just enough to see the step, the width is for figures */
export const PHONE_INDENT = 8

/** the scroller: no text selection or callout under a held finger, no double-tap zoom, no pull on the page behind it */
export const PHONE_SCROLLER = 'touch-manipulation overscroll-contain select-none [-webkit-touch-callout:none]'
/** the filter chips: one line, swiped sideways */
export const CHIPS_LINE = 'overflow-x-auto overscroll-x-contain *:shrink-0 *:flex-nowrap'
/** words in a cell: two lines as even as they go, then an ellipsis; text the page itself would cut wraps with them, but a
 *  badge is one line high */
export const WRAPPED =
  'line-clamp-2 leading-tight text-balance break-words whitespace-normal **:whitespace-normal [&_.truncate]:inline [&_[data-slot=badge]]:whitespace-nowrap'
/** the columns joined into a cell, after its own words: grey, as the wide grid draws them (JOINED_PART) */
export const JOINED_WORDS = 'text-muted-foreground'
/** a cell whose page puts a small button in it (a pencil shown on hover): no finger finds it there, the line's sheet has it */
export const PHONE_CELL = 'pointer-coarse:[&_button]:pointer-events-none'
/** the same cell in the line's sheet: the button shows */
export const DETAIL_VALUE = 'min-w-0 text-right break-words [&_button]:opacity-100'
/** the line's sheet: every column as a caption and its value, one per line */
export const DETAIL_LIST = 'grid grid-cols-[auto_1fr] gap-x-4 text-sm'
export const DETAIL_LINE = 'col-span-2 grid grid-cols-subgrid items-baseline border-b py-1.5 last:border-b-0'
export const DETAIL_CAPTION = 'text-muted-foreground'
/** why the line is marked, over its columns in the mark's colour */
export const MARK_REASON = 'text-xs'

/** the one bar over the grid, in place of the layout tabs and the toolbar */
export const PHONE_BAR = `flex items-center gap-1 ${TOOL_ROW} px-1.5 py-1`
/** the open layout's name in it */
export const BAR_LAYOUT = 'truncate text-sm'

/** a caption: the whole cell is the button, its words on two lines */
export const PHONE_CAPTION = 'flex h-full w-full min-w-0 items-center gap-0.5 text-left outline-none focus-visible:outline-offset-[-2px]'
/** the funnel of a column that filters, left of the resize edge: dim, the primary colour while the column filters */
export const PHONE_FUNNEL = 'absolute top-0 right-3 flex h-full w-3.5 items-center justify-center outline-none'
export const PHONE_FUNNEL_IDLE = 'text-muted-foreground/60'
export const PHONE_FUNNEL_ON = 'text-primary'
/** the caption's right edge, as wide as a finger needs: dragged sideways it sets the column's width (no scroll under it) */
export const PHONE_RESIZE_EDGE = 'absolute top-0 right-0 z-[2] flex h-full w-3 touch-none items-center justify-center after:h-1/2 after:w-px after:bg-border active:bg-primary/30'

/** the cell that names a line (its table's first): one button as big as the cell */
export const NAME_BUTTON = 'flex h-full w-full min-w-0 items-center gap-1 text-left outline-none'
/** a line's name with what stands under it: the two lines close together */
export const NAME_LINES = 'min-w-0 leading-tight'
/** what stands under a line's name: one line, cut where the column ends */
export const NAME_MORE = 'block truncate text-muted-foreground'

/** the sub-table whose rows scroll by, named where the grid's own captions stood */
export const STUCK_TITLE = 'sticky left-0 flex items-center border-b border-border/70 bg-[color-mix(in_oklab,var(--foreground)_6%,var(--card))] pl-2 text-xs'
/** the groups above it, grey and cut first, then the step to its own name */
export const STUCK_BEFORE = 'min-w-0 truncate text-muted-foreground'
export const STUCK_STEP = 'shrink-0 whitespace-pre text-muted-foreground'
/** its own name: whole, unless it would take most of the line */
export const STUCK_NAME = 'max-w-[70%] shrink-0 truncate font-medium'
/** what else it is called: the room that is left */
export const STUCK_MORE = 'ml-2 min-w-0 flex-1 basis-0 truncate text-muted-foreground'
export const STUCK_CLOSE = 'ml-auto flex h-full w-12 shrink-0 items-center justify-center text-muted-foreground outline-none focus-visible:outline-offset-[-2px]'

/** a long list inside a sheet: it scrolls by itself under the search */
export const SHEET_LIST = 'h-[50svh] overflow-x-hidden overflow-y-auto'
export const SHEET_LINE = 'absolute inset-x-0 flex items-center border-b border-border/70'
export const SHEET_LINE_BUTTON = 'flex h-full min-w-0 flex-1 items-center gap-2.5 rounded-sm px-1 text-left text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset'
/** the note in its place when nothing in the list matches the search */
export const SHEET_NOTE = 'p-2 text-xs'

/** a sheet: never taller than most of the screen; it takes the focus itself (so no box opens the keyboard), with no outline */
export const SHEET = 'max-h-[85svh] outline-none'
/** the tick on the open layout in the layouts sheet */
export const OPEN_MARK = 'size-4 text-primary'
/** the arrow at the end of a tool's line: it leads on to a sheet of its own */
export const TOOL_ARROW = 'size-4 text-muted-foreground'

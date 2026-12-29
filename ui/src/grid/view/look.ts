// The grid's look: every class string in one place, theme colours only (each a stock variable mixed onto the card),
// so a new theme restyles the grid with nothing to change here. Text follows the Appearance size (text-xs) in cells,
// headers, totals and the status bar alike. The primary colour is kept for the cursor, the selection and lit captions:
// sub-tables' titles, headers and rails are neutral, so nothing else competes with the cursor for the eye.
import type { RowMark } from '../core/rowMark'
import type { Tone } from '../core/styles'

/** px per sub-table level: a band starts this far right of the table that opened it */
export const INDENT = 20
/** px drawn beyond each side of the window sideways (columns ready before they scroll in) */
export const COLUMN_MARGIN = 80
/** The one scroller of the grid's lines: no outline of its own while it has the focus, the cursor shows where keys act. */
export const SCROLLER = 'relative min-h-0 overflow-auto outline-none'

/**
 * A cell: one line, always in the middle of the cell's height (align-content centres it whatever line height the text
 * size brings), clipped with an ellipsis, a soft rule right and below.
 */
export const CELL = 'relative content-center truncate border-r border-b border-border/70 px-1.5 text-xs'
/** A figure: mono, right-aligned, tabular. */
export const FIGURE = 'text-right font-mono tabular-nums'
/** Every cell paints an opaque ground, so a pinned cell hides the columns scrolling under it. */
export const GROUND = 'bg-card'
export const PINNED = 'sticky z-[1]'
/**
 * The last pinned column's right edge, on every one of its cells (header and totals too): a heavier rule where the
 * scrolling columns pass under. Only the last pinned column has it, however many are pinned.
 */
export const PIN_EDGE = 'border-r-2 border-r-border'
/** Bold, where a column's format or a style rule asks for it (the Format window's sample too). */
export const BOLD = 'font-semibold'

/** A dot in a tone: a choice of colour shows the colour itself, whatever the theme makes of it. */
export const TONE_DOT_CLASS: Record<Tone, string> = {
  gain: 'bg-success',
  loss: 'bg-destructive',
  warn: 'bg-warning',
  info: 'bg-info',
  accent: 'bg-primary',
  muted: 'bg-muted-foreground',
}
/** Text in a tone (literal class names, so the style sheet holds them). */
export const TONE_TEXT_CLASS: Record<Tone, string> = {
  gain: 'text-success',
  loss: 'text-destructive',
  warn: 'text-warning',
  info: 'text-info',
  accent: 'text-primary',
  muted: 'text-muted-foreground',
}
/** A ground in a tone, opaque (mixed onto the card), so a pinned cell stays solid. */
export const TONE_GROUND_CLASS: Record<Tone, string> = {
  gain: 'bg-[color-mix(in_oklab,var(--success)_16%,var(--card))]',
  loss: 'bg-[color-mix(in_oklab,var(--destructive)_16%,var(--card))]',
  warn: 'bg-[color-mix(in_oklab,var(--warning)_18%,var(--card))]',
  info: 'bg-[color-mix(in_oklab,var(--info)_16%,var(--card))]',
  accent: 'bg-[color-mix(in_oklab,var(--primary)_16%,var(--card))]',
  muted: 'bg-[color-mix(in_oklab,var(--muted)_80%,var(--card))]',
}
/** The text class of a value's tone (core `toneOf`): none when the value takes no tone. */
export const toneTextClass = (t: Tone | undefined): string => (t ? TONE_TEXT_CLASS[t] : '')

/** Header cells: their own ground and heavier text, so they never read as data; the same soft rules as every cell. */
export const HEAD_CELL = 'relative content-center overflow-hidden border-r border-b border-border/70 bg-muted px-1.5 text-xs font-semibold text-foreground select-none'
/** The caption's button, the cell's room beside its tools; its focus ring drawn inside it, where the cell cannot clip it. */
export const HEAD_BUTTON = 'flex h-full w-full min-w-0 items-center gap-1 outline-none focus-visible:outline-offset-[-2px]'
/** A caption's size: a little smaller than the cells' text. */
export const CAPTION_TEXT = 'text-[0.9em]'
/** A caption: one line (its column is as wide as the caption; an ellipsis only while a width is dragged narrower). */
export const CAPTION = `min-w-0 truncate ${CAPTION_TEXT}`
/** The arrow after the caption of the column that sorts. */
export const SORT_ARROW = 'shrink-0 text-[0.7em] text-primary'
export const SORT_GLYPH = { asc: '▲', desc: '▼' } as const
/** A caption's tool in use: the funnel of a column that filters, the menu button while its menu is open. */
export const HEAD_TOOL_LIT = 'text-primary'
/** A caption's funnel: dim until its column filters; its focus ring inside it. */
export const FUNNEL = 'flex h-full items-center focus-visible:outline-offset-[-2px]'
export const FUNNEL_IDLE = 'text-muted-foreground/60 hover:text-foreground'
/** A caption's menu button at its right edge: grey until its menu opens; its focus ring inside it. */
export const MENU_BUTTON = 'absolute top-0 right-0.5 flex h-full items-center text-muted-foreground hover:text-foreground focus-visible:outline-offset-[-2px]'
/** The caption a dragged column is held over: a bar in the primary colour at its left edge. */
export const DROP_TARGET = 'shadow-[inset_3px_0_0_var(--primary)]'
/** A caption's right edge, dragged to resize its column (lit under the pointer); a double click fits the column. */
export const RESIZE_EDGE = 'absolute top-0 right-0 z-[2] h-full w-1.5 cursor-col-resize hover:bg-primary/40'

/** A band's title line: the sub-table's name and its tools, on the header's neutral ground. */
export const BAND_TITLE = 'flex h-full items-center gap-2 border-b border-border/70 bg-[color-mix(in_oklab,var(--foreground)_6%,var(--card))] px-2 text-xs font-medium'
/** The rail colour: the line on a band's left edge, and the rails of the bands around a nested one (the normal rule). */
export const RAIL_COLOUR = 'var(--border)'
/** px of a rail: the width of every other rule */
export const RAIL_PX = 1
/** A band's rail on its lines' left edge. */
export const BAND_RAIL = 'border-l border-l-border'
/** px of space above a boxed sub-table and below it */
export const BOX_GAP = 6
/** A boxed sub-table's frame on each of its lines: a rule at the left and the right. */
export const BOX_FRAME = 'border-x border-border'
/** A boxed sub-table's title: its own toolbar line, the box's rounded top. */
export const BOX_TITLE = 'flex items-center gap-2 rounded-t-md border-t border-border bg-[color-mix(in_oklab,var(--foreground)_6%,var(--card))] px-2 text-xs font-medium'
/**
 * A boxed sub-table's totals: the box's rounded bottom. Clipped, not hidden: a hidden overflow makes the line a scroller
 * of its own, and its pinned cells would stick to it instead of to the grid.
 */
export const BOX_FOOT = 'overflow-clip rounded-b-md border-b border-border'
/** A sub-table's own tool button (columns, export) in its title line. */
export const TITLE_TOOL = 'flex items-center text-muted-foreground hover:text-foreground'
/** The ground left of a band (its indent), so the band reads as inside its row. */
export const BAND_SPACE = 'bg-[color-mix(in_oklab,var(--foreground)_3%,var(--card))]'
/** The title and header of the sub-table whose rows scroll by, stuck at the top: a shadow parts them from the lines under. */
export const STUCK_BAND = 'absolute left-0 overflow-clip shadow-sm'

/** Totals: a band's totals line and the grid's footer, heavier, on the header's ground, with every cell's soft rules. */
export const FOOT_CELL = 'relative content-center truncate border-r border-t border-border/70 bg-muted px-1.5 text-xs font-semibold'

/** The kind a totals cell shows before its figure when it is not the sum (Min, Max, Avg, Count). */
export const TOTALS_WORD = 'mr-1 font-sans font-normal text-muted-foreground'

/** The joined columns inside a host's cell (client code, then the name in grey). */
export const JOINED = 'flex min-w-0 items-baseline gap-2'
export const JOINED_PART = 'min-w-0 truncate font-normal text-muted-foreground'

/** The status bar under the rows. */
export const STATUS = 'flex min-h-7 flex-wrap items-center gap-x-4 gap-y-0.5 border-t px-2 py-1 text-xs text-muted-foreground'
export const STATUS_FIGURE = 'font-mono text-foreground tabular-nums'
/** The same bar naming the line picked on a phone: one line, its button at the right. */
export const STATUS_PHONE = 'flex-nowrap py-0.5 pr-1 text-foreground'

/** The triangle of a line that opens a table: pointing right while closed, down while open. */
export const TRIANGLE = 'size-2.5 shrink-0 fill-current text-muted-foreground transition-transform'
export const TRIANGLE_OPEN = 'rotate-90'
/** The "!" of a marked row before its name, in the mark's colour. */
export const MARK_BANG = 'shrink-0 font-bold'
/** The dot of what is in use (a tool, a filtered column): small, round, in the primary colour; its anchor places it. */
export const USE_DOT = 'size-1.5 rounded-full bg-primary'
/** On a tool that is in use (levels applied, a filter on): at the button's top right corner. */
export const IN_USE_DOT = `absolute top-0.5 right-0.5 ${USE_DOT}`
/** On the funnel of a column that filters: just off the icon's corner. */
export const FUNNEL_DOT = `absolute -top-0.5 -right-0.5 ${USE_DOT}`

/** A menu's first line, naming what it acts on (a column, a line, a layout): at full strength, unlike the labels under it. */
export const MENU_TITLE = 'truncate text-foreground'
/** A layout's name box in the tab row: as tall as a tab; its text at full strength (the row greys the closed tabs'). */
export const NAME_BOX = 'h-6 w-40 text-foreground'
/** The word after the name of a layout someone else shared: grey, the name leads. */
export const SHARED_WORD = 'text-muted-foreground'
/** The dot after a layout's name while it has a change that is not saved (its tab, a phone's bar). */
export const UNSAVED_DOT = 'size-1.5 rounded-full bg-warning'

/** A condition line: its operator, then its operand boxes. */
export const COND_LINE = 'flex items-center gap-1'
export const COND_OP = 'w-40 shrink-0'
export const COND_OPERANDS = 'flex min-w-0 flex-1 items-center gap-0.5'
export const COND_BOX = 'min-w-0 flex-1'
/** An operator that needs no operand ("is blank"): its words where the boxes would be. */
export const COND_NO_OPERAND = 'flex-1 truncate text-xs'

/** A row of tools over the grid (the layout tabs, the toolbar, the filter chips, a phone's bar): a rule under it. */
export const TOOL_ROW = 'border-b'
/** The filter chips under the toolbar: a row of the tables that filter, each its chips, then one Clear filters. */
export const CHIP_ROW = `flex items-center gap-x-3 ${TOOL_ROW} px-1.5 py-1`
/** on a wide screen the tables' chips wrap onto more lines (a phone's scroll sideways on one) */
export const CHIP_ROW_WRAP = 'flex-wrap'
export const CHIP_GROUP = 'flex flex-wrap items-center gap-1'
/** A chip: room for its remove button at the right; its words cut short past 18 rem. */
export const CHIP = 'pr-0.5'
export const CHIP_LABEL = 'max-w-72 truncate'

/** A column's value list in its filter: a framed box that scrolls, its focus ring on the box (the keys move its active line). */
export const VALUE_BOX = 'relative overflow-auto rounded-md border outline-none focus-visible:ring-2 focus-visible:ring-ring'
/** A value's line: its tick, its words, how many rows hold it; the line the keys are on has the accent ground. */
export const VALUE_LINE = 'absolute right-0 left-0 flex cursor-default items-center gap-2 rounded-sm px-2 text-xs'
export const VALUE_LINE_ACTIVE = 'bg-accent'
export const VALUE_COUNT = 'shrink-0 font-mono text-muted-foreground tabular-nums'
/** Select all above the list: its tick in line with the lines' ticks. */
export const VALUE_ALL = 'px-2'

/** A tone's swatch before its word, in a pick of colours (the Format window). */
export const TONE_SWATCH = 'size-2.5 shrink-0 rounded-full'
/** A figure in the Format window's sample line: the cells' figure face. */
export const SAMPLE_FIGURE = 'font-mono tabular-nums'
/** A formula's expression, in the list and in its box: monospaced, so it reads as typed. */
export const EXPRESSION = 'font-mono'
/** What this grid could not take from a layout in a file, under the layout's name: in the warning colour. */
export const IMPORT_NOTE = 'text-warning'

/** The colour of a marked row's "!" and its reason. */
export const MARK_TEXT: Record<RowMark['tone'], string> = { breach: 'text-destructive', warn: 'text-warning', muted: 'text-muted-foreground' }
/** A marked row's ground, opaque like every ground. */
export const MARK_GROUND: Record<RowMark['tone'], string> = {
  breach: 'bg-[color-mix(in_oklab,var(--destructive)_10%,var(--card))]',
  warn: 'bg-[color-mix(in_oklab,var(--warning)_10%,var(--card))]',
  muted: 'bg-[color-mix(in_oklab,var(--muted)_60%,var(--card))] text-muted-foreground',
}

/** A filter line's own value list (its popover). */
export const VALUE_LIST = 'w-96'
export const VALUE_LIST_ITEMS = 'max-h-64'
export const VALUE_COLUMNS = '**:[[cmdk-group-items]]:grid **:[[cmdk-group-items]]:grid-cols-2'

/**
 * The Columns window: two lists, a column is a line dragged by its name; the current one (clicked or moved to) tinted
 * with an accent bar at its left, a picked-up one tinted and ringed.
 */
export const COLUMN_LIST = 'h-80 overflow-auto'
export const COLUMN_ITEM =
  'flex h-7 cursor-grab items-center gap-1 rounded-sm px-1.5 outline-none select-none hover:bg-accent aria-selected:bg-primary/10 aria-selected:shadow-[inset_2px_0_0_var(--primary)] focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset'
export const COLUMN_ITEM_PICKED = 'bg-primary/15 text-primary ring-1 ring-primary/60 ring-inset'
export const COLUMN_ITEM_DRAGGED = 'opacity-50'
/** The "fx" of a formula column. */
export const FORMULA_MARK = 'font-mono text-info'
/** A join or pin button's icon: primary while on. */
export const toggleIcon = (on: boolean) => (on ? 'text-primary' : 'text-muted-foreground')

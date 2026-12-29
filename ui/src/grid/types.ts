// The shared grid's public props (DataGrid.tsx). One grid for every page: `gridId` + `schema` (GridColumn[],
// grid/core/gridColumn.ts) with its layout in the user's layout set.
import type { ReactNode } from 'react'
import type { Density } from '@/lib/prefs'
import type { GridColumn } from './core/gridColumn'
import type { SheetBody } from './core/sheet'
import type { RowMark } from './core/rowMark'

/** A page action in the row's right-click menu. */
export type RowAction = { label: string; icon?: React.ComponentType<{ className?: string }>; onSelect: () => void; destructive?: boolean }

/** A row under the totals row: its label and a figure per column id (missing = blank), worked out from the filtered rows. */
export type FooterRow<T> = { id: string; label: string; values: (rows: readonly T[]) => Record<string, number | null> }

export type DataGridProps<T> = {
  data: T[]
  /** keys the saved layouts, filters and tabs (use [a-z0-9_.-], e.g. "positions.rows") */
  gridId: string
  schema: GridColumn<T>[]
  /** what the rows are called ("Clients"), for the count in the status bar, the rows' table and screen readers */
  label?: string
  /** the grid's name where several grids are listed (the layout sets window, its files); its label when absent */
  title?: string
  /**
   * a data row's lasting key, one per row: live changes, the cursor and the open lines follow it while rows move (rows that
   * share a key are all kept and sorted, but these follow only one of them)
   */
  rowKey?: (row: T) => string
  /** Enter on the row or a double click */
  onRowClick?: (row: T) => void
  /**
   * whole-row tint and its reason: a client in breach gets the loss tint and a ! marker that says why; a group that is one
   * entity has the mark that all its rows have
   */
  rowTone?: (row: T) => RowMark | undefined
  /** the kinds of marks `rowTone` sets, each with an on / off switch in Settings (one choice per user, every grid) */
  rowMarkKinds?: readonly { id: string; label: string }[]
  /** density this grid opens with until the user picks one (grids of figures: compact; settings: normal) */
  defaultDensity?: Density
  empty?: string
  /** what the server refused (shown as an error state instead of the empty message) */
  error?: string
  /** skeleton rows instead of the empty state while no data has come; also when it failed, because nobody knows what is there */
  loading?: boolean
  /** page actions in the row's right-click menu */
  rowMenu?: (row: T) => RowAction[]
  /** Σ totals of numeric columns in a footer row (default on) */
  footer?: boolean
  /** more footer rows under the totals row, stacked and sticky (keep the array stable) */
  footerRows?: FooterRow<T>[]
  /** page controls in the toolbar */
  toolbarExtra?: ReactNode
  /** a line above the toolbar inside the card (a page's figures and status for what the grid shows) */
  header?: ReactNode
  /**
   * The entity a row belongs to. Columns marked `entity` hold its figures: a group of whole clients adds them once per
   * client, rows inside one client leave them blank.
   */
  entityKey?: (row: T) => string
  /** a row that only carries its entity (a client with no positions): it makes the client's group, never a row */
  stubRow?: (row: T) => boolean
  /** the page's own look, which the grid shows until the user makes a layout: levels, sorting, columns; keep it stable */
  builtIn?: Partial<SheetBody>
  /**
   * what the page's own filters are set to (its toggles, a client picked): new rows that come with a new value are read as
   * they are, their figures not marked as live changes
   */
  viewKey?: string
}

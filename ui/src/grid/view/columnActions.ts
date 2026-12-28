// What a column's header can do: the captions, their menu and the phone's tools all change a table through these.
import type { FooterSummary } from '@/grid/core/gridColumn'

export type ColumnActions = {
  sort: (table: number, col: string, desc: boolean | null) => void
  pin: (table: number, col: string, pinned: boolean) => void
  hide: (table: number, col: string) => void
  show: (table: number, col: string) => void
  /** a width while dragging (`done` false) and when let go (`done` true) */
  resize: (table: number, col: string, width: number, done: boolean) => void
  /** a column's width fitted to the widest of its caption, its totals and its lines */
  fit: (table: number, col: string) => void
  /** every shown column of the table fitted the same way */
  fitAll: (table: number) => void
  /** a caption dropped on another: the column moves before it */
  move: (table: number, col: string, before: string) => void
  /** on a phone: a tap on the caption opens the column's own sheet (sort, filter and the rest) */
  open: (table: number, col: string) => void
  /** the column whose menu is open (lit in its own band), or none */
  lit: (table: number, col: string | null, band: string) => void
  /** the table's columns dialog */
  columns: (table: number) => void
  /** the formula columns editor (formulas are columns of the rows) */
  formulas: () => void
  /** the column's format dialog */
  format: (table: number, col: string) => void
  /** what the table's totals show for the column */
  summary: (table: number, col: string, summary: FooterSummary) => void
  /** whether the column can become a level of the grid ('add'), is one ('remove'), or neither (null) */
  level: (table: number, col: string) => 'add' | 'remove' | null
  /** the column added as the grid's last level, or that level removed */
  toggleLevel: (col: string) => void
}

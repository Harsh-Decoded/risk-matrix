// A column of a grid, as the page that owns the grid defines it.
import type { ReactNode } from 'react'
import type { FilterKind } from '@/lib/filters'
import type { Value } from './expr'

/**
 * text: shown as-is; number: decimals + sign/scale; int: whole numbers (counts, lots); date: YYYY-MM-DD; id: a number
 * that names something (token, trade id, run, entry, file line), sorted and filtered as a number but shown as written,
 * never digit-grouped and never totalled (footer Count or None only).
 */
export type GridKind = 'text' | 'number' | 'int' | 'id' | 'date'

/** Footer summary of a column. */
export type FooterSummary = 'sum' | 'min' | 'max' | 'avg' | 'count' | 'none'

/** What a custom cell renderer or the default renderer gets for one cell. */
export type CellInfo = {
  /** display value (sign and scale applied for numeric columns) */
  value: number | string | null
  /** formatted text (decimals applied; '—' when null) */
  text: string
  colour: 'pnl' | null
}

/** Schema of one grid column, defined by the page (stable identity: define at module level or memoise). */
export type GridColumn<T> = {
  /** stable id: used in layouts, formulas and export; [a-z0-9_.-] */
  id: string
  header: string
  kind?: GridKind
  /** default width in px */
  width?: number
  /** default decimals for number columns (default 2) */
  decimals?: number
  /** per-row minimum decimals for display (e.g. 4 for currency prices quoted to 0.0025); never fewer than `decimals` */
  rowDecimals?: (row: T) => number | undefined
  colour?: 'pnl' | null
  /** hidden until the user shows it in the column chooser */
  defaultHidden?: boolean
  /**
   * Always shown: selection checkboxes or action buttons. Not in the chooser, not exported, no sort/filter.
   * 'start' columns come before the others, 'end' columns after.
   */
  locked?: 'start' | 'end'
  /** raw value: sort, filter, formulas and export. Omit for locked/action columns. */
  value?: (row: T) => Value
  /** custom cell body; the default renders the formatted, coloured value */
  render?: (row: T, cell: CellInfo) => ReactNode
  /** when this key's change time is recent (live feed), the cell flashes */
  flashKey?: (row: T) => string
  /** money column — follows the grid's display scale (1 / thousand / lakh / crore) */
  money?: boolean
  /**
   * a live figure (moves with market ticks: prices, exchange delta, futures equivalent): its value shows in the primary
   * (blue) text, unless the column is coloured by sign (`colour: 'pnl'`)
   */
  live?: boolean
  /** identity column frozen at the left (Client, Symbol); leading columns only */
  frozen?: boolean
  /** default footer summary (percent columns: 'max' or 'none'); a saved layout overrides it */
  summary?: FooterSummary
  /** The figures of several rows do not add up: a group shows the largest one, and so does the footer (peak margins of several days). */
  largest?: boolean
  /**
   * Whole-entity figure: the value belongs to the row's entity (the grid's `entityKey`, e.g. the client) and repeats on
   * each of its rows. A group that holds whole entities adds it once per entity (one entity: text columns show too);
   * rows inside a one-entity group leave it blank; the footer adds it once per entity.
   */
  entity?: boolean
  /**
   * An entity figure of one part of its entity (a client's figure in one segment: the row's segment). The column shows
   * it on that part's rows only; a group adds it once per part, and leaves it blank when it holds only some rows of a
   * part that carries it.
   */
  entityPart?: (row: T) => string
  /**
   * The entity's own figure for a row-level column (the client's MTM beside each position's MTM): a group that holds
   * whole entities shows it once per entity instead of the sum of its rows, and so does the footer; rows and groups
   * inside one entity keep the row values.
   */
  entityValue?: (row: T) => Value
  /**
   * An entity figure's finer figure (the client's margin → the client's margin in one underlying): a group that cuts its
   * entities, yet holds whole parts (`part`: the row's part of its entity), shows the parts' `value` added once per part;
   * a group that cuts a part shows nothing.
   */
  finer?: {
    part: (row: T) => string
    value: (row: T) => number | null
  }
  /**
   * An entity figure's counterpart on one row (the client's margin → the position's margin on its own; null: none): what
   * a row under levels shows instead of the entity's figure.
   */
  ownValue?: (row: T) => Value
  /**
   * A figure of more rows than one (a client's margin in one underlying, an account's netting benefit), repeated on each
   * of them: `unitOf` gives the row's unit. A level line shows it only when it holds every row of one unit; a row under
   * levels leaves it blank.
   */
  unitOf?: (row: T) => string
  /** a line the column's header shows on hover, after its name (what the column means at each level) */
  hint?: string
  /**
   * An entity text column (status, name) on a group that holds several whole entities: what the group shows for their
   * values (each entity's once); without it the group shows the value only when all of them have the same one.
   */
  combine?: (values: readonly string[]) => string | null
  /** how a group row or a level table draws this entity text column's value (a status as its badge); default: the text */
  renderText?: (text: string) => ReactNode
  /** shown inside the previous visible column's cell by default; a layout overrides it */
  joinPrevious?: boolean
  /** shown inside the cell of this column (wherever the layout puts it; client name in the client code's cell) */
  joinWith?: string
}

/** Filter kind of a grid column. */
export const filterKindOf = (k: GridKind): FilterKind => (k === 'text' ? 'text' : k === 'date' ? 'date' : 'number')

/** Whether a column's header filter lists its values; text, dates and ids (token) keep the list. */
export const hasValueList = (k: GridKind): boolean => k === 'text' || k === 'date' || k === 'id'

/** A column rows can be grouped by. */
export const groupsBy = <R,>(c: GridColumn<R>) => !!c.value && !c.locked

// The columns that a page shows at first, out of all that it has. A layout of the user wins over it.
import type { GridColumn } from './gridColumn'

/** A column's id, its width (its own when left out), and `false` to keep it at this place but hidden. */
export type OrderEntry = readonly [id: string, width?: number, isShown?: boolean]

/** The listed columns first, then all others, hidden. A locked column keeps its own rule. */
export function ordered<T>(schema: readonly GridColumn<T>[], order: readonly OrderEntry[]): GridColumn<T>[] {
  const rest = new Map(schema.map((c) => [c.id, c]))
  const out: GridColumn<T>[] = []
  for (const [id, width, isShown = true] of order) {
    const column = rest.get(id)
    if (!column) throw new Error(`there is no column ${id}, or it is listed twice`)
    rest.delete(id)
    out.push({ ...column, defaultHidden: !isShown, ...(width && { width }) })
  }
  for (const column of rest.values()) out.push({ ...column, defaultHidden: column.locked ? column.defaultHidden : true })
  return out
}

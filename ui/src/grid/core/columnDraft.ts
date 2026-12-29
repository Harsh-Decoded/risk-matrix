// The Columns dialog's draft: the arrangeable columns in layout order with their shown / fixed / joined state. The
// dialog edits the draft only; Apply writes it into the layout body, anything else drops it.

export type DraftColumn = {
  id: string
  caption: string
  formula: boolean
  visible: boolean
  fixed: boolean
  join: boolean
}

export type ColumnDraft = readonly DraftColumn[]

/** A column as the dialog is given it. */
export type Arranged = { id: string; caption: string; formula: boolean; visible: boolean; fixed: boolean; join: boolean }

export const draftOf = (columns: readonly Arranged[]): ColumnDraft =>
  columns.map(({ id, caption, formula, visible, fixed, join }) => ({ id, caption, formula, visible, fixed, join }))

/** The shown list as the grid draws it: fixed columns first, each part in draft order. */
export const shownOf = (d: ColumnDraft): DraftColumn[] => [...d.filter((c) => c.visible && c.fixed), ...d.filter((c) => c.visible && !c.fixed)]

export const hiddenOf = (d: ColumnDraft): DraftColumn[] => d.filter((c) => !c.visible)

/** A search matches every word of the query somewhere in the caption, any case. */
export function matchesSearch(caption: string, query: string): boolean {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  const text = caption.toLowerCase()
  return words.every((w) => text.includes(w))
}

const patch = (d: ColumnDraft, id: string, p: Partial<Omit<DraftColumn, 'id'>>): ColumnDraft => d.map((c) => (c.id === id ? { ...c, ...p } : c))

export const setVisible = (d: ColumnDraft, id: string, visible: boolean) => patch(d, id, { visible })
export const setFixed = (d: ColumnDraft, id: string, fixed: boolean) => patch(d, id, { fixed })
export const setJoin = (d: ColumnDraft, id: string, join: boolean) => patch(d, id, { join })
export const showAll = (d: ColumnDraft): ColumnDraft => d.map((c) => (c.visible ? c : { ...c, visible: true }))

/** `id` moved to just before or after `target`. */
export function moveNextTo(d: ColumnDraft, id: string, target: string, after: boolean): ColumnDraft {
  const moving = d.find((c) => c.id === id)
  if (!moving || id === target) return d
  const rest = d.filter((c) => c.id !== id)
  const at = rest.findIndex((c) => c.id === target)
  if (at < 0) return d
  rest.splice(after ? at + 1 : at, 0, moving)
  return rest
}

/**
 * A mouse drop: `id` shown or hidden to match the list it lands in, then put before `target` there. A drop on a shown
 * column of the other kind (fixed / not fixed) leaves its place alone, as the fixed columns are always drawn first.
 */
export function dropOnto(d: ColumnDraft, id: string, target: string | null, shown: boolean): ColumnDraft {
  const placed = d.find((c) => c.id === id)?.visible === shown ? d : setVisible(d, id, shown)
  if (!target || target === id) return placed
  const moving = placed.find((c) => c.id === id)
  const onto = placed.find((c) => c.id === target)
  if (shown && moving && onto && moving.fixed !== onto.fixed) return placed
  return moveNextTo(placed, id, target, false)
}

/** One string per column set and state, to tell when the grid's columns changed under an open dialog. */
export const draftSignature = (d: ColumnDraft): string =>
  d.map((c) => [c.id, c.caption, c.formula, c.visible, c.fixed, c.join].join('\u0001')).join('\u0002')

export const sameDraft = (a: ColumnDraft, b: ColumnDraft) =>
  a.length === b.length && a.every((c, i) => {
    const o = b[i]
    return !!o && o.id === c.id && o.visible === c.visible && o.fixed === c.fixed && o.join === c.join
  })

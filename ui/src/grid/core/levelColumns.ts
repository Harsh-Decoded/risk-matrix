// The columns of a level's table (a sub-table of groups): the group's name, how many rows it holds, its marked rows per
// kind, the entities' own text columns, and then the figures in the rows' order: every column that adds up, totalled over
// the group, and every other one, showing the one value that the group's rows share (hidden until the user shows it, but
// for the entity's own figures, such as a client's margin used). Each level's table has its own layout in the sheet, so it
// is built per level.
import type { ReactNode } from 'react'
import type { GridColumn } from './gridColumn'
import type { LevelRow } from './levels'
import type { SameValue } from './sameValue'

/** The id of a level table's name column (the group's value). */
export const LEVEL_KEY = 'key'
export const LEVEL_COUNT = 'count'

export function levelColumns<T>(
  by: GridColumn<T>,
  sumCols: readonly GridColumn<T>[],
  countWord: string,
  marks: readonly { id: string; label: string }[],
  textCols: readonly GridColumn<T>[],
  /** the rest of the rows' columns, what a group shows for them, and the place of every column among the rows' */
  one?: { cols: readonly GridColumn<T>[]; value: SameValue<T>; places: ReadonlyMap<string, number> },
  renderKey?: (row: LevelRow<T>) => ReactNode,
): GridColumn<LevelRow<T>>[] {
  const taken = new Set([LEVEL_KEY, LEVEL_COUNT, by.id, ...textCols.map((c) => c.id), ...sumCols.map((c) => c.id), ...marks.map((k) => `mark_${k.id}`)])
  const place = (c: { id: string }) => one?.places.get(c.id) ?? 0
  const figures: GridColumn<LevelRow<T>>[] = [
    ...sumCols.map(
      (c): GridColumn<LevelRow<T>> => ({
        id: c.id,
        header: c.header,
        kind: c.kind,
        decimals: c.decimals,
        colour: c.colour,
        money: c.money,
        width: c.width,
        live: c.live,
        defaultHidden: c.defaultHidden,
        summary: c.summary,
        largest: c.largest,
        hint: c.largest ? [c.hint, 'Here the largest of the group.'].filter(Boolean).join(' ') : c.hint,
        value: (r) => r.sums[c.id] ?? null,
        // a formula's column keeps its mark in a level's table
        ...((c as { formula?: boolean }).formula ? { formula: true } : {}),
      }),
    ),
    ...(one?.cols ?? [])
      .filter((c) => !taken.has(c.id))
      .map(
        (c): GridColumn<LevelRow<T>> => ({
          id: c.id,
          header: c.header,
          kind: c.kind,
          decimals: c.decimals,
          colour: c.colour,
          money: c.money,
          width: c.width,
          hint: c.hint,
          defaultHidden: c.entity ? c.defaultHidden : true,
          summary: 'none',
          value: (r) => one!.value(r, c),
          ...((c as { formula?: boolean }).formula ? { formula: true } : {}),
        }),
      ),
  ].sort((a, b) => place(a) - place(b))
  return [
    {
      id: LEVEL_KEY,
      header: by.header,
      kind: by.kind === 'date' ? 'date' : 'text',
      width: Math.max(150, by.width ?? 0),
      frozen: true,
      value: (r) => r.value,
      render: renderKey,
    },
    { id: LEVEL_COUNT, header: countWord, kind: 'int', width: 80, value: (r) => r.count },
    ...textCols
      .filter((c) => c.id !== by.id)
      .map(
        (c): GridColumn<LevelRow<T>> => ({
          id: c.id,
          header: c.header,
          width: c.width,
          defaultHidden: c.defaultHidden,
          value: (r) => r.texts?.[c.id] ?? null,
          render: c.renderText
            ? (r) => {
                const t = r.texts?.[c.id]
                return t ? c.renderText!(t) : null
              }
            : undefined,
        }),
      ),
    ...marks.map((k): GridColumn<LevelRow<T>> => ({ id: `mark_${k.id}`, header: k.label, kind: 'int', width: 110, value: (r) => r.marks[k.id] ?? 0 })),
    ...figures,
  ]
}

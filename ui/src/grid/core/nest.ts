// The levels of a grid, grouped in the browser: the first level's groups, each group's groups of the next level, and the
// rows under the last. Group totals follow the shared level rule (a client's margin once per whole client, never once
// per row), worked out by `groupRows` over one basis per data: each row's figures are read once for every
// group they fall in. Each level's groups are worked out once per data change, the first time a table under them shows.
import type { GridColumn } from './gridColumn'
import type { LevelEntities, LevelRow } from './levels'
import { groupBasis, groupRows } from './groupRows'

export type Nest<T> = {
  /** the level columns, top first (none = one flat table) */
  readonly levels: readonly GridColumn<T>[]
  /** the first level's groups */
  top(): readonly LevelRow<T>[]
  /** a group's groups of the next level (none under the last level) */
  children(g: LevelRow<T>): readonly LevelRow<T>[]
  /** every group of level `depth` under `g` (its children's children …), top first */
  under(g: LevelRow<T>, depth: number): readonly LevelRow<T>[]
  /** whether the next level's table left some of a group's groups out, by its filter or its top N (null: the first level's) */
  narrowed(g: LevelRow<T> | null): boolean
  /** the groups as one: the totals of all they hold by the same rule (what a table shows once a filter left some out) */
  over(groups: readonly LevelRow<T>[]): LevelRow<T>
}

/** Every row in one group. An entity's column, so a row that only carries its entity counts in it too. */
const ALL: GridColumn<never> = { id: 'all', header: 'All', entity: true, value: () => 'all' }
const NOTHING: LevelRow<never> = { key: '', value: '', path: [], count: 0, marks: {}, sums: {}, rows: [] }

export type NestInput<T> = {
  rows: readonly T[]
  levels: readonly GridColumn<T>[]
  /** the columns whose figures add up (group totals) */
  sumCols: readonly GridColumn<T>[]
  markOf?: (row: T) => string | undefined
  entities?: LevelEntities<T>
  /** the order of a level's groups (by default the group's name) */
  order?: (groups: LevelRow<T>[], depth: number) => LevelRow<T>[]
  /** keeps the last build's group objects where nothing in them changed (the lines showing them are not drawn again) */
  keeper?: GroupKeeper<T>
}

const sameRows = <T>(a: readonly T[], b: readonly T[]) => a.length === b.length && a.every((r, i) => r === b[i])

function sameCounts<K>(a: ReadonlyMap<K, number> | undefined, b: ReadonlyMap<K, number> | undefined): boolean {
  if (a === b) return true
  if (!a || !b || a.size !== b.size) return false
  for (const [k, n] of a) if (b.get(k) !== n) return false
  return true
}

/**
 * The group objects of the last build, by key. A live tick builds every group again; a group holding the very same row
 * objects in the same order has the same count, marks, totals and texts, so the old object is kept and anything that
 * compares groups by object (the lines on screen) sees no change. Whole-book facts a group's totals lean on (how many
 * rows each client has, and each client's part) must be the same too, or no group is kept.
 */
export class GroupKeeper<T> {
  private last = new Map<string, LevelRow<T>>()
  private now = new Map<string, LevelRow<T>>()
  private rowsPer: ReadonlyMap<string, number> | undefined
  private parts: readonly ReadonlyMap<string, number>[] = []
  private rules: readonly unknown[] = []

  /**
   * A new build starts: the groups made since the last start become the ones to keep from, unless the whole-book facts
   * or the rules that make a group (`rules`: its levels, added columns, marks, entity reading) changed.
   */
  start(entities: LevelEntities<T> | undefined, parts: readonly ReadonlyMap<string, number>[], rules: readonly unknown[]) {
    const same =
      sameCounts(this.rowsPer, entities?.rowsPer) &&
      this.parts.length === parts.length &&
      this.parts.every((m, i) => sameCounts(m, parts[i])) &&
      this.rules.length === rules.length &&
      this.rules.every((r, i) => r === rules[i])
    this.last = same ? this.now : new Map()
    this.now = new Map()
    this.rowsPer = entities?.rowsPer
    this.parts = parts
    this.rules = rules
  }

  keep(g: LevelRow<T>): LevelRow<T> {
    const old = this.last.get(g.key)
    const out = old && sameRows(old.rows, g.rows) ? old : g
    this.now.set(g.key, out)
    return out
  }
}

export function buildNest<T>(input: NestInput<T>): Nest<T> {
  const { rows, levels, sumCols, markOf, entities, order, keeper } = input
  const cache = new WeakMap<LevelRow<T>, readonly LevelRow<T>[]>()
  const merged = new WeakMap<readonly LevelRow<T>[], LevelRow<T>>()
  /** the lists a level's filter made shorter */
  const cut = new WeakSet<readonly LevelRow<T>[]>()
  const basis = groupBasis(sumCols, entities, markOf)
  keeper?.start(entities, [...basis.partCounts.values()], [levels, sumCols, markOf, entities?.key, entities?.texts, entities?.stub])
  const groupsOf = (list: readonly T[], depth: number, path: readonly string[]): readonly LevelRow<T>[] => {
    const col = levels[depth]
    if (!col) return []
    const made = groupRows(list, col, path, basis)
    const groups = keeper ? made.map((g) => keeper.keep(g)) : made
    if (!order) return groups
    const shown = order(groups, depth)
    if (shown.length < groups.length) cut.add(shown)
    return shown
  }
  let top: readonly LevelRow<T>[] | null = null
  const nest: Nest<T> = {
    levels,
    top: () => (top ??= groupsOf(rows, 0, [])),
    children: (g) => {
      const depth = g.path.length
      if (depth >= levels.length) return []
      let kids = cache.get(g)
      if (!kids) {
        kids = groupsOf(g.rows, depth, g.path)
        cache.set(g, kids)
      }
      return kids
    },
    under: (g, depth) => {
      let level: readonly LevelRow<T>[] = [g]
      while (level.length && (level[0]?.path.length ?? depth) < depth) level = level.flatMap((x) => nest.children(x))
      return level
    },
    narrowed: (g) => cut.has(g ? nest.children(g) : nest.top()),
    over: (groups) => {
      let one = merged.get(groups)
      if (!one) {
        one = groupRows(
          groups.flatMap((g) => g.rows),
          ALL as GridColumn<T>,
          [],
          basis,
        )[0] ?? (NOTHING as LevelRow<T>)
        merged.set(groups, one)
      }
      return one
    },
  }
  return nest
}

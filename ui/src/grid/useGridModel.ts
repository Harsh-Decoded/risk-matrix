// The grid's data path, from the page's rows to the lines the scroller draws, worked out again only when its
// inputs change: the rows' filter (header funnels of the rows' table), the sort (warm start from the last order), the
// levels grouped in the browser (group totals by the shared level rule; each level's table its own filter and sort),
// the tables of the open way (columns, formats, style rules, the span of barred and scaled columns), the open lines,
// the grid's totals and every sub-table's.
import { useCallback, useMemo, useState } from 'react'
import { useLatest } from '@/hooks/use-latest'
import { filterKindOf, hasValueList, type GridColumn } from '@/grid/core/gridColumn'
import type { Value } from '@/grid/core/expr'

import { groupsBy } from '@/grid/core/gridColumn'
import { hasTotals, groupText, levelEntities, pathWords, type LevelRow } from '@/grid/core/levels'
import { groupMark, type RowMark } from './core/rowMark'
import { clearHeader, compileFilter, conditionCount, headerFilter, listCond, setHeaderPart, tickedValues, type FilterKind, type Group } from '@/lib/filters'
import { fmtDate, istToday } from '@/lib/format'
import { useMarksOff } from '@/lib/prefs'
import { cellText, cellValue, headText, joinColumns, resolveColumns, shownColumns, type Col } from './core/columns'
import { levelColumns } from './core/levelColumns'
import { sameValueOf } from './core/sameValue'
import { sameUnitCounts, unitCountsOf } from './core/unitCounts'
import { rowCellOf, shownValue } from './core/rowCell'
import type { BandItem } from './core/bands'
import { bandItems, type ModeInput, type Node } from './core/modes'
import { GroupKeeper, buildNest } from './core/nest'
import type { FormulaGridColumn } from './core/formulas'
import { NO_PARTS, hasParts, numberParts, setNumberParts } from './core/numberFilter'
import { BLANK } from './core/numberFormat'
import { alsoNamedBy, phoneColumns } from './core/phoneColumns'
import { atWidths, type KnownWidths } from './core/phoneWidths'
import { keepRanked } from './core/rank'
import { ROWS_TABLE, levelTable, setFilter, setRank, tableLayout, type RankFilter, type SheetBody, type TableLayout } from './core/sheet'
import { WarmSorter, sortRows } from './core/sortRows'
import { compileRules } from './core/styles'
import { aggregate, footerValues, gridTotals, pageFootLines } from './core/totals'
import { filterValue, valueIndex } from './core/valueIndex'
import { totalLabel } from './core/words'
import type { ColumnFilter } from './view/FilterPopover'
import type { FootLine } from './view/FooterLane'
import { levelTableView, rangesOf, rowsTableView, type AnyCol, type ShownLine, type TableStyles, type TableView } from './view/tableView'

export type ModelInput<T> = {
  schema: readonly GridColumn<T>[]
  data: readonly T[]
  body: SheetBody
  setBody: (f: (b: SheetBody) => SheetBody) => void
  countWord: string
  open: ReadonlySet<string>
  rowKey?: (row: T) => string
  entityKey?: (row: T) => string
  stubRow?: (row: T) => boolean
  rowTone?: (row: T) => RowMark | undefined
  rowMarkKinds?: readonly { id: string; label: string }[]
  footer?: boolean
  footerRows?: readonly { id: string; label: string; values: (rows: readonly T[]) => Record<string, number | null> }[]
  /** a width being dragged (drawn at once, saved when let go) */
  dragW: { table: string; col: string; w: number } | null
  /** the width a column needs to show its whole caption */
  headFit: ((caption: string) => number) | null
  /** on a phone: the widths found so far (usePhoneWidths), and the tables are arranged for it; null: a wide screen */
  phone: ReadonlyMap<string, KnownWidths<AnyCol>> | null
}

const NO_FILTER: Group = { join: 'and', items: [] }

/** The lines a table's top / bottom N keep, each rank over what the ones before it kept (no ranks: the lines as they are). */
function ranked<R>(lines: readonly R[], ranks: readonly RankFilter[] | undefined, byId: ReadonlyMap<string, Col<R>>, read: (c: Col<R>, x: R) => Value = cellValue): readonly R[] {
  if (!ranks?.length) return lines
  let out = lines
  for (const r of ranks) {
    const col = byId.get(r.field)
    if (!col) continue
    out = keepRanked(
      out,
      (x) => {
        const v = read(col, x)
        return typeof v === 'number' ? v : null
      },
      r.dir,
      r.n,
    )
  }
  return out
}

/** A predicate keeping the lines `g` lets through, reading a line's values by column id (null: no filter). */
function keeperOf<R>(g: Group | undefined, byId: ReadonlyMap<string, Col<R>>, read: (c: Col<R>, x: R) => Value = cellValue): ((r: R) => boolean) | null {
  if (!g?.items.length) return null
  const kindOf = (f: string): FilterKind | undefined => {
    const c = byId.get(f)
    return c ? filterKindOf(c.kind) : undefined
  }
  const pred = compileFilter(g, kindOf, istToday())
  return (r) =>
    pred((field) => {
      const c = byId.get(field)
      return c ? filterValue(read(c, r), filterKindOf(c.kind)) : undefined
    })
}

/** The widths a table's layout sets (a column resized, on either screen), with the one being dragged: a phone keeps them. */
function layoutWidths(layout: TableLayout, key: string, dragW: { table: string; col: string; w: number } | null): ReadonlyMap<string, number> | undefined {
  const set = new Map<string, number>()
  for (const c of layout.columns ?? []) if (c.width !== undefined) set.set(c.id, c.width)
  if (dragW && dragW.table === key) set.set(dragW.col, Math.min(1200, Math.max(40, Math.round(dragW.w))))
  return set.size ? set : undefined
}

export function useGridModel<T>(m: ModelInput<T>) {
  const { schema, data, body, setBody, countWord, open, rowKey, entityKey, stubRow, dragW, headFit, phone } = m
  const onPhone = phone !== null
  const mode = body.sub
  // a table's widths as drawn: at least what its caption needs, a dragged width as it moves
  const withDrag = useCallback(
    <R,>(key: string, cols: Col<R>[]): Col<R>[] => {
      const fitted = headFit
        ? cols.map((c) => {
            const w = Math.min(1200, headFit(headText(c)))
            return w > c.width ? { ...c, width: w } : c
          })
        : cols
      return dragW && dragW.table === key ? fitted.map((c) => (c.id === dragW.col ? { ...c, width: Math.min(1200, Math.max(40, Math.round(dragW.w))) } : c)) : fitted
    },
    [dragW, headFit],
  )

  // ── marks (a client in shortfall): one switch per kind, the user's ──
  // the preference hands back a new empty list on every draw: its content is the key, so the tables stay the same
  const [marksOffList] = useMarksOff()
  const marksOffKey = marksOffList.join('\u0001')
  const marksOff = useMemo(() => (marksOffKey ? marksOffKey.split('\u0001') : []), [marksOffKey])
  const { rowTone } = m
  const markOfRow = useMemo(
    () => (r: T) => {
      const mk = rowTone?.(r)
      return mk && !marksOff.includes(mk.kind) ? mk : undefined
    },
    [rowTone, marksOff],
  )
  const markKinds = useMemo(() => (m.rowMarkKinds ?? []).filter((k) => !marksOff.includes(k.id)), [m.rowMarkKinds, marksOff])

  // ── levels: grouped in the browser, each level its own table, layout, filter and sort ──
  const levelChoices = useMemo(() => schema.filter(groupsBy), [schema])
  const levelCols = useMemo(() => body.levels.flatMap((id) => levelChoices.filter((c) => c.id === id)), [body.levels, levelChoices])
  // what a row's cell shows under levels (a position's own margin, a client's figure blank): the rows' table shows, sorts
  // and filters by it
  const hasLevels = levelCols.length > 0
  const rowCell = useMemo(() => rowCellOf<T>(hasLevels, stubRow), [hasLevels, stubRow])
  const readRow = useCallback((c: Col<T>, r: T) => shownValue(c, r, rowCell), [rowCell])

  // ── the rows' table: its columns, its filter, its sort ──
  const rowsLayout = tableLayout(body, ROWS_TABLE)
  const rowsSort = rowsLayout.sorting?.[0]
  const rowsAll = useMemo(() => resolveColumns(schema, rowsLayout, body.money), [schema, rowsLayout, body.money])
  const rowsById = useMemo(() => new Map(rowsAll.map((c) => [c.id, c])), [rowsAll])
  const rowsFilter = rowsLayout.filter ?? NO_FILTER
  const rowsRanks = rowsLayout.ranks
  const filtered = useMemo(() => {
    const keep = keeperOf(rowsFilter, rowsById, readRow)
    return ranked(keep ? data.filter(keep) : data, rowsRanks, rowsById, readRow)
  }, [data, rowsFilter, rowsRanks, rowsById, readRow])
  const [sorter] = useState(() => new WarmSorter<T>())
  const sorted = useMemo(() => {
    const col = rowsSort ? rowsById.get(rowsSort.id) : undefined
    if (!col || !rowsSort) return filtered
    return sorter.sort(filtered, [{ value: (r) => readRow(col, r), kind: col.figure ? 'number' : 'text', desc: rowsSort.desc }], rowKey)
  }, [filtered, rowsSort, rowsById, rowKey, sorter, readRow])

  const sumCols = useMemo(() => schema.filter(hasTotals), [schema])
  const textCols = useMemo(() => (entityKey ? schema.filter((c) => c.entity && (!c.kind || c.kind === 'text') && !c.locked) : []), [schema, entityKey])
  const entities = useMemo(() => (entityKey ? levelEntities(sorted, entityKey, textCols, stubRow) : undefined), [sorted, entityKey, textCols, stubRow])
  // every other column of the rows, in a level's table: the one value a group's rows share
  const oneCols = useMemo(() => schema.filter((c) => !c.locked && !!c.value && !hasTotals(c) && !textCols.includes(c)), [schema, textCols])
  // rows per unit (a client's underlying, an account): kept while a tick only moves figures, so the groups' one values
  // are not read again on every tick
  const unitFns = useMemo(() => [...new Set(schema.flatMap((c) => (c.unitOf ? [c.unitOf] : [])))], [schema])
  const unitsNow = useMemo(() => unitCountsOf(sorted, unitFns, stubRow), [sorted, unitFns, stubRow])
  const [units, setUnits] = useState(unitsNow)
  if (units !== unitsNow && !sameUnitCounts(units, unitsNow)) setUnits(unitsNow)
  const places = useMemo(() => new Map(schema.map((c, i) => [c.id, i])), [schema])
  const one = useMemo(() => ({ cols: oneCols, value: sameValueOf(stubRow, units), places }), [oneCols, stubRow, units, places])
  const kindOf = useMemo(() => (r: T) => markOfRow(r)?.kind, [markOfRow])
  // group objects whose rows did not change are kept from tick to tick, so their lines are not drawn again
  const [keeper] = useState(() => new GroupKeeper<T>())
  const levelAll = useMemo(
    () => levelCols.map((c) => resolveColumns(levelColumns(c, sumCols, countWord, markKinds, textCols, one) as GridColumn<unknown>[], tableLayout(body, levelTable(c.id)), body.money)),
    [levelCols, sumCols, countWord, markKinds, textCols, one, body],
  )
  const nest = useMemo(() => {
    if (!levelCols.length) return null
    const order = (groups: LevelRow<T>[], depth: number): LevelRow<T>[] => {
      const c = levelCols[depth]
      const layout = c ? tableLayout(body, levelTable(c.id)) : undefined
      const all = levelAll[depth] ?? []
      const byId = new Map(all.map((x) => [x.id, x]))
      const keep = keeperOf(layout?.filter, byId)
      const kept = ranked(keep ? groups.filter((g) => keep(g as unknown)) : groups, layout?.ranks, byId as ReadonlyMap<string, Col<LevelRow<T>>>) as LevelRow<T>[]
      const s = layout?.sorting?.[0]
      const col = s ? all.find((x) => x.id === s.id) : undefined
      if (!s || !col) return kept
      return sortRows(kept, [{ value: (g) => cellValue(col, g), kind: col.figure ? 'number' : 'text', desc: s.desc }])
    }
    return buildNest({ rows: sorted, levels: levelCols, sumCols, markOf: kindOf, entities, order, keeper })
  }, [levelCols, sorted, sumCols, kindOf, entities, body, levelAll, keeper])
  const L = levelCols.length

  // ── the lines of the open way. A row that only carries its entity (a client with funds and no positions) makes the
  // client's group and counts in its totals; it is never a line of its own ──
  const rowsOf = useCallback((g: LevelRow<T>): readonly T[] => (stubRow ? g.rows.filter((r) => !stubRow(r)) : g.rows), [stubRow])
  /** A row that stands for a whole group: the positions of one client are the client. */
  const standsFor = useCallback((g: LevelRow<T>): T | undefined => (entityKey && g.rows[0] !== undefined && g.rows.every((r) => entityKey(r) === entityKey(g.rows[0]!)) ? g.rows[0] : undefined), [entityKey])
  const leaves = useMemo(() => (stubRow ? sorted.filter((r) => !stubRow(r)) : sorted), [sorted, stubRow])
  /** The lines of the table `t` under a group: the next level's groups, or its rows. */
  const nodesUnder = useCallback(
    (g: LevelRow<T>, t: number): Node<T>[] => (t < L && nest ? nest.children(g).map((level, i) => ({ level, i })) : rowsOf(g).map((row, i) => ({ row, i }))),
    [nest, L, rowsOf],
  )
  // what a level's value is also called: the columns drawn in its column's cell of the rows' table, joined by the layout
  // or the screen (the name beside a client's code)
  const alsoNamed = useMemo(() => alsoNamedBy(levelCols.map((c) => c.id), joinColumns(shownColumns(rowsAll)), rowsAll), [levelCols, rowsAll])
  /** A group's name, then what else it is called: C130, MR. SHAH. */
  const namesOf = useCallback(
    (g: LevelRow<T>): string[] => {
      const row = g.rows[0]
      const more = row === undefined ? [] : (alsoNamed[g.path.length - 1] ?? []).map((c) => cellText(c, cellValue(c, row)))
      return [fmtDate(g.value), ...more.filter((t) => t && t !== BLANK)]
    },
    [alsoNamed],
  )
  /** The name of the table under a group: the next level's, or the rows'. */
  const titleOf = useCallback((depth: number, owner: LevelRow<T>) => `${levelCols[depth]?.header ?? countWord} of ${pathWords(owner.path).join(' › ')}`, [levelCols, countWord])
  const input = useMemo(
    (): ModeInput<T> => ({
      nest,
      rows: leaves,
      rowsOf,
      rowKey,
      open,
      titleOf,
    }),
    [nest, leaves, rowsOf, rowKey, open, titleOf],
  )
  const items = useMemo(() => bandItems(input), [input])

  // ── style rules per table: they follow the layout only, so the tables stay the same objects across live ticks ──
  const stylesOf = useCallback(
    (key: string, all: readonly AnyCol[]): TableStyles => {
      const rules = tableLayout(body, key).rules ?? []
      const byId = new Map(all.map((c) => [c.id, c]))
      return {
        rules: compileRules(rules, (f) => {
          const c = byId.get(f)
          return c ? filterKindOf(c.kind) : undefined
        }, istToday()),
      }
    },
    [body],
  )

  // ── the tables of the open way: each with its own layout, every column of it, and how its lines are read ──
  const bases = useMemo(
    () => [...levelCols.map((c, d) => ({ key: levelTable(c.id), all: (levelAll[d] ?? []) as AnyCol[], view: levelTableView<T> })), { key: ROWS_TABLE, all: rowsAll as AnyCol[], view: rowsTableView<T> }],
    [levelCols, levelAll, rowsAll],
  )

  // ── on a phone: the columns each table would show, the layout's own in its order. A level's line says its own name, and
  // what else that is called; the level that names the entity (the client's code) says all the entity's own columns
  // hold: the tables leave those out ──
  const entityLevel = entityKey && onPhone ? levelCols.findIndex((c) => leaves.length > 0 && leaves.slice(0, 50).every((r) => groupText(c, r) === entityKey(r))) : -1
  const phoneCols = useMemo(() => {
    if (!onPhone) return null
    const levels = new Set(levelCols.map((c) => c.id))
    const named = new Set(alsoNamed.flat().map((c) => c.id))
    return bases.map(({ all }, i) => {
      const underEntity = entityLevel >= 0 && i > entityLevel
      const said = (c: AnyCol) => {
        // a level's table carries the rows' columns under their ids; what a column is joined to is known there
        const own = rowsById.get(c.id)?.source
        return levels.has(c.id) || named.has(c.id) || (underEntity && !!own?.entity)
      }
      return phoneColumns(joinColumns(shownColumns(all)), said) as AnyCol[]
    })
  }, [onPhone, bases, levelCols, alsoNamed, entityLevel, rowsById])

  // how the lines' figures read: the tables' columns as resolved (formats, units, formulas) and the layout (filters, top N,
  // levels), not their widths: a column dragged wider or a phone column grown is not a reason to read every figure again
  const readView = useMemo(() => ({ bases, body }), [bases, body])

  const tables = useMemo(
    (): TableView<T>[] =>
      bases.map((b, i) => {
        const all = withDrag(b.key, b.all)
        const candidates = phoneCols?.[i]
        const layout = tableLayout(body, b.key)
        return b.view(i, b.key, all, layout.sorting?.[0], stylesOf(b.key, all), candidates && { candidates, cols: atWidths(candidates, phone?.get(b.key), layoutWidths(layout, b.key, dragW)) }, rowCell)
      }),
    [bases, withDrag, body, stylesOf, phoneCols, phone, dragW, rowCell],
  )

  // ── the span of each table's barred or scaled columns over its lines (bars and scales measure against it) ──
  const ranges = useMemo(() => rangesOf(tables, shownLines(items)), [tables, items])
  const headTable = 0

  // ── totals: a sub-table's from the group it is under, the grid's over the rows under the shown groups ──
  /** The totals of the table `t` under the group `g` (shown or not), by column id. */
  const footUnder = useCallback(
    (g: LevelRow<T>, t: TableView<T>): Record<string, Value> => {
      // a sum of what adds up is the group's own total (a client's figure once), or that of the groups the table's filter
      // left; any other kind, and a sum the user picked for a figure that does not add up, reads the table's lines
      const out = t.foot(nest && t.index < L && nest.narrowed(g) ? nest.over(nest.children(g)) : g)
      let lines: Node<T>[] | undefined
      for (const c of t.cols) {
        if (c.summary === 'sum' && c.adds) continue
        if (c.summary === 'none') {
          delete out[c.id]
          continue
        }
        lines ??= nodesUnder(g, t.index)
        out[c.id] = aggregate(lines.map((n) => t.value(n, c)), c.summary)
      }
      return out
    },
    [nest, L, nodesUnder],
  )
  const footOf = useCallback(
    (i: number) => {
      const it = items[i]
      const title = it?.kind === 'foot' ? items[it.band] : undefined
      const owner = title?.kind === 'title' ? items[title.owner] : undefined
      const g = owner?.kind === 'row' ? owner.row.level : undefined
      const t = it ? tables[it.table] : undefined
      return g && t ? footUnder(g, t) : undefined
    },
    [items, tables, footUnder],
  )
  // the rows under the top groups a level filter keeps (all the rows when there are no levels)
  const shownRows = useMemo(() => (nest ? nest.top().flatMap((g) => g.rows) : sorted), [nest, sorted])
  const rowsCount = useMemo(() => (stubRow ? shownRows.reduce((n, r) => (stubRow(r) ? n : n + 1), 0) : shownRows.length), [shownRows, stubRow])
  const head = tables[headTable]
  const { footer, footerRows } = m
  /** The grid's totals of the columns `cols` of its top table, by column id. */
  const totalsOf = useCallback(
    (cols: readonly AnyCol[]): Record<string, Value> => {
      if (!head) return {}
      const opts = { entityKey, stub: stubRow }
      // a level's table totals its own columns, and any summary but the sum, over its groups on screen
      const top = nest && head.key !== ROWS_TABLE ? { lines: nest.top().map((level, i): Node<T> => ({ level, i })), value: head.value } : undefined
      const values: Record<string, Value> = gridTotals(cols, shownRows, (id) => rowsById.get(id), opts, top)
      // a filter that left some of the first level's groups out may leave part of a client: its figures are then those
      // of the groups shown as one, by the groups' rule (the client's margin in the underlyings shown, or nothing)
      const shown = nest?.narrowed(null) ? nest.over(nest.top()) : undefined
      const entitySum = (rc: Col<T>): number | null | undefined => {
        if (!shown || !rc.source.entity || !rc.adds) return undefined
        return shown.sums[rc.id] ?? null
      }
      for (const c of cols) {
        const rc = rowsById.get(c.id)
        const v = rc && c.summary === 'sum' ? entitySum(rc) : undefined
        if (v !== undefined) values[c.id] = v
      }
      // a formula over totals (a ratio of sums) is worked out from the grand totals of every column it may use
      const ofTotals = cols.flatMap((c) => {
        const of = (rowsById.get(c.id)?.source as FormulaGridColumn<T> | undefined)?.totalsOf
        return of && c.summary === 'sum' ? [{ id: c.id, of }] : []
      })
      if (ofTotals.length) {
        const grand: Record<string, number> = {}
        for (const rc of rowsById.values()) {
          if (!rc.adds) continue
          const own = entitySum(rc)
          const v = own !== undefined ? own : aggregate(footerValues(shownRows, rc, opts), 'sum')
          if (v !== null) grand[rc.id] = v
        }
        for (const { id, of } of ofTotals) values[id] = of(grand)
      }
      return values
    },
    [head, shownRows, rowsById, entityKey, stubRow, nest],
  )
  /** every table's filter and top / bottom N, for the chips (and the page's lines under the totals) */
  const filters = useMemo(
    () =>
      tables
        .map((t) => ({ table: t, filter: tableLayout(body, t.key).filter ?? NO_FILTER, ranks: tableLayout(body, t.key).ranks ?? [] }))
        .filter((x) => conditionCount(x.filter) > 0 || x.ranks.length > 0),
    [tables, body],
  )

  const totals = useMemo((): FootLine[] => {
    if (!head || !shownRows.length || footer === false) return []
    // the label counts the rows of the table it totals (the top level's groups, or the rows), the counts of what is
    // under them stand in their own columns
    const lines: FootLine[] = [{ id: 'totals', label: totalLabel(nest ? nest.top().length : rowsCount), values: totalsOf(head.cols) }]
    for (const f of pageFootLines(footerRows, filters.length > 0)) lines.push({ id: f.id, label: f.label, values: f.values(shownRows) })
    return lines
  }, [head, shownRows, totalsOf, rowsCount, nest, footer, footerRows, filters])

  // ── header funnels: any column of any table filters that table (the rows' table its rows, a level's its groups).
  // The values a funnel lists are read when it opens (the latest data), so the headers do not redraw on every tick ──
  const latest = useLatest({ data, sorted, levelCols, sumCols, kindOf, entities })
  const filterFor = useCallback(
    (t: number, colId: string): ColumnFilter | null => {
      const table = tables[t]
      const col = table?.all.find((c) => c.id === colId)
      if (!table || !col || col.locked || !col.source.value) return null
      const key = table.key
      const g = tableLayout(body, key).filter ?? NO_FILTER
      const kind = filterKindOf(col.kind)
      const { cond, list } = headerFilter(g, colId)
      const rank = tableLayout(body, key).ranks?.find((r) => r.field === colId)
      // a figure column's filter is its parts: quick pick, range, more conditions
      const parts = kind === 'number' ? numberParts(g, colId) : undefined
      const domainOf = (entries: readonly { value: string | number | null }[]) => entries.map((e) => (e.value === null ? '' : e.value))
      const put = (f: (x: Group) => Group) => setBody((b) => setFilter(b, key, f))
      // a level table's name column lists the groups' names; its figures filter its groups
      const isLevel = key !== ROWS_TABLE
      return {
        field: colId,
        // filter values are rupees: the column is named without the unit its figures are shown in
        caption: col.header,
        number: col.number,
        kind,
        list: hasValueList(col.kind),
        condition: kind === 'number' || kind === 'date',
        active: (parts ? hasParts(parts) : !!cond) || !!list || !!rank,
        cond,
        rank,
        setRank: (r) => setBody((b) => setRank(b, key, colId, r)),
        parts,
        setParts: parts ? (p) => put((x) => setNumberParts(x, colId, p)) : undefined,
        entries: () => {
          const { data, sorted, levelCols, sumCols, kindOf, entities } = latest.current
          const byId = new Map(table.all.map((c) => [c.id, c]))
          // every other filter of the table, without this column's own (its conditions, its value list, its parts)
          const own = clearHeader(g, colId)
          const others = keeperOf(parts ? setNumberParts(own, colId, NO_PARTS) : own, byId, isLevel ? cellValue : (c, x) => readRow(c as Col<T>, x as T))
          if (isLevel) {
            // the level's groups before its own table's filter and top / bottom N, so the column lists every group
            // the other columns let through (the grid's own groups are already narrowed by this column)
            const plain = buildNest({ rows: sorted, levels: levelCols, sumCols, markOf: kindOf, entities })
            const depth = t
            const groups = depth === 0 ? plain.top() : plain.top().flatMap((x) => plain.under(x, depth + 1))
            const keep = others ? groups.filter((x) => others(x as unknown)) : groups
            return valueIndex(keep.map((x) => cellValue(col, x)), (v) => cellText(col, v))
          }
          // a row that only carries its entity lists under what names the entity, not as a blank stock or a zero figure
          const says = (r: T) => !stubRow?.(r) || !!col.source.entity || cellValue(col, r) === entityKey?.(r)
          const rows = others || stubRow ? data.filter((r) => says(r) && (!others || others(r as unknown))) : data
          return valueIndex(rows.map((r) => readRow(col as Col<T>, r)), (v) => cellText(col, v))
        },
        ticked: (entries) => tickedValues(list, domainOf(entries)),
        setCond: (c) => put((x) => setHeaderPart(x, colId, 'cond', c)),
        setTicked: (entries, ticked) => put((x) => setHeaderPart(x, colId, 'list', listCond(colId, domainOf(entries), ticked))),
        clear: () =>
          setBody((b) => setRank(setFilter(b, key, (x) => (parts ? setNumberParts(clearHeader(x, colId), colId, NO_PARTS) : clearHeader(x, colId))), key, colId, null)),
      }
    },
    [tables, body, setBody, latest, stubRow, entityKey, readRow],
  )
  const markOfNode = useCallback((n: Node<T>) => (n.row !== undefined ? markOfRow(n.row) : n.level && groupMark(n.level, entityKey, markOfRow)), [markOfRow, entityKey])

  return {
    mode,
    L,
    levelChoices,
    levelCols,
    rowsAll,
    sorted,
    /** the data rows in their order, without those that only carry an entity; and those under a group */
    leaves,
    rowsOf,
    nodesUnder,
    standsFor,
    nest,
    items,
    tables,
    readView,
    ranges,
    headTable,
    footOf,
    footUnder,
    titleOf,
    namesOf,
    totals,
    totalsOf,
    rowsCount,
    filterFor,
    filters,
    markOfRow,
    markOfNode,
  }
}

/** The groups and rows among the grid's lines (not its sub-tables' titles, headers and totals). */
export function* shownLines<T>(items: readonly BandItem<Node<T>>[]): Generator<ShownLine<T>> {
  for (const it of items) if (it.kind === 'row') yield { table: it.table, node: it.row }
}

export type GridModel<T> = ReturnType<typeof useGridModel<T>>

// Formula columns: a user's column worked out from the row's other columns (`[MTM] * 100 / [Funds]`). Each formula becomes a column of the rows like any other
// (order, width, format, filter, sort, export); it holds no look of its own, the column's format does. A name in
// brackets finds its column by id, by caption, or by caption without a bracketed note at its end. On group lines a
// formula adds up its rows' figures ("sum"), is worked out again from the group's totals ("totals": a ratio of sums),
// or is left blank ("none").
import type { GridColumn } from './gridColumn'
import { compileExpr, toNumber, type Value } from './expr'

/**
 * What a group line and the totals show for a formula: `sum` = the rows' results added up, `totals` = the formula on the
 * group's own totals (right for a ratio), `none` = blank.
 */
export type FormulaRollup = 'sum' | 'totals' | 'none'

/** A user's formula column as a layout stores it (no rollup: the rows' sum). */
export type Formula = { id: string; caption: string; expr: string; rollup?: FormulaRollup }

/** A formula's column: a schema column that also knows how to work itself out from a group's totals. */
export type FormulaGridColumn<T> = GridColumn<T> & {
  /** the header shows the "fx" mark */
  formula: true
  /** "totals": the formula over totals by column id. Absent: a group adds up its rows. */
  totalsOf?: (sums: Readonly<Record<string, number>>) => number | null
}

/** A column a formula may name. */
export type FormulaField = Pick<GridColumn<unknown>, 'id' | 'header' | 'locked'>

/** Lower-cased name → column id: ids first, then captions (the first one met wins). */
function nameMap(cols: readonly FormulaField[]): Map<string, string> {
  const m = new Map<string, string>()
  const add = (name: string | undefined, id: string) => {
    const k = (name ?? '').trim().toLowerCase()
    if (k && !m.has(k)) m.set(k, id)
  }
  const live = cols.filter((c) => !c.locked)
  for (const c of live) add(c.id, c.id)
  for (const c of live) add(c.header, c.id)
  return m
}

/**
 * The column a formula's [name] means: the name as written, else the name without a note in brackets at its end, so a
 * caption whose note changes ("Scenario1 (-20%)" after the shocks change) still finds its column by the short name.
 */
function columnIdOf(names: ReadonlyMap<string, string>, name: string): string | undefined {
  const key = name.trim().toLowerCase()
  return names.get(key) ?? names.get(key.replace(/\s*\([^()]*\)$/, ''))
}

/** An id no column has yet. */
export function newFormulaId(taken: ReadonlySet<string>): string {
  for (;;) {
    const id = `f_${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`
    if (!taken.has(id)) return id
  }
}

/** Whether an expression works over these columns: the names it uses, or what is wrong and where. */
export function checkFormula(expr: string, fields: readonly FormulaField[]): { ok: true; refs: string[] } | { ok: false; message: string; pos: number } {
  const c = compileExpr(expr)
  if (!c.ok) return { ok: false, message: c.message, pos: c.pos }
  const names = nameMap(fields)
  const unknown = c.expr.fieldRefs.find((r) => !columnIdOf(names, r.name))
  return unknown ? { ok: false, message: `no column is called [${unknown.name}]`, pos: unknown.pos } : { ok: true, refs: [...c.expr.refs] }
}

/** The formulas as columns of the rows, after the schema's (a formula may use the formulas before it). */
export function formulaColumns<T>(formulas: readonly Formula[], schema: readonly GridColumn<T>[]): FormulaGridColumn<T>[] {
  const out: FormulaGridColumn<T>[] = []
  const byId = new Map<string, GridColumn<T>>(schema.map((c) => [c.id, c]))
  for (const f of formulas) {
    const compiled = compileExpr(f.expr)
    const expr = compiled.ok ? compiled.expr : null
    const names = nameMap([...byId.values()])
    const read = (row: T) => (name: string): Value => {
      const id = columnIdOf(names, name)
      const c = id ? byId.get(id) : undefined
      const v = c?.value?.(row)
      if (v === null || v === undefined) return null
      if (typeof v === 'number' || (c && (c.kind === 'number' || c.kind === 'int'))) {
        return toNumber(v as Value)
      }
      return String(v)
    }
    const col: FormulaGridColumn<T> = {
      id: f.id,
      header: f.caption,
      kind: 'number',
      decimals: 2,
      width: 120,
      formula: true,
      // a formula totals on group lines and in level tables unless it stays blank there
      summary: f.rollup === 'none' ? 'none' : 'sum',
      value: (row) => (expr ? expr.evaluate(read(row)) : null),
    }
    if (expr && f.rollup === 'totals')
      col.totalsOf = (sums) =>
        expr.evaluate((name) => {
          const id = columnIdOf(names, name)
          return (id !== undefined && byId.has(id) ? sums[id] : undefined) ?? null
        })
    out.push(col)
    byId.set(col.id, col)
  }
  return out
}

/** Formulas read from a stored layout: well formed, unique ids, at most 50. */
export function readFormulas(raw: unknown): Formula[] {
  if (!Array.isArray(raw)) return []
  const seen = new Set<string>()
  const out: Formula[] = []
  for (const f of raw) {
    if (!f || typeof f !== 'object') continue
    const x = f as Record<string, unknown>
    if (typeof x.id !== 'string' || typeof x.caption !== 'string' || typeof x.expr !== 'string' || seen.has(x.id)) continue
    seen.add(x.id)
    out.push({
      id: x.id,
      caption: x.caption.slice(0, 80),
      expr: x.expr.slice(0, 1000),
      ...(x.rollup === 'totals' || x.rollup === 'none' ? { rollup: x.rollup } : {}),
    })
    if (out.length >= 50) break
  }
  return out
}

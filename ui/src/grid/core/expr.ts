// Safe formula evaluator for user-defined grid columns (`[MTM] * 100`).
// Hand-written tokenizer + recursive-descent parser. Never uses eval or the Function constructor.
//
// Grammar (lowest precedence first): comparison:= additive ( ('<' | '<=' | '>' | '>=' | '=' | '<>') additive )?
// additive:= multiplicative ( ('+' | '-') multiplicative )* multiplicative:= unary ( ('*' | '/') unary )* unary:= ('-'
// | '+') unary | primary primary:= number | '[' field name ']' | '(' comparison ')' | fn '(' args ')' fn:= abs(x) |
// min(a, b,...) | max(a, b,...) | round(x [, digits]) | if(cond, a, b)
//
// Semantics: a comparison yields 1 (true) or 0 (false). Field values may be numbers, numeric strings (decimals arrive
// as strings) or null. Null, non-numeric input, NaN/Infinity and division by zero all yield null (the result is null,
// not 0). `if` evaluates only the branch it picks; a null condition yields null.

/** A field value as the evaluator sees it. */
export type Value = number | string | null | undefined

export class ExprSyntaxError extends Error {
  constructor(
    message: string,
    /** 0-based offset into the source text (the source length for "unexpected end") */
    public readonly pos: number,
  ) {
    super(message)
    this.name = 'ExprSyntaxError'
  }
}

export type ExprFn = 'abs' | 'min' | 'max' | 'round' | 'if'
export type ExprBinOp = '+' | '-' | '*' | '/' | '<' | '<=' | '>' | '>=' | '=' | '<>'

/** Parsed syntax tree. Exported for tests and for tooling that wants to walk references. */
export type Expr =
  | { t: 'num'; v: number }
  | { t: 'ref'; name: string; pos: number }
  | { t: 'neg'; a: Expr }
  | { t: 'bin'; op: ExprBinOp; a: Expr; b: Expr }
  | { t: 'call'; fn: ExprFn; args: Expr[]; pos: number }

export const MAX_FORMULA_LENGTH = 1000
const MAX_NESTING = 64

const FUNCTIONS: Record<ExprFn, { min: number; max: number }> = {
  abs: { min: 1, max: 1 },
  min: { min: 1, max: Number.POSITIVE_INFINITY },
  max: { min: 1, max: Number.POSITIVE_INFINITY },
  round: { min: 1, max: 2 },
  if: { min: 3, max: 3 },
}

const COMPARISONS = new Set(['<', '<=', '>', '>=', '=', '<>'])

type Tok =
  | { k: 'num'; v: number; pos: number }
  | { k: 'ref'; v: string; pos: number }
  | { k: 'id'; v: string; pos: number }
  | { k: 'op'; v: string; pos: number }
  | { k: 'end'; pos: number }

function tokenize(src: string): Tok[] {
  if (src.length > MAX_FORMULA_LENGTH) {
    throw new ExprSyntaxError(`formula is longer than ${MAX_FORMULA_LENGTH} characters`, MAX_FORMULA_LENGTH)
  }
  const out: Tok[] = []
  let i = 0
  while (i < src.length) {
    const c = src.charAt(i)
    if (/\s/.test(c)) {
      i++
      continue
    }
    const pos = i
    if (/[0-9]/.test(c) || (c === '.' && /[0-9]/.test(src.charAt(i + 1)))) {
      const m = /^(?:\d+(?:\.\d*)?|\.\d+)/.exec(src.slice(i))
      const text = m ? m[0] : c
      out.push({ k: 'num', v: Number(text), pos })
      i += text.length
      continue
    }
    if (c === '[') {
      const end = src.indexOf(']', i + 1)
      if (end < 0) throw new ExprSyntaxError("field reference is missing its closing ']'", pos)
      const name = src.slice(i + 1, end).trim()
      if (name === '') throw new ExprSyntaxError('empty field reference []', pos)
      out.push({ k: 'ref', v: name, pos })
      i = end + 1
      continue
    }
    if (/[A-Za-z_]/.test(c)) {
      const m = /^[A-Za-z_][A-Za-z0-9_]*/.exec(src.slice(i))
      const text = m ? m[0] : c
      out.push({ k: 'id', v: text, pos })
      i += text.length
      continue
    }
    const two = src.slice(i, i + 2)
    if (two === '<=' || two === '>=' || two === '<>') {
      out.push({ k: 'op', v: two, pos })
      i += 2
      continue
    }
    if ('+-*/(),<>='.includes(c)) {
      out.push({ k: 'op', v: c, pos })
      i++
      continue
    }
    throw new ExprSyntaxError(`unexpected character '${c}'`, pos)
  }
  out.push({ k: 'end', pos: src.length })
  return out
}

function describe(t: Tok): string {
  switch (t.k) {
    case 'num':
      return `number ${t.v}`
    case 'ref':
      return `field [${t.v}]`
    case 'id':
      return `name '${t.v}'`
    case 'op':
      return `'${t.v}'`
    case 'end':
      return 'end of formula'
  }
}

class Parser {
  private i = 0
  private depth = 0

  constructor(private readonly toks: Tok[]) {}

  parse(): Expr {
    const e = this.comparison()
    const t = this.peek()
    if (t.k !== 'end') throw new ExprSyntaxError(`unexpected ${describe(t)}`, t.pos)
    return e
  }

  private peek(): Tok {
    return this.toks[this.i] as Tok
  }

  private next(): Tok {
    const t = this.peek()
    if (t.k !== 'end') this.i++
    return t
  }

  private isOp(v: string): boolean {
    const t = this.peek()
    return t.k === 'op' && t.v === v
  }

  private comparison(): Expr {
    this.depth++
    if (this.depth > MAX_NESTING) throw new ExprSyntaxError('formula is nested too deeply', this.peek().pos)
    let a = this.additive()
    const t = this.peek()
    if (t.k === 'op' && COMPARISONS.has(t.v)) {
      this.next()
      a = { t: 'bin', op: t.v as ExprBinOp, a, b: this.additive() }
    }
    this.depth--
    return a
  }

  /** consumes the current operator token and returns its text */
  private takeOp(): ExprBinOp {
    const t = this.next()
    return (t.k === 'op' ? t.v : '') as ExprBinOp
  }

  private additive(): Expr {
    let a = this.multiplicative()
    while (this.isOp('+') || this.isOp('-')) {
      const op = this.takeOp()
      a = { t: 'bin', op, a, b: this.multiplicative() }
    }
    return a
  }

  private multiplicative(): Expr {
    let a = this.unary()
    while (this.isOp('*') || this.isOp('/')) {
      const op = this.takeOp()
      a = { t: 'bin', op, a, b: this.unary() }
    }
    return a
  }

  private unary(): Expr {
    if (this.isOp('-')) {
      this.next()
      return { t: 'neg', a: this.unary() }
    }
    if (this.isOp('+')) {
      this.next()
      return this.unary()
    }
    return this.primary()
  }

  private primary(): Expr {
    const t = this.next()
    switch (t.k) {
      case 'num':
        return { t: 'num', v: t.v }
      case 'ref':
        return { t: 'ref', name: t.v, pos: t.pos }
      case 'id': {
        const fn = t.v.toLowerCase() as ExprFn
        if (!this.isOp('(')) {
          throw new ExprSyntaxError(`unknown name '${t.v}' (field references go in [square brackets])`, t.pos)
        }
        if (!Object.prototype.hasOwnProperty.call(FUNCTIONS, fn)) {
          throw new ExprSyntaxError(`unknown function '${t.v}'`, t.pos)
        }
        this.next() // (
        const args: Expr[] = []
        if (!this.isOp(')')) {
          args.push(this.comparison())
          while (this.isOp(',')) {
            this.next()
            args.push(this.comparison())
          }
        }
        const close = this.next()
        if (!(close.k === 'op' && close.v === ')')) {
          throw new ExprSyntaxError(`expected ',' or ')' but found ${describe(close)}`, close.pos)
        }
        const spec = FUNCTIONS[fn]
        if (args.length < spec.min || args.length > spec.max) {
          const noun = (n: number) => (n === 1 ? 'argument' : 'arguments')
          const want =
            spec.max === spec.min
              ? `${spec.min} ${noun(spec.min)}`
              : spec.max === Number.POSITIVE_INFINITY
                ? `at least ${spec.min} ${noun(spec.min)}`
                : `${spec.min} or ${spec.max} arguments`
          throw new ExprSyntaxError(`${fn}() takes ${want}, got ${args.length}`, t.pos)
        }
        return { t: 'call', fn, args, pos: t.pos }
      }
      case 'op': {
        if (t.v !== '(') throw new ExprSyntaxError(`unexpected ${describe(t)}`, t.pos)
        const e = this.comparison()
        const c = this.next()
        if (!(c.k === 'op' && c.v === ')')) throw new ExprSyntaxError(`expected ')' but found ${describe(c)}`, c.pos)
        return e
      }
      case 'end':
        throw new ExprSyntaxError('unexpected end of formula', t.pos)
    }
  }
}

/** Parses a formula. Throws ExprSyntaxError with the offending position. */
export function parseExpr(src: string): Expr {
  return new Parser(tokenize(src)).parse()
}

/** Field values as numbers, or null when the value cannot be used in arithmetic. */
export function toNumber(v: Value): number | null {
  if (typeof v === 'number') return Number.isFinite(v) ? v : null
  if (typeof v === 'string') {
    const t = v.trim()
    if (t === '') return null
    const n = Number(t)
    return Number.isFinite(n) ? n : null
  }
  return null
}

function roundHalfAway(x: number, digits: number): number {
  const d = Math.min(15, Math.max(-15, Math.trunc(digits)))
  const f = 10 ** d
  const r = Math.round(Math.abs(x) * f) / f
  return x < 0 ? -r : r
}

function evaluate(e: Expr, lookup: (name: string) => Value): number | null {
  switch (e.t) {
    case 'num':
      return e.v
    case 'ref':
      return toNumber(lookup(e.name))
    case 'neg': {
      const a = evaluate(e.a, lookup)
      return a === null ? null : -a
    }
    case 'bin': {
      const a = evaluate(e.a, lookup)
      const b = evaluate(e.b, lookup)
      if (a === null || b === null) return null
      switch (e.op) {
        case '+':
          return finite(a + b)
        case '-':
          return finite(a - b)
        case '*':
          return finite(a * b)
        case '/':
          return b === 0 ? null : finite(a / b)
        case '<':
          return a < b ? 1 : 0
        case '<=':
          return a <= b ? 1 : 0
        case '>':
          return a > b ? 1 : 0
        case '>=':
          return a >= b ? 1 : 0
        case '=':
          return a === b ? 1 : 0
        case '<>':
          return a !== b ? 1 : 0
      }
      return null
    }
    case 'call': {
      switch (e.fn) {
        case 'abs': {
          const x = evaluate(e.args[0] as Expr, lookup)
          return x === null ? null : Math.abs(x)
        }
        case 'min':
        case 'max': {
          const vals: number[] = []
          for (const a of e.args) {
            const v = evaluate(a, lookup)
            if (v === null) return null
            vals.push(v)
          }
          return e.fn === 'min' ? Math.min(...vals) : Math.max(...vals)
        }
        case 'round': {
          const x = evaluate(e.args[0] as Expr, lookup)
          const d = e.args.length > 1 ? evaluate(e.args[1] as Expr, lookup) : 0
          if (x === null || d === null) return null
          return finite(roundHalfAway(x, d))
        }
        case 'if': {
          const c = evaluate(e.args[0] as Expr, lookup)
          if (c === null) return null
          return evaluate((c !== 0 ? e.args[1] : e.args[2]) as Expr, lookup)
        }
      }
      return null
    }
  }
}

function finite(n: number): number | null {
  return Number.isFinite(n) ? n : null
}

export type FieldRef = { name: string; pos: number }

export type CompiledExpr = {
  readonly source: string
  /** distinct field names referenced, as written (trimmed) */
  readonly refs: readonly string[]
  /** every field reference in source order, with its position (for "unknown field" errors in the editor) */
  readonly fieldRefs: readonly FieldRef[]
  /** evaluates against one row; `lookup` returns a field's value by the name written in the formula */
  evaluate(lookup: (name: string) => Value): number | null
}

export type CompileResult = { ok: true; expr: CompiledExpr } | { ok: false; message: string; pos: number }

/** Compile once, evaluate per row. Never throws: parse errors come back with a position for the editor. */
export function compileExpr(src: string): CompileResult {
  try {
    const ast = parseExpr(src)
    const fieldRefs = collectRefs(ast)
    return {
      ok: true,
      expr: {
        source: src,
        refs: [...new Set(fieldRefs.map((r) => r.name))],
        fieldRefs,
        evaluate: (lookup) => evaluate(ast, lookup),
      },
    }
  } catch (err) {
    if (err instanceof ExprSyntaxError) return { ok: false, message: err.message, pos: err.pos }
    throw err
  }
}

function collectRefs(e: Expr): FieldRef[] {
  switch (e.t) {
    case 'num':
      return []
    case 'ref':
      return [{ name: e.name, pos: e.pos }]
    case 'neg':
      return collectRefs(e.a)
    case 'bin':
      return [...collectRefs(e.a), ...collectRefs(e.b)]
    case 'call':
      return e.args.flatMap(collectRefs)
  }
}

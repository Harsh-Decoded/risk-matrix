import { describe, expect, it } from 'vitest'
import { compileExpr, toNumber, type Value } from './expr'

/** Evaluates a formula against a fixed set of field values (names matched exactly, as written). */
function run(src: string, fields: Record<string, Value> = {}): number | null {
  const c = compileExpr(src)
  if (!c.ok) throw new Error(`unexpected syntax error in "${src}": ${c.message} at ${c.pos}`)
  return c.expr.evaluate((name) => fields[name])
}

function syntaxError(src: string): { message: string; pos: number } {
  const c = compileExpr(src)
  if (c.ok) throw new Error(`expected a syntax error for "${src}"`)
  return { message: c.message, pos: c.pos }
}

describe('arithmetic and precedence', () => {
  it('multiplies before adding', () => {
    expect(run('2 + 3 * 4')).toBe(14)
  })

  it('honours parentheses', () => {
    expect(run('(2 + 3) * 4')).toBe(20)
    expect(run('((1))')).toBe(1)
  })

  it('is left-associative for - and /', () => {
    expect(run('10 - 4 - 3')).toBe(3)
    expect(run('8 / 2 / 2')).toBe(2)
  })

  it('supports unary minus and plus', () => {
    expect(run('-2 * 3')).toBe(-6)
    expect(run('4 - -2')).toBe(6)
    expect(run('+5')).toBe(5)
    expect(run('2 * -(3 + 1)')).toBe(-8)
  })

  it('accepts decimals and a leading dot', () => {
    expect(run('0.5 + .25')).toBe(0.75)
    expect(run('100 * 1.5')).toBe(150)
  })

  it('multiplies a field by a constant', () => {
    expect(run('[MTM] * 100', { MTM: 0.25 })).toBe(25)
  })

  it('adds two fields', () => {
    expect(run('[Adhoc] + [MCXMTM]', { Adhoc: 10, MCXMTM: '2.5' })).toBe(12.5)
  })
})

describe('comparisons', () => {
  it('yields 1 for true and 0 for false', () => {
    expect(run('3 > 2')).toBe(1)
    expect(run('3 < 2')).toBe(0)
    expect(run('2 <= 2')).toBe(1)
    expect(run('2 >= 3')).toBe(0)
    expect(run('2 = 2')).toBe(1)
    expect(run('2 <> 2')).toBe(0)
    expect(run('2 <> 3')).toBe(1)
  })

  it('compares field values', () => {
    expect(run('[Net] < 0', { Net: '-4' })).toBe(1)
  })

  it('allows a comparison inside parentheses and arithmetic', () => {
    expect(run('(1 + 1) = 2')).toBe(1)
    expect(run('[a] * ([b] > 0)', { a: 7, b: 1 })).toBe(7)
  })
})

describe('field references', () => {
  it('passes the name exactly as written (trimmed) to the lookup', () => {
    const seen: string[] = []
    const c = compileExpr('[ Field Name ] + [MTM]')
    if (!c.ok) throw new Error(c.message)
    c.expr.evaluate((name) => {
      seen.push(name)
      return 1
    })
    expect(seen).toEqual(['Field Name', 'MTM'])
    expect(c.expr.refs).toEqual(['Field Name', 'MTM'])
  })

  it('returns refs without duplicates', () => {
    const c = compileExpr('[a] * [a] + [b]')
    if (!c.ok) throw new Error(c.message)
    expect(c.expr.refs).toEqual(['a', 'b'])
  })

  it('accepts field names with spaces and punctuation inside brackets', () => {
    expect(run('[Day net premium] - [Intraday cost]', { 'Day net premium': 100, 'Intraday cost': 40 })).toBe(60)
  })
})

describe('functions', () => {
  it('abs', () => {
    expect(run('abs(-3)')).toBe(3)
    expect(run('abs(3.5)')).toBe(3.5)
  })

  it('min and max take any number of arguments', () => {
    expect(run('min(4, 2, 7)')).toBe(2)
    expect(run('max(4, 2, 7)')).toBe(7)
    expect(run('min(5)')).toBe(5)
  })

  it('round with and without digits (half away from zero)', () => {
    expect(run('round(2.5)')).toBe(3)
    expect(run('round(-2.5)')).toBe(-3)
    expect(run('round(1.23456, 2)')).toBe(1.23)
    expect(run('round(1234.5678, 1)')).toBe(1234.6)
    expect(run('round(1234.5678, 0)')).toBe(1235)
  })

  it('if picks a branch and only evaluates that branch', () => {
    expect(run('if(1 < 2, 10, 20)')).toBe(10)
    expect(run('if(0, 10, 20)')).toBe(20)
    // the untaken branch divides by zero but must not poison the result
    expect(run('if(1, 5, 1 / 0)')).toBe(5)
  })

  it('function names are case-insensitive', () => {
    expect(run('MAX(1, 9)')).toBe(9)
  })

  it('combines functions with fields', () => {
    expect(run('round([x] * 100 / [y], 2)', { x: 1, y: 3 })).toBe(33.33)
  })
})

describe('null, NaN and division by zero', () => {
  it('propagates null through arithmetic', () => {
    expect(run('[x] + 1', { x: null })).toBeNull()
    expect(run('2 * [missing]')).toBeNull()
    expect(run('-[x]', { x: null })).toBeNull()
  })

  it('propagates null through functions and comparisons', () => {
    expect(run('min(1, [x])', { x: null })).toBeNull()
    expect(run('max(1, [x])', { x: undefined })).toBeNull()
    expect(run('abs([x])', { x: null })).toBeNull()
    expect(run('round([x], 2)', { x: null })).toBeNull()
    expect(run('[x] > 0', { x: null })).toBeNull()
    expect(run('if([x], 1, 2)', { x: null })).toBeNull()
  })

  it('treats non-numeric strings and blank strings as null', () => {
    expect(run('[x] + 1', { x: 'abc' })).toBeNull()
    expect(run('[x] + 1', { x: '   ' })).toBeNull()
    expect(run('[x] + 1', { x: 'NaN' })).toBeNull()
  })

  it('uses numeric strings as numbers (decimals arrive as strings)', () => {
    expect(run('[x] * 2', { x: '12.50' })).toBe(25)
    expect(run('[x] * 2', { x: ' -3 ' })).toBe(-6)
  })

  it('returns null for division by zero, including computed zeros', () => {
    expect(run('1 / 0')).toBeNull()
    expect(run('[a] / ([b] - [b])', { a: 4, b: 2 })).toBeNull()
  })

  it('returns null when the result is not finite', () => {
    expect(run('[x] * 10', { x: 1e308 })).toBeNull()
  })
})

describe('syntax errors', () => {
  it('reports a dangling operator at the end of the formula', () => {
    expect(syntaxError('1 +')).toEqual({ message: 'unexpected end of formula', pos: 3 })
  })

  it('reports a missing closing parenthesis at the end', () => {
    expect(syntaxError('(1 + 2')).toEqual({ message: "expected ')' but found end of formula", pos: 6 })
  })

  it('reports an unknown character with its position', () => {
    expect(syntaxError('1 $ 2')).toEqual({ message: "unexpected character '$'", pos: 2 })
  })

  it('reports an unknown function at the function name', () => {
    expect(syntaxError('foo(1)')).toEqual({ message: "unknown function 'foo'", pos: 0 })
  })

  it('reports a bare word that is not a function', () => {
    const e = syntaxError('2 * mtm')
    expect(e.pos).toBe(4)
    expect(e.message).toContain("unknown name 'mtm'")
  })

  it('reports an unclosed field reference', () => {
    expect(syntaxError('[abc')).toEqual({ message: "field reference is missing its closing ']'", pos: 0 })
  })

  it('reports an empty field reference', () => {
    expect(syntaxError('[  ] + 1')).toEqual({ message: 'empty field reference []', pos: 0 })
  })

  it('reports two numbers in a row', () => {
    expect(syntaxError('1 2')).toEqual({ message: 'unexpected number 2', pos: 2 })
  })

  it('reports a chained comparison at the second operator', () => {
    expect(syntaxError('2 < 3 < 4')).toEqual({ message: "unexpected '<'", pos: 6 })
  })

  it('checks function arity', () => {
    const abs = syntaxError('abs(1, 2)')
    expect(abs.pos).toBe(0)
    expect(abs.message).toBe('abs() takes 1 argument, got 2')
    expect(syntaxError('if(1, 2)').message).toBe('if() takes 3 arguments, got 2')
    expect(syntaxError('round()').message).toBe('round() takes 1 or 2 arguments, got 0')
    expect(syntaxError('min()').message).toBe('min() takes at least 1 argument, got 0')
  })

  it('rejects an empty formula', () => {
    expect(syntaxError('')).toEqual({ message: 'unexpected end of formula', pos: 0 })
  })

  it('rejects formulas that are too long', () => {
    const e = syntaxError('1' + ' + 1'.repeat(400))
    expect(e.message).toContain('longer than')
  })

  it('rejects absurd nesting instead of overflowing the stack', () => {
    const e = syntaxError('('.repeat(200) + '1' + ')'.repeat(200))
    expect(e.message).toBe('formula is nested too deeply')
  })
})

describe('compiled reuse', () => {
  it('evaluates one compiled formula against many rows', () => {
    const c = compileExpr('[a] * 2 + [b]')
    if (!c.ok) throw new Error(c.message)
    const rows = [
      { a: 1, b: 1 },
      { a: '2', b: null },
      { a: 'x', b: 1 },
    ]
    const out = rows.map((r) => c.expr.evaluate((n) => (r as Record<string, Value>)[n]))
    expect(out).toEqual([3, null, null])
  })
})

describe('toNumber', () => {
  it('converts the value kinds the grid produces', () => {
    expect(toNumber(3)).toBe(3)
    expect(toNumber(Number.NaN)).toBeNull()
    expect(toNumber('1.50')).toBe(1.5)
    expect(toNumber('')).toBeNull()
    expect(toNumber(null)).toBeNull()
    expect(toNumber(undefined)).toBeNull()
  })
})

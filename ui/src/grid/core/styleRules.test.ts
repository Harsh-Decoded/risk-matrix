import { describe, expect, it } from 'vitest'
import { attr, crosshairRules, flashRules, selectionRules, stripeRules } from './styleRules'

describe('style rules', () => {
  it('quotes attribute values safely', () => {
    expect(attr('mtm')).toBe('"mtm"')
    expect(attr('a"b\\c')).toBe('"a\\"b\\\\c"')
    expect(attr('C1\u0001NIFTY')).toBe('"C1\\1 NIFTY"')
  })

  it('draws the crosshair of the cursor: row, column inside its band, caption, then the ringed cell', () => {
    const { bands, cell } = crosshairRules('g1', { row: 'C002', table: 1, band: 'ST\u0002', col: 'mtm' }, null)
    // the column inside its table and band, in lines that are not part of a selected block
    expect(bands).toContain('[data-grid="g1"] :not([data-sel])>[data-b="ST\\2 "][data-t="1"]>[data-c="mtm"]{')
    expect(bands).toContain('[data-grid="g1"] [data-k="C002"]:not([data-sel])>[data-t]>[data-c]{')
    expect(bands).toContain('var(--primary) 10%, var(--card)')
    // the caption keeps its ground: a bar under it
    expect(bands).toContain('[data-b="ST\\2 "][data-t="1"]>[data-hc="1:mtm"]{box-shadow:inset 0 -2px 0 var(--primary)}')
    // the cell: a ring over the light, every text keeping its own colour
    expect(cell).toBe(
      '[data-grid="g1"] [data-k="C002"]>[data-b][data-t]>[data-c="mtm"]{box-shadow:inset 0 0 0 2px var(--ring),inset 0 0 0 100vmax color-mix(in oklab, var(--primary) 10%, var(--card))}',
    )
    expect(`${bands}${cell}`).not.toMatch(/[{;]color:/)
  })

  it('weighs the cell like the row and the column, so the cell (written last) draws over them', () => {
    const r = crosshairRules('g1', { row: 'r', table: 0, band: '', col: 'mtm' }, null)
    // a selector's weight in attribute parts (`:not(x)` weighs as its argument)
    const parts = (sel: string) => (sel.match(/\[data-/g) ?? []).length
    const row = r.bands.split('\n').find((l) => l.includes('[data-k="r"]'))!.split('{')[0]!
    const col = r.bands.split('\n').find((l) => l.includes('>[data-c="mtm"]{'))!.split('{')[0]!
    const cellSel = r.cell.split('{')[0]!
    expect(parts(cellSel)).toBe(parts(row))
    expect(parts(cellSel)).toBe(parts(col))
  })

  it('draws nothing while the grid has no cursor or no focus', () => {
    expect(crosshairRules('g1', null, null)).toEqual({ bands: '', cell: '' })
  })

  it('lights the column of an open menu in its own band, its caption only barred', () => {
    const { bands, cell } = crosshairRules('g1', null, { table: 2, band: 'A\u0002', col: 'margin' })
    expect(bands).toContain('[data-b="A\\2 "][data-t="2"]>[data-c="margin"]')
    expect(bands).toContain('[data-hc="2:margin"]{box-shadow:inset 0 -2px 0 var(--primary)}')
    expect(cell).toBe('')
  })

  it('shades every other row with a faint layer over any ground', () => {
    expect(stripeRules('g1')).toBe(
      '[data-grid="g1"] [data-odd]>[data-t]>[data-c]{background-image:linear-gradient(color-mix(in oklab, var(--foreground) 5%, transparent),color-mix(in oklab, var(--foreground) 5%, transparent))}',
    )
  })

  it('tints the selected block by column', () => {
    expect(selectionRules('g1', 1, [])).toBe('')
    const css = selectionRules('g1', 1, ['a', 'b'])
    expect(css.match(/\[data-sel\]/g)).toHaveLength(2)
    expect(css).toContain('[data-sel]>[data-t="1"]>[data-c="b"]')
  })

  it('colours a change softly, one rule per colour a column may pick', () => {
    const css = flashRules('g:1', 600)
    expect(css).toContain('[data-fl^="gain-"]::before{background:color-mix(in oklab, var(--success) 14%, transparent)}')
    expect(css).toContain('[data-fl^="loss-"]::before{background:color-mix(in oklab, var(--destructive) 14%, transparent)}')
    expect(css).toContain('[data-fl^="accent-"]::before{background:color-mix(in oklab, var(--primary) 14%, transparent)}')
    expect(css).toContain('@keyframes g2f0g1')
    expect(css).toContain('600ms')
    expect(css).not.toMatch(/#[0-9a-f]{3,6}\b|chart-/i)
  })
})

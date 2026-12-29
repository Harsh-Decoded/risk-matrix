import { describe, expect, it } from 'vitest'
import { DEFAULT_APPEARANCE, parseAppearance, textSizeVars } from './appearance'

describe('parseAppearance', () => {
  it('reads a saved choice', () => {
    expect(parseAppearance('{"font":"roboto","figures":"jetbrains-mono","textSize":"14","scale":"125"}')).toEqual({ font: 'roboto', figures: 'jetbrains-mono', textSize: '14', scale: '125' })
  })
  it('falls back to the default when nothing or something damaged is stored', () => {
    expect(parseAppearance(null)).toEqual(DEFAULT_APPEARANCE)
    expect(parseAppearance('not json')).toEqual(DEFAULT_APPEARANCE)
    expect(parseAppearance('[1,2]')).toEqual(DEFAULT_APPEARANCE)
  })
  it('keeps the known fields and defaults the unknown ones', () => {
    expect(parseAppearance('{"font":"comic","figures":"inter","textSize":"16","scale":200}')).toEqual({ font: 'inter', figures: 'inter', textSize: '16', scale: '100' })
  })
  it('keeps the font size inside 11 to 16 px', () => {
    expect(parseAppearance('{"textSize":"10"}').textSize).toBe('12')
    expect(parseAppearance('{"textSize":"17"}').textSize).toBe('12')
    expect(parseAppearance('{"textSize":"lg"}').textSize).toBe('12')
  })
})

describe('textSizeVars', () => {
  it('sets the picked size and two pixels more, in rem', () => {
    expect(textSizeVars('12')).toEqual({ '--text-xs': '0.75rem', '--text-sm': '0.875rem' })
    expect(textSizeVars('16')).toEqual({ '--text-xs': '1rem', '--text-sm': '1.125rem' })
  })
})

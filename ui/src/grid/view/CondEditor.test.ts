import { describe, expect, it } from 'vitest'
import { condOps } from './CondEditor'

describe('header filter condition line', () => {
  it('offers each kind its operators without the value lists (those are the list under it)', () => {
    expect(condOps('number')).toEqual(['eq', 'ne', 'gt', 'ge', 'lt', 'le', 'between', 'blank', 'not_blank'])
    expect(condOps('date')).toEqual(['on', 'before', 'after', 'between', 'relative', 'blank', 'not_blank'])
    expect(condOps('text')).not.toContain('in')
    expect(condOps('text')).not.toContain('not_in')
  })
})

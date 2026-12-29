import { describe, expect, it } from 'vitest'
import { condOps, withOp } from './condEdit'

describe('a condition line', () => {
  it('offers each kind its operators without the value lists (those are the list under it)', () => {
    expect(condOps('number')).toEqual(['eq', 'ne', 'gt', 'ge', 'lt', 'le', 'between', 'blank', 'not_blank'])
    expect(condOps('date')).toEqual(['on', 'before', 'after', 'between', 'relative', 'blank', 'not_blank'])
    expect(condOps('text')).not.toContain('in')
    expect(condOps('text')).not.toContain('not_in')
  })

  it('keeps what was typed when the operator changes, as far as it still makes sense', () => {
    expect(withOp({ field: 'mtm', op: 'gt', value: '5' }, 'between')).toEqual({ field: 'mtm', op: 'between', value: '5', value2: '' })
    expect(withOp({ field: 'mtm', op: 'between', value: '5', value2: '9' }, 'lt')).toEqual({ field: 'mtm', op: 'lt', value: '5' })
    expect(withOp({ field: 'mtm', op: 'gt', value: '5' }, 'blank')).toEqual({ field: 'mtm', op: 'blank' })
  })
})

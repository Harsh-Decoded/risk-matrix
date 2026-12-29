import { describe, expect, it } from 'vitest'
import { groupMark, type RowMark } from './rowMark'

type Row = { client: string; why?: string }
const client = (r: Row) => r.client
const markOf = (r: Row): RowMark | undefined => (r.why ? { kind: 'k', tone: 'breach', reason: r.why } : undefined)
const mark = (value: string, rows: Row[]) => groupMark({ value, rows }, client, markOf)?.reason

describe('the mark of a group', () => {
  it('is the one that all rows of the client have', () => {
    expect(mark('A', [{ client: 'A', why: 'x' }, { client: 'A', why: 'x' }])).toBe('x')
  })
  it('is absent when a row has none or another', () => {
    expect(mark('A', [{ client: 'A', why: 'x' }, { client: 'A' }])).toBeUndefined()
    expect(mark('A', [{ client: 'A', why: 'x' }, { client: 'A', why: 'y' }])).toBeUndefined()
  })
  it('is absent for a group that is not a client', () => {
    expect(mark('NIFTY', [{ client: 'A', why: 'x' }])).toBeUndefined()
    expect(mark('A', [])).toBeUndefined()
    expect(groupMark({ value: 'A', rows: [{ client: 'A', why: 'x' }] }, undefined, markOf)).toBeUndefined()
  })
})

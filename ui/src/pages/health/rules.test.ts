import { describe, expect, it } from 'vitest'
import type { Health, Program } from '@/lib/server/types'
import { checkRows, needsAttention } from './rules'

const program = (name: string, part: Partial<Program>): Program => ({ name, state: 'ok', problem: null, version: '1', started_at: null, checks: [], ...part })
const health = (...programs: Program[]): Health => ({ at: '2030-01-01T00:00:00Z', programs })

describe('the checks of the page Health', () => {
  it('stand with the worst first, and in the order of the server where they are equal', () => {
    const rows = checkRows(
      health(
        program('core', {
          checks: [
            { name: 'Prices', state: 'ok', detail: '' },
            { name: 'Margins', state: 'waiting', detail: '' },
            { name: 'Trades', state: 'failed', detail: '' },
          ],
        }),
        program('web', { checks: [{ name: 'Certificate', state: 'warning', detail: '' }] }),
      ),
    )
    expect(rows.map((r) => r.key)).toEqual(['core/Trades', 'web/Certificate', 'core/Margins', 'core/Prices'])
    expect(rows.filter(needsAttention).map((r) => r.name)).toEqual(['Trades', 'Certificate'])
  })

  it('name a program that does not answer', () => {
    const rows = checkRows(health(program('intake', { state: 'failed', problem: 'Nothing listens there.' })))
    expect(rows).toEqual([{ key: 'intake/Answers', program: 'intake', name: 'Answers', state: 'failed', detail: 'Nothing listens there.' }])
  })
})

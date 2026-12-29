// Figures of the whole book, added up.
import { SEGMENTS } from '@/lib/server/words.gen'
import type { PositionRow } from './rows'

export type SegmentMtm = {
  code: string
  name: string
  /** null when the MTM of none of its positions is known */
  mtm: number | null
  /** positions whose MTM is not known, so that the sum is without them */
  unknown: number
}

/** The MTM of the day in each segment that has positions, in the exchanges' order. */
export function mtmBySegment(all: readonly PositionRow[]): SegmentMtm[] {
  const sums = new Map<string, Pick<SegmentMtm, 'mtm' | 'unknown'>>()
  for (const { instrument, dayMtm, isInDoubt } of all) {
    if (!instrument) continue
    const sum = sums.get(instrument.segment) ?? { mtm: null, unknown: 0 }
    if (dayMtm !== null) sum.mtm = (sum.mtm ?? 0) + dayMtm
    if (dayMtm === null || isInDoubt) sum.unknown += 1
    sums.set(instrument.segment, sum)
  }
  return SEGMENTS.flatMap(({ code, name }) => {
    const sum = sums.get(code)
    return sum ? [{ code, name, ...sum }] : []
  })
}

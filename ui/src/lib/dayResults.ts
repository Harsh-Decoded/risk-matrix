// What the result of a day is without.
import type { DayResult } from './server/types'
import { segmentName } from './words'

export const SOMETHING = 'A price, a trade or an opening position is missing'

/** null when the result of the day is whole. */
export function missingIn({ mtm, missing, is_complete }: DayResult): string | null {
  if (mtm === null) return 'This day was not closed'
  if (missing.length > 0) return `${missing.map(segmentName).join(', ')} ${missing.length === 1 ? 'was' : 'were'} not closed`
  return is_complete ? null : SOMETHING
}

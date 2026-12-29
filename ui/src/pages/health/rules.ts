// Health: the pure rules of the page. Which checks need somebody, in which order, and the words for a state.
import type { Tone } from '@/components/app/badges'
import type { Check, CheckState, Health, Program } from '@/lib/server/types'

export const STATE: Record<CheckState, { word: string; tone: Tone; rank: number }> = {
  failed: { word: 'Failed', tone: 'destructive', rank: 0 },
  warning: { word: 'Warning', tone: 'warning', rank: 1 },
  waiting: { word: 'Waiting', tone: 'neutral', rank: 2 },
  ok: { word: 'Good', tone: 'success', rank: 3 },
}

/** One check of one program. */
export type CheckRow = Check & { key: string; program: string }

/** A program that does not answer has no checks; its problem stands as one. */
function checksOf(program: Program): Check[] {
  return program.problem === null ? program.checks : [{ name: 'Answers', state: 'failed', detail: program.problem }]
}

/** Every check, the worst first; equal ones stay in the order of the server. */
export function checkRows(health: Health): CheckRow[] {
  const rows = health.programs.flatMap((program) =>
    checksOf(program).map((check) => ({ ...check, program: program.name, key: `${program.name}/${check.name}` })),
  )
  return rows.sort((a, b) => STATE[a.state].rank - STATE[b.state].rank)
}

/** What somebody has to look at. Waiting is normal before the day's files and outside trading hours. */
export const needsAttention = (row: CheckRow) => row.state === 'failed' || row.state === 'warning'

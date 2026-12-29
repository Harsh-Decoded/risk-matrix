// The lines that the desk enters, as the server has them, and their changes. Every change says what the person saw, so
// nobody undoes the work of somebody else without noticing.
import { useQuery } from '@tanstack/react-query'
import { api } from './api'
import { isOvertaken, useChange } from './change'
import type { DeskLine, DeskLines } from './types'

/** Where each kind of lines is read and changed. */
export type LinesPath = '/api/limits' | '/api/index-limits' | '/api/rules' | '/api/scenarios' | '/api/special-sessions'

export const useDeskLines = (path: LinesPath) => useQuery({ queryKey: [path], queryFn: () => api<DeskLines>(path) })

/** Without `was` the line is new, without `now` it goes away. */
export type LineChange = { was: DeskLine | null; now: DeskLine | null }

export function useLineChange(path: LinesPath, onDone: (change: LineChange) => void) {
  return useChange([path], (change: LineChange) => api(path, { method: 'PUT', json: change }), (_, change) => onDone(change))
}

/** `present` is the line as it is there now: another one than the person saw, once `isLate`, or none. */
export function presentLine(error: unknown, line: DeskLine | null, lines: readonly DeskLine[], keyOf: (line: DeskLine) => string) {
  const isLate = line !== null && isOvertaken(error)
  return { isLate, present: isLate ? (lines.find((l) => keyOf(l) === keyOf(line)) ?? null) : line }
}

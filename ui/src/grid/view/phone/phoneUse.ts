// What the grid's lines need on a phone: the names they show, and what a finger opens. Given = the grid is drawn for a
// phone; the same object from draw to draw, so no line is drawn again for it.
import type { LevelRow } from '@/grid/core/levels'

export type PhoneUse<T> = {
  /** a group's name, then what else it is called */
  namesOf: (g: LevelRow<T>) => readonly string[]
  /** every column of a line (a tap on a row's name, a finger held on any line) */
  onDetails: (key: string) => void
}

// The phone's sheets: which one is open, and when an open one must close because what it is about has gone.

/** The sheets the bar opens (the look from the tools). */
export type PhoneTool = 'layouts' | 'filter' | 'columns' | 'tools' | 'look'

/** What is open: a bar sheet, a column's sheet, a line's sheet (by the line's key). */
export type OpenSheets = { tool: PhoneTool | null; column: { open: boolean }; line: { key: string; open: boolean } }

/**
 * Whether an open sheet has outlived what it is about: the phone's layout (the screen turned or widened past it), or for
 * a line's sheet the line (squared off, filtered out). Left open, it would come back by itself with them.
 */
export const outlived = (s: OpenSheets, phone: boolean, lines: ReadonlyMap<string, unknown>): boolean =>
  (!phone && (s.tool !== null || s.column.open || s.line.open)) || (s.line.open && !lines.has(s.line.key))

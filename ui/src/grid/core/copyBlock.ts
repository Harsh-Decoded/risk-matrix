// A selected block of cells as copied text: a line per row, tab-separated, each value as the grid compares it (figures in
// rupees with their sign, no grouping). The captions line names the columns without a unit ("MTM", not "MTM in lakhs"):
// the figures under it are rupees whatever unit the grid shows them in.
import type { Value } from './expr'
import type { Col } from './columns'

export function blockText<L>(cols: readonly Pick<Col<unknown>, 'header'>[], lines: readonly L[], value: (line: L, col: number) => Value, withCaptions: boolean): string {
  const out: string[] = []
  if (withCaptions) out.push(cols.map((c) => c.header).join('\t'))
  for (const l of lines) out.push(cols.map((_, i) => String(value(l, i) ?? '')).join('\t'))
  return out.join('\n')
}

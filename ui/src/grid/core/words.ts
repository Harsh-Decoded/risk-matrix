// Counts and captions in a line of words: "1 position", "13 families", "549 positions".

/** The word for one of a plural: positions → position, rows → row, clients → client. */
export const singular = (plural: string) => (/[^s]s$/i.test(plural) ? plural.slice(0, -1) : plural)

/** A count and its word, grouped the Indian way: "1 position", "4,789 positions". */
export const countOf = (n: number, plural: string): string => `${n.toLocaleString('en-IN')} ${n === 1 ? singular(plural) : plural}`

/** The word for several of one: client → clients, family → families, branch → branches. */
export function pluralOf(one: string): string {
  if (/series$/i.test(one)) return one
  if (/[^aeiou]y$/i.test(one)) return `${one.slice(0, -1)}ies`
  return /(s|x|z|ch|sh)$/i.test(one) ? `${one}es` : `${one}s`
}

/** A caption inside a line: small letters, except a name written in capitals ("PAN or account", "NSE F&O margin"). */
export const inLine = (caption: string): string =>
  caption
    .split(' ')
    .map((w) => (/[A-Z&].*[A-Z&]/.test(w) ? w : w.toLowerCase()))
    .join(' ')

/** How many of a level's groups, by the level's caption: "1 client", "13 families". */
export const groupsOf = (n: number, caption: string): string => `${n.toLocaleString('en-IN')} ${inLine(n === 1 ? caption : pluralOf(caption))}`

/** A totals line's label: the rows of the table it totals ("Total, 13 rows"). */
export const totalLabel = (rows: number) => `Total, ${countOf(rows, 'rows')}`

/** What a column's two sorts do, smallest first and largest first, in the words of what it holds. */
export const sortWords = (c: { kind: string; figure: boolean }): [string, string] =>
  c.figure ? ['Smallest first', 'Largest first'] : c.kind === 'date' ? ['Earliest first', 'Latest first'] : ['A to Z', 'Z to A']

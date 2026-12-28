// The names of a grid's layouts. The server keeps a name once per grid and user; here names that differ only in case or
// in the spaces around them count as the same, so two tabs never read alike.

const plain = (name: string) => name.trim().toLowerCase()

export const sameName = (a: string, b: string) => plain(a) === plain(b)

/** The next free "Layout n" name. */
export function nextLayoutName(names: readonly string[]): string {
  const taken = new Set(names.map(plain))
  for (let n = 1; ; n++) if (!taken.has(`layout ${n}`)) return `Layout ${n}`
}

/** Whether another layout of the user's has this name (`id` = the layout being named, null = the built-in one). */
export const nameTaken = (layouts: readonly { id: number | null; name: string; own: boolean }[], id: number | null, name: string): boolean =>
  layouts.some((l) => l.own && l.id !== null && l.id !== id && sameName(l.name, name))

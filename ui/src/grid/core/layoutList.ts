// The grid's saved layouts as the page keeps them between reads from the server.
import type { Layout, Layouts } from '@/lib/server/types'

/** The list with a layout just made in it (it is not read again before the next change to the layout is saved). */
export function withLayout<B>(list: Layouts<B> | undefined, made: Layout<B>): Layouts<B> | undefined {
  if (!list || list.layouts.some((l) => l.id === made.id)) return list
  return { ...list, layouts: [...list.layouts, made] }
}

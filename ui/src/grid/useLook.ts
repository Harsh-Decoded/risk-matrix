// The user's look of every grid (one preference): whether every other row is shaded. How the cursor shows, how
// captions read and which figures flash are not settings: the cursor and the captions look the same everywhere, and a
// column's own format says how it shows a change.
import { usePref } from '@/lib/prefs'

export type LookSettings = { /** every other row shaded */ stripes: boolean }

const DEFAULT_LOOK: LookSettings = { stripes: false }
const isLook = (v: unknown): v is LookSettings => !!v && typeof v === 'object' && typeof (v as LookSettings).stripes === 'boolean'

export const useLookSettings = () => usePref<LookSettings>('grid.look', DEFAULT_LOOK, isLook)

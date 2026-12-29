// The page area. The address names the page, so Back, Forward and bookmarks work. Everything that opens a page (sidebar,
// search, links, messages, shortcuts) calls `workspace.open`; the shell connects the router and reports the page shown.
const RECENT_KEY = 'recent-pages'
const RECENT = 6

const readRecent = (): string[] => {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(RECENT_KEY) ?? '[]')
    return Array.isArray(v) ? v.filter((x) => typeof x === 'string').slice(0, RECENT) : []
  } catch {
    return []
  }
}

let navigate: ((path: string) => void) | null = null
/** the pages shown last, newest first (this browser only) */
let recent = readRecent()

export const workspace = {
  connect(to: typeof navigate) {
    navigate = to
  },
  open: (path: string) => navigate?.(path),
  shown(path: string) {
    if (path === recent[0]) return
    recent = [path, ...recent.filter((p) => p !== path)].slice(0, RECENT)
    try {
      localStorage.setItem(RECENT_KEY, JSON.stringify(recent))
    } catch {
      /* storage off: the list lasts for this tab only */
    }
  },
  recent: () => recent,
}

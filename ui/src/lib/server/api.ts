// The one way to the server: `api` for data, `downloadFile` for a file. Data for the screens goes through TanStack Query
// on top of this. The session itself is a cookie that this program cannot read; what it keeps is who is signed in.
import { createStore } from '@/lib/store'
import type { ProblemBody, Right, SignedInUser } from './types'

/** A request the server refused, or an answer that is not data. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    /** the field that was filled in wrongly, if it was one */
    readonly field: string | null = null,
    /** finds the lines of the server's logs that belong to the request */
    readonly trace: string | null = null,
  ) {
    super(message)
  }
}

type Init = Omit<RequestInit, 'body'> & { json?: unknown }

async function send(path: string, { json, ...init }: Init): Promise<Response> {
  const headers = new Headers(init.headers)
  if (json !== undefined) headers.set('Content-Type', 'application/json')
  const res = await fetch(path, { cache: 'no-store', ...init, headers, body: json === undefined ? undefined : JSON.stringify(json) })
  if (res.ok) return res
  const problem = await problemOf(res)
  if (problem.code === 'not_signed_in') session.end()
  throw problem
}

/** What the server says about a refusal; something between here and the server may have answered instead. */
async function problemOf(res: Response): Promise<ApiError> {
  try {
    const { code, message, field, trace } = (await res.json()) as ProblemBody
    return new ApiError(res.status, code, message, field, trace)
  } catch {
    return new ApiError(res.status, 'no_answer', `The server did not answer as expected (${res.status} ${res.statusText}).`)
  }
}

export async function api<T>(path: string, init: Init = {}): Promise<T> {
  return (await (await send(path, init)).json()) as T
}

/** Fetches a file and saves it under the name the server gives it. */
export async function downloadFile(path: string, init: Init, fallbackName: string): Promise<void> {
  const res = await send(path, init)
  const name = /filename="([^"]+)"/.exec(res.headers.get('Content-Disposition') ?? '')?.[1] ?? fallbackName
  saveBlob(await res.blob(), name)
}

/** Hands a file made on this page, or fetched, to the browser's download. */
export function saveBlob(blob: Blob, name: string): void {
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 10_000)
}

// ───────────────────────────── who is signed in ─────────────────────────────
type Session = {
  user: SignedInUser | null
  /** the server ended the session: too long without use, a change by an administrator, or signed out on another tab */
  hasEnded: boolean
}

const store = createStore<Session>({ user: null, hasEnded: false })
let asked: Promise<void> | null = null

export const session = {
  get: () => store.get().user,
  hasEnded: () => store.get().hasEnded,
  subscribe: store.subscribe,
  /** Asks the server once who is signed in; the first page waits for it. After a failure the next call asks again. */
  start(): Promise<void> {
    asked ??= api<SignedInUser>('/api/session').then(
      (user) => store.set({ user, hasEnded: false }),
      (e: unknown) => {
        if (e instanceof ApiError && e.code === 'not_signed_in') return
        asked = null
        throw e
      },
    )
    return asked
  },
  async signIn(username: string, password: string): Promise<void> {
    const user = await api<SignedInUser>('/api/session', { method: 'POST', json: { username, password } })
    store.set({ user, hasEnded: false })
  },
  /** The page shows the sign-in form at once, whether or not the server can still be reached. */
  signOut(): void {
    void api('/api/session', { method: 'DELETE' }).catch(() => undefined)
    store.set({ user: null, hasEnded: false })
  },
  /** The server no longer knows the session. */
  end(): void {
    if (store.get().user) store.set({ user: null, hasEnded: true })
  },
}

/** Whether the user has the right; of a list, one is enough. */
export function may(user: SignedInUser | null | undefined, wanted: Right | readonly Right[]): boolean {
  const any: readonly Right[] = typeof wanted === 'string' ? [wanted] : wanted
  return !!user && any.some((right) => user.rights.includes(right))
}

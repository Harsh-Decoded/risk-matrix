// What the server answers and what it is sent. `samples.gen.ts` holds one sample of every answer, made by the server's own
// tests, so the type check fails when the two differ.

/** Any value that arrives without a form of its own: preferences, bodies of layouts, the two sides of a change. */
export type JsonValue = string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue }

/** How a request is refused. */
export type ProblemBody = {
  /** for this program; it never changes */
  code: string
  /** for the person */
  message: string
  /** the field that was filled in wrongly, if it was one */
  field: string | null
  /** finds the lines of the server's logs that belong to the request */
  trace: string
}

// ───────────────────────────── who is signed in ─────────────────────────────
export type Right =
  | 'positions.read.own'
  | 'positions.read.all'
  | 'health.read'
  | 'audit.read'
  | 'users.manage'
  | 'layouts.publish'

export type SignedInUser = {
  id: number
  username: string
  display_name: string
  role: string
  role_name: string
  rights: Right[]
}

// ───────────────────────────── users ─────────────────────────────
export type UserLine = {
  id: number
  username: string
  display_name: string
  role: string
  role_name: string
  is_disabled: boolean
  locked_until: string | null
  signed_in_at: string | null
  created_at: string
  /** how many clients the user was given */
  clients: number
  /** how many sessions are open now */
  sessions: number
  version: number
}
export type Users = { users: UserLine[] }

export type RoleLine = {
  code: string
  name: string
  description: string
  /** what the role may do, in words */
  rights: string[]
  sees_all_clients: boolean
}
export type RoleLines = RoleLine[]

export type Added = { id: number }
export type Changed = { version: number }

/** One client of a user; a code that no client has (any more) comes without a name. */
export type ClientOfUser = { code: string; name: string | null }
export type ClientsOfUser = { clients: ClientOfUser[] }

/** Every client of the client list. */
export type ClientName = { code: string; name: string }
export type ClientNames = { clients: ClientName[] }

/** One change of a user, as the server takes it. */
export type UserChange =
  | { display_name: string }
  | { role: string }
  | { password: string }
  | { clients: string[] }
  | 'disable'
  | 'enable'
  | 'unlock'
  | 'sign_out'

// ───────────────────────────── the audit log ─────────────────────────────
export type AuditEntry = {
  id: number
  at: string
  /** nobody was signed in: an attempt to sign in, or a change by the system */
  user: string | null
  address: string | null
  action: string
  action_name: string
  subject: string
  before: JsonValue
  after: JsonValue
  trace: string | null
}
export type AuditEntries = { entries: AuditEntry[]; has_more: boolean }
export type AuditChoices = { users: string[]; actions: { code: string; name: string }[] }

// ───────────────────────────── what people save for themselves ─────────────────────────────
export type Preferences = { preferences: Record<string, JsonValue> }

export type Layout<B = unknown> = {
  id: number
  table: string
  name: string
  /** the name of the user it belongs to */
  owner: string
  is_own: boolean
  is_shared: boolean
  is_for_everyone: boolean
  body: B
  updated_at: string
  updated_by: string
}
export type Layouts<B = unknown> = {
  layouts: Layout<B>[]
  /** the layout the table starts with: the one the user chose, else the one for everybody */
  first: number | null
}

// ───────────────────────────── the state of the system ─────────────────────────────
export type CheckState = 'ok' | 'waiting' | 'warning' | 'failed'
export type Check = { name: string; state: CheckState; detail: string }
export type Program = {
  name: string
  state: CheckState
  problem: string | null
  version: string | null
  started_at: string | null
  checks: Check[]
}
export type Health = { at: string; programs: Program[] }

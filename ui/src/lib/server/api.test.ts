import { afterEach, describe, expect, it, vi } from 'vitest'
import { api, ApiError, may, session } from './api'
import { signedInUser } from './samples.gen'

const answer = (status: number, body: unknown) => vi.stubGlobal('fetch', vi.fn(async () => new Response(typeof body === 'string' ? body : JSON.stringify(body), { status })))
const notSignedIn = { code: 'not_signed_in', message: 'Your session has ended.', field: null, trace: '0af7' }
const refusal = async (path: string) => (await api(path).catch((e: unknown) => e)) as ApiError

afterEach(() => vi.unstubAllGlobals())

describe('api', () => {
  it('gives the reason, the field and the trace of a refusal', async () => {
    answer(400, { code: 'unusable', message: 'Type the name.', field: 'display_name', trace: '0af7' })
    expect(await refusal('/api/users')).toMatchObject({ status: 400, code: 'unusable', message: 'Type the name.', field: 'display_name', trace: '0af7' })
  })
  it('says so when something else than the server answers', async () => {
    answer(502, '<html>')
    expect(await refusal('/api/users')).toMatchObject({ status: 502, code: 'no_answer' })
  })
})

describe('session', () => {
  it('ends when the server no longer knows it, and says so', async () => {
    answer(200, signedInUser)
    await session.signIn('first.user', 'a password')
    expect(session.get()?.username).toBe('first.user')
    answer(401, notSignedIn)
    await refusal('/api/users')
    expect(session.get()).toBeNull()
    expect(session.hasEnded()).toBe(true)
  })
  it('does not say that it ended when the user signed out', async () => {
    answer(200, signedInUser)
    await session.signIn('first.user', 'a password')
    session.signOut()
    expect(session.get()).toBeNull()
    expect(session.hasEnded()).toBe(false)
  })
  it('asks again after the server could not be reached, and takes nobody signed in as an answer', async () => {
    answer(503, { code: 'no_database', message: 'Later.', field: null, trace: '0af7' })
    await expect(session.start()).rejects.toMatchObject({ code: 'no_database' })
    answer(401, notSignedIn)
    await session.start()
    expect(session.get()).toBeNull()
    expect(session.hasEnded()).toBe(false)
  })
})

describe('may', () => {
  it('needs one of the rights', () => {
    const trader = { ...signedInUser, rights: ['positions.read.own' as const] }
    expect(may(trader, 'audit.read')).toBe(false)
    expect(may(trader, ['positions.read.all', 'positions.read.own'])).toBe(true)
    expect(may(null, 'positions.read.own')).toBe(false)
  })
})

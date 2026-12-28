// The signed-in user as React state (`session` in api.ts holds it).
import { useSyncExternalStore } from 'react'
import { session } from './api'

export const useUser = () => useSyncExternalStore(session.subscribe, session.get)

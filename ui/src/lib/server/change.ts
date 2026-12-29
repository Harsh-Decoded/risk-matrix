// A change on the server, and the data that follows from it.
import { useMutation, useQueryClient, type QueryKey } from '@tanstack/react-query'
import { ApiError } from './api'

/**
 * `onDone` runs once everything under `changed` has come again. After a refusal it comes again too, because what the
 * person saw may be old, unless the refusal is about what was typed into a field.
 */
export function useChange<V, R>(changed: QueryKey, run: (wanted: V) => Promise<R>, onDone: (result: R, wanted: V) => void) {
  const client = useQueryClient()
  const refresh = () => client.invalidateQueries({ queryKey: changed })
  return useMutation({
    mutationFn: run,
    onSuccess: async (result, wanted) => {
      await refresh()
      onDone(result, wanted)
    },
    onError: (error) => (error instanceof ApiError && error.field !== null ? undefined : refresh()),
  })
}

/** Somebody else was faster. By now the new state has come. */
export const isOvertaken = (error: unknown) => error instanceof ApiError && error.code === 'changed_meanwhile'

/** What the server says about one field of the form. */
export const faultOf = (error: unknown, field: string) => (error instanceof ApiError && error.field === field ? error.message : null)

/** After a refusal the focus goes to the field that it is about. `id` is the beginning of the ids of the fields. */
export const toTheField = (id: string) => (error: unknown) => {
  if (error instanceof ApiError && error.field) document.getElementById(`${id}-${error.field}`)?.focus()
}

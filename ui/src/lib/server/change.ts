// A change on the server, and the data that follows from it.
import { useMutation, useQueryClient, type QueryKey } from '@tanstack/react-query'

/**
 * `onDone` runs once everything under `changed` has come again. After a refusal it comes again too, because what the
 * person saw may be old.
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
    onError: refresh,
  })
}

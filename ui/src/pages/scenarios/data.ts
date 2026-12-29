import { useQuery } from '@tanstack/react-query'
import { bookNow, useBook } from '@/lib/live/live'
import { api } from '@/lib/server/api'
import type { ScenarioGains } from '@/lib/server/types'

const EVERY = 5_000

/** The gains with the positions as they were when the gains came, so that all figures are of one moment. */
export function useScenarioGains() {
  const { isKnown } = useBook()
  return useQuery({
    // a change of a scenario asks again
    queryKey: ['/api/scenarios', 'gains'],
    queryFn: async ({ signal }) => {
      const gains = await api<ScenarioGains>('/api/scenarios/gains', { signal })
      return { gains, book: bookNow() }
    },
    enabled: isKnown,
    refetchInterval: EVERY,
    // the book is large, and every answer is new anyway
    structuralSharing: false,
  })
}

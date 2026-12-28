// What the grid asks the server for: the saved layouts of a table, and the export of a table as a file.
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { api, downloadFile } from '@/lib/server/api'
import type { Layout, Layouts } from '@/lib/server/types'

type Wanted<B> = Pick<Layout<B>, 'table' | 'name' | 'is_shared' | 'is_for_everyone' | 'body'>

export const layoutsKey = (table: string) => ['layouts', table] as const

export const askLayouts = <B>(table: string) => api<Layouts<B>>(`/api/layouts?table=${encodeURIComponent(table)}`)

export const changeLayout = <B>({ id, ...wanted }: Wanted<B> & { id: number }) => api<Layout<B>>(`/api/layouts/${id}`, { method: 'PUT', json: wanted })

export function useLayouts<B>(table: string) {
  return useQuery({ queryKey: layoutsKey(table), queryFn: () => askLayouts<B>(table), staleTime: 60_000 })
}

export function useLayoutMutations<B>(table: string) {
  const client = useQueryClient()
  const onSuccess = () => client.invalidateQueries({ queryKey: layoutsKey(table) })
  return {
    create: useMutation({ mutationFn: (wanted: Wanted<B>) => api<Layout<B>>('/api/layouts', { method: 'POST', json: wanted }), onSuccess }),
    update: useMutation({ mutationFn: changeLayout<B>, onSuccess }),
    remove: useMutation({ mutationFn: (id: number) => api(`/api/layouts/${id}`, { method: 'DELETE' }), onSuccess }),
    /** null: no choice of the user's own, so the layout for everybody comes first */
    choose: useMutation({ mutationFn: (layout: number | null) => api('/api/chosen-layout', { method: 'PUT', json: { table, layout } }), onSuccess }),
  }
}

export type ExportColumn = { caption: string; type: 'text' | 'number' | 'int'; decimals?: number }
export type ExportRequest = {
  format: 'csv' | 'xlsx'
  /** without its ending */
  filename: string
  columns: ExportColumn[]
  rows: (string | number | null)[][]
}

/** The server makes the file, and writes down who took which table. */
export const exportGrid = (wanted: ExportRequest) => downloadFile('/api/export', { method: 'POST', json: wanted }, `${wanted.filename}.${wanted.format}`)

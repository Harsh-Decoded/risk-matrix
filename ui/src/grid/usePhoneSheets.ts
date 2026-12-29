// Which sheet of the phone's grid is open, and what it is about: that is kept while the sheet slides away. A sheet goes
// with what it is about: the phone's layout, and for a line's sheet the line.
import { useCallback, useMemo, useRef, useState } from 'react'
import { outlived, type PhoneTool } from './core/phoneSheets'

/** `phone`: the grid has the phone's layout; `lines`: the lines in the list, by key. */
export function usePhoneSheets(phone: boolean, lines: ReadonlyMap<string, unknown>) {
  const [tool, setTool] = useState<PhoneTool | null>(null)
  /** the table the columns sheet lists */
  const [table, setTable] = useState(0)
  const [column, setColumn] = useState({ table: 0, col: '', open: false })
  const [line, setLine] = useState({ key: '', open: false })
  const close = useCallback(() => {
    setTool(null)
    setColumn((c) => (c.open ? { ...c, open: false } : c))
    setLine((l) => (l.open ? { ...l, open: false } : l))
  }, [])
  if (outlived({ tool, column, line }, phone, lines)) close()
  // the caption a column's sheet was opened from: the sheet's own way back, when a change there takes that caption away
  const opener = useRef<HTMLElement | null>(null)
  const onColumn = useCallback((table: number, col: string) => {
    opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
    setColumn({ table, col, open: true })
  }, [])
  const columnOpener = useCallback(() => opener.current, [])
  const onDetails = useCallback((key: string) => setLine({ key, open: true }), [])
  /** The columns of a table, from the tools or from one of its columns. */
  const onColumns = useCallback((table: number) => {
    setTable(table)
    setTool('columns')
  }, [])
  return useMemo(
    () => ({ tool, setTool, table, setTable, column, line, close, onColumn, columnOpener, onDetails, onColumns }),
    [tool, table, column, line, close, onColumn, columnOpener, onDetails, onColumns],
  )
}

export type PhoneSheetsState = ReturnType<typeof usePhoneSheets>

// A page in several parts, with a tab for each in the page's toolbar. A part is there only while its tab is picked.
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Separator } from '@/components/ui/separator'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { PageToolbar } from './PageToolbar'

/** `mark` stands beside the label. */
export type PagePart = { value: string; label: string; mark?: ReactNode; content: ReactNode }

type Props = {
  title: string
  parts: readonly PagePart[]
  /** for a page that opens one part out of another; without it the page keeps the picked tab itself */
  tab?: string
  onTab?: (tab: string) => void
}

export function TabbedPage({ title, parts, tab, onTab }: Props) {
  const [own, setOwn] = useState(parts[0]?.value)
  const list = useRef<HTMLDivElement>(null)
  const before = useRef(tab)
  useEffect(() => {
    // the row that opened the other part goes away, and the keyboard would be nowhere
    if (before.current !== tab && !list.current?.contains(document.activeElement)) list.current?.querySelector<HTMLElement>('[role=tab][aria-selected=true]')?.focus()
    before.current = tab
  }, [tab])
  return (
    <Tabs value={tab ?? own} onValueChange={(v) => (onTab ?? setOwn)(String(v))} className="h-full min-h-0 gap-0">
      <h1 className="sr-only">{title}</h1>
      {parts.length > 1 && (
        <PageToolbar>
          <TabsList ref={list} aria-label={`Parts of the page ${title}`}>
            {parts.map(({ value, label, mark }) => (
              <TabsTrigger key={value} value={value}>
                {label}
                {mark}
              </TabsTrigger>
            ))}
          </TabsList>
          <Separator orientation="vertical" className="last:hidden" />
        </PageToolbar>
      )}
      {parts.map(({ value, content }) => (
        // the table inside takes the focus, so the panel itself is no stop of the Tab key
        <TabsContent key={value} value={value} tabIndex={-1} className="flex min-h-0 flex-col gap-2 overflow-y-auto p-2">
          {content}
        </TabsContent>
      ))}
    </Tabs>
  )
}

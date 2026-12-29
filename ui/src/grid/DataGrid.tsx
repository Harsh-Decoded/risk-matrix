// The shared grid. One card: the layout tabs, the toolbar, the filter chips, one scroller for every table in view, the
// status bar. The levels show as bands (the default) or boxed sub-tables, both in the one scroll; every level keeps its
// own columns, filter, sort, formats and style rules. A phone has the same grid and the same layout: taller lines, widths
// fitted to the screen, and one bar with sheets in place of the tabs, the toolbar and the menus (view/phone). A click sets
// the cursor; a row opens on Enter or a double click.
//
// The data path lives in useGridModel; this file holds what the user does with it: the cursor and the selected block,
// opening rows, the column actions from any header, the Columns and Format dialogs, export, the layouts' files, live
// changes and the one small style sheet (crosshair, block, change colours).
import { useCallback, useId, useMemo, useRef, useState, type ReactNode } from 'react'
import { ColumnsDialog } from '@/grid/view/ColumnsDialog'
import { FilterEditor } from '@/grid/view/FilterEditor'
import type { Arranged } from '@/grid/core/columnDraft'
import { filterKindOf, groupsBy } from '@/grid/core/gridColumn'
import type { LevelRow } from '@/grid/core/levels'
import type { DataGridProps } from '@/grid/types'
import { GridCard } from '@/components/app/surfaces'
import { EmptyState, ErrorState, LoadingRows } from '@/components/app/states'
import { useAppearance } from '@/lib/appearance'
import { emptyFilter } from '@/lib/filters'
import { DENSITY_ROW, useDensity, useMarksOff } from '@/lib/prefs'
import { may, saveBlob } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { toast } from '@/lib/toast'
import { useIsMobile } from '@/hooks/use-mobile'
import { useLatest } from '@/hooks/use-latest'
import { useOpener } from '@/hooks/use-opener'
import { bandId, type BandItem } from './core/bands'
import { FLASH_MS } from './core/flashes'
import { openKeys, type Node } from './core/modes'
import { formulaColumns } from './core/formulas'
import { ROWS_TABLE, applyColumns, defaultSheet, sanitizeSheet, setColumn, setFilter, setFormulas, setRules, tableLayout, type SheetBody } from './core/sheet'
import { lineHeightFor, phoneSizes, wideSizes } from './core/sizes'
import { WHOLE_ROW, type StyleRule } from './core/styles'
import { crosshairRules, flashRules, selectionRules, stripeRules, type LitColumn } from './core/styleRules'
import { describeView, readViewFile, viewFile, viewFileName, type ReadFile } from './core/viewFile'
import { useExport } from './useExport'
import { useFit } from './useFit'
import { useFlash } from './useFlash'
import { useLookSettings } from './useLook'
import { useSetPick } from './useLayoutSets'
import { useColumnActions, type DragWidth } from './useColumnActions'
import { useCursor } from './useCursor'
import { countOf, groupsOf } from './core/words'
import { shownLines, useGridModel } from './useGridModel'
import { usePhoneSheets } from './usePhoneSheets'
import { NO_WIDTHS, usePhoneWidths } from './usePhoneWidths'
import { useSheets } from './useSheets'
import { FormatDialog } from './view/FormatDialog'
import { FormulasDialog } from './view/FormulasDialog'
import { GroupByDialog } from './view/GroupByDialog'
import type { ColumnActions } from './view/columnActions'
import { ImportViewsDialog } from './view/ImportViewsDialog'
import { LayoutSetsDialog } from './view/LayoutSetsDialog'
import type { TitleAction } from './view/Line'
import { SheetTabs } from './view/SheetTabs'
import { StatusBar } from './view/StatusBar'
import { textFit, useFontLoads } from './view/measureText'
import { ChipRow } from './view/ChipRow'
import { PhoneBar } from './view/phone/PhoneBar'
import { PhoneSheets } from './view/phone/PhoneSheets'
import type { PhoneUse } from './view/phone/phoneUse'
import { pinnedParts } from './view/phone/pinned'
import { Surface } from './view/Surface'
import type { AnyCol } from './view/tableView'
import { Toolbar } from './view/Toolbar'

const NO_OPEN: ReadonlySet<string> = new Set()

/** A column as the Columns dialog arranges it. */
const forColumnsDialog = ({ id, caption, formula, visible, pinned, join }: AnyCol): Arranged => ({ id, caption, formula, visible, fixed: pinned, join })

export function DataGrid<T>(p: DataGridProps<T>) {
  const { schema, gridId, data, rowKey, entityKey } = p
  const gid = `g${useId().replace(/[^a-zA-Z0-9]/g, '')}`
  const [density] = useDensity(p.defaultDensity ?? 'compact')
  // line heights follow the Appearance text size and UI scale, so the text stays in the middle of its line
  const app = useAppearance()
  const textPx = (Number(app.textSize) * Number(app.scale)) / 100
  const rowH = lineHeightFor(DENSITY_ROW[density], textPx)
  const [look, setLook] = useLookSettings()
  // captions always show whole: every column is at least as wide as its caption, in the faces drawn with now
  const fonts = useFontLoads()
  const measure = useMemo(() => textFit(textPx, `${app.font}|${app.figures}|${app.scale}|${fonts}`), [textPx, app.font, app.figures, app.scale, fonts])
  const mobile = useIsMobile()
  const countWord = p.label ?? 'Rows'
  const title = p.title ?? p.label ?? gridId

  // ── the open layout (a tab) ──
  const levelIds = useMemo(() => new Set(schema.filter(groupsBy).map((c) => c.id)), [schema])
  // what a layout of the rows' table may name: the page's columns
  const schemaIds = useMemo(() => new Set(schema.map((c) => c.id)), [schema])
  const builtin = useMemo(() => ({ ...defaultSheet(), ...p.builtIn }), [p.builtIn])
  const sanitize = useCallback((raw: unknown): SheetBody => sanitizeSheet(raw, levelIds, (table, id) => table !== ROWS_TABLE || schemaIds.has(id)), [levelIds, schemaIds])
  const setPick = useSetPick(gridId)
  const sheets = useSheets(gridId, title, builtin, sanitize, setPick)
  const user = useUser()
  const canPublish = may(user, 'layouts.publish')
  const [setsOpen, setSetsOpen] = useState(false)
  const setsFocus = useOpener(setsOpen)
  const onSets = useCallback(() => setSetsOpen(true), [])
  const { body, setBody } = sheets

  const [open, setOpen] = useState<ReadonlySet<string>>(NO_OPEN)
  const [dragW, setDragW] = useState<DragWidth | null>(null)
  // the user's formula columns are columns of the rows, after the page's own
  const fullSchema = useMemo(() => (body.formulas?.length ? [...schema, ...formulaColumns(body.formulas, schema)] : schema), [schema, body.formulas])
  // on a phone the widths come from what the tables show, found as the lines come, unless the layout sets a column's width
  const [phoneWidths, setPhoneWidths] = useState(NO_WIDTHS)
  const model = useGridModel({
    schema: fullSchema,
    data,
    body,
    setBody,
    countWord,
    open,
    rowKey,
    entityKey,
    stubRow: p.stubRow,
    rowTone: p.rowTone,
    rowMarkKinds: p.rowMarkKinds,
    footer: p.footer,
    footerRows: p.footerRows,
    dragW,
    headFit: mobile ? null : measure.caption,
    phone: mobile ? phoneWidths : null,
  })
  const widths = usePhoneWidths(phoneWidths, model, measure, textPx, mobile)
  if (widths !== phoneWidths) setPhoneWidths(widths)
  const { items, tables, readView, nest, L, levelCols, mode } = model
  const main = useCursor(items, tables)
  const tableCount = tables.length
  const sizes = useMemo(() => (mobile ? phoneSizes(textPx, tableCount) : wideSizes(rowH, tableCount)), [mobile, textPx, rowH, tableCount])
  const phoneSheets = usePhoneSheets(mobile, main.index)
  const { namesOf } = model
  const { onDetails } = phoneSheets
  const phone = useMemo((): PhoneUse<T> | undefined => (mobile ? { namesOf, onDetails } : undefined), [mobile, namesOf, onDetails])
  const captionOf = useCallback((id: string) => fullSchema.find((c) => c.id === id)?.header ?? id, [fullSchema])

  const [formulasOpen, setFormulasOpen] = useState(false)
  const formulasFocus = useOpener(formulasOpen)
  const onFormulas = useCallback(() => setFormulasOpen(true), [])

  // ── the filter editor of a table (conditions in groups, saved filter sets) ──
  const [filterOf, setFilterOf] = useState<number | null>(null)
  const filterFocus = useOpener(filterOf !== null)
  const filterTable = filterOf !== null ? tables[filterOf] : undefined
  const filterFields = useMemo(
    () => (filterTable ? filterTable.all.filter((c) => !c.locked && c.source.value).map((c) => ({ id: c.id, caption: c.header, kind: filterKindOf(c.kind) })) : []),
    [filterTable],
  )
  const onFilter = useCallback((t: number) => setFilterOf(t), [])

  // ── live changes: the figures of the columns that show their changes, compared once per data ──
  const keyOfNode = useCallback((n: Node<T>) => (n.level ? n.level.key : n.row !== undefined && rowKey ? rowKey(n.row) : undefined), [rowKey])
  const watch = useMemo(() => [...new Set(tables.flatMap((t) => t.cols).filter((c) => c.changes).map((c) => c.id))], [tables])
  const linesShown = useCallback(() => shownLines(items), [items])
  const flashView = useMemo(() => [readView, p.viewKey], [readView, p.viewKey])
  const flash = useFlash({ data, tables, view: flashView, watch, lines: linesShown, keyOf: keyOfNode })

  // ── dialogs: Group by, a table's columns, a column's format, layouts from a file ──
  const [groupOpen, setGroupOpen] = useState(false)
  // a window opened from the phone's tools gives the focus back to their button (the sheet it came from is gone)
  const toolsRef = useRef<HTMLButtonElement>(null)
  const fromTools = () => toolsRef.current ?? true
  const groupFocus = useOpener(groupOpen)
  // the table stays named while the window closes
  const [columnsWin, setColumnsWin] = useState({ table: 0, open: false })
  const columnsFocus = useOpener(columnsWin.open)
  const onColumns = useCallback((t: number) => setColumnsWin({ table: t, open: true }), [])
  const [formatOf, setFormatOf] = useState<{ table: number; col: string } | null>(null)
  const [reading, setReading] = useState<Extract<ReadFile, { views: unknown }> | null>(null)

  // ── the levels: changing them closes every open row (their keys are paths through the old ones) ──
  const onLevels = useCallback(
    (ids: string[]) => {
      setOpen(NO_OPEN)
      setBody((b) => ({ ...b, levels: ids }))
    },
    [setBody],
  )

  // ── column changes from any header ──
  const [lit, setLit] = useState<LitColumn | null>(null)
  const onLit = useCallback<ColumnActions['lit']>((t, col, band) => setLit(col ? { table: t, col, band } : null), [])
  const onFormat = useCallback((table: number, col: string) => setFormatOf({ table, col }), [])
  const widthsOf = useFit(gid, model, measure)
  // a column of the screen, or a formula column of the layout's own, may be a level
  const canGroup = useMemo(() => (body.formulas?.length ? new Set([...levelIds, ...body.formulas.map((f) => f.id)]) : levelIds), [levelIds, body.formulas])
  const actions = useColumnActions({ tables, setBody, widthsOf, canGroup, levels: body.levels, onDrag: setDragW, onLevels, lit: onLit, open: phoneSheets.onColumn, columns: onColumns, formulas: onFormulas, format: onFormat })

  // ── opening and activating lines. The lines' handlers read the lines as they are now and stay the same themselves: a
  // handler that changed with every live tick would draw every line again ──
  const now = useLatest({ items, index: main.index })
  const lineOf = useCallback((key: string) => now.current.items[now.current.index.get(key) ?? -1], [now])
  const toggle = useCallback(
    (key: string) => {
      const it = lineOf(key)
      if (it?.kind !== 'row' || !it.canOpen) return
      setOpen((prev) => {
        const next = new Set(prev)
        if (next.has(key)) next.delete(key)
        else next.add(key)
        return next
      })
    },
    [lineOf],
  )
  const { onRowClick, rowMenu } = p
  const activate = useCallback(
    (key: string) => {
      const it = lineOf(key)
      if (it?.kind !== 'row') return
      if (it.row.level) {
        if (it.canOpen) toggle(key)
        return
      }
      if (it.row.row !== undefined) onRowClick?.(it.row.row)
    },
    [lineOf, toggle, onRowClick],
  )
  // a group of one whole client stands for the client in the row menu (Client window …)
  const { standsFor } = model
  const nodeMenu = useMemo(
    () =>
      rowMenu
        ? (n: Node<T>) => {
            const row = n.row ?? (n.level && standsFor(n.level))
            return row !== undefined ? rowMenu(row) : []
          }
        : undefined,
    [rowMenu, standsFor],
  )

  // ── export: the grid's own table or a sub-table, alone or with every level below it ──
  const { exporting, exportTop, exportUnder } = useExport(model, gridId)
  const exportOwn = useCallback((g: LevelRow<T>) => (g.path.length >= L ? null : 'Its table only'), [L])
  const exportMenu = useMemo(() => ({ own: exportOwn, run: exportUnder }), [exportOwn, exportUnder])
  const onTitle = useCallback(
    (item: BandItem<Node<T>>, action: TitleAction) => {
      if (action === 'columns') return onColumns(item.table)
      // the title as it is now: the line may have been drawn before the last tick, with its row elsewhere in the list
      const title = lineOf(item.key)
      const owner = title?.kind === 'title' ? now.current.items[title.owner] : undefined
      const g = owner?.kind === 'row' ? owner.row.level : undefined
      if (g) exportUnder(g, action === 'export-below')
    },
    [now, lineOf, exportUnder, onColumns],
  )

  // ── layouts as files ──
  const { views: viewsOf } = sheets
  const exportViews = useCallback(
    (all: boolean, id?: number | null) => {
      const views = viewsOf(all, id)
      // a tab deleted while its menu was open has nothing to write
      if (!views.length) return
      saveBlob(new Blob([JSON.stringify(viewFile(gridId, views), null, 1)], { type: 'application/json' }), viewFileName(title, views))
    },
    [viewsOf, gridId, title],
  )
  const importViews = useCallback(
    (text: string) => {
      const read = readViewFile(text, gridId, sanitize, (id) => schemaIds.has(id), captionOf)
      if ('error' in read) toast.push({ tone: 'warn', title: 'Layouts not read', body: read.error })
      else setReading(read)
    },
    [gridId, sanitize, schemaIds, captionOf],
  )

  // ── the style sheet: shading, the crosshair while the grid has the focus (its column inside the cursor's band), the
  // selected block (it stays, with its figures in the status bar), change colours ──
  const cursorItem = main.focused && main.cursor ? items[main.index.get(main.cursor.key) ?? -1] : undefined
  const cross = crosshairRules(gid, main.cursor && cursorItem ? { row: cursorItem.key, table: cursorItem.table, band: bandId(cursorItem), col: main.cursor.col } : null, lit)
  const changeRules = useMemo(() => flashRules(gid, FLASH_MS), [gid])
  const styleText = [
    look.stripes ? stripeRules(gid) : '',
    cross.bands,
    main.block ? selectionRules(gid, main.block.table, main.block.cols.map((c) => c.id)) : '',
    cross.cell,
    changeRules,
  ].join('\n')

  // ── row marks: one switch per kind, the user's (every grid) ──
  const [marksOffList, setMarksOff] = useMarksOff()
  const marksOffKey = marksOffList.join('\u0001')
  const marksOff = useMemo(() => (marksOffKey ? marksOffKey.split('\u0001') : []), [marksOffKey])
  const marks = useMemo(() => (p.rowMarkKinds ?? []).map((k) => ({ id: k.id, label: k.label, on: !marksOff.includes(k.id) })), [p.rowMarkKinds, marksOff])

  // ── the toolbar's inputs, kept the same across live ticks (the toolbar redraws only when one of them changes) ──
  const toolLevels = useMemo(() => levelCols.map((c) => ({ id: c.id, header: c.header })), [levelCols])
  const toolLevelOptions = useMemo(() => model.levelChoices.map((c) => ({ value: c.id, label: c.header })), [model.levelChoices])
  // the tables the Columns tool arranges: every level's and the rows'
  const columnTables = useMemo(
    () => tables.map((t) => ({ index: t.index, label: `${t.key === ROWS_TABLE ? countWord : (levelCols[t.index]?.header ?? 'Level')} table` })),
    [tables, countWord, levelCols],
  )
  /** A window that works on one table names it when the grid has several. */
  const titleFor = (what: string, t: number) => (columnTables.length > 1 ? `${what}: ${columnTables[t]?.label ?? ''}` : what)
  const onMode = useCallback(
    (m: SheetBody['sub']) => {
      setOpen(NO_OPEN)
      setBody((b) => ({ ...b, sub: m }))
    },
    [setBody],
  )
  const onCollapseAll = useCallback(() => setOpen(NO_OPEN), [])
  const onGroupBy = useCallback(() => setGroupOpen(true), [])
  // the preference setters are new on every draw: the toolbar gets stable handlers that call the latest
  const setters = useLatest({ setMarksOff, setLook })
  const onMark = useCallback((id: string, on: boolean) => setters.current.setMarksOff(on ? marksOff.filter((x) => x !== id) : [...marksOff, id]), [marksOff, setters])
  const onLook = useCallback((s: Parameters<typeof setLook>[0]) => setters.current.setLook(s), [setters])
  const onMoney = useCallback(
    (u: NonNullable<SheetBody['money']> | 'rupees') =>
      setBody((b) => {
        const next: SheetBody = { ...b, money: u }
        if (u === 'rupees') delete next.money
        return next
      }),
    [setBody],
  )
  const latestNest = useLatest(nest)
  const onOpenTo = useCallback((depth: number) => setOpen(openKeys(latestNest.current, depth)), [latestNest])

  const empty: ReactNode = p.error ? (
    <ErrorState error={p.error} what="The server could not build these rows" className="m-2 w-auto" />
  ) : p.loading ? (
    <LoadingRows rowHeight={rowH} />
  ) : (
    <EmptyState title={p.empty ?? 'No rows'} />
  )
  const formatTable = formatOf ? tables[formatOf.table] : undefined
  const formatCol = formatOf ? formatTable?.all.find((c) => c.id === formatOf.col) : undefined
  const columnsTable = tables[columnsWin.table]
  const columnsList = useMemo(() => (columnsTable ? columnsTable.all.filter((c) => !c.locked).map(forColumnsDialog) : []), [columnsTable])
  const sameRule = (r: StyleRule, col: string) => r.when.field === col && (r.column === col || r.column === WHOLE_ROW)

  // on a phone the bar under the rows names the line picked by what its pinned cells say
  const pickedItem = mobile && main.cursor ? items[main.index.get(main.cursor.key) ?? -1] : undefined
  const pickedTable = pickedItem ? tables[pickedItem.table] : undefined
  const picked =
    pickedItem?.kind === 'row' && pickedTable
      ? { name: pinnedParts(pickedTable, pickedItem.row, namesOf).map((x) => x.text).join(', '), onDetails: () => onDetails(pickedItem.key) }
      : undefined

  return (
    <GridCard className="h-full min-h-0 min-w-0">
      {p.header}
      {mobile ? (
        <PhoneBar
          layout={sheets.tabs.find((t) => t.id === sheets.active)?.name ?? 'Built-in'}
          unsaved={sheets.marked(sheets.active)}
          onLayouts={() => phoneSheets.setTool('layouts')}
          onCollapseAll={L ? onCollapseAll : undefined}
          anyOpen={open.size > 0}
          filtered={model.filters.length > 0}
          onFilter={() => phoneSheets.setTool('filter')}
          onTools={() => phoneSheets.setTool('tools')}
          toolsRef={toolsRef}
        />
      ) : (
        <>
          <SheetTabs sheets={sheets} onExport={exportViews} onImport={importViews} onSets={onSets} canPublish={canPublish} />
          <Toolbar
            mode={mode}
            levels={toolLevels}
            onGroupBy={onGroupBy}
            onCollapseAll={onCollapseAll}
            columnTables={columnTables}
            onColumns={onColumns}
            onFormulas={onFormulas}
            onFilter={onFilter}
            filtered={model.filters.length > 0}
            look={look}
            onLook={onLook}
            marks={marks}
            onMark={onMark}
            onReset={sheets.reset}
            money={body.money ?? 'rupees'}
            onMoney={onMoney}
            onExport={exportTop}
            exporting={exporting}
            extra={p.toolbarExtra}
          />
        </>
      )}
      <ChipRow filters={model.filters} setBody={setBody} oneLine={mobile} />
      <Surface
        gid={gid}
        label={title}
        boxed={mode === 'boxes'}
        items={items}
        index={main.index}
        tables={tables}
        ranges={model.ranges}
        headTable={model.headTable}
        sizes={sizes}
        foot={model.totals}
        footOf={model.footOf}
        markOf={model.markOfNode}
        flash={flash}
        cursor={main.cursor}
        selected={main.selected}
        styleText={styleText}
        actions={actions}
        filterFor={model.filterFor}
        onMove={main.onMove}
        onPick={main.onPick}
        onToggle={toggle}
        onOpenTo={L ? onOpenTo : undefined}
        onActivate={activate}
        onSelectAll={main.selectAll}
        onCopy={main.copy}
        onEscape={main.clear}
        onFocusChange={main.setFocused}
        onEnter={() => {
          if (!main.cursor) main.onMove('down', false, 1)
        }}
        rowMenu={nodeMenu}
        onTitle={onTitle}
        exportUnder={exportMenu}
        empty={empty}
        phone={phone}
        className="flex-1"
      />
      <StatusBar
        rows={`${countOf(model.rowsCount, countWord.toLowerCase())}${L ? `, ${groupsOf(nest?.top().length ?? 0, levelCols[0]?.header ?? '')}` : ''}`}
        note={sheets.readOnly && sheets.unsaved ? 'Shared layout: your changes are not saved. Copy it to keep them.' : undefined}
        stats={main.stats}
        picked={main.stats ? undefined : picked}
      />
      {mobile && (
        <PhoneSheets
          state={phoneSheets}
          model={model}
          index={main.index}
          tables={columnTables}
          sheets={sheets}
          actions={actions}
          look={{ look, onLook, marks, onMark, money: body.money ?? 'rupees', onMoney }}
          onSets={onSets}
          onGroupBy={onGroupBy}
          formulas={body.formulas?.length ?? 0}
          onFormulas={onFormulas}
          onConditions={onFilter}
          rowMenu={nodeMenu}
          exporting={exporting}
          onExport={exportTop}
          onExportUnder={exportUnder}
          extra={p.toolbarExtra}
        />
      )}
      {formulasOpen && (
        <FormulasDialog formulas={body.formulas ?? []} fields={schema} onChange={(f) => setBody((b) => setFormulas(b, f))} onClose={() => setFormulasOpen(false)} finalFocus={mobile ? fromTools : formulasFocus} />
      )}
      {filterTable && filterOf !== null && (
        <FilterEditor
          open
          onOpenChange={(o) => {
            if (!o) setFilterOf(null)
          }}
          finalFocus={mobile ? fromTools : filterFocus}
          title={titleFor('Filter', filterOf)}
          about={
            filterTable.key === ROWS_TABLE
              ? `Only the ${countWord.toLowerCase()} that match stay, and every total counts those only. Each group matches all or any of its lines.`
              : 'Only the lines of this table that match stay. Each group matches all or any of its lines.'
          }
          // one list of saved filter sets per table, in a short id (the sets' id is cut at 64 characters)
          gridId={`${gridId}.${filterTable.key.replace(/^level\./, '')}`}
          filter={tableLayout(body, filterTable.key).filter ?? emptyFilter()}
          onApply={(g) => setBody((b) => setFilter(b, filterTable.key, () => g))}
          fields={filterFields}
          domain={(field) => (model.filterFor(filterOf, field)?.entries() ?? []).map((e) => (e.value === null ? '' : e.value))}
          captionOf={(field) => filterTable.all.find((c) => c.id === field)?.header ?? field}
          user={user}
        />
      )}
      <LayoutSetsDialog open={setsOpen} onOpenChange={setSetsOpen} finalFocus={mobile ? fromTools : setsFocus} user={user} autoSave={sheets.autoSave} onAutoSave={sheets.setAutoSave} />
      <GroupByDialog
        open={groupOpen}
        onOpenChange={setGroupOpen}
        finalFocus={mobile ? fromTools : groupFocus}
        mode={mode}
        onMode={onMode}
        levels={toolLevels}
        options={toolLevelOptions}
        onLevels={onLevels}
        onOpenTo={onOpenTo}
        quiet={mobile}
      />
      <ColumnsDialog
        title={titleFor('Columns', columnsWin.table)}
        open={columnsWin.open}
        onOpenChange={(o) => setColumnsWin((w) => ({ ...w, open: o }))}
        finalFocus={columnsFocus}
        columns={columnsList}
        onApply={(base, draft) => {
          if (columnsTable) setBody((b) => applyColumns(b, columnsTable.key, base, draft))
        }}
      />
      {formatTable && formatCol && (
        <FormatDialog
          col={formatCol}
          samples={items.flatMap((it) => {
            if (it.kind !== 'row' || it.table !== formatTable.index) return []
            const v = formatTable.value(it.row, formatCol)
            return typeof v === 'number' ? [v] : []
          })}
          words={items.flatMap((it) => {
            if (it.kind !== 'row' || it.table !== formatTable.index) return []
            const v = formatTable.value(it.row, formatCol)
            return typeof v === 'string' ? [v] : []
          })}
          rules={(tableLayout(body, formatTable.key).rules ?? []).filter((r) => sameRule(r, formatCol.id))}
          onClose={() => setFormatOf(null)}
          onApply={(format, rules: StyleRule[]) =>
            setBody((b) => {
              const others = (tableLayout(b, formatTable.key).rules ?? []).filter((r) => !sameRule(r, formatCol.id))
              return setRules(setColumn(b, formatTable.key, formatCol.id, { format }), formatTable.key, [...others, ...rules])
            })
          }
        />
      )}
      {reading && (
        <ImportViewsDialog
          views={reading.views}
          otherGrid={reading.otherGrid}
          describe={(v) =>
            describeView(v.body, captionOf, (table) =>
              table === ROWS_TABLE ? schema.filter((c) => !c.locked && (tableLayout(v.body, table).columns?.find((x) => x.id === c.id)?.visible ?? !c.defaultHidden)).length : 0,
            )
          }
          onAdd={(views) => void sheets.addViews(views)}
          onReplace={(v) => setBody(() => v.body)}
          onClose={() => setReading(null)}
        />
      )}
    </GridCard>
  )
}

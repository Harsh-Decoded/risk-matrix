// The columns of the analysis, one for each scenario among them, and of the list of scenarios.
import { ordered, type OrderEntry } from '@/grid/core/columnOrder'
import type { GridColumn } from '@/grid/core/gridColumn'
import { levelTable, ROWS_TABLE, type SheetBody } from '@/grid/core/sheet'
import { clientColumns } from '@/grid/schemas/clientColumns'
import { positionColumns } from '@/grid/schemas/positionColumns'
import type { DeskLine } from '@/lib/server/types'
import { countsInWorstCase, ownMoves, percent, scenarioHeader, scenarioInWords } from './lines'
import { underlyingOf, unitOf, type ScenarioRow } from './rules'

type Column = GridColumn<ScenarioRow>

/** A layout of a user stays valid while a scenario keeps its name. */
function idsOf(scenarios: readonly DeskLine[]): string[] {
  const seen = new Map<string, number>()
  return scenarios.map(({ name = '' }) => {
    const id = `scenario.${name.toLowerCase().replaceAll(/[^a-z0-9]+/g, '_')}`
    const before = seen.get(id) ?? 0
    seen.set(id, before + 1)
    return before === 0 ? id : `${id}.${before + 1}`
  })
}

const amount = { kind: 'number', decimals: 0, money: true, colour: 'pnl', width: 130 } as const

/** Two lines with the same scenarios give the same columns. */
export function analysisSchema(scenarios: readonly DeskLine[]): Column[] {
  const ids = idsOf(scenarios)
  const headers = scenarios.map(scenarioHeader)
  const ofScenarios = scenarios.map((line, i): Column => ({ ...amount, id: ids[i] ?? '', header: headers[i] ?? '', value: (r) => r.figures[i] ?? null, hint: scenarioInWords(line) }))
  const columns: Column[] = [
    ...positionColumns,
    ...clientColumns,
    ...ofScenarios,
    {
      ...amount,
      id: 'worst_case',
      header: 'Worst case',
      entity: true,
      entityPart: underlyingOf,
      value: (r) => r.worstCase,
      hint: 'Of a client in an underlying: the scenario with the largest loss, among those that count. Several underlyings add up, as if each had its own worst day.',
    },
    { id: 'worst_scenario', header: 'Worst scenario', width: 150, unitOf, value: (r) => (r.worstOf === null ? null : (headers[r.worstOf] ?? null)) },
    {
      id: 'unknown',
      header: 'Not known',
      kind: 'int',
      width: 95,
      value: (r) => (r.isUnknown ? 1 : null),
      hint: 'Positions whose price, volatility or currency rate is missing. No sum has them.',
    },
  ]
  const order: OrderEntry[] = [['client'], ['name'], ['scrip'], ['net'], ['price'], ['mtm'], ...ids.map((id): OrderEntry => [id]), ['worst_case'], ['worst_scenario'], ['unknown'], ['margin'], ['funds']]
  return ordered(columns, order)
}

const shown = (isShown: boolean, ...ids: string[]) => ids.map((id) => ({ id, visible: isShown }))
const worstFirst = [{ id: 'worst_case', desc: false }]

/** Clients, the underlyings of each and their positions, the largest loss first. */
export const byClient: Partial<SheetBody> = {
  levels: ['client', 'underlying'],
  tables: {
    [levelTable('client')]: { columns: shown(false, 'net', 'price', 'worst_scenario'), sorting: worstFirst },
    [levelTable('underlying')]: { columns: [...shown(false, 'name', 'price', 'funds'), ...shown(true, 'worst_scenario')], sorting: worstFirst },
    [ROWS_TABLE]: { columns: shown(false, 'name', 'worst_case', 'worst_scenario', 'funds') },
  },
}

const change = (id: 'price' | 'volatility', header: string): GridColumn<DeskLine> => ({
  id,
  header,
  kind: 'number',
  width: 130,
  value: (l) => Number(l[id] ?? '0'),
  render: (l) => percent(l[id]),
})

export const scenariosSchema: GridColumn<DeskLine>[] = [
  { id: 'name', header: 'Name', width: 220, value: (l) => l.name ?? null },
  change('price', 'Price'),
  change('volatility', 'Volatility'),
  { id: 'counts', header: 'In the worst case', width: 130, value: (l) => (countsInWorstCase(l) ? 'Yes' : 'No') },
  {
    id: 'own',
    header: 'Underlyings with their own move',
    width: 420,
    value: (l) => ownMoves(l).map((m) => `${m.symbol} ${percent(m.price)}, volatility ${percent(m.volatility)}`).join('; ') || null,
  },
]

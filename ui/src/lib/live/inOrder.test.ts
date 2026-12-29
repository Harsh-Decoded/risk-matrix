import { expect, it, vi } from 'vitest'
import { InOrder } from './inOrder'

const packed = async (text: string) => new Blob([await new Response(new Blob([text]).stream().pipeThrough(new CompressionStream('deflate-raw'))).arrayBuffer()])

it('x4 opens a packed message, and nothing overtakes it', async () => {
  const told: string[] = []
  const messages = new InOrder((text) => told.push(text), vi.fn<() => void>())
  messages.take('first')
  expect(told, 'a text goes on at once').toEqual(['first'])
  messages.take(await packed('second'.repeat(1_000)))
  messages.take('third')
  messages.take(await packed('fourth'))
  await vi.waitFor(() => expect(told).toHaveLength(4))
  expect(told).toEqual(['first', 'second'.repeat(1_000), 'third', 'fourth'])
  messages.take('fifth')
  expect(told).toHaveLength(5)
})

it('a damaged message ends the connection, and what came after it is not used', async () => {
  const [hand, broken] = [vi.fn<(text: string) => void>(), vi.fn<() => void>()]
  const messages = new InOrder(hand, broken)
  messages.take(new Blob(['not packed']))
  messages.take('later')
  await vi.waitFor(() => expect(broken).toHaveBeenCalledTimes(1))
  expect(hand).not.toHaveBeenCalled()
})

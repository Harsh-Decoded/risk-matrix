import { describe, expect, it } from 'vitest'
import { createStore } from './store'

describe('createStore', () => {
  it('tells its readers about a change, not about the same value again', () => {
    const store = createStore('all')
    let calls = 0
    const off = store.subscribe(() => calls++)
    store.set('new')
    store.set('new')
    expect([store.get(), calls]).toEqual(['new', 1])
    off()
    store.set('all')
    expect([store.get(), calls]).toEqual(['all', 1])
  })
})

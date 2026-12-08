import { describe, expect, it } from 'vitest'

import type { Cost, MaterialSummary, Writer } from '@/api'
import { compileCommand, costLine, dollars, making, pickedLine, runsOf, stateLine, wordOf } from '@/stories'

const cost = (over: Partial<Cost> & { input?: number; output?: number } = {}): Cost => ({
  tokens: { input: over.input ?? 0, output: over.output ?? 0, cache_write: 0, cache_read: 0 },
  micros: over.micros ?? 0,
  subscription: over.subscription ?? false,
  unpriced: over.unpriced ?? false,
})

const material = (over: Partial<MaterialSummary>): MaterialSummary => ({
  id: 1,
  template: 'story',
  version: 1,
  state: 'waiting',
  asked_at: '2026-12-08T10:00:00Z',
  built_at: null,
  title: null,
  new_words: [],
  error: null,
  attempts: 0,
  cost: cost(),
  text_id: null,
  ...over,
})

const api: Writer = { provider: 'api', api: true, model: 'claude-opus-5-5' }
const desk: Writer = { provider: 'desk', api: false, model: 'claude-opus-5-5' }

describe('the cost of a story', () => {
  it('says the API’s money to the tenth of a cent under a dollar, to the cent over', () => {
    expect(dollars(52_000)).toBe('$0.052')
    expect(dollars(1_250_000)).toBe('$1.25')
    expect(dollars(400)).toBe('under $0.001')
    expect(dollars(0)).toBe('$0.000')
  })

  it('counts every token and says the money only when money was spent', () => {
    expect(costLine(cost({ input: 3_000, output: 2_000, micros: 52_000 }))).toBe('5,000 tokens · $0.052')
    expect(costLine(cost({ input: 3_000, output: 2_000, subscription: true }))).toBe('5,000 tokens on your Claude subscription')
    expect(costLine(cost({ input: 1, output: 1, micros: 30_000, subscription: true }))).toBe(
      '2 tokens · $0.030, some of them on your Claude subscription',
    )
    expect(costLine(cost())).toBe('Nothing spent yet')
    expect(costLine(cost({ input: 10, unpriced: true }))).toContain('without a known price')
  })
})

describe('what a story is doing', () => {
  it('says who it waits for', () => {
    expect(stateLine(material({}), api)).toBe('Waiting for Claude')
    expect(stateLine(material({}), desk)).toBe('Waiting for your computer to write it')
    expect(stateLine(material({ attempts: 2 }), desk)).toBe('Refused 2 times, waiting to be written again')
    expect(stateLine(material({ state: 'compiling', attempts: 1 }), api)).toBe('Being written again (reply 2)')
    expect(stateLine(material({ state: 'accepted' }), api)).toBe('Taken: in your texts')
  })

  it('is being made while it waits or is written, and only then', () => {
    expect(making('waiting') && making('compiling')).toBe(true)
    expect(['ready', 'failed', 'accepted', 'dismissed'].some((state) => making(state as never))).toBe(false)
  })
})

describe('a sentence cut at its new words', () => {
  it('marks each new word where it stands, by character', () => {
    expect(runsOf({ text: 'Tom has a key.', marks: [{ start: 10, length: 3, word: 0 }] })).toEqual([
      { text: 'Tom has a ', word: null },
      { text: 'key', word: 0 },
      { text: '.', word: null },
    ])
    // A character past the basic plane counts once, as the server counts it.
    expect(runsOf({ text: '😀 a key', marks: [{ start: 4, length: 3, word: 2 }] })).toEqual([
      { text: '😀 a ', word: null },
      { text: 'key', word: 2 },
    ])
  })

  it('leaves a mark that does not fit as plain text', () => {
    expect(runsOf({ text: 'a key', marks: [{ start: 3, length: 9, word: 0 }] })).toEqual([{ text: 'a key', word: null }])
  })
})

it('says the words a story put in the deck as words, not ids', () => {
  expect(wordOf('en:key')).toBe('key')
  expect(wordOf('en:turn off')).toBe('turn off')
  expect(pickedLine(['en:at', 'en:room', 'en:family'])).toBe('at, room and family are in your deck, met in the story.')
  expect(pickedLine(['en:key'])).toBe('key is in your deck, met in the story.')
  expect(pickedLine([])).toBe('Its new words were in your deck already.')
})

it('gives the command as the stand is reached from here', () => {
  expect(compileCommand('http://pi:8086')).toBe('hilvan compile --stand http://pi:8086')
})

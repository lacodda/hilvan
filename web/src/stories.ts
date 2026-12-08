import type { Cost, MaterialState, MaterialSummary, StoryLine, Writer } from '@/api'

/** Whether a material is still being written: asked for, or in the writer's hands. */
export function making(state: MaterialState): boolean {
  return state === 'waiting' || state === 'compiling'
}

/** Every token a material took, of every kind. */
export function tokensOf(cost: Cost): number {
  const { input, output, cache_write, cache_read } = cost.tokens
  return input + output + cache_write + cache_read
}

/** Dollars from millionths of one: cents for a story, a third digit while it is under a dollar. */
export function dollars(micros: number): string {
  if (micros > 0 && micros < 1_000) return 'under $0.001'
  return `$${(micros / 1_000_000).toFixed(micros < 1_000_000 ? 3 : 2)}`
}

/**
 * What a material cost, as its card says it: tokens always, and money where
 * money was spent. A subscription's tokens are not money spent here - Claude
 * Code's own estimate of them is not what the learner pays.
 */
export function costLine(cost: Cost): string {
  const tokens = tokensOf(cost)
  if (tokens === 0) return 'Nothing spent yet'
  const counted = `${tokens.toLocaleString('en-US')} tokens`
  const paid = cost.micros > 0 ? ` · ${dollars(cost.micros)}` : ''
  const subscription = cost.subscription ? (cost.micros > 0 ? ', some of them on your Claude subscription' : ' on your Claude subscription') : ''
  const unpriced = cost.unpriced ? ' (a model without a known price wrote some)' : ''
  return `${counted}${paid}${subscription}${unpriced}`
}

/** What a material is doing, said for the list. */
export function stateLine(material: MaterialSummary, writer: Writer): string {
  switch (material.state) {
    case 'waiting':
      if (material.attempts > 0) return `Refused ${material.attempts === 1 ? 'once' : `${material.attempts} times`}, waiting to be written again`
      return writer.provider === 'api' ? 'Waiting for Claude' : 'Waiting for your computer to write it'
    case 'compiling':
      return material.attempts > 0 ? `Being written again (reply ${material.attempts + 1})` : 'Being written'
    case 'ready':
      return 'Ready to read'
    case 'failed':
      return 'Given up'
    case 'accepted':
      return 'Taken: in your texts'
    case 'dismissed':
      return 'Set aside'
  }
}

/** A piece of a sentence: plain text, or one of the story's new words by its index. */
export interface Run {
  text: string
  word: number | null
}

/**
 * A sentence cut at its new words. Marks count characters, not UTF-16
 * units, hence `Array.from`; a mark that does not fit where it is said to be
 * is left as plain text rather than cut wrong.
 */
export function runsOf(line: StoryLine): Run[] {
  const chars = Array.from(line.text)
  const runs: Run[] = []
  let at = 0
  for (const mark of [...line.marks].sort((a, b) => a.start - b.start)) {
    if (mark.start < at || mark.start + mark.length > chars.length || mark.length <= 0) continue
    if (mark.start > at) runs.push({ text: chars.slice(at, mark.start).join(''), word: null })
    runs.push({ text: chars.slice(mark.start, mark.start + mark.length).join(''), word: mark.word })
    at = mark.start + mark.length
  }
  if (at < chars.length) runs.push({ text: chars.slice(at).join(''), word: null })
  return runs
}

/** A word as the learner reads it, from its id: `en:key` is "key". */
export function wordOf(id: string): string {
  return id.slice(id.indexOf(':') + 1)
}

/** What taking a story put in the deck, as a sentence. */
export function pickedLine(picked: readonly string[]): string {
  if (picked.length === 0) return 'Its new words were in your deck already.'
  const words = picked.map(wordOf)
  const listed = words.length === 1 ? words[0]! : `${words.slice(0, -1).join(', ')} and ${words.at(-1)!}`
  return `${listed} ${words.length === 1 ? 'is' : 'are'} in your deck, met in the story.`
}

/** The command that writes what the stand waits for, as this page is reached. */
export function compileCommand(origin: string): string {
  return `hilvan compile --stand ${origin}`
}

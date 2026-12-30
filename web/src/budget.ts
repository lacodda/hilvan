/** The ElevenLabs budget and the engines, said the way a person would. */

import type { Budget, EngineState, Permission, VoicesScreen } from '@/api'

const day = new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric' })
const count = new Intl.NumberFormat('en')

/** "20,000 of 30,000 credits left". */
export function remainingLine(budget: Budget): string {
  return `${count.format(budget.remaining)} of ${count.format(budget.limit)} credits left`
}

/**
 * Whether the credits last, and until when.
 *
 * The one question worth asking before a lesson: will this period's credits
 * hold until they start over? Said as a date, because "34.2 days" is a sum
 * the learner would have to do.
 */
export function forecastLine(budget: Budget): string {
  const reset = budget.resets_at ? day.format(new Date(budget.resets_at)) : null
  if (budget.runs_out_at === null) {
    return reset ? `Nothing spent lately - they last until the reset on ${reset}.` : 'Nothing spent lately.'
  }
  const out = day.format(new Date(budget.runs_out_at))
  if (budget.lasts) {
    return reset ? `At ${Math.round(budget.per_day)} a day they last until the reset on ${reset}.` : `At ${Math.round(budget.per_day)} a day they last until ${out}.`
  }
  return reset
    ? `At ${Math.round(budget.per_day)} a day they run out around ${out}, before the reset on ${reset}.`
    : `At ${Math.round(budget.per_day)} a day they run out around ${out}.`
}

/** What an engine's state means for the learner. */
export function engineLine(name: string, state: EngineState): string {
  switch (state) {
    case 'ok':
      return `${name} is speaking.`
    case 'unreachable':
      return `${name} is not answering - its sentences are silent until it is back.`
    case 'refused':
      return `${name} refuses the key.`
    case 'off':
      return `${name} is not set up.`
  }
}

/** The permissions as the page a key is made on names them. */
const PERMISSIONS: Record<Permission, string> = {
  text_to_speech: 'Text to Speech',
  voices_read: 'Voices (read)',
  user_read: 'User (read)',
}

/**
 * What the key cannot do for the voice of the language being learnt, and
 * what to do about it. A list with only Piper in it does not say that a
 * native voice was meant to be there.
 */
export function voiceTrouble(screen: Pick<VoicesScreen, 'elevenlabs' | 'missing'>): string | null {
  const lacks = (['voices_read', 'text_to_speech'] as const).filter((permission) => screen.missing.includes(permission))
  if (lacks.length > 0) {
    const named = lacks.map((permission) => PERMISSIONS[permission]).join(' and ')
    return `The ElevenLabs key may not ${lacks[0] === 'voices_read' ? 'list the voices' : 'speak'}: give it the permission ${named} where it was made.`
  }
  if (screen.elevenlabs === 'refused') {
    return 'ElevenLabs does not know the key: it was mistyped, or deleted since. Put a new one in HILVAN_ELEVENLABS_KEY.'
  }
  return null
}

/** Why there is no budget to show. */
export function noBudgetLine(screen: Pick<VoicesScreen, 'elevenlabs' | 'missing'>): string {
  if (screen.elevenlabs === 'off') {
    return 'No ElevenLabs key: the language you learn is spoken by Piper. Add HILVAN_ELEVENLABS_KEY to the stand to give it a native voice.'
  }
  if (screen.missing.includes('user_read')) {
    return `The key may not read the account: with the permission ${PERMISSIONS.user_read} the credits left show here.`
  }
  if (screen.elevenlabs === 'refused' && screen.missing.length === 0) {
    return 'The credits left show here once ElevenLabs knows the key.'
  }
  return 'The account did not answer; the budget shows when it does.'
}

/** The learner's word for a language code. */
export function languageName(code: string): string {
  try {
    return new Intl.DisplayNames(['en'], { type: 'language' }).of(code) ?? code
  } catch {
    return code
  }
}

import { describe, expect, it } from 'vitest'

import { noBudgetLine, voiceTrouble } from './budget'

describe('what a key cannot do', () => {
  it('names the permission a list without a native voice is short of', () => {
    expect(voiceTrouble({ elevenlabs: 'refused', missing: ['voices_read', 'user_read'] })).toBe(
      'The ElevenLabs key may not list the voices: give it the permission Voices (read) where it was made.',
    )
    expect(voiceTrouble({ elevenlabs: 'ok', missing: ['text_to_speech'] })).toContain('may not speak')
    expect(voiceTrouble({ elevenlabs: 'refused', missing: ['text_to_speech', 'voices_read'] })).toContain('Voices (read) and Text to Speech')
  })

  it('tells a key that is not known from one that lacks something', () => {
    expect(voiceTrouble({ elevenlabs: 'refused', missing: [] })).toContain('does not know the key')
  })

  it('says nothing of a key that does what is asked of it', () => {
    expect(voiceTrouble({ elevenlabs: 'ok', missing: [] })).toBeNull()
    expect(voiceTrouble({ elevenlabs: 'off', missing: [] })).toBeNull()
    expect(voiceTrouble({ elevenlabs: 'unreachable', missing: [] })).toBeNull()
    // The account is the budget's to tell of: the voice is not worse for it.
    expect(voiceTrouble({ elevenlabs: 'ok', missing: ['user_read'] })).toBeNull()
  })

  it('says why there is no budget', () => {
    expect(noBudgetLine({ elevenlabs: 'off', missing: [] })).toContain('No ElevenLabs key')
    expect(noBudgetLine({ elevenlabs: 'ok', missing: ['user_read'] })).toContain('User (read)')
    expect(noBudgetLine({ elevenlabs: 'refused', missing: [] })).toContain('knows the key')
    expect(noBudgetLine({ elevenlabs: 'ok', missing: [] })).toContain('did not answer')
  })
})

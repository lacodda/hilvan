/**
 * An audio lesson on this device: where in it the learner is, what they
 * have heard of it, and the file itself, kept for the road.
 *
 * The file is downloaded whole and played from here, never streamed: a walk
 * leaves the home network within minutes, and a lesson half fetched is a
 * lesson that stops in the park. It lives in a cache of its own, apart from
 * the app's - a new version of the app does not throw a lesson away - and a
 * lesson stays until it is done with: a week made ahead is taken whole.
 */

import { lessonAudioUrl, lessonPath, type Lesson, type Stretch } from '@/api'

const LESSONS = 'hilvan-lessons'

/** Where a lesson's description is kept beside its file. */
const describedAt = (id: number): string => `/api${lessonPath(id)}`

/** The stretch playing at `ms`: the last one started by then. */
export function stretchAt(chapters: readonly Stretch[], ms: number): number {
  let at = 0
  chapters.forEach((stretch, index) => {
    if (stretch.start_ms <= ms) at = index
  })
  return at
}

/** Where "next" goes from `ms`: the start of the stretch after the one playing. `null` at the last. */
export function nextStart(chapters: readonly Stretch[], ms: number): number | null {
  const next = chapters[stretchAt(chapters, ms) + 1]
  return next ? next.start_ms : null
}

/**
 * Where "back" goes from `ms`: the start of the stretch playing, or - in the
 * first two seconds of it - the one before, as a player's back button does.
 */
export function previousStart(chapters: readonly Stretch[], ms: number): number {
  const at = stretchAt(chapters, ms)
  const current = chapters[at]
  if (!current) return 0
  if (ms - current.start_ms > 2_000 || at === 0) return current.start_ms
  return chapters[at - 1]!.start_ms
}

/**
 * The longest step between two reports of the player that is still playing
 * rather than a jump: a phone reports a few times a second, less often with
 * the screen off; "Next phrase" moves ten seconds and more at once.
 */
export const PLAYED_MS = 5_000

/**
 * The phrases whose asking ended while the player went from `from` to `to`
 * by playing. A jump - back, or forward past the step of playing - hears
 * nothing: a phrase skipped was not answered. A fresh phrase only heard and
 * not yet asked has not been answered either.
 */
export function playedThrough(chapters: readonly Stretch[], from: number, to: number): number[] {
  if (to < from || to - from > PLAYED_MS) return []
  const asked = new Set<number>()
  for (const stretch of chapters) {
    if (stretch.turn === 'asked' && stretch.end_ms > from && stretch.end_ms <= to) asked.add(stretch.phrase)
  }
  return [...asked].sort((a, b) => a - b)
}

/** What this device remembers of one lesson. */
export interface Listened {
  /** How far into it, in milliseconds. */
  at: number
  /** Each phrase heard to the end of an asking, with when, by this device's clock. */
  heard: Record<number, number>
  /**
   * Whether it is done with: a recall lesson graded, an echo lesson heard
   * through. Then it is neither played nor offered again.
   */
  graded: boolean
}

const listenedKey = (id: number): string => `hilvan-lesson-${id}`

/** What this device remembers of a lesson; nothing for one never played here. */
export function listened(id: number): Listened {
  try {
    const kept = localStorage.getItem(listenedKey(id))
    if (kept) return JSON.parse(kept) as Listened
  } catch {
    // Storage refused, or what was there is not ours: start from the top.
  }
  return { at: 0, heard: {}, graded: false }
}

/** Keeps where a lesson stands on this device. */
export function remember(id: number, state: Listened): void {
  try {
    localStorage.setItem(listenedKey(id), JSON.stringify(state))
  } catch {
    // Kept for this page only; the lesson still plays.
  }
}

/**
 * Lays a step of the player, from `from` to `ms`, over what was remembered:
 * each phrase whose asking was played to its end in it is heard, at `now`
 * unless it was heard before. The place moves by whole seconds: a player
 * reports it four times a second, and the device need not write it down
 * that often.
 */
export function hear(state: Listened, chapters: readonly Stretch[], from: number, ms: number, now: number): Listened {
  const heard = { ...state.heard }
  let changed = false
  for (const phrase of playedThrough(chapters, from, ms)) {
    if (heard[phrase] === undefined) {
      heard[phrase] = now
      changed = true
    }
  }
  return changed || Math.abs(ms - state.at) >= 1_000 ? { ...state, at: ms, heard } : state
}

/** A lesson on the device: what it says, and its file. */
export interface Kept {
  lesson: Lesson
  audio: Blob
}

/**
 * When the browser keeps no caches - a page over plain HTTP - lessons are
 * held in this page for as long as it is open.
 */
const inPage = new Map<number, Kept>()

const cachesHere = (): boolean => typeof caches !== 'undefined'

/**
 * Takes a lesson onto the device, file and all. Lessons done with here -
 * graded, or an echo lesson heard through - are let go on the way: a week
 * taken for a trip is seven files, and the phone keeps what is still to
 * be heard.
 */
export async function keep(lesson: Lesson): Promise<Kept> {
  const response = await fetch(lessonAudioUrl(lesson.id), { credentials: 'same-origin' })
  if (!response.ok) throw new Error(`the lesson's file could not be fetched: the tutor answered ${response.status}`)
  const audio = await response.blob()
  const kept = { lesson, audio }
  const done = (id: number) => id !== lesson.id && listened(id).graded
  if (!cachesHere()) {
    inPage.set(lesson.id, kept)
    for (const id of [...inPage.keys()]) if (done(id)) inPage.delete(id)
    return kept
  }
  const cache = await caches.open(LESSONS)
  await cache.put(lessonAudioUrl(lesson.id), new Response(audio, { headers: { 'content-type': 'audio/mpeg' } }))
  await cache.put(describedAt(lesson.id), new Response(JSON.stringify(lesson), { headers: { 'content-type': 'application/json' } }))
  for (const request of await cache.keys()) {
    const id = idOf(request.url)
    if (id !== null && done(id)) await cache.delete(request)
  }
  return kept
}

/** The lesson a cached URL belongs to - its description or its file - if any. */
function idOf(url: string): number | null {
  const id = /^\/api\/lessons\/(\d+)(?:\/audio)?$/.exec(new URL(url).pathname)?.[1]
  return id === undefined ? null : Number(id)
}

/** Every lesson on the device, the earliest day first. */
export async function keptAll(): Promise<Kept[]> {
  if (!cachesHere()) return [...inPage.values()].sort(byDay)
  const all: Kept[] = []
  try {
    const cache = await caches.open(LESSONS)
    for (const request of await cache.keys()) {
      const path = new URL(request.url).pathname
      const id = /^\/api\/lessons\/(\d+)$/.exec(path)?.[1]
      if (id === undefined) continue
      const [described, audio] = await Promise.all([cache.match(request), cache.match(lessonAudioUrl(Number(id)))])
      if (!described || !audio) continue
      all.push({ lesson: (await described.json()) as Lesson, audio: await audio.blob() })
    }
  } catch {
    // A cache that cannot be read holds nothing to play.
  }
  return all.sort(byDay)
}

const byDay = (a: Kept, b: Kept): number => a.lesson.day.localeCompare(b.lesson.day) || a.lesson.id - b.lesson.id

/** The tutor's day now: the schedule's, which turns at midnight UTC. */
export function tutorDay(now: Date = new Date()): string {
  return now.toISOString().slice(0, 10)
}

/**
 * The lesson to play when the learner has not picked one: of those on the
 * device and not done with, today's - the latest made - else the earliest
 * left from a day gone. A lesson for a day still to come waits for its day,
 * or for the learner to pick it.
 */
export function toPlay(kept: readonly Kept[], today: string, done: (id: number) => boolean): Kept | null {
  const open = kept.filter((each) => !done(each.lesson.id))
  const todays = open.filter((each) => each.lesson.day === today)
  if (todays.length > 0) return todays.reduce((latest, each) => (each.lesson.id > latest.lesson.id ? each : latest))
  return open.find((each) => each.lesson.day < today) ?? null
}

/** A lesson's day as a person says it, from the tutor's day `today`: "Today", "Tomorrow", "Thu 3 Dec". */
export function dayLine(day: string, today: string): string {
  const at = (iso: string) => Date.parse(`${iso}T00:00:00Z`)
  const offset = Math.round((at(day) - at(today)) / 86_400_000)
  if (offset === 0) return 'Today'
  if (offset === 1) return 'Tomorrow'
  if (offset === -1) return 'Yesterday'
  return new Date(at(day)).toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric', month: 'short', timeZone: 'UTC' }).replace(',', '')
}

/** What a kind of lesson is called on the screen. */
export function kindLine(kind: Lesson['kind']): string {
  return kind === 'recall' ? 'Answer aloud' : 'Say it after'
}

/** The name a lesson's file is saved and shared under. */
export function fileName(lesson: Pick<Lesson, 'day' | 'kind'>): string {
  return `hilvan-${lesson.day}-${lesson.kind}.mp3`
}

/** How long a lesson lasts, as a person says it: "24 min". */
export function minutesLine(ms: number): string {
  return `${Math.max(1, Math.round(ms / 60_000))} min`
}

/** A moment in a lesson as a player shows it: "12:05". */
export function clock(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1_000))
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
}

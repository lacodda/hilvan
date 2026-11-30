import { use, useEffect, useMemo, useRef, useState } from 'react'

import { api, lessonAudioUrl, lessonDownloadUrl, Unreachable, type Lesson, type LessonKind, type Lessons } from '@/api'
import { answerByEar } from '@/answers'
import { Shell } from '@/App'
import {
  clock,
  dayLine,
  fileName,
  hear,
  keep,
  keptAll,
  kindLine,
  listened,
  minutesLine,
  nextStart,
  previousStart,
  remember,
  stretchAt,
  toPlay,
  tutorDay,
  type Kept,
  type Listened,
} from '@/lessons'
import { player } from '@/speech'

import { Button } from '@/components/ui/button'
import { Progress } from '@/components/ui/progress'
import { Segment, SegmentedControl } from '@/components/ui/segmented-control'
import { useToastManager } from '@/components/ui/toast'

/** What became of a lesson's grades: how many held and slipped, and whether any wait on the phone. */
interface Sent {
  held: number
  slipped: number
  kept: boolean
}

/** How often lessons being made are asked about. */
const FOLLOW_MS = 2_000

/** Where the kind of lesson the learner last made is remembered on this device. */
const KIND = 'hilvan-lesson-kind'

function storedKind(): LessonKind {
  try {
    return localStorage.getItem(KIND) === 'echo' ? 'echo' : 'recall'
  } catch {
    return 'recall'
  }
}

/** The lesson screen as it opens: what the tutor says, or `null` out of its reach. */
export function openLessons(): Promise<Lessons | null> {
  return api.lessons().catch((error: unknown) => {
    if (error instanceof Unreachable) return null
    throw error
  })
}

/** A lesson's length as the screen says it: measured once made, asked for before. */
function lengthLine(lesson: Lesson): string {
  return lesson.length_ms === null ? `${lesson.minutes} min` : minutesLine(lesson.length_ms)
}

/**
 * Today by ear: the day's cards as an audio lesson for a walk.
 *
 * A lesson is made on the stand - asked for here, made as the day begins,
 * or a week of them ahead for days away - and taken onto the phone whole,
 * so it plays out of reach of the tutor; or a podcast app fetches it by the
 * feed's address. A recall lesson is Pimsleur's: a question, a pause to
 * answer aloud, the answer, room to say it again; what was asked is graded
 * afterwards, held or slipped. An echo lesson says each phrase with room to
 * say it after, and is not graded.
 */
export function LessonScreen({ opening, onLeave }: { opening: Promise<Lessons | null>; onLeave: () => void }) {
  const told = use(opening)
  const [kind, setKind] = useState<LessonKind>(storedKind)
  const [minutes, setMinutes] = useState(told?.minutes ?? 25)
  const [lessons, setLessons] = useState<Lesson[]>(told?.lessons ?? [])
  const [mornings, setMornings] = useState(told?.mornings ?? false)
  const [feed, setFeed] = useState<string | null>(told?.feed ?? null)
  const [device, setDevice] = useState<Kept[] | undefined>(undefined)
  const [picked, setPicked] = useState<number | null>(null)
  const [elsewhere, setElsewhere] = useState<Lesson | null>(null)
  const [sent, setSent] = useState<Sent | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [another, setAnother] = useState(false)
  // Done with here - graded, or heard through - whether or not the device
  // could write it down.
  const [finished, setFinished] = useState<ReadonlySet<number>>(new Set())
  const toasts = useToastManager()
  const today = tutorDay()

  useEffect(() => {
    player.stop()
    void keptAll().then(setDevice)
  }, [])

  // Lessons being made, or waiting to be, are followed until they are done.
  const making = lessons.some((lesson) => lesson.state === 'building' || lesson.state === 'waiting')
  useEffect(() => {
    if (!making) return undefined
    const timer = window.setInterval(() => {
      void api
        .lessons()
        .then((screen) => {
          setLessons(screen.lessons)
          setMornings(screen.mornings)
        })
        .catch(() => undefined)
    }, FOLLOW_MS)
    return () => window.clearInterval(timer)
  }, [making])

  const failed = (what: string) => (error: unknown) =>
    toasts.add({
      title: what,
      description: error instanceof Unreachable ? 'Out of the tutor’s reach - try again at home.' : error instanceof Error ? error.message : String(error),
      type: 'error',
    })

  const done = (id: number) => finished.has(id) || listened(id).graded
  const finish = (id: number) => {
    remember(id, { ...listened(id), graded: true })
    setFinished((before) => new Set(before).add(id))
    setPicked(null)
  }
  const onDevice = new Map((device ?? []).map((each) => [each.lesson.id, each]))
  const playing = picked !== null ? (onDevice.get(picked) ?? null) : device ? toPlay(device, today, done) : null

  const ask = () => {
    setBusy('ask')
    setSent(null)
    try {
      localStorage.setItem(KIND, kind)
    } catch {
      // Remembered for this visit only.
    }
    void api
      .askLesson(minutes, kind)
      .then((lesson) => setLessons((before) => [lesson, ...before.filter((each) => each.id !== lesson.id)]))
      .catch(failed('Not started'))
      .finally(() => setBusy(null))
  }

  const askWeek = () => {
    setBusy('week')
    setSent(null)
    void api
      .askWeek(minutes)
      .then((made) => {
        if (made.length === 0)
          toasts.add({
            title: 'The week is covered',
            description: 'Every day of it has a lesson already.',
          })
        return api.lessons()
      })
      .then((screen) => setLessons(screen.lessons))
      .catch(failed('Not started'))
      .finally(() => setBusy(null))
  }

  const take = (chosen: Lesson[]) => {
    setBusy('take')
    void (async () => {
      for (const lesson of chosen) await keep(lesson)
      setDevice(await keptAll())
    })()
      .catch(failed('Not taken'))
      .finally(() => setBusy(null))
  }

  // What the week ahead holds that this phone does not yet.
  const toTake = lessons.filter(
    (lesson) => lesson.state === 'ready' && lesson.day >= today && !onDevice.has(lesson.id) && !done(lesson.id) && lesson.graded_at === null,
  )
  const listed = inOrder(told ? lessons : (device ?? []).map((each) => each.lesson), today)

  return (
    <Shell
      aside={
        <Button onClick={onLeave} variant="link" className="text-base text-faint underline">
          Back to today
        </Button>
      }
    >
      <header className="flex flex-col gap-1">
        <h2 className="text-2xl font-semibold tracking-tight">By ear</h2>
        <p className="text-base text-faint">Today’s cards as a lesson for a walk: a question, a pause to answer aloud, the answer, and room to say it again.</p>
      </header>

      {sent && (
        <section className="flex flex-col gap-2 rounded-md bg-raise p-4">
          <p className="text-xl">
            {sent.held} held
            {sent.slipped > 0 ? `, ${sent.slipped} slipped` : ''}.
          </p>
          <p className="text-base text-dim">
            {sent.kept
              ? 'Kept on this phone until the tutor is in reach; then what slipped comes back soon, the rest when it is due.'
              : 'Gone to your schedule: what slipped comes back soon, the rest when it is due.'}
          </p>
        </section>
      )}

      {/* Nothing below the heading until the phone has said what it keeps:
       * the screen would open on one thing and jump to another. */}
      {device === undefined ? null : elsewhere ? (
        <Grade
          lesson={elsewhere}
          heard={null}
          onBack={() => setElsewhere(null)}
          onSent={(counts) => {
            setSent(counts)
            finish(elsewhere.id)
            setElsewhere(null)
          }}
        />
      ) : playing ? (
        <Player
          key={playing.lesson.id}
          kept={playing}
          today={today}
          onGraded={(counts) => {
            setSent(counts)
            finish(playing.lesson.id)
          }}
          onFinished={() => finish(playing.lesson.id)}
        />
      ) : (
        <Making
          told={told !== null}
          kind={kind}
          minutes={minutes}
          lengths={told?.lengths ?? [15, 25, 40]}
          busy={busy}
          onKind={setKind}
          onMinutes={setMinutes}
          onAsk={ask}
          onWeek={askWeek}
        />
      )}

      {device !== undefined && told && toTake.length > 0 && (
        <section className="flex flex-col gap-2 rounded-md bg-raise p-4">
          <p className="text-lg">
            {toTake.length === 1
              ? `${dayLine(toTake[0]!.day, today)}’s lesson is ready.`
              : `${toTake.length} lessons are ready: ${toTake.some((lesson) => lesson.day === today) ? 'today’s and the days ahead' : 'the days ahead'}.`}
          </p>
          <Button onClick={() => take(toTake)} disabled={busy !== null} variant="primary" size={null} className="self-start px-4 py-3 text-lg">
            {busy === 'take' ? 'Taking…' : toTake.length === 1 ? 'Take it with you' : 'Take them with you'}
          </Button>
          <p className="text-base text-faint">Kept on this phone, they play without the tutor.</p>
        </section>
      )}

      {device !== undefined && (
        <LessonList
          told={told !== null}
          lessons={listed}
          onDevice={onDevice}
          today={today}
          playing={playing?.lesson.id ?? null}
          done={done}
          busy={busy}
          onPlay={(id) => {
            setElsewhere(null)
            setPicked(id)
          }}
          onTake={(lesson) => take([lesson])}
          onElsewhere={(lesson) => {
            setPicked(null)
            setElsewhere(lesson)
          }}
        />
      )}

      {/* A lesson on the phone takes the top of the screen; another - an
       * echo lesson, a longer one - is still to be had below. */}
      {told && (playing || elsewhere) && (
        <section className="flex flex-col gap-3">
          {another ? (
            <Making
              told
              kind={kind}
              minutes={minutes}
              lengths={told.lengths}
              busy={busy}
              onKind={setKind}
              onMinutes={setMinutes}
              onAsk={ask}
              onWeek={askWeek}
            />
          ) : (
            <Button onClick={() => setAnother(true)} variant="ghost" size={null} className="self-start px-4 py-3 text-lg text-text">
              Make another lesson
            </Button>
          )}
        </section>
      )}

      {told && (
        <p className="text-base text-faint">
          {mornings
            ? 'A lesson is made for you as each day begins, for as long as you keep taking them.'
            : 'No lesson is made in the mornings now: none was taken this week. Take one, and they start again.'}
        </p>
      )}

      {told && <Podcast feed={feed} onFeed={setFeed} onFailed={failed} />}
    </Shell>
  )
}

/**
 * The lessons in the order they are heard in: today and the days ahead,
 * the soonest first, then the days gone, the latest first.
 */
function inOrder(lessons: readonly Lesson[], today: string): Lesson[] {
  const ahead = lessons.filter((lesson) => lesson.day >= today).sort((a, b) => a.day.localeCompare(b.day) || b.id - a.id)
  const gone = lessons.filter((lesson) => lesson.day < today).sort((a, b) => b.day.localeCompare(a.day) || b.id - a.id)
  return [...ahead, ...gone]
}

/** Asking for a lesson, or for the week ahead. */
function Making({
  told,
  kind,
  minutes,
  lengths,
  busy,
  onKind,
  onMinutes,
  onAsk,
  onWeek,
}: {
  told: boolean
  kind: LessonKind
  minutes: number
  lengths: number[]
  busy: string | null
  onKind: (kind: LessonKind) => void
  onMinutes: (minutes: number) => void
  onAsk: () => void
  onWeek: () => void
}) {
  if (!told) {
    return <p className="text-xl text-dim">Out of the tutor’s reach, and no lesson to hear is on this phone. Make one at home and take it with you.</p>
  }
  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-col gap-2">
        <span id="lesson-kind" className="text-base text-dim">
          What kind
        </span>
        <SegmentedControl aria-labelledby="lesson-kind" value={kind} onValueChange={(value) => onKind(value === 'echo' ? 'echo' : 'recall')}>
          <Segment value="recall">Answer aloud</Segment>
          <Segment value="echo">Say it after</Segment>
        </SegmentedControl>
        <p className="text-base text-faint">
          {kind === 'recall'
            ? 'Hear the meaning, say the phrase in the pause, hear it right. Graded at the end.'
            : 'Only the language you learn: each phrase, and room to say it after the voice. Nothing to grade.'}
        </p>
      </div>
      <div className="flex flex-col gap-2">
        <span id="lesson-length" className="text-base text-dim">
          How long
        </span>
        <SegmentedControl aria-labelledby="lesson-length" value={String(minutes)} onValueChange={(value) => onMinutes(Number(value))}>
          {lengths.map((length) => (
            <Segment key={length} value={String(length)}>
              {length} min
            </Segment>
          ))}
        </SegmentedControl>
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <Button onClick={onAsk} disabled={busy !== null} variant="primary" size={null} className="px-4 py-3 text-lg">
          {busy === 'ask' ? 'Asking…' : `Make a ${minutes}-minute lesson`}
        </Button>
        <Button onClick={onWeek} disabled={busy !== null} variant="ghost" size={null} className="px-4 py-3 text-lg text-text">
          {busy === 'week' ? 'Asking…' : 'Make the week ahead'}
        </Button>
      </div>
      <p className="text-base text-faint">
        What is due comes first, then what is about to be forgotten. The week ahead is seven lessons to answer aloud, each made from the day it is for, to take
        away from home.
      </p>
    </section>
  )
}

/** The lessons on the tutor - or, out of its reach, on this phone - and what can be done with each. */
function LessonList({
  told,
  lessons,
  onDevice,
  today,
  playing,
  done,
  busy,
  onPlay,
  onTake,
  onElsewhere,
}: {
  told: boolean
  lessons: Lesson[]
  onDevice: ReadonlyMap<number, Kept>
  today: string
  playing: number | null
  done: (id: number) => boolean
  busy: string | null
  onPlay: (id: number) => void
  onTake: (lesson: Lesson) => void
  onElsewhere: (lesson: Lesson) => void
}) {
  if (lessons.length === 0) return null
  return (
    <section className="flex flex-col gap-2">
      <h3 className="text-lg font-semibold">{told ? 'Lessons' : 'On this phone'}</h3>
      <ul className="flex flex-col divide-y divide-line border-y border-line">
        {lessons.map((lesson) => {
          const kept = onDevice.get(lesson.id)
          const graded = done(lesson.id) || lesson.graded_at !== null
          return (
            <li key={lesson.id} className="flex flex-col gap-2 py-3">
              <div className="flex items-baseline justify-between gap-3">
                <span className="text-lg">
                  {dayLine(lesson.day, today)} · {kindLine(lesson.kind)}
                </span>
                <span className="shrink-0 font-mono text-sm text-faint">{lengthLine(lesson)}</span>
              </div>
              <Status lesson={lesson} kept={kept !== undefined} graded={graded} playing={playing === lesson.id} />
              {lesson.state === 'ready' && (
                <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
                  {kept && playing !== lesson.id && !graded && (
                    <Button onClick={() => onPlay(lesson.id)} variant="link" className="text-base underline">
                      Play
                    </Button>
                  )}
                  {told && !kept && !graded && (
                    <Button onClick={() => onTake(lesson)} disabled={busy !== null} variant="link" className="text-base underline">
                      Take it with you
                    </Button>
                  )}
                  {told && <SaveFile lesson={lesson} />}
                  <ShareFile lesson={lesson} kept={kept} />
                  {told && lesson.kind === 'recall' && !graded && lesson.day <= today && playing !== lesson.id && (
                    <Button onClick={() => onElsewhere(lesson)} variant="link" className="text-base text-dim underline">
                      Heard it elsewhere
                    </Button>
                  )}
                </div>
              )}
            </li>
          )
        })}
      </ul>
    </section>
  )
}

/** Where one lesson stands, in a line. */
function Status({ lesson, kept, graded, playing }: { lesson: Lesson; kept: boolean; graded: boolean; playing: boolean }) {
  if (lesson.state === 'waiting') return <p className="text-base text-faint">Waiting its turn to be made.</p>
  if (lesson.state === 'building') {
    return (
      <div className="flex flex-col gap-1">
        <Progress value={lesson.total === 0 ? undefined : lesson.done} max={Math.max(lesson.total, 1)} label="Lines said so far" />
        <p className="text-base text-faint">
          {lesson.total === 0 ? 'Choosing the phrases.' : `Making it: ${lesson.done} of ${lesson.total} lines said.`} New lines take a moment each; those heard
          before are instant.
        </p>
      </div>
    )
  }
  if (lesson.state === 'failed') return <p className="text-base text-bad">{lesson.error ?? 'It could not be made.'}</p>
  const parts = [
    `${lesson.phrases.length} phrases`,
    lesson.origin === 'morning' ? 'made this morning' : lesson.origin === 'ahead' ? 'made ahead' : null,
    playing ? 'playing' : kept ? 'on this phone' : null,
    graded ? (lesson.kind === 'recall' ? 'graded' : 'heard') : null,
  ].filter((part) => part !== null)
  return (
    <div className="flex flex-col gap-1">
      <p className="text-base text-dim">{parts.join(' · ')}</p>
      {lesson.stand_in > 0 && (
        <p className="text-base text-faint">
          {lesson.stand_in === lesson.phrases.length ? 'Said' : `${lesson.stand_in} of its phrases said`} in the stand-in voice: the native one could not pay
          for them, or could not be reached.
        </p>
      )}
    </div>
  )
}

/** The lesson as a file to keep: into a phone's folder, onto a player. */
function SaveFile({ lesson }: { lesson: Lesson }) {
  return (
    <a href={lessonDownloadUrl(lesson.id)} download={fileName(lesson)} className="text-base text-accent underline underline-offset-4">
      Save the file
    </a>
  )
}

/** Hands the file to another app - a player, a folder - where the phone can. */
function ShareFile({ lesson, kept }: { lesson: Lesson; kept: Kept | undefined }) {
  const [sharing, setSharing] = useState(false)
  const probe = useMemo(() => new File([], fileName(lesson), { type: 'audio/mpeg' }), [lesson])
  if (typeof navigator === 'undefined' || !navigator.canShare?.({ files: [probe] })) return null
  const share = () => {
    setSharing(true)
    void (async () => {
      const audio = kept?.audio ?? (await (await fetch(lessonAudioUrl(lesson.id), { credentials: 'same-origin' })).blob())
      await navigator.share({
        files: [new File([audio], fileName(lesson), { type: 'audio/mpeg' })],
        title: `${kindLine(lesson.kind)} · ${lesson.day}`,
      })
    })()
      // Cancelled, or the other app said no: nothing to tell.
      .catch(() => undefined)
      .finally(() => setSharing(false))
  }
  return (
    <Button onClick={share} disabled={sharing} variant="link" className="text-base underline">
      {sharing ? 'Sharing…' : 'Share'}
    </Button>
  )
}

/** The podcast feed: its address, to subscribe to in a podcast app. */
function Podcast({
  feed,
  onFeed,
  onFailed,
}: {
  feed: string | null
  onFeed: (feed: string | null) => void
  onFailed: (what: string) => (error: unknown) => void
}) {
  const [busy, setBusy] = useState(false)
  const [copied, setCopied] = useState(false)
  const address = feed === null ? null : new URL(feed, location.href).href
  const open = () => {
    setBusy(true)
    void api
      .openFeed()
      .then(onFeed)
      .catch(onFailed('No address made'))
      .finally(() => setBusy(false))
  }
  const close = () => {
    setBusy(true)
    void api
      .closeFeed()
      .then(() => onFeed(null))
      .catch(onFailed('Not stopped'))
      .finally(() => setBusy(false))
  }
  return (
    <section className="flex flex-col gap-2 border-t border-line pt-4">
      <h3 className="text-lg font-semibold">In a podcast app</h3>
      <p className="text-base text-faint">
        A podcast app fetches each lesson on its own, keeps it offline and plays it with the screen locked. Grade a recall lesson here afterwards, with “Heard
        it elsewhere”.
      </p>
      {address === null ? (
        <Button onClick={open} disabled={busy} variant="ghost" size={null} className="self-start px-4 py-3 text-lg text-text">
          Make a podcast address
        </Button>
      ) : (
        <>
          <code className="rounded-md bg-raise p-3 font-mono text-sm break-all text-dim">{address}</code>
          <p className="text-base text-faint">The address is the key: anyone who has it hears your lessons. A new one retires this one.</p>
          <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
            <Button
              onClick={() =>
                void navigator.clipboard
                  .writeText(address)
                  .then(() => setCopied(true))
                  .catch(onFailed('Not copied'))
              }
              variant="link"
              className="text-base underline"
            >
              {copied ? 'Copied' : 'Copy the address'}
            </Button>
            <Button onClick={open} disabled={busy} variant="link" className="text-base text-dim underline">
              New address
            </Button>
            <Button onClick={close} disabled={busy} variant="link" className="text-base text-dim underline">
              Stop the feed
            </Button>
          </div>
        </>
      )}
    </section>
  )
}

/** The lesson on the device, played: where it is, what has been heard, and the grading after. */
function Player({ kept, today, onGraded, onFinished }: { kept: Kept; today: string; onGraded: (sent: Sent) => void; onFinished: () => void }) {
  const { lesson, audio } = kept
  const chapters = lesson.chapters
  const length = lesson.length_ms ?? 0
  const recall = lesson.kind === 'recall'
  const element = useRef<HTMLAudioElement>(null)
  // The file's URL is made, handed to the player and let go by one effect: a
  // URL made once and revoked by an effect's cleanup is dead the moment the
  // effect runs again - React runs it twice in development - and the lesson
  // stops a few seconds in.
  useEffect(() => {
    const made = URL.createObjectURL(audio)
    if (element.current) element.current.src = made
    return () => URL.revokeObjectURL(made)
  }, [audio])
  const [state, setState] = useState<Listened>(() => listened(lesson.id))
  const [playing, setPlaying] = useState(false)
  const [grading, setGrading] = useState(false)
  // Where the player last reported, to tell playing from a jump.
  const last = useRef(state.at)

  useEffect(() => remember(lesson.id, state), [lesson.id, state])

  const at = state.at
  const stretch = chapters[stretchAt(chapters, at)]
  const asked = Object.keys(state.heard).length
  const name = `${dayLine(lesson.day, today)} · ${kindLine(lesson.kind)}`

  const seek = (ms: number) => {
    const audio = element.current
    if (audio) audio.currentTime = ms / 1_000
  }
  const toggle = () => {
    const audio = element.current
    if (!audio) return
    if (audio.paused) void audio.play()
    else audio.pause()
  }
  const end = () => {
    element.current?.pause()
    if (recall) setGrading(true)
    else onFinished()
  }

  // The lock screen's buttons skip by phrase, as the ones here do.
  useEffect(() => {
    const session = typeof navigator === 'undefined' ? undefined : navigator.mediaSession
    if (!session) return undefined
    if (typeof MediaMetadata !== 'undefined') {
      session.metadata = new MediaMetadata({
        title: `${name} · ${minutesLine(length)}`,
        artist: 'hilvan',
      })
    }
    const now = () => (element.current?.currentTime ?? 0) * 1_000
    const handlers: [MediaSessionAction, MediaSessionActionHandler][] = [
      ['play', () => void element.current?.play()],
      ['pause', () => element.current?.pause()],
      ['previoustrack', () => seek(previousStart(chapters, now()))],
      [
        'nexttrack',
        () => {
          const next = nextStart(chapters, now())
          if (next !== null) seek(next)
        },
      ],
    ]
    for (const [action, handler] of handlers) {
      try {
        session.setActionHandler(action, handler)
      } catch {
        // An action this browser does not offer.
      }
    }
    return () => {
      for (const [action] of handlers) {
        try {
          session.setActionHandler(action, null)
        } catch {
          // Nothing was set.
        }
      }
    }
  }, [chapters, length, name])

  if (grading) {
    return (
      <Grade
        lesson={lesson}
        heard={state.heard}
        onBack={() => setGrading(false)}
        onSent={(counts) => {
          setState((before) => ({ ...before, graded: true }))
          onGraded(counts)
        }}
      />
    )
  }

  return (
    <section className="flex flex-col gap-5">
      <p className="text-xl">
        {name} <span className="text-dim">· {minutesLine(length)}</span>
      </p>
      <audio
        ref={element}
        preload="auto"
        onLoadedMetadata={() => {
          // Back where the learner stopped, a few seconds early so the
          // question is heard again.
          if (state.at > 0) seek(Math.max(0, state.at - 3_000))
        }}
        onTimeUpdate={(event) => {
          const ms = Math.floor(event.currentTarget.currentTime * 1_000)
          const from = last.current
          last.current = ms
          setState((before) => hear(before, chapters, from, ms, Date.now()))
        }}
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onEnded={() => {
          setPlaying(false)
          end()
        }}
      />

      <div className="flex flex-col gap-2">
        <Progress value={Math.min(at, length)} max={Math.max(length, 1)} label="How far into the lesson" />
        <div className="flex items-baseline justify-between font-mono text-sm text-faint">
          <span>{clock(at)}</span>
          <span>{clock(length)}</span>
        </div>
      </div>

      <p className="text-lg text-dim">
        Phrase {stretch ? stretch.phrase + 1 : 0} of {lesson.phrases.length}
        {recall && stretch?.turn === 'heard' ? ' · new, listen first' : ''}
      </p>

      <div className="flex items-center gap-3">
        <Button onClick={() => seek(previousStart(chapters, at))} variant="ghost" size={null} className="px-3 py-3 text-base text-text">
          Back a phrase
        </Button>
        <Button onClick={toggle} variant="primary" size={null} className="flex-1 px-4 py-4 text-xl">
          {playing ? 'Pause' : at > 0 ? 'Go on' : 'Play'}
        </Button>
        <Button
          onClick={() => {
            const next = nextStart(chapters, at)
            if (next !== null) seek(next)
          }}
          variant="ghost"
          size={null}
          className="px-3 py-3 text-base text-text"
        >
          Next phrase
        </Button>
      </div>

      <footer className="flex flex-col gap-2 border-t border-line pt-4">
        <Button onClick={end} variant="ghost" size={null} className="self-start px-4 py-3 text-lg text-text">
          Done listening
        </Button>
        <p className="text-base text-faint">
          {recall
            ? asked === 0
              ? 'Nothing asked to the end yet.'
              : `${asked} of ${lesson.phrases.length} phrases asked so far; you say how they went at the end.`
            : 'Nothing to grade: say each phrase after the voice.'}
        </p>
      </footer>
    </section>
  )
}

/** How a phrase went: held, slipped - or, for a lesson heard elsewhere, not heard at all. */
type Went = 'held' | 'slipped' | 'missed'

/**
 * How it went: every phrase asked to the end, held unless the learner says
 * it slipped. A lesson heard elsewhere - in a podcast app - has no record of
 * what was played, so every phrase it asks is listed, and one the learner
 * did not get to is marked not heard and not answered.
 */
function Grade({ lesson, heard, onBack, onSent }: { lesson: Lesson; heard: Record<number, number> | null; onBack: () => void; onSent: (sent: Sent) => void }) {
  const [now] = useState(() => Date.now())
  const phrases = useMemo(() => {
    if (heard !== null) {
      return Object.keys(heard)
        .map(Number)
        .sort((a, b) => a - b)
    }
    return [...new Set(lesson.chapters.filter((stretch) => stretch.turn === 'asked').map((stretch) => stretch.phrase))].sort((a, b) => a - b)
  }, [heard, lesson])
  const [went, setWent] = useState<ReadonlyMap<number, Went>>(new Map())
  const [sending, setSending] = useState(false)
  const cycle: Went[] = heard === null ? ['held', 'slipped', 'missed'] : ['held', 'slipped']
  const of = (phrase: number): Went => went.get(phrase) ?? 'held'

  const send = () => {
    setSending(true)
    const answered = phrases.filter((phrase) => of(phrase) !== 'missed')
    void Promise.all(answered.map((phrase) => answerByEar(lesson.phrases[phrase]!.card, of(phrase) === 'held', heard?.[phrase] ?? now, lesson.id)))
      .then((outcomes) => {
        const slipped = answered.filter((phrase) => of(phrase) === 'slipped').length
        onSent({
          held: answered.length - slipped,
          slipped,
          kept: outcomes.some((outcome) => outcome.kind === 'kept'),
        })
      })
      .finally(() => setSending(false))
  }

  if (phrases.length === 0) {
    return (
      <section className="flex flex-col gap-3">
        <p className="text-xl text-dim">Nothing was asked to the end yet, so there is nothing to say how it went.</p>
        <Button onClick={onBack} variant="primary" size={null} className="self-start px-4 py-3 text-lg">
          Back to the lesson
        </Button>
      </section>
    )
  }

  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <h3 className="text-xl font-semibold">How did it go?</h3>
        <p className="text-base text-faint">
          {heard === null
            ? 'Tap a phrase that did not come in the pause; tap again for one you did not get to. The rest count as held.'
            : 'Tap a phrase that did not come in the pause. The rest count as held.'}
        </p>
      </div>
      <ol className="flex flex-col gap-2">
        {phrases.map((phrase) => {
          const said = lesson.phrases[phrase]!
          const state = of(phrase)
          return (
            <li key={phrase}>
              <Button
                onClick={() => setWent((before) => new Map(before).set(phrase, cycle[(cycle.indexOf(state) + 1) % cycle.length]!))}
                aria-pressed={state !== 'held'}
                variant="ghost"
                size={null}
                className="flex w-full flex-col items-stretch gap-1 px-3 py-3 text-left font-normal whitespace-normal text-text aria-pressed:bg-raise"
              >
                <span className="flex items-baseline justify-between gap-3">
                  <span className={`text-lg ${state === 'missed' ? 'text-faint line-through' : 'text-accent'}`}>{said.target}</span>
                  <span className={`shrink-0 text-base ${state === 'slipped' ? 'text-bad' : 'text-faint'}`}>
                    {state === 'held' ? 'Held' : state === 'slipped' ? 'Slipped' : 'Not heard'}
                  </span>
                </span>
                <span className="text-base text-dim">{said.native}</span>
              </Button>
            </li>
          )
        })}
      </ol>
      <div className="flex items-center gap-3">
        <Button onClick={send} disabled={sending} variant="primary" size={null} className="px-4 py-3 text-lg">
          {sending ? 'Sending…' : 'That is how it went'}
        </Button>
        <Button onClick={onBack} variant="link" className="text-base text-faint underline">
          Back
        </Button>
      </div>
    </section>
  )
}

import { use, useEffect, useState } from 'react'

import { api, type Material, type MaterialSummary, type Materials, type StoryView, type Writer, type WriterKind } from '@/api'
import { Shell } from '@/App'
import { compileCommand, costLine, making, pickedLine, runsOf, stateLine } from '@/stories'

import { Button } from '@/components/ui/button'
import { Segment, SegmentedControl } from '@/components/ui/segmented-control'
import { useToastManager } from '@/components/ui/toast'

/** How often a story being written is asked about. */
const FOLLOW_MS = 3_000

/**
 * Stories written for the learner: a short one in the words they hold,
 * with three new ones said twice each, and questions on it.
 *
 * Claude writes it - from the stand with the API, or on the learner's own
 * computer with Claude Code - and the tutor checks every word against the
 * learner's before showing it: a story with a word outside them is sent
 * back with the words named. Taken, it is a text of the reader, and its new
 * words are in the deck.
 */
export function StoriesScreen({ materials: opening, onRead, onLeave }: { materials: Promise<Materials>; onRead: (text: number) => void; onLeave: () => void }) {
  const told = use(opening)
  const [writer, setWriter] = useState<Writer>(told.compiler)
  const [materials, setMaterials] = useState<MaterialSummary[]>(told.materials)
  const [open, setOpen] = useState<Material | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const toasts = useToastManager()

  const failed = (what: string) => (error: unknown) =>
    toasts.add({ title: what, description: error instanceof Error ? error.message : String(error), type: 'error' })

  const refresh = () =>
    api.materials().then((screen) => {
      setWriter(screen.compiler)
      setMaterials(screen.materials)
    })

  // A story being written is followed until it is done; one open on the
  // screen is read again when it is.
  const inMaking = materials.some((material) => making(material.state))
  useEffect(() => {
    if (!inMaking) return undefined
    const timer = window.setInterval(() => void refresh().catch(() => undefined), FOLLOW_MS)
    return () => window.clearInterval(timer)
  }, [inMaking])

  const show = (id: number) => {
    setBusy(`open:${id}`)
    void api
      .material(id)
      .then(setOpen)
      .catch(failed('Not opened'))
      .finally(() => setBusy(null))
  }

  const ask = () => {
    setBusy('ask')
    void api
      .askStory()
      .then((material) => setMaterials((before) => [material, ...before.filter((each) => each.id !== material.id)]))
      .catch(failed('Not asked'))
      .finally(() => setBusy(null))
  }

  const choose = (provider: WriterKind) => {
    setBusy('writer')
    void api
      .chooseWriter(provider)
      .then(setWriter)
      .then(refresh)
      .catch(failed('Not changed'))
      .finally(() => setBusy(null))
  }

  const accept = (material: Material) => {
    setBusy('accept')
    void api
      .acceptMaterial(material.id)
      .then((accepted) => {
        toasts.add({
          title: 'In your texts',
          description: pickedLine(accepted.picked),
          actionProps: { children: 'Read it', onClick: () => onRead(accepted.text_id) },
        })
        setOpen(null)
        return refresh()
      })
      .catch(failed('Not taken'))
      .finally(() => setBusy(null))
  }

  const dismiss = (material: Material) => {
    setBusy('dismiss')
    void api
      .dismissMaterial(material.id)
      .then(() => {
        setOpen(null)
        return refresh()
      })
      .catch(failed('Not set aside'))
      .finally(() => setBusy(null))
  }

  const back = open ? () => setOpen(null) : onLeave

  return (
    <Shell
      aside={
        <Button onClick={back} variant="link" className="text-base text-faint underline">
          {open ? 'Back to stories' : 'Back to today'}
        </Button>
      }
    >
      {open ? (
        <Opened material={open} busy={busy} onAccept={() => accept(open)} onDismiss={() => dismiss(open)} onRead={onRead} />
      ) : (
        <>
          <header className="flex flex-col gap-1">
            <h2 className="text-2xl font-semibold tracking-tight">Stories</h2>
            <p className="text-base text-faint">
              A short story in the words you hold, with three new ones said twice each, and questions on it. Claude writes it; the tutor checks every word
              against yours before you see it.
            </p>
          </header>

          <section className="flex flex-col gap-3">
            <Button onClick={ask} disabled={busy !== null || inMaking} variant="primary" size={null} className="self-start px-4 py-3 text-lg">
              {busy === 'ask' ? 'Asking…' : inMaking ? 'A story is being written' : 'Write me a story'}
            </Button>
            <WriterChoice writer={writer} busy={busy} onChoose={choose} waiting={inMaking} />
          </section>

          {materials.length > 0 && (
            <section className="flex flex-col gap-1">
              <h3 className="text-base font-medium tracking-caption text-dim uppercase">Yours</h3>
              <ul className="flex flex-col">
                {materials.map((material) => (
                  <li key={material.id}>
                    <Listed material={material} writer={writer} busy={busy} onOpen={() => show(material.id)} onRead={onRead} />
                  </li>
                ))}
              </ul>
            </section>
          )}
        </>
      )}
    </Shell>
  )
}

/** Who writes: the stand's API, or the learner's computer, and what that asks of them. */
function WriterChoice({ writer, busy, waiting, onChoose }: { writer: Writer; busy: string | null; waiting: boolean; onChoose: (kind: WriterKind) => void }) {
  const command = compileCommand(window.location.origin)
  return (
    <div className="flex flex-col gap-2">
      {writer.api && (
        <>
          <span id="writer" className="text-base text-dim">
            Who writes
          </span>
          <SegmentedControl
            aria-labelledby="writer"
            value={writer.provider}
            onValueChange={(value) => onChoose(value === 'desk' ? 'desk' : 'api')}
            disabled={busy !== null}
          >
            <Segment value="api">The stand</Segment>
            <Segment value="desk">Your computer</Segment>
          </SegmentedControl>
        </>
      )}
      {writer.provider === 'api' ? (
        <p className="text-base text-faint">Written on the stand with the Claude API, paid by its key: each story says what it cost.</p>
      ) : (
        <div className="flex flex-col gap-1.5">
          <p className="text-base text-faint">
            {waiting ? 'Waiting for your computer. ' : ''}Written on your computer, with your own Claude Code: run this where it is signed in, and the stories
            waiting here are written and handed back.
          </p>
          <code className="self-start rounded-xs bg-raise px-2 py-1 font-mono text-base break-all text-text">{command}</code>
        </div>
      )}
    </div>
  )
}

/** A material in the list: what it is, where it is, what it cost. */
function Listed({
  material,
  writer,
  busy,
  onOpen,
  onRead,
}: {
  material: MaterialSummary
  writer: Writer
  busy: string | null
  onOpen: () => void
  onRead: (text: number) => void
}) {
  const title = material.title ?? 'A story'
  const asked = new Date(material.asked_at).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' })
  const opens = material.state === 'ready' || material.state === 'failed'
  const content = (
    <>
      <span className="flex items-baseline justify-between gap-3">
        <span className="text-lg text-balance">{title}</span>
        <span className="shrink-0 text-base text-dim">{asked}</span>
      </span>
      <span className="text-base text-dim">
        {stateLine(material, writer)}
        {material.new_words.length > 0 ? ` · new: ${material.new_words.join(', ')}` : ''}
      </span>
      {material.state === 'failed' && material.error && <span className="text-base text-faint">{material.error}</span>}
      <span className="text-sm text-faint">{costLine(material.cost)}</span>
    </>
  )
  const row = 'flex w-full flex-col items-stretch gap-1 px-3 py-3 text-left font-normal whitespace-normal text-text'
  if (opens) {
    return (
      <Button onClick={onOpen} disabled={busy !== null} variant="ghost" size={null} className={row}>
        {content}
      </Button>
    )
  }
  if (material.state === 'accepted' && material.text_id !== null) {
    const text = material.text_id
    return (
      <Button onClick={() => onRead(text)} variant="ghost" size={null} className={row}>
        {content}
      </Button>
    )
  }
  return <div className={row}>{content}</div>
}

/** A story open to read before deciding: take it, or set it aside. */
function Opened({
  material,
  busy,
  onAccept,
  onDismiss,
  onRead,
}: {
  material: Material
  busy: string | null
  onAccept: () => void
  onDismiss: () => void
  onRead: (text: number) => void
}) {
  const writtenBy = material.model ? `Written by ${material.model}${material.provider === 'desk' ? ' on your computer' : ' on the stand'}` : null
  const replies =
    material.attempts > 1 ? `${material.attempts} replies, ${material.refused.length} sent back for words outside yours` : material.attempts === 1 ? '1 reply' : null
  return (
    <article className="flex flex-col gap-6">
      {material.story ? (
        <Story story={material.story} />
      ) : (
        <header className="flex flex-col gap-1">
          <h2 className="text-2xl font-semibold tracking-tight">Not written</h2>
          <p className="text-base text-dim">{material.error ?? 'The writer gave nothing to read.'}</p>
        </header>
      )}

      <section className="flex flex-col gap-1">
        <p className="text-base text-dim">{costLine(material.cost)}</p>
        <p className="text-sm text-faint">
          {[writtenBy, replies, `${material.known} words of yours when asked`, `${material.template} template v${material.version}`].filter(Boolean).join(' · ')}
        </p>
      </section>

      {material.refused.length > 0 && (
        <details className="text-base text-faint">
          <summary className="cursor-pointer text-dim">Why the tutor sent it back</summary>
          <ol className="mt-2 flex list-decimal flex-col gap-2 pl-5">
            {material.refused.map((reasons, index) => (
              <li key={index} className="whitespace-pre-line">
                {reasons}
              </li>
            ))}
          </ol>
        </details>
      )}

      <div className="flex flex-wrap items-center gap-3">
        {material.state === 'ready' && (
          <Button onClick={onAccept} disabled={busy !== null} variant="primary" size={null} className="px-4 py-3 text-lg">
            {busy === 'accept' ? 'Taking…' : 'Take it'}
          </Button>
        )}
        {material.state === 'accepted' && material.text_id !== null && (
          <Button onClick={() => onRead(material.text_id!)} variant="primary" size={null} className="px-4 py-3 text-lg">
            Read it in your texts
          </Button>
        )}
        {material.state !== 'accepted' && (
          <Button onClick={onDismiss} disabled={busy !== null} variant="ghost" size={null} className="px-4 py-3 text-lg text-text">
            {busy === 'dismiss' ? 'Setting aside…' : 'Set it aside'}
          </Button>
        )}
      </div>
      {material.state === 'ready' && (
        <p className="text-base text-faint">Taken, it is one of your texts, and its three new words go into your deck, met in its sentences.</p>
      )}
    </article>
  )
}

/** The story itself: its sentences with the new words marked, the words, and the questions. */
function Story({ story }: { story: StoryView }) {
  const [shown, setShown] = useState<ReadonlySet<number>>(new Set())
  return (
    <>
      <header className="flex flex-col gap-1">
        <h2 className="text-2xl font-semibold tracking-tight text-balance">{story.title}</h2>
      </header>

      <section className="flex flex-col gap-4 text-xl leading-relaxed">
        {story.paragraphs.map((paragraph, index) => (
          <p key={index}>
            {paragraph.map((line, sentence) => (
              <span key={sentence}>
                {runsOf(line).map((run, piece) =>
                  run.word === null ? (
                    <span key={piece}>{run.text}</span>
                  ) : (
                    <mark key={piece} className="rounded-xs bg-accent-soft text-text">
                      {run.text}
                    </mark>
                  ),
                )}{' '}
              </span>
            ))}
          </p>
        ))}
      </section>

      <section className="flex flex-col gap-2">
        <h3 className="text-base font-medium tracking-caption text-dim uppercase">New words</h3>
        <dl className="grid grid-cols-[auto_1fr] items-baseline gap-x-4 gap-y-1.5">
          {story.new_words.map((word) => (
            <div key={word.word} className="contents">
              <dt className="text-lg font-medium">{word.word}</dt>
              <dd className="text-lg text-dim">
                {word.meaning}
                {word.gloss && word.gloss !== word.meaning ? <span className="text-base text-faint"> · {word.gloss}</span> : null}
              </dd>
            </div>
          ))}
        </dl>
      </section>

      <section className="flex flex-col gap-2">
        <h3 className="text-base font-medium tracking-caption text-dim uppercase">Questions</h3>
        <ol className="flex list-decimal flex-col gap-2 pl-6">
          {story.questions.map((question, index) => (
            <li key={index} className="text-lg">
              <span>{question.question}</span>{' '}
              {shown.has(index) ? (
                <span className="text-dim">{question.answer}</span>
              ) : (
                <Button
                  onClick={() => setShown((before) => new Set(before).add(index))}
                  variant="link"
                  size={null}
                  className="inline text-base text-faint underline"
                >
                  answer
                </Button>
              )}
            </li>
          ))}
        </ol>
      </section>

      {/* Below the story, not above it: the formulas are what it was built
          from, not what it is about. */}
      {story.formulas.length > 0 && <p className="text-sm text-faint">Built on your formulas: {story.formulas.join(' · ')}</p>}
    </>
  )
}

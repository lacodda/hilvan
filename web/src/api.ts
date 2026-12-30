/** What the server answers with, and the calls that ask it. */

/** A pair: the learner's own language and the language being learnt. */
export interface Pair {
  /** The prompt, in the learner's own language. */
  native: string
  /** The answer, in the language being learnt. */
  target: string
}

/** A word marked in a sentence: where it stands, and how it is spelt there. */
export interface Mark {
  /** The word's id, `en:doctor`. */
  word: string
  lemma: string
  /** As spelt in the sentence: "went" for go; for a phrase, from its first word to its last. */
  form: string
  /** The character it starts at. */
  start: number
  /** A phrase's own words as they stand - "turned" and "off" - absent for a word of one. */
  parts?: string[]
}

/** A worked example of a formula: a sentence, what it means, and its words. */
export interface Sample extends Pair {
  sentence: number
  words: Mark[]
  /** Other spellings just as right: "I am not hungry." for "I'm not hungry.". */
  accept: string[]
  /** The topics the sentence is about, by id; absent when it is in none. */
  topics?: string[]
}

/** One filling for a slot, with the forms that agree with it. */
export interface Value extends Pair {
  /** What `say` picks from for agreement: `be` is "is" on "he". */
  forms: Record<string, string>
  /** Whether this is one of the learner's own words rather than the pack's. */
  own: boolean
}

/** What kind of the learner's own words a slot takes. */
export type OwnKind = 'noun' | 'verb'

/** A hole in a formula's pattern, with what can go in it. */
export interface Slot {
  name: string
  /** The kind of own words the slot takes besides its values, when any. */
  takes: OwnKind | null
  values: Value[]
}

/** A formula another stands on, and where it stands. */
export interface Parent {
  id: string
  name: string
  stitch: Stitch
}

/** Which of the three ways a shape can be said. */
export type Form = 'statement' | 'negation' | 'question'

/** Another form of the same shape, as the switch on the card shows it. */
export interface Sister {
  id: string
  form: Form
  name: string
  pattern: string
  /** Where that form stands, so the switch can show what is still untouched. */
  stitch: Stitch
}

/** A grammar formula: a shape sentences are assembled from. */
export interface Formula {
  id: string
  name: string
  pattern: string
  /** The sentence a substitution says, with `<slot>` and `<slot:form>` holes. */
  say: string | null
  explanation: string
  samples: Sample[]
  slots: Slot[]
  /** The shape this is one form of, when it is one of several. */
  family: string | null
  form: Form | null
  /** The other forms of the same shape. Empty when the formula stands alone. */
  sisters: Sister[]
  /** Other templates as right as `say`: "<pronoun>'d like <thing>.". */
  accept: string[]
  /** The formulas this one stands on; it opened once they were all sewn. */
  parents: Parent[]
  /** Which language each side is in, ISO 639-1: what the voice is asked for. */
  languages: { native: string; target: string }
}

/** How far along a formula is - the basting stitch the product is named after. */
export type Stitch = 'new' | 'basted' | 'sewn'

/**
 * Which way round a formula is being asked.
 *
 * Producing is saying it: the prompt is in your own language. Recognising is
 * understanding it: the prompt is the English. They are scheduled apart,
 * because they are learnt apart.
 */
export type Direction = 'produce' | 'recognise'

/**
 * How fast a card usually comes.
 *
 * The second dimension of knowing something: stability says whether it is
 * still there, pace says whether it still costs thought. Shown, never used to
 * schedule.
 */
export interface Pace {
  /** The median of the last few answers, in milliseconds. */
  typical_ms: number
  /** The most recent answer. */
  last_ms: number
  /** How many timed answers the median rests on. */
  answers: number
}

/**
 * Where a sentence comes from: a worked example of a formula, or a text the
 * learner reads - `id` and `title` null once the text is gone and the
 * sentence is kept for a word taken from it.
 */
export type Source = { kind: 'formula'; id: string } | { kind: 'text'; id: number | null; title: string | null }

/** One sentence a word stands in. */
export interface Context {
  sentence: number
  /** The sentence, in the language being learnt. */
  text: string
  /** What it means, in the learner's own; null for a sentence of a text. */
  translation: string | null
  /** How the word is spelt here. */
  form: string
  /** The character the word starts at. */
  start: number
  source: Source
  /** Whether this is the sentence the word is heard in. */
  anchor: boolean
}

/** A word: a lemma met inside sentences. */
export interface Word {
  /** `en:doctor`. */
  id: string
  /** As written: "doctor", "I", "Monday". */
  lemma: string
  /** What it means, in the learner's own language; null when the pack has no gloss for it. */
  gloss: string | null
  /** How it sounds, IPA. */
  ipa: string | null
  /** Its place among the commonest words of the language, 1 the commonest. */
  rank: number | null
  /** The smallest level that holds it - 1000, 2000 or 5000 - or null past it. */
  level: number | null
  /** The sentences it has been met in, its anchor first. */
  contexts: Context[]
  /** The other words of its family - decision and decisive for decide - commonest first. */
  family: Kin[]
  languages: { native: string; target: string }
}

/** A word of the same family, shown with the word it is kin to. */
export interface Kin {
  /** `en:decision`. */
  id: string
  lemma: string
  gloss: string | null
  /** What the learner holds of it; null when it is not in hand. */
  hold: Hold | null
}

/** One word of a pair the learner confuses. */
export interface Side {
  /** `en:tell`. */
  id: string
  lemma: string
  gloss: string | null
  /** How many times it was typed where the other one stood. */
  typed_for_the_other: number
}

/** A sentence a pair asks, with the word left out. */
export interface Question {
  /** The whole sentence. */
  text: string
  /** Where the word stands in it, in characters: what the card hides. */
  start: number
  length: number
  /** What it means in the learner's own language, when it is known. */
  translation: string | null
  /** The word that stands there: one of the pair's ids. */
  answer: string
}

/** Two words the learner typed one for the other, and the sentences that tell them apart. */
export interface WordPair {
  /** `en:say|tell`. */
  id: string
  words: Side[]
  questions: Question[]
  languages: { native: string; target: string }
}

/** A sentence of a pair, answered: the sentence as shown, and the word chosen for its gap. */
export interface Choice {
  text: string
  chosen: string
}

/** A topic the pack's sentences are about. */
export interface Topic {
  id: string
  /** As shown: "Food and drink". */
  name: string
}

/** What every item in today's queue carries, whatever it is about. */
interface DueCommon {
  stitch: Stitch
  is_new: boolean
  due: string
  pace: Pace | null
  /** How firmly it holds, in days: FSRS's stability. 0 for a card never answered. Drawn as a bar. */
  stability: number
  /** The topics of the sentences it is asked in, by id. */
  topics: string[]
}

/** A formula, asked one way round. */
export type FormulaDue = DueCommon & { kind: 'formula'; formula: Formula; direction: Direction }

/** A word, asked in its sentence. */
export type WordDue = DueCommon & { kind: 'word'; word: Word }

/** Two words the learner confuses, asked in sentences with the word left out. */
export type PairDue = DueCommon & { kind: 'pair'; pair: WordPair }

/** One item in today's queue. */
export type Due = FormulaDue | WordDue | PairDue

/** How many formulas or words stand in each state. */
export interface Counts {
  new: number
  basted: number
  sewn: number
}

/** The same standing told once per direction. */
export interface Progress {
  produce: Counts
  recognise: Counts
}

/** One level - the commonest 1000, 2000 or 5000 words - and the learner's words in it. */
export interface Level {
  size: number
  basted: number
  sewn: number
}

/** Where the learner stands with words. */
export interface Words {
  /** The pack's words, by state. */
  counts: Counts
  /** Every word in hand against the levels, the pack's and those declared known. */
  levels: Level[]
  /** Met in a sentence and not started yet. */
  waiting: number
  /** Held on the learner's word alone: declared known and not asked since. */
  declared: number
  /** How many of those are likely guesses, by the inventory's made-up words. */
  doubtful: number
}

/** The formula next in line, and the parents it is waiting on. */
export interface Next {
  id: string
  name: string
  /** Parents not yet sewn; empty when it waits only for a day with room. */
  waits_for: Parent[]
}

/** What a day has room for that is new, and what took the rest. */
export interface Room {
  /** Cards that had waited through a whole day they could have been answered on, as the day began. */
  debt: number
  /** New words the day opens, all told: ten, one fewer for every card of debt. */
  words: number
  /** New formulas the day opens: one while the debt leaves room for a word. */
  formulas: number
}

/** A break: the schedule's clock stopped while the learner is away. */
export interface Break {
  id: number
  starts_at: string
  /** When the learner is back; null until they say so. */
  ends_at: string | null
}

/** Last week's slips, as the first sitting of a week is told them. */
export interface Note {
  /** The Monday of the week, YYYY-MM-DD. */
  starts_on: string
  slipped: number
  /** The first few, by name. */
  names: string[]
}

/** Everything the Today screen shows. */
export interface Today {
  queue: Due[]
  reviewed_today: number
  counts: Counts
  progress: Progress
  words: Words
  /** The next formula not opening today, or null once all have started. */
  next: Next | null
  room: Room
  /** The break the learner is on; the queue is empty while there is one. */
  on_break: Break | null
  /** The last answer, when the time since it could be counted as a break. */
  away_since: string | null
  /** What slipped last week, while this week has had no answer yet. */
  last_week: Note | null
  /** When the tutor read this: a copy kept on the device says how old it is. */
  as_of: string
  /** How long an answer usually takes, by kind: what a short sitting is measured with. */
  usual: Usual
  /** When the cards not in the queue come back over the next week, earliest first. */
  coming: string[]
  /** The topics the packs' sentences are about: what a sitting of one topic is chosen from. */
  topics: Topic[]
}

/** How long an answer usually takes, in milliseconds; null before there are enough. */
export interface Usual {
  produce: number | null
  recognise: number | null
  word: number | null
  pair: number | null
}

/** Today as the device read it: from the tutor, or from the copy kept for the road. */
export interface Read {
  today: Today
  /** True when the tutor was out of reach and this is the copy last read. */
  cached: boolean
  /** When the read began, by this device's clock. */
  readAt: number
}

/**
 * Put on an answer the service worker gave from its copy because the tutor
 * did not answer. Named in `public/sw.js` too.
 */
export const FROM_CACHE = 'x-hilvan-cached'

/** Something the learner had come up with, and then could not. */
export interface Slip {
  kind: 'formula' | 'word'
  id: string
  /** The formula's name, or the word's lemma. */
  name: string
  /** Which way round a formula slipped; null for a word. */
  direction: Direction | null
  /** What a word means; null for a formula. */
  gloss: string | null
  at: string
  /** Where it stands now. */
  stitch: Stitch
  /** Whether it slipped from the learner's declaration that they knew it. */
  declared: boolean
}

/** One week's slips. */
export interface Week {
  /** Its Monday, YYYY-MM-DD. */
  starts_on: string
  slips: Slip[]
}

/** What slipped this week and last. */
export interface Drift {
  this_week: Week
  last_week: Week
}

/** How the answer went. The four the drill offers. */
export type Rating = 'again' | 'hard' | 'good' | 'easy'

/** What an answer changed. */
export interface Reviewed {
  stitch: Stitch
  due: string
  interval_days: number
  pace: Pace | null
  /** The grade it was given: the learner's when heard, the turns' when typed. */
  rating: Rating
  /** Words whose failure was sent to their own cards. */
  words: string[]
  /** How firmly it holds now, and held before the answer, in days. */
  stability: number
  stability_before: number
}

/**
 * Which question a typed turn asked: one of the formula's own sentences, by
 * id, or a substitution, by the value put in each slot.
 */
export type Asked = { sample: number } | { values: Record<string, string> }

/** One typed turn. */
export interface Turn {
  asked: Asked
  typed: string
}

/** What went wrong in a typed answer. */
export type Failure = 'formula' | 'order' | 'word'

/** One word of the right answer, and whether the typed answer had it. */
export interface Expected {
  text: string
  /** A word the formula carries, rather than the formula's own. */
  word: boolean
  came: boolean
}

/** What the check of a typed turn found. */
export interface Checked {
  correct: boolean
  /** The formula's own answer, as it is heard. */
  answer: string
  /** The right answer closest to what was typed. */
  closest: string
  expected: Expected[]
  /** Words typed that the right answer does not have. */
  extra: string[]
  failure: Failure | null
  /** Words the shape carried that did not come. */
  missed: string[]
}

/** One of the learner's own words. */
export interface OwnWord {
  id: number
  kind: OwnKind
  native: string
  target: string
  /** Whether the lexicon knows every word of it - a hint at a typo. */
  known: boolean
}

/** How fast a sentence is said: slowly while it is new. */
export type Tempo = 'slow' | 'normal'

/** A voice the learner can choose. */
export interface Voice {
  engine: 'piper' | 'elevenlabs'
  id: string
  name: string
  /** Empty for a voice that speaks any language. */
  languages: string[]
}

/** One language as the voices screen shows it. */
export interface LanguageVoices {
  code: string
  /** `native` for the learner's own language, `target` for one being learnt. */
  role: 'native' | 'target'
  /** The voice it is spoken in now, and whether the learner chose it. */
  spoken: { voice: Voice; chosen: boolean } | null
  options: Voice[]
  /** A sentence of the material to hear a voice say. */
  sample: string | null
}

/** Whether an engine is configured and answering; `refused` is an answer, and not to this key. */
export type EngineState = 'ok' | 'unreachable' | 'refused' | 'off'

/** What an ElevenLabs key is allowed apart from the rest. */
export type Permission = 'text_to_speech' | 'voices_read' | 'user_read'

/** What is left of the ElevenLabs budget, and whether it will last. */
export interface Budget {
  remaining: number
  limit: number
  resets_at: string | null
  per_day: number
  runs_out_at: string | null
  lasts: boolean
}

/** Everything the voices screen shows. */
export interface VoicesScreen {
  languages: LanguageVoices[]
  piper: EngineState
  elevenlabs: EngineState
  budget: Budget | null
  /** The permissions the ElevenLabs key is known to lack. */
  missing: Permission[]
}

/** Which side of a phrase a lesson asks for: say it, or understand it. */
export type Asks = 'produce' | 'recognise'

/** The card a phrase heard in a lesson answers. */
export type CardRef = { kind: 'formula'; id: string; direction: Direction } | { kind: 'word'; id: string }

/** One phrase of an audio lesson, and the card it answers. */
export interface Phrase {
  card: CardRef
  /** What it means, in the learner's own language. */
  native: string
  /** The phrase, in the language being learnt. */
  target: string
  asks: Asks
  /** Heard for the first time in this lesson. */
  fresh: boolean
}

/** A stretch of a lesson's file: a phrase heard - for the first time, or in an echo lesson - or asked. */
export interface Stretch {
  /** The phrase, by its place in the lesson's list. */
  phrase: number
  turn: 'heard' | 'asked'
  start_ms: number
  end_ms: number
}

/**
 * What kind of lesson: `recall` asks - a question, a pause to answer aloud,
 * the answer - and is graded afterwards; `echo` says each phrase with room to
 * say it after, and asks nothing.
 */
export type LessonKind = 'recall' | 'echo'

/** What made a lesson: the learner, the morning, or a week made ahead. */
export type LessonOrigin = 'asked' | 'morning' | 'ahead'

/** An audio lesson, as the tutor makes it. */
export interface Lesson {
  id: number
  asked_at: string
  /** The tutor's day it is for, YYYY-MM-DD. */
  day: string
  kind: LessonKind
  origin: LessonOrigin
  minutes: number
  /** `waiting`: made ahead, its turn not come - a stand makes one at a time. */
  state: 'waiting' | 'building' | 'ready' | 'failed'
  /** Why it failed, in words to act on. */
  error: string | null
  /** While it is being made: the lines said so far, of how many. */
  done: number
  total: number
  built_at: string | null
  length_ms: number | null
  /** What its new lines cost the paid voice. */
  credits: number
  /** How many of its phrases the stand-in voice said: the paid one could not pay, or be reached. */
  stand_in: number
  /** When it was graded, on whichever device; `null` until then. */
  graded_at: string | null
  /** In the order first heard; empty until ready. */
  phrases: Phrase[]
  chapters: Stretch[]
}

/** What the lesson screen opens on. */
export interface Lessons {
  /** The length the learner likes, in minutes. */
  minutes: number
  /** The lengths there are. */
  lengths: number[]
  /** The lessons kept: the latest day first, the latest made first within a day. */
  lessons: Lesson[]
  /** Whether the day's lesson is made every morning: lessons were taken this week. */
  mornings: boolean
  /** The podcast feed's path on the tutor, secret and all; `null` with no feed. */
  feed: string | null
}

/** A word the inventory asks about. */
export interface InventoryItem {
  /** What it means, by the pack's glossary: shown once the word is answered, never before. */
  gloss: string | null
  /** `en:house`: what the answer is sent back under. */
  word: string
  lemma: string
  /** How it sounds, IPA, when the lexicon has it. */
  ipa: string | null
  /** Its place in the frequency list, 1 the commonest; for a made-up word, the place it is asked at. */
  rank: number
  /** Not a word at all: said once it is answered, never before. */
  made_up: boolean
}

/** How far "I know it" can be trusted, by the made-up words among the real. */
export interface Trust {
  /** Made-up words asked. */
  asked: number
  /** Those of them said to be known. */
  claimed: number
  /** The share of "I know it" that is likely a guess, 0 to 1; null while too few were asked to say. */
  guessed: number | null
}

/** One level, and how far the inventory has gone through it. */
export interface Reach {
  size: number
  /** Words of the level still to be asked. */
  left: number
  /** Words of the level answered "I know it". */
  known: number
}

/** Where the inventory stands, and what it asks next. */
export interface InventoryRun {
  /** The language being learnt; null before a pack is loaded. */
  language: string | null
  /** The next words to ask, commonest first. */
  next: InventoryItem[]
  levels: Reach[]
  /** Answers given, either way, to words that are words. */
  answered: number
  known: number
  trust: Trust
}

/** One answer of the inventory. */
export interface InventoryAnswer {
  word: string
  known: boolean
}

/** Where the learner stood at a moment, counted the way Today counts. */
export interface Snapshot {
  at: string
  progress: Progress
  words: Words
  /** Answers given by then, asked ones. */
  answers: number
}

/** Where the learner stood at a moment, beside where they stand now. */
export interface Standings {
  then: Snapshot
  now: Snapshot
  /** The first answer the tutor asked for, if any. */
  began: string | null
}

/** Where the learner stands with a lemma: in the deck and not started, being learnt, held. */
export type Hold = 'deck' | 'basted' | 'sewn'

/** How a running word of a text stands, as the core counts it. */
export type Standing = 'name' | 'beyond' | 'unknown' | Hold

/** How a text stands, counted in running words. Names are not in `words`. */
export interface Coverage {
  words: number
  sewn: number
  basted: number
  deck: number
  unknown: number
  beyond: number
  names: number
}

/** How a text came in: written out, a web page, a Wikipedia article, a book. */
export type TextFormat = 'plain' | 'markdown' | 'subtitles' | 'html' | 'wiki' | 'epub' | 'fb2'

/** A chapter as a list or the contents show it. */
export interface ChapterSummary {
  /** Its place among the chapters, from 0. */
  position: number
  title: string | null
  /** The paragraph it starts at, through the whole text. */
  paragraph: number
  paragraphs: number
  coverage: Coverage
}

/** A text as the list shows it. */
export interface TextSummary {
  id: number
  title: string
  author: string | null
  /** The link it came from; null for a text pasted or opened from a file. */
  source: string | null
  language: string
  format: TextFormat
  added_at: string
  opened_at: string | null
  /** The paragraph the learner stopped at, through the whole text, from 0. */
  paragraph: number
  paragraphs: number
  finished_at: string | null
  coverage: Coverage
  /** How many chapters it has: 1 for anything but a book. */
  chapters: number
  /** The chapter the learner stopped in. */
  chapter: ChapterSummary
}

/** What to read next: a text of the learner's at the chapter they are in, or an item of the shelf. */
export type NextRead =
  | {
      kind: 'text'
      id: number
      title: string
      /** The chapter, for a book. */
      chapter: number | null
      chapter_title: string | null
      /** How much of it is the learner's, in whole percent. */
      yours: number
      started: boolean
    }
  | { kind: 'shelf'; id: string; title: string; author: string | null; estimate: number }

/** The learner's texts, and what to read next. */
export interface Texts {
  texts: TextSummary[]
  next: NextRead | null
}

/** An open text of the shelf. */
export interface ShelfItem {
  id: string
  kind: 'book' | 'article'
  title: string
  author: string | null
  source: string
  /** Running words, names left out. */
  words: number
  /** The lexicon it needs for 95% of it; null past the whole lexicon. */
  level: number | null
  /** About how much of it is the learner's, in percent. */
  estimate: number
  /** The learner's text it became, once taken. */
  taken: number | null
}

/** One running word of a sentence. */
export interface Token {
  /** The character it starts at, counted in code points. */
  start: number
  length: number
  /** The words it is made of, each the lemmas it can be, as indices into the text's `lemmas`. */
  parts: number[][]
  name: boolean
}

/** One sentence of a text, read. */
export interface Line {
  sentence: number
  text: string
  tokens: Token[]
}

/** A chapter of a text as the reader shows it. */
export interface Text extends TextSummary {
  /** Every chapter, with how much of each is the learner's. */
  contents: ChapterSummary[]
  /** The chapter shown: its position among `contents`. */
  shown: number
  /** The shown chapter's paragraphs, each the sentences in it. */
  lines: Line[][]
  /** Every lemma its words can be, `en:go`. */
  lemmas: string[]
  /** What the learner holds of each, by the same index. */
  holds: (Hold | null)[]
}

/** A sentence of the learner's own material a word stands in. */
export interface Example {
  sentence: number
  text: string
  translation: string | null
  start: number
  length: number
  source: Source
}

/** What the learner holds of each word a change touched; null for nothing. */
export type Holds = Record<string, Hold | null>

/** Whether the door is locked, and whether this browser is through it. */
export interface Session {
  required: boolean
  signed_in: boolean
}

/** Who writes material: the Claude API from the stand, or Claude Code on the learner's computer. */
export type WriterKind = 'api' | 'desk'

/** Where a material is: asked for, being written, read to decide, taken, given up, set aside. */
export type MaterialState = 'waiting' | 'compiling' | 'ready' | 'failed' | 'accepted' | 'dismissed'

/** Tokens, as the writer counted them. */
export interface Usage {
  input: number
  output: number
  cache_write: number
  cache_read: number
}

/** What a material cost: every reply it took, the refused ones too. */
export interface Cost {
  tokens: Usage
  /** Millionths of a dollar, of the replies the API wrote. */
  micros: number
  /** Whether some of it the learner's Claude subscription paid for: tokens without money. */
  subscription: boolean
  /** Whether some reply came from a model with no known price. */
  unpriced: boolean
}

/** A material as the list shows it. */
export interface MaterialSummary {
  id: number
  template: string
  /** The version of the template it was asked with. */
  version: number
  state: MaterialState
  asked_at: string
  built_at: string | null
  title: string | null
  new_words: string[]
  error: string | null
  /** Replies written so far, the refused ones too. */
  attempts: number
  cost: Cost
  /** The text an accepted story became. */
  text_id: number | null
}

/** A new word of a story: where it stands in a sentence, by character, and which of the three it is. */
export interface StoryMark {
  start: number
  length: number
  word: number
}

export interface StoryLine {
  text: string
  marks: StoryMark[]
}

/** A story as the learner reads it before taking it. */
export interface StoryView {
  title: string
  /** Paragraphs of sentences. */
  paragraphs: StoryLine[][]
  new_words: { word: string; meaning: string; gloss: string | null }[]
  questions: { question: string; answer: string }[]
  /** The formulas it is built on, by name. */
  formulas: string[]
}

/** One material whole. */
export interface Material extends MaterialSummary {
  story: StoryView | null
  /** The model the kept reply came from. */
  model: string | null
  provider: WriterKind | null
  /** Why the replies before it were refused, the first first. */
  refused: string[]
  /** How many words were in hand when it was asked for. */
  known: number
}

/** Who writes material on this stand, and whether it could be the API. */
export interface Writer {
  provider: WriterKind
  /** Whether the stand has a Claude API key. */
  api: boolean
  model: string
}

export interface Materials {
  compiler: Writer
  materials: MaterialSummary[]
}

/** What taking a story made: a text of the reader, and the new words put in the deck. */
export interface Accepted {
  text_id: number
  picked: string[]
}

/** A request the server turned away for want of a session. */
export class Unauthorized extends Error {
  constructor() {
    super('sign in first')
    this.name = 'Unauthorized'
  }
}

/** The tutor could not be reached, and nothing was kept to answer instead. */
export class Unreachable extends Error {
  constructor() {
    super('The tutor cannot be reached from here, and nothing was kept on this device to go on with.')
    this.name = 'Unreachable'
  }
}

async function respond(path: string, init?: RequestInit): Promise<Response> {
  let response: Response
  try {
    response = await fetch(`/api${path}`, {
      ...init,
      headers: init?.body ? { 'content-type': 'application/json', ...init.headers } : init?.headers,
    })
  } catch {
    throw new Unreachable()
  }
  if (response.status === 401) {
    throw new Unauthorized()
  }
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as { error?: string } | null
    throw new Error(body?.error ?? `the server answered ${response.status}`)
  }
  return response
}

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  return (await (await respond(path, init)).json()) as T
}

/** Where a lesson is read, without `/api`. */
export const lessonPath = (id: number): string => `/lessons/${id}`

/** Where a lesson's file is fetched from. */
export const lessonAudioUrl = (id: number): string => `/api/lessons/${id}/audio`

/** Where a lesson's file is saved from: handed over as a file named by its day and kind. */
export const lessonDownloadUrl = (id: number): string => `/api/lessons/${id}/audio?download=true`

export const api = {
  session: () => call<Session>('/session'),
  logIn: (password: string) => call<Session>('/session', { method: 'POST', body: JSON.stringify({ password }) }),
  logOut: () => call<Session>('/session', { method: 'DELETE' }),
  /** Today, from the tutor or - out of its reach - from the copy the worker kept. */
  today: async (): Promise<Read> => {
    const readAt = Date.now()
    const response = await respond('/today')
    return { today: (await response.json()) as Today, cached: response.headers.get(FROM_CACHE) === '1', readAt }
  },
  formula: (id: string) => call<Formula>(`/formulas/${encodeURIComponent(id)}`),
  word: (id: string) => call<Word>(`/words/${encodeURIComponent(id)}`),
  pair: (id: string) => call<WordPair>(`/pairs/${encodeURIComponent(id)}`),
  voices: () => call<VoicesScreen>('/voices'),
  chooseVoice: (language: string, voice: Voice) =>
    call<Voice>(`/voices/${encodeURIComponent(language)}`, {
      method: 'PUT',
      body: JSON.stringify({ engine: voice.engine, voice: voice.id }),
    }),
  lessons: () => call<Lessons>('/lessons'),
  /** Asks for a lesson of `kind` and `minutes`; it is made on the stand, and followed by its id. */
  askLesson: (minutes: number, kind: LessonKind) => call<Lesson>('/lessons', { method: 'POST', body: JSON.stringify({ minutes, kind }) }),
  /** Asks for the week ahead: a recall lesson for every day of it that has none. */
  askWeek: (minutes: number) =>
    call<{ lessons: Lesson[] }>('/lessons/week', { method: 'POST', body: JSON.stringify({ minutes }) }).then((body) => body.lessons),
  lesson: (id: number) => call<Lesson>(lessonPath(id)),
  /** Opens the podcast feed at a new address, retiring the old one. */
  openFeed: () => call<{ feed: string }>('/feed', { method: 'POST' }).then((body) => body.feed),
  closeFeed: () => remove('/feed'),
  ownWords: () => call<{ words: OwnWord[] }>('/own-words').then((body) => body.words),
  addOwnWord: (kind: OwnKind, native: string, target: string) =>
    call<OwnWord>('/own-words', { method: 'POST', body: JSON.stringify({ kind, native, target }) }),
  removeOwnWord: (id: number) => remove(`/own-words/${id}`),
  inventory: () => call<InventoryRun>('/inventory'),
  /** Answers, oldest first; the run as it stands after them. */
  answerInventory: (answers: InventoryAnswer[]) =>
    call<InventoryRun>('/inventory', { method: 'POST', body: JSON.stringify({ answers }) }),
  /** Takes an answer back; the run as it stands after. */
  undoInventory: (word: string) => call<InventoryRun>(`/inventory/${encodeURIComponent(word)}`, { method: 'DELETE' }),
  /** Where the learner stood at `at`, an ISO moment, and stands now. */
  standing: (at: string) => call<Standings>(`/model/standing?${new URLSearchParams({ at }).toString()}`),
  /** Starts a break now, until `until` (an ISO moment) or until the learner is back. */
  takeBreak: (until: string | null) => call<Break>('/breaks', { method: 'POST', body: JSON.stringify({ until }) }),
  /** Counts the time since the last answer as a break that ended now. */
  countAway: () => call<Break>('/breaks/away', { method: 'POST' }),
  /** Ends the break going on: the learner is back. */
  endBreak: (id: number) => call<Break>(`/breaks/${id}/end`, { method: 'POST' }),
  /** Removes a break as if it had never been taken. */
  removeBreak: (id: number) => remove(`/breaks/${id}`),
  drift: () => call<Drift>('/drift'),
  texts: () => call<Texts>('/texts'),
  /** One chapter of a text, every word read: the one asked for, or the one the learner stopped in. */
  text: (id: number, chapter?: number) => call<Text>(textPath(id, chapter)),
  addText: (body: string, title: string | null, format: TextFormat | null) =>
    call<TextSummary>('/texts', { method: 'POST', body: JSON.stringify({ body, title, format }) }),
  /** A file as it is - a book, a page, subtitles - read by the tutor; its name says what it is. */
  addFile: (file: Blob, name: string) =>
    call<TextSummary>(`/texts/file?${new URLSearchParams({ name }).toString()}`, {
      method: 'POST',
      body: file,
      headers: { 'content-type': 'application/octet-stream' },
    }),
  /** A text by its link: a Gutenberg book, a Wikipedia article, a page, a file. */
  addLink: (url: string) => call<TextSummary>('/texts/link', { method: 'POST', body: JSON.stringify({ url }) }),
  shelf: () => call<{ items: ShelfItem[] }>('/shelf').then((body) => body.items),
  /** Takes an item of the shelf: fetched by the tutor and kept as a text. */
  takeFromShelf: (id: string) => call<TextSummary>(`/shelf/${encodeURIComponent(id)}`, { method: 'POST' }),
  /** Where the learner is in a text, and whether they have read it all. */
  placeInText: (id: number, place: { paragraph?: number; finished?: boolean }) =>
    call<TextSummary>(`/texts/${id}`, { method: 'PATCH', body: JSON.stringify(place) }),
  removeText: (id: number) => remove(`/texts/${id}`),
  examples: (word: string) => call<Example[]>(`/words/${encodeURIComponent(word)}/examples`),
  /** "I know these": declared; what the learner holds of each after. */
  declare: (words: string[]) =>
    call<{ declared: string[]; holds: Holds }>('/declarations', { method: 'POST', body: JSON.stringify({ words }) }),
  takeBack: (words: string[]) =>
    call<{ taken: string[]; holds: Holds }>('/declarations/take-back', { method: 'POST', body: JSON.stringify({ words }) }),
  /** Into the deck, with the sentence it stands in. */
  pick: (word: string, sentence: number, start: number) =>
    call<{ holds: Holds }>(`/words/${encodeURIComponent(word)}/picks`, { method: 'POST', body: JSON.stringify({ sentence, start }) }),
  unpick: (word: string, sentence: number) =>
    call<{ holds: Holds }>(`/words/${encodeURIComponent(word)}/picks/${sentence}`, { method: 'DELETE' }),
  materials: () => call<Materials>('/materials'),
  /** Asks for a story; it is written in the background and followed by its id. */
  askStory: () => call<Material>('/materials', { method: 'POST', body: JSON.stringify({ template: 'story' }) }),
  material: (id: number) => call<Material>(`/materials/${id}`),
  /** Takes a story: a text of the reader, its new words in the deck. */
  acceptMaterial: (id: number) => call<Accepted>(`/materials/${id}/accept`, { method: 'POST' }),
  dismissMaterial: (id: number) => remove(`/materials/${id}`),
  chooseWriter: (provider: WriterKind) => call<Writer>('/compiler', { method: 'PUT', body: JSON.stringify({ provider }) }),
}

/**
 * Where a text is read from, under `/api`: one chapter, or the one the
 * learner stopped in. One spelling of it, because the worker keeps a read by
 * its address, and a chapter fetched for the road under another spelling is
 * a chapter the road does not have.
 */
export function textPath(id: number, chapter?: number): string {
  return chapter === undefined ? `/texts/${id}` : `/texts/${id}?chapter=${chapter}`
}

/**
 * Where the learner model downloads from: as it stands, or as it stood at
 * `at`. A URL rather than a call, so a link can save it as a file.
 */
export function modelUrl(at?: string): string {
  return at ? `/api/model?${new URLSearchParams({ at }).toString()}` : '/api/model'
}

/** Where the words taken from texts download as a file for Anki. */
export const ANKI_URL = '/api/picks/anki'

/** A DELETE, which answers with no body. */
async function remove(path: string): Promise<void> {
  const response = await fetch(`/api${path}`, { method: 'DELETE' })
  if (response.status === 401) throw new Unauthorized()
  if (!response.ok) throw new Error(`the server answered ${response.status}`)
}

/**
 * Where a sentence of the material is spoken.
 *
 * A URL rather than a call: an audio element fetches it itself, with the
 * cookie, and the browser keeps the sound under its ETag.
 */
export function speechUrl(language: string, text: string, tempo: Tempo): string {
  const query = new URLSearchParams({ language, text, tempo })
  return `/api/speech?${query.toString()}`
}

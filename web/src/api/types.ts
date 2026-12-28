// The shapes in docs/API.md.

import type { Needs } from "./problem"

export type Note = {
  id: string
  text: string
  about: string[]
  project: string | null
  quote: string | null
  source: string | null
  agent: string | null
  computer: string
  made: number
  confirmed: boolean
  /** The person was shown it and said nothing. Weaker than a yes, but settled. */
  accepted: boolean
  hidden: boolean
  /** How often agents found it on this computer, and when last. */
  used: { times: number; at: number } | null
  replaces: { id: string; text: string; made: number }[]
  replacedBy: string | null
  conflictsWith: string[]
}

export type Session = {
  id: string
  agent: string
  native: string
  project: string
  title: string
  started: number
  last: number
  messages: number
  computer: string
  hidden: boolean
}

export type Message = {
  id: string
  session: string
  who: "person" | "agent" | "program"
  said: number
  text: string
  /** By itself, or with its session or project. */
  hidden: boolean
}

export type Project = {
  /** For marking and erasing. Notes and sessions refer to a project by its name. */
  id: string
  /** The whole name, such as github.com/owner/name. */
  name: string
  sessions: number
  messages: number
  notes: number
  last: number
  hidden: boolean
}

export type Hit = {
  kind: "note" | "message"
  id: string
  text: string
  marks: [number, number][]
  session: Session | null
  note: Note | null
  who: Message["who"] | null
  at: number
  project: string | null
}

export type Agent = {
  id: string
  name: string
  installed: boolean
  connected: boolean
  sessions: number
  note: string | null
  /** Whether its conversations are read. `null`: Nightbook cannot read them. */
  read: boolean | null
}

export type Settings = {
  cards: boolean
  /** A small window shows for some seconds what an agent does. `null`: this system cannot have one. */
  floating: boolean | null
  /** The person hid it until then. */
  floatingAfter: number
  /** Screenshots show that window, and those who are shown the screen see it. */
  floatingInPictures: boolean
  /** That window approves a new note if the person sees it and says nothing. It is never on without the window. */
  autoApprove: boolean
  /** What the window keeps for itself. */
  window?: Record<string, unknown>
}

/** Something that went wrong, and what to do. */
export type Trouble = { text: string; help: string | null }

export type State = {
  version: string
  computer: { id: string; name: string }
  counts: { projects: number; sessions: number; messages: number; notes: number; review: number }
  /** Whether there is anything to bring back, by itself or with its project. */
  /** Another one after every change of the memory. */
  revision: number
  forgotten: { notes: boolean; sessions: boolean; messages: boolean }
  indexing: { reading: boolean; done: number; total: number }
  models: {
    state: "missing" | "downloading" | "ready" | "off"
    done: number
    total: number
    waiting: number
    /** Why the last download failed, and when the next one begins. */
    error: Trouble | null
    next: number | null
  }
  /** The file with the memory is damaged. */
  damage: Trouble | null
  agents: Agent[]
  sharing: Sharing
  pairing: Pairing["stage"]
  settings: Settings
  folder: string
  bytes: number
}

export type RouteKind = "git" | "tailscale" | "folder" | "s3"

export type Computer = {
  id: string
  name: string
  you: boolean
  owner: boolean
  seen: number
  /** This computer took over, and that one asks the person there whether it may. */
  waits: boolean
}

export type SharingRoute = {
  id: string
  kind: RouteKind
  label: string
  ok: number | null
  error: { text: string; help: string | null; needs: Needs | null } | null
  busy: boolean
  /** The other computer that added it. */
  by: string | null
  /** The names of the computers that share with this one only there. */
  only: string[]
}

/** A bucket that another computer uses. Here it only needs a key. */
export type KnownWay = {
  kind: "s3"
  label: string
  computer: string
  endpoint: string
  region: string
  bucket: string
}

/** What a computer that was removed left behind and nobody has read. */
export type Former = {
  id: string
  name: string
  /** It was still with the person when it was removed. */
  had: boolean
  notes: number
  sessions: number
  erasures: number
  files: number
}

export type Sharing = {
  on: boolean
  owner: boolean
  computers: Computer[]
  routes: SharingRoute[]
  /** This computer has recovery words that open the memory. */
  hasWords: boolean
  recoverySaved: boolean
  /** Why this computer stopped by itself. What to do then is in `problems`. */
  stopped: "twoOwners" | "removed" | "leftOut" | "declined" | "copied" | "restored" | null
  problems: string[]
  known: KnownWay[]
  former: Former[]
  /** Those that belonged to it once. What they wrote is still here. */
  removed: { id: string; name: string }[]
  /**
   * Another computer took over with the recovery words, and the person says whether that was them. One that is not
   * `known` here chose the name itself.
   */
  newOwner: { name: string; known: boolean } | null
  /** There are new recovery words. Nothing is shared until they are written down. */
  wordsWait: boolean
}

/** A memory that the recovery words open. */
export type Lost = {
  vault: string
  computers: Computer[]
  sessions: number
  notes: number
  /** What could not be read, in sentences. */
  missing: string[]
}

export type Offer = {
  kind: RouteKind
  ready: boolean
  label: string
  detail: string
  help: string | null
  choices: { label: string; value: string }[]
}

export type Pairing = {
  stage: "none" | "waiting" | "compare" | "finishing" | "done" | "failed"
  /** Empty while the stage is "none". */
  role: "owner" | "new" | ""
  code: string | null
  numbers: [string, string, string] | null
  other: string | null
  /** Whose place in the owner's list the new computer takes. */
  replaces: string | null
  expires: number | null
  error: string | null
  /** Where this computer's files from before are. */
  stays: string[]
}

export type Bucket = { endpoint: string; region: string; bucket: string; key: string; secret: string }

/** A way as a person chose it. Without a value, git is their own GitHub. `anyway`: without what cannot be read elsewhere. */
export type Way = { kind: RouteKind; value?: string; s3?: Bucket; anyway?: boolean }

/** What a code cannot say: where the shared folder is on this computer, the key of a bucket, and `anyway` as in `Way`. */
export type JoinHelp = { value?: string; s3?: Pick<Bucket, "key" | "secret">; anyway?: boolean }

/** What goes with something that is erased, and what the other notes say in which it can still be read. */
export type Toll = {
  sessions: number
  messages: number
  notes: number
  /** They came from it, and go too if the person wants that. */
  taken: string[]
  /** They only have some of the same words, and stay. */
  alike: string[]
  /** Older notes that count again, because what replaced them goes. The second one: if `taken` goes too. */
  again: string[]
  againWithNotes: string[]
  /** Stands for all that goes and stays. An erasure with it is refused when that is something else by then. */
  state: string
}

export type Topic = "memory" | "activity" | "sharing" | "models" | "agents" | "settings"

/** `accepted`: the person was shown a note and said nothing. */
export type Mark = { id: string; field: "hidden" | "confirmed" | "accepted"; on: boolean }

export type Memory = { projects: Project[]; notes: Note[] }
export type NoteStory = {
  note: Note
  /** The one that replaced it. */
  newer: Note | null
  /** What it replaced, and until when each of these held. */
  history: { note: Note; until: number }[]
  message: Message | null
  session: Session | null
}
/** A message that was forgotten by itself. */
export type ForgottenMessage = { message: Message; session: Session }
export type Conversation = { session: Session; messages: Message[]; before: boolean; after: boolean }
/** `weak`: the matches may not answer the question. */
export type Found = { hits: Hit[]; nothing: boolean; weak: boolean; ms: number }
/** What one call saved or found, as far as it is still there, and what lies around it. */
export type Around = {
  /** `from`: the conversation a note came from. */
  notes: { note: Note; newer: Note | null; from: Session | null }[]
  sessions: Session[]
  /** The messages among them, with how they begin. `hidden`: by itself, and then `sessions` leaves its conversation out. */
  messages: { id: string; text: string; hidden: boolean; session: Session }[]
  /** The projects of all that is here, with what the map calls them. */
  projects: { name: string; title: string; hidden: boolean }[]
  /**
   * What most of it belongs to, and how many notes that has: a project, or outside of one what the first note is about,
   * and otherwise the other chats. Neither: what holds everywhere.
   */
  place: { project: string | null; subject: string | null; notes: number }
  /** Others in the same place, those nearest to the first one first, and how many of these there are. */
  near: Note[]
  others: number
  /** The sentence that was found, as somebody said it, unless it is forgotten. */
  passage: { text: string; message: string; session: string; who: Message["who"] } | null
  /** Whether the program takes changes from who is looking. In most chats it does not. */
  mayChange: boolean
}
/** What an agent did with the memory, without the words. */
export type Activity = {
  id: string
  at: number
  tool: "recall" | "remember" | "forget"
  agent: string
  project: string | null
  query: string | null
  weak: boolean
  /** The best first. */
  notes: string[]
  sessions: string[]
  /** The place of the sentence that was found, for `around`. */
  passage: string | null
  /** The program that the agent started, which says in which app it works. */
  process?: number
}
export type SharingPage = { sharing: Sharing; offers: Offer[]; pairing: Pairing }

/** What a repair could still read. */
export type Saved = {
  sessions: number
  messages: number
  notes: number
  incomplete: boolean
  /** What is missing does not come back from the agents' logs. */
  withoutLogs: boolean
}

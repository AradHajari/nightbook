// The shapes in docs/API.md.

import type { Needs } from "./problem"

/** One saved memory. */
export type Note = {
  id: string
  /** A few words. Never empty: without one of its own it is how the sentence begins, with "…". */
  title: string
  text: string
  /** One to three names, and the first one is a section: `["Projects", "Harbor", "Payments"]`. */
  place: string[]
  /** Somebody said where it belongs. Else the program guessed. */
  placed: boolean
  /** Where it was before its last change, if that moved it. */
  was: string[] | null
  /** Its version: another one after every change of its title, place or `about`. */
  changed: string
  /** 0 to 1: how much it is used, and how lately. */
  strength: number
  /** Other topics that it also concerns. */
  about: string[]
  project: string | null
  quote: string | null
  /** No AI may miss it and it waits for a yes, so until then they hear this: the person's own words. */
  heard: string | null
  source: string | null
  agent: string | null
  computer: string
  made: number
  confirmed: boolean
  /** The person was shown it and said nothing. Weaker than a yes, but settled. */
  accepted: boolean
  hidden: boolean
  /** How often agents used it, on all computers, and when last. */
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
  /** Its entry is there, but the app's own settings switch it off. */
  off?: boolean
  sessions: number
  note: string | null
  /** Whether its conversations are read. `null`: Vixi Memory cannot read them. */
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
  counts: {
    projects: number
    sessions: number
    messages: number
    notes: number
    /** What the map shows. */
    memories: number
    /** Those among them that stand in no topic yet. */
    unsorted: number
    /** Those that wait for a yes, or disagree with another. */
    review: number
    /** Plans that wait for a yes. */
    plans: number
  }
  /** Another one after every change of the memory. */
  revision: number
  /** Whether there is anything to bring back, by itself or with its project. */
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
  /** It had an older version when it last shared. */
  old: boolean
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

/**
 * `accepted`: the person was shown a note and said nothing. `changed`: the version they read, so that approving it also
 * approves the names of its place.
 */
export type Mark = { id: string; field: "hidden" | "confirmed" | "accepted"; on: boolean; changed?: string }
/** `changed`: those that were not so before. `hid`: what was forgotten with them, because it disagreed. */
export type Marked = { hid: string[]; changed: Mark[] }

export type NoteStory = {
  note: Note
  /** The one that replaced it. */
  newer: Note | null
  /** What it replaced, and until when each of these held. */
  history: { note: Note; until: number }[]
  /** What the person said, when it came from that. */
  message: { text: string; said: number } | null
}
/** What a person can change of a memory. */
export type NoteChange = { text?: string; title?: string; place?: string[]; about?: string[] }
/** How memories were before a change. Sent back, it undoes that, but not for those that were changed since. */
export type Before = {
  id: string
  title: string
  place: string[]
  about: string[]
  was: string[]
  /** Its version after the change. */
  changed: string
  /** What takes back what the change marked, each with the version of that mark after it. Null: nobody has made it yet. */
  marks?: [id: string, field: Mark["field"], on: boolean, changed: string | null][]
}[]
export type Edited = Note & { before: Before }
/** How many memories moved. */
export type Moved = {
  moved: number
  /** Those that were changed since, and stay. */
  left: number
  before: Before
}
/** A message that was forgotten by itself. */
export type ForgottenMessage = { message: Message; session: Session }
/** `weak`: the matches may not answer the question. */
export type Found = { hits: Hit[]; nothing: boolean; weak: boolean; ms: number }
/** Some memories, as far as they are still there, and what lies around them. */
export type Around = {
  notes: { note: Note; newer: Note | null }[]
  /** The strongest others of the same topic, and if these are few, of the one above it. */
  near: Note[]
  /** How many others there are in all. */
  others: number
  /** Whether the program takes changes from who is looking. In most chats it does not. */
  mayChange: boolean
}
/** A memory that one call saved. `changed`: another one took its place since, so nothing takes that call back. */
export type Shown = { state: "done" | "undone" | "changed"; note: Note }
/** A memory as it was called when an agent used it. */
export type Named = { id: string; title: string; place: string[] }
/** A memory as a plan or a checkpoint has it. `shown`: the person saw it and said nothing. */
export type Seen = {
  id: string
  title: string
  place: string[]
  text: string
  state: "approved" | "shown" | "waiting"
  about: string[]
}
/** What belongs together in a plan. */
export type Group = {
  n: number
  kind: "topic" | "merge" | "reword" | "move" | "split" | "forget" | "add"
  before: Seen[]
  after: Omit<Seen, "id" | "state">[]
  /**
   * What else changes with it, such as what it is about when a topic gets another name. Or `goes` with it: an approved
   * memory that one of these had replaced, for example.
   */
  also: (Seen & { goes: boolean })[]
  /** Only of a topic: where it was, where it goes, and how many memories go with it that no other group is about. */
  from?: string[]
  to?: string[]
  count?: number
  /** Those that this one needs. */
  with: number[]
  /** Something in it was changed since, so it is not done. Once the plan is undone: that stayed. */
  outdated: boolean
}
/** Changes of several memories that an agent wants to make, and that wait for the person. */
export type Plan = {
  id: string
  agent: string
  at: number
  why: string | null
  state: "waiting" | "applied" | "refused" | "withdrawn" | "outdated" | "undone"
  /** The one that took its place. */
  next: string | null
  /** Stands for all that it does as things are now. A yes or an undo says which one the person saw. */
  mark: string
  counts: {
    before: number
    after: number
    merged: number
    reworded: number
    moved: number
    renamed: number
    split: number
    forgotten: number
    added: number
  }
  groups: Group[]
}
/**
 * `mayChange`: whether who asks may decide about it. `rest`: the places of memories that still stand, but whose group is
 * outdated, as far as a topic could take them along.
 */
export type AskedPlan = Plan & { mayChange: boolean; rest: string[][] }
/** How the whole map was before a larger change, which is `why` it was kept. */
export type Checkpoint = { id: string; at: number; why: string; memories: number }
/**
 * What going back there would do. `goes`: stands now, and not any more. `since`: saved after it. `stays`: what the person
 * corrected after it.
 */
export type WayBack = {
  back: Seen[]
  change: { now: Seen; then: Seen }[]
  goes: Seen[]
  since: Seen[]
  stays: Seen[]
  /** Stands for all of this, as in a plan. */
  mark: string
}
/** What an agent did with the memory. */
export type Activity = {
  id: string
  at: number
  agent: string
  /** The best first. */
  notes: Named[]
  /** Nothing in the memory answers it. These only probably matter. */
  near?: boolean
  /** It was asked to save what was there already. */
  known?: boolean
  /** The program that the agent started, which says in which app it works. */
  process?: number
  /** `move`: another title, place or `about`. */
  tool: "recall" | "remember" | "move" | "forget" | "rearrange"
  /** It waits for the person. With another tool, one change too many became a part of it. */
  plan?: Plan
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

import { changed } from "./changes"
import { direct } from "./direct"
import type { Problem } from "./problem"
import type { Transport } from "./transport"
import type {
  Activity,
  Around,
  AskedPlan,
  Before,
  Checkpoint,
  Edited,
  ForgottenMessage,
  Found,
  JoinHelp,
  Lost,
  Mark,
  Marked,
  Moved,
  Note,
  NoteChange,
  NoteStory,
  Pairing,
  Plan,
  Project,
  Session,
  Saved,
  Settings,
  Shown,
  SharingPage,
  State,
  Toll,
  Way,
  WayBack,
} from "./types"

export { asProblem, Problem } from "./problem"

let transport: Transport = direct

/** Decides how every request below travels. */
export function travelBy(next: Transport) {
  transport = next
}

export const followChanges = (onLink: (problem: Problem | null) => void) => transport.changes(changed, onLink)

const call = <T>(method: string, path: string, body?: unknown, signal?: AbortSignal) =>
  transport.request(method, path, body, signal) as Promise<T>

function query(values: Record<string, string | number | boolean | null | undefined>) {
  const params = new URLSearchParams()
  for (const [name, value] of Object.entries(values)) {
    if (value !== null && value !== undefined) params.set(name, String(value))
  }
  const text = params.toString()
  return text ? `?${text}` : ""
}

const id = encodeURIComponent

export const api = {
  state: () => call<State>("GET", "/api/state"),
  map: () => call<{ notes: Note[] }>("GET", "/api/map"),
  /** Those that were forgotten. */
  forgotten: (ask: { before?: number; limit?: number }) =>
    call<{ notes: Note[]; more: boolean }>("GET", `/api/notes${query({ hidden: true, ...ask })}`),
  note: (note: string) => call<NoteStory>("GET", `/api/notes/${id(note)}`),
  /** What the person writes is approved too. Without a place it is unsorted. */
  add: (text: string, place: string[]) =>
    call<Note>("POST", "/api/notes", { text, ...(place.length && { place }) }),
  /** What the person changes they also approve. Another sentence makes another memory, which replaces this one. */
  change: ({ id: note, changed }: Note, change: NoteChange) =>
    call<Edited>("PUT", `/api/notes/${id(note)}`, { ...change, changed }),
  /** Moves or renames a topic with all in it. If there is one with that name already they become one. */
  move: (from: string[], to: string[]) => call<Moved>("POST", "/api/places", { from, to }),
  /** Puts a memory somewhere else, and approves nothing with that. */
  moveNote: (note: string, place: string[]) =>
    call<Moved>("POST", "/api/places", { notes: [{ id: note, place }] }),
  putBack: (notes: Before) => call<Moved>("POST", "/api/places", { notes }),

  /** Those that wait first, and then the last ones. */
  plans: () => call<{ plans: Plan[] }>("GET", "/api/plans"),
  plan: async (plan: string): Promise<AskedPlan> => {
    const { groups, ...asked } = await call<Omit<AskedPlan, "rest">>("GET", `/api/plans/${id(plan)}`)
    const stand = groups.flatMap(({ outdated, before, also }) =>
      outdated ? [...before, ...also.filter(({ goes }) => goes)] : [],
    )
    const old = [...new Set(stand.map(({ id }) => id))]
    const isAsked = old.length && asked.state === "waiting" && groups.some(({ from }) => from)
    const { notes } = isAsked ? await api.around(old) : { notes: [] }
    return {
      ...asked,
      // Nothing is left of what was erased since.
      groups: groups.filter(({ before, after, to }) => before.length || after.length || to),
      rest: notes.flatMap(({ note, newer }) => (newer || note.hidden ? [] : [note.place])),
    }
  },
  /** The plan with this id, or the one that took its place. */
  latestPlan: async (id: string): Promise<AskedPlan> => {
    const plan = await api.plan(id)
    return plan.state === "withdrawn" && plan.next ? api.latestPlan(plan.next) : plan
  },
  /** Does these groups of it, and no others, and nothing if it does something else by now than `plan` says. */
  applyPlan: ({ id: plan, mark }: Plan, groups: number[]) =>
    call<Plan>("POST", `/api/plans/${id(plan)}`, { do: "apply", groups, mark }),
  refusePlan: (plan: Plan) => call<Plan>("POST", `/api/plans/${id(plan.id)}`, { do: "refuse" }),
  undoPlan: ({ id: plan, mark }: Plan) => call<Plan>("POST", `/api/plans/${id(plan)}`, { do: "undo", mark }),
  checkpoints: () => call<{ checkpoints: Checkpoint[] }>("GET", "/api/checkpoints"),
  checkpoint: (checkpoint: string) => call<WayBack>("GET", `/api/checkpoints/${id(checkpoint)}`),
  /** Of what was saved since, `without` is forgotten. `mark`: what the person saw. Answers with the checkpoint that undoes it. */
  goBackTo: (checkpoint: string, without: string[], mark: string) =>
    call<{ checkpoint: string }>("POST", `/api/checkpoints/${id(checkpoint)}`, { without, mark }),

  /** Where past chats took place, and how many. */
  chats: () => call<{ projects: Project[] }>("GET", "/api/chats"),
  /** Chats and messages that were forgotten by themselves. */
  forgottenChats: (ask: { before?: number; limit?: number }) =>
    call<{ sessions: Session[]; more: boolean }>("GET", `/api/sessions${query({ hidden: true, ...ask })}`),
  forgottenMessages: (ask: { before?: number; limit?: number }) =>
    call<{ messages: ForgottenMessage[]; more: boolean }>(
      "GET",
      `/api/messages${query({ hidden: true, ...ask })}`,
    ),
  /** `typing`: only the words, and quickly. `chats`: past chats instead of memories. */
  search: (q: string, how: { typing?: boolean; chats?: boolean }, signal: AbortSignal) =>
    call<Found>("GET", `/api/search${query({ q, ...how })}`, undefined, signal),
  /** Some memories, and a few that lie beside them. */
  around: (ids: string[]) => call<Around>("GET", `/api/around${query({ ids: ids.join(",") })}`),

  /** All of them or none. Confirming a note that disagrees with others also forgets those. */
  mark: async (marks: Mark[]): Promise<Marked> => {
    const did = await call<Partial<Marked> | null>("POST", "/api/marks", { marks })
    // Some chats do not hand over the answer.
    return { changed: marks, hid: [], ...did }
  },
  toll: (target: string) => call<Toll>("GET", `/api/erase${query({ id: target })}`),
  erase: (target: string, notes: boolean, state: string) =>
    call<null>("POST", "/api/erase", { id: target, notes, state }),
  repair: () => call<{ saved: Saved | null }>("POST", "/api/repair"),
  connect: (agent: string, connected: boolean) =>
    call<null>("POST", `/api/agents/${id(agent)}`, { connected }),
  readAgent: (agent: string, read: boolean) => call<null>("POST", `/api/agents/${id(agent)}`, { read }),
  models: (on: boolean) => call<null>("POST", "/api/models", { on }),
  settings: (change: Partial<Settings>) => call<Settings>("POST", "/api/settings", change),

  /** What this card in a chat shows, as it is now. */
  card: () => call<Shown | AskedPlan>("GET", "/api/this"),
  /** Takes that back. */
  undoCard: () => call<Shown | AskedPlan>("POST", "/api/undo"),

  activity: () => call<{ activity: Activity[] }>("GET", "/api/activity"),
  /** An address that opens this window once, in another browser. */
  ticket: () => call<{ url: string }>("POST", "/api/ticket"),

  sharing: () => call<SharingPage>("GET", "/api/sharing"),
  /** Quick, while `sharing` looks around on this computer first. */
  pairing: () => call<Pairing>("GET", "/api/sharing/pairing"),
  /** Where sharing had stopped, this begins a new memory. Answers with where the files of the one before are. */
  addRoute: (way: Way) => call<{ stays: string[] }>("POST", "/api/sharing/routes", way),
  /** What is there stays. Answers with where that is, if it is a place of its own. */
  removeRoute: (route: string, anyway: boolean) =>
    call<{ stays?: string | null }>("DELETE", `/api/sharing/routes/${id(route)}${query({ anyway })}`),
  shareNow: () => call<null>("POST", "/api/sharing/now"),
  recovery: () => call<{ words: string }>("POST", "/api/sharing/recovery"),
  recoverySaved: () => call<null>("POST", "/api/sharing/recovery/saved"),
  invite: () => call<Pairing>("POST", "/api/sharing/invite"),
  join: (code: string, help: JoinHelp = {}) => call<Pairing>("POST", "/api/sharing/join", { code, ...help }),
  /** Whether these can be recovery words at all. */
  checkWords: (words: string) => call<null>("POST", "/api/sharing/check", { words }),
  /** What the words open, there or, on a computer that shares already, where it shares. It changes nothing. */
  look: (words: string, way: Way | null) =>
    call<{ found: Lost[] }>("POST", "/api/sharing/recover", { words, ...way }),
  /** Brings that memory back to this computer, which then is the owner. Answers with the new recovery words,
   * and with where the files are that it shared before. */
  recover: (words: string, way: Way | null, vault: string, keep: string[], anyway: boolean) =>
    call<{ words: string; stays: string[] }>("POST", "/api/sharing/recover", {
      words,
      ...way,
      sure: true,
      vault,
      keep,
      anyway,
    }),
  allowOwner: (accept: boolean) => call<null>("POST", "/api/sharing/owner", { accept }),
  former: (computer: string, add: boolean) =>
    call<null>("POST", "/api/sharing/former", { id: computer, add }),
  answer: (same: boolean) => call<null>("POST", "/api/sharing/answer", { same }),
  /** With `have` it is read once more first. Answers with the places where to sign it out. */
  removeComputer: (computer: string, have: boolean) =>
    call<{ signOut?: string[] }>("DELETE", `/api/sharing/computers/${id(computer)}${query({ have })}`),
}

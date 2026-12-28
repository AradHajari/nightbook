import { changed } from "./changes"
import { direct } from "./direct"
import type { Problem } from "./problem"
import type { Transport } from "./transport"
import type {
  Activity,
  Around,
  Conversation,
  ForgottenMessage,
  Found,
  JoinHelp,
  Lost,
  Mark,
  Memory,
  Note,
  NoteStory,
  Pairing,
  Session,
  Saved,
  Settings,
  SharingPage,
  State,
  Toll,
  Way,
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
  memory: () => call<Memory>("GET", "/api/map"),
  notes: (ask: { project?: string; hidden?: boolean; before?: number; limit?: number }) =>
    call<{ notes: Note[]; more: boolean }>("GET", `/api/notes${query(ask)}`),
  note: (note: string) => call<NoteStory>("GET", `/api/notes/${id(note)}`),
  sessions: (ask: { project?: string; hidden?: boolean; before?: number; limit?: number }) =>
    call<{ sessions: Session[]; more: boolean }>("GET", `/api/sessions${query(ask)}`),
  /** Those that were forgotten by themselves. */
  messages: (ask: { before?: number; limit?: number }) =>
    call<{ messages: ForgottenMessage[]; more: boolean }>(
      "GET",
      `/api/messages${query({ hidden: true, ...ask })}`,
    ),
  session: (session: string, ask: { around?: string | null; limit?: number }) =>
    call<Conversation>("GET", `/api/sessions/${id(session)}${query(ask)}`),
  search: (q: string, typing: boolean, signal: AbortSignal) =>
    call<Found>("GET", `/api/search${query({ q, typing: typing || null })}`, undefined, signal),
  /** `near`: how many notes beside those at most, or a few. */
  around: (ids: string[], passage: string | null, near: number | null = null) =>
    call<Around>("GET", `/api/around${query({ ids: ids.join(","), passage, near })}`),

  save: (note: { text: string; about: string[]; project: string | null; replaces?: string }) =>
    call<Note>("POST", "/api/notes", note),
  /** All of them or none. Confirming a note that disagrees with others also forgets those, and answers which. */
  mark: (marks: Mark[]) => call<{ hid: string[] }>("POST", "/api/marks", { marks }),
  toll: (target: string) => call<Toll>("GET", `/api/erase${query({ id: target })}`),
  erase: (target: string, notes: boolean, state: string) =>
    call<null>("POST", "/api/erase", { id: target, notes, state }),
  repair: () => call<{ saved: Saved | null }>("POST", "/api/repair"),
  connect: (agent: string, connected: boolean) =>
    call<null>("POST", `/api/agents/${id(agent)}`, { connected }),
  readAgent: (agent: string, read: boolean) => call<null>("POST", `/api/agents/${id(agent)}`, { read }),
  models: (on: boolean) => call<null>("POST", "/api/models", { on }),
  settings: (change: Partial<Settings>) => call<Settings>("POST", "/api/settings", change),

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

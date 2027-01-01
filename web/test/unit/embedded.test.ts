import { afterEach, beforeEach, describe, expect, test, vi } from "vitest"
import { embedded, whatChanged } from "../../src/api/embedded"
import type { State } from "../../src/api/types"
import { Host } from "../../src/host/host"

type Sent = { id?: number; method?: string; params?: Record<string, unknown>; result?: unknown }

let sent: Sent[]
let receive: (event: { source: unknown; data: unknown }) => void
const parent = { postMessage: (message: Sent) => sent.push(message) }
const say = (message: object, source: unknown = parent) =>
  receive({ source, data: { jsonrpc: "2.0", ...message } })
const answer = (result: unknown) => say({ id: sent.at(-1)!.id, result })
const refuse = (message: string, data?: object) =>
  say({ id: sent.at(-1)!.id, error: { code: -32000, message, data } })
const text = (value: unknown) => ({ contents: [{ text: JSON.stringify(value) }] })

beforeEach(() => {
  sent = []
  vi.useFakeTimers()
  vi.stubGlobal("window", { parent, setTimeout })
  vi.stubGlobal("addEventListener", (_: string, listener: typeof receive) => (receive = listener))
  vi.stubGlobal("document", {
    visibilityState: "visible",
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  })
})
afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

describe("the app around the window", () => {
  test("they introduce themselves", async () => {
    const host = new Host()
    const met = host.meet()
    expect(sent[0]).toMatchObject({
      jsonrpc: "2.0",
      method: "ui/initialize",
      params: {
        protocolVersion: "2026-01-26",
        appInfo: { name: "Vixi Memory" },
        appCapabilities: { availableDisplayModes: ["inline", "fullscreen"] },
      },
    })
    answer({ hostContext: { theme: "light", displayMode: "inline" } })
    await met
    expect(host.context).toEqual({ theme: "light", displayMode: "inline" })
    expect(sent[1].method).toBe("ui/notifications/initialized")
  })

  test("it is followed when it changes, and only it is listened to", () => {
    const host = new Host()
    const told = vi.fn()
    host.listen(told)
    say({ method: "ui/notifications/host-context-changed", params: { theme: "dark" } })
    say({ method: "ui/notifications/host-context-changed", params: { displayMode: "fullscreen" } })
    say({ method: "ui/notifications/tool-input", params: { arguments: { query: "charts" } } })
    say({ method: "ui/notifications/host-context-changed", params: { theme: "light" } }, {})
    expect(host.context).toEqual({ theme: "dark", displayMode: "fullscreen" })
    expect(host.call.arguments).toEqual({ query: "charts" })
    expect(told).toHaveBeenCalledTimes(3)
  })

  test("its questions are answered", () => {
    new Host()
    say({ id: "a", method: "ping" })
    say({ id: "b", method: "ui/resource-teardown", params: {} })
    say({ id: "c", method: "tools/list" })
    expect(sent).toMatchObject([
      { id: "a", result: {} },
      { id: "b", result: {} },
      { id: "c", error: { code: -32601 } },
    ])
  })

  test("it is never asked for more than eight things at once", async () => {
    const host = new Host()
    const all = Array.from({ length: 10 }, (_, i) => host.ask("resources/read", { i }))
    expect(sent).toHaveLength(8)
    say({ id: sent[0].id, result: "first" })
    expect(await all[0]).toBe("first")
    expect(sent.map(({ params }) => params?.i)).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8])
  })
})

describe("requests through the app", () => {
  test("reading asks for a resource", async () => {
    const { request } = embedded(new Host())
    const found = request("GET", "/api/search?q=low%20tide&typing=true")
    expect(sent[0]).toMatchObject({
      method: "resources/read",
      params: { uri: "ui://vixi-memory/api/search?q=low%20tide&typing=true" },
    })
    answer(text({ hits: [] }))
    expect(await found).toEqual({ hits: [] })
  })

  test("a refusal keeps its sentence, and silence ends after a while", async () => {
    const { request } = embedded(new Host())
    const refused = request("GET", "/api/notes/gone")
    refuse("This note is not there any more.")
    await expect(refused).rejects.toMatchObject({
      message: "This note is not there any more.",
      offline: false,
    })
    const there = request("GET", "/api/notes/damaged")
    refuse("A part of the memory is damaged.")
    await expect(there).rejects.toMatchObject({ gone: false })
    const missing = request("GET", "/api/notes/gone")
    say({ id: sent.at(-1)!.id, error: { code: -32002, message: "This note does not exist." } })
    await expect(missing).rejects.toMatchObject({ gone: true })
    const locked = request("GET", "/api/notes/gone")
    refuse("The bucket needs a key.", { error: "The bucket needs a key.", help: "Enter one.", needs: "key" })
    await expect(locked).rejects.toMatchObject({ help: "Enter one.", needs: "key" })
    const silent = expect(request("GET", "/api/map")).rejects.toMatchObject({ offline: true })
    await vi.advanceTimersByTimeAsync(30_000)
    await silent
  })

  test("a change calls the tool, waits for the person, and is told to everybody", async () => {
    const { request, changes } = embedded(new Host())
    const changed = vi.fn()
    const stop = changes(changed, vi.fn())
    const hide = { id: "n1", field: "hidden", on: true }
    const marked = request("POST", "/api/marks", { marks: [hide] })
    expect(sent.at(-1)).toMatchObject({
      method: "tools/call",
      params: {
        name: "window",
        arguments: { method: "POST", path: "/api/marks", body: { marks: [hide] } },
      },
    })
    const { id } = sent.at(-1)!
    await vi.advanceTimersByTimeAsync(120_000)
    say({ id, result: { content: [], structuredContent: { ok: true } } })
    expect(await marked).toEqual({ ok: true })
    expect(changed).toHaveBeenCalledWith("all")

    const failed = request("POST", "/api/marks", {})
    answer({ isError: true, content: [{ type: "text", text: "The folder is full." }] })
    await expect(failed).rejects.toThrow("The folder is full.")
    stop()
  })
})

describe("changes without a stream", () => {
  const state = (notes: number, revision = 1) =>
    ({ revision, counts: { notes }, indexing: { done: 1 } }) as unknown as State

  test("only what differs is read again", () => {
    expect(whatChanged(state(1), state(1))).toEqual([])
    expect(whatChanged(state(1), state(2))).toEqual(["memory"])
    // A note was corrected: there are as many as before.
    expect(whatChanged(state(1), state(1, 2))).toEqual(["memory"])
    expect(whatChanged(state(1), { ...state(1), agents: [] })).toEqual(["agents"])
    expect(whatChanged(state(1), { ...state(1), pairing: "compare" })).toEqual(["sharing"])
    const damaged = { ...state(1), damage: { since: 1 } } as unknown as State
    expect(whatChanged(state(1), damaged)).toEqual(["settings"])
  })

  test("the state is looked at every five seconds, but not while the window is hidden", async () => {
    const changed = vi.fn()
    const onLink = vi.fn()
    const stop = embedded(new Host()).changes(changed, onLink)
    answer(text(state(1)))
    await vi.advanceTimersByTimeAsync(5000)
    expect(sent).toHaveLength(2)
    answer(text(state(2)))
    await vi.advanceTimersByTimeAsync(0)
    expect(changed.mock.calls.flat()).toEqual(["memory"])
    expect(onLink).toHaveBeenLastCalledWith(null)

    await vi.advanceTimersByTimeAsync(5000)
    refuse("Vixi Memory is not running.")
    await vi.advanceTimersByTimeAsync(0)
    expect(onLink.mock.lastCall?.[0]).toMatchObject({ message: "Vixi Memory is not running.", offline: true })

    await vi.advanceTimersByTimeAsync(5000)
    answer(text(state(2)))
    await vi.advanceTimersByTimeAsync(0)
    expect(changed).toHaveBeenLastCalledWith("all")

    vi.stubGlobal("document", { ...document, visibilityState: "hidden" })
    await vi.advanceTimersByTimeAsync(60_000)
    expect(sent).toHaveLength(4)
    stop()
  })
})

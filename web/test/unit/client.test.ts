import { afterEach, beforeEach, describe, expect, test, vi } from "vitest"
import { changed, listen } from "../../src/api/changes"
import { api, Problem } from "../../src/api/client"
import { enter, takeEvents } from "../../src/api/direct"

const store = new Map<string, string>()
const fetched = vi.fn<typeof fetch>()
const answer = (value: unknown, status = 200) => new Response(JSON.stringify(value), { status })

beforeEach(() => {
  store.clear()
  fetched.mockReset()
  vi.stubGlobal("fetch", fetched)
  vi.stubGlobal("window", globalThis)
  vi.stubGlobal("location", { hash: "", pathname: "/" })
  vi.stubGlobal("history", { replaceState: vi.fn() })
  vi.stubGlobal("sessionStorage", {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => store.set(key, value),
  })
})
afterEach(() => vi.unstubAllGlobals())

describe("the way in", () => {
  test("a ticket is exchanged once, kept as a token and cleared from the address", async () => {
    location.hash = "#ticket=abc%20d"
    fetched.mockResolvedValueOnce(answer({ token: "secret" }))
    expect(await enter()).toBe(true)
    expect(JSON.parse(String(fetched.mock.calls[0][1]?.body))).toEqual({ ticket: "abc d" })
    expect(history.replaceState).toHaveBeenCalledWith(null, "", "/")

    fetched.mockResolvedValueOnce(answer({ notes: [] }))
    await api.map()
    expect(fetched.mock.calls[1][1]?.headers).toMatchObject({ Authorization: "Bearer secret" })
  })

  test("after a ticket comes where to go, and that can be the start", async () => {
    for (const page of ["/", "/note/1"]) {
      location.hash = `#ticket=abc${page}`
      fetched.mockResolvedValueOnce(answer({ token: "secret" }))
      expect(await enter()).toBe(true)
      expect(JSON.parse(String(fetched.mock.lastCall![1]?.body))).toEqual({ ticket: "abc" })
      expect(history.replaceState).toHaveBeenLastCalledWith(null, "", `#${page}`)
    }
  })

  test("an old ticket is refused, but does no harm to a window that is signed in", async () => {
    location.hash = "#ticket=old"
    const refusal = () =>
      answer({ error: "This link was already used or is too old", help: "Run: vixi-memory open" }, 401)
    fetched.mockResolvedValueOnce(refusal())
    await expect(enter()).rejects.toMatchObject({ locked: true, help: "Run: vixi-memory open" })
    store.set("vixi-memory.token", "secret")
    fetched.mockResolvedValueOnce(refusal())
    expect(await enter()).toBe(true)
  })

  test("a ticket that got no answer can be tried again", async () => {
    location.hash = "#ticket=abc"
    fetched.mockRejectedValueOnce(new TypeError("Failed to fetch"))
    await expect(enter()).rejects.toMatchObject({ offline: true })
    location.hash = ""
    fetched.mockResolvedValueOnce(answer({ token: "secret" }))
    expect(await enter()).toBe(true)
    expect(JSON.parse(String(fetched.mock.calls[1][1]?.body))).toEqual({ ticket: "abc" })
    expect(await enter()).toBe(true)
    expect(fetched).toHaveBeenCalledTimes(2)
  })

  test("only what is missing is gone: a wrong question and trouble of the program are something else", async () => {
    const isGone = async (status: number) => {
      fetched.mockResolvedValueOnce(answer({ error: "No." }, status))
      return (await api.note("n1").catch((problem: Problem) => problem)) as Problem
    }
    expect((await isGone(404)).gone).toBe(true)
    expect((await isGone(400)).gone).toBe(false)
    expect((await isGone(500)).gone).toBe(false)
  })

  test("a program that says nothing is given up, sooner for a short question than for work or the network", async () => {
    vi.useFakeTimers()
    fetched.mockImplementation(
      (_, options) =>
        new Promise((_, fail) =>
          options!.signal!.addEventListener("abort", () => fail(options!.signal!.reason)),
        ),
    )
    const ended: string[] = []
    const late = (name: string) => (cause: Problem) => ended.push(`${name} ${cause.late}`)
    void api.map().catch(late("memory"))
    void api.mark([{ id: "a", field: "hidden", on: true }]).catch(late("work"))
    void api.shareNow().catch(late("sharing"))
    await vi.advanceTimersByTimeAsync(7900)
    expect(ended).toEqual([])
    await vi.advanceTimersByTimeAsync(200)
    expect(ended).toEqual(["memory true"])
    await vi.advanceTimersByTimeAsync(53_000)
    expect(ended).toEqual(["memory true", "work true"])
    await vi.advanceTimersByTimeAsync(240_000)
    expect(ended).toEqual(["memory true", "work true", "sharing true"])
    vi.useRealTimers()
  })

  test("without a ticket and a token there is no way in", async () => {
    expect(await enter()).toBe(false)
    expect(fetched).not.toHaveBeenCalled()
  })
})

describe("requests", () => {
  test("names and ids are safe in an address", async () => {
    fetched.mockImplementation(async () => answer({ notes: [], more: false }))
    await api.note("a/b & c")
    await api.around(["a", "b c"])
    await api.forgotten({ before: undefined, limit: 12 })
    expect(fetched.mock.calls.map(([address]) => address)).toEqual([
      "/api/notes/a%2Fb%20%26%20c",
      "/api/around?ids=a%2Cb+c",
      "/api/notes?hidden=true&limit=12",
    ])
  })

  test("memories are searched, and past chats only when somebody asks for them", async () => {
    fetched.mockImplementation(async () => answer({ hits: [], nothing: true, ms: 1 }))
    const { signal } = new AbortController()
    await api.search("tide", {}, signal)
    await api.search("tide", { chats: true, typing: true }, signal)
    expect(fetched.mock.calls.map(([address]) => address)).toEqual([
      "/api/search?q=tide",
      "/api/search?q=tide&chats=true&typing=true",
    ])
  })

  test("an error says what happened and what to do", async () => {
    fetched.mockResolvedValueOnce(answer({ error: "The folder is full.", help: "Make some room." }, 500))
    const problem = await api.shareNow().catch((cause) => cause)
    expect(problem).toBeInstanceOf(Problem)
    expect(problem).toMatchObject({ message: "The folder is full.", help: "Make some room.", offline: false })
  })

  test("an answer that is not JSON still becomes a sentence", async () => {
    fetched.mockResolvedValueOnce(new Response("<html>", { status: 502 }))
    await expect(api.shareNow()).rejects.toMatchObject({
      message: "Vixi Memory could not do that.",
      status: 502,
    })
  })

  test("no answer at all means the program is not running", async () => {
    fetched.mockRejectedValueOnce(new TypeError("Failed to fetch"))
    await expect(api.map()).rejects.toMatchObject({ offline: true })
  })
})

describe("changes", () => {
  test("events are put together from pieces, and comments are skipped", () => {
    const first = takeEvents(': hello\n\ndata: {"what":"memory"}\n\ndata: {"wh')
    expect(first.topics).toEqual(["memory"])
    expect(takeEvents(`${first.rest}at":"sharing"}\n\n`)).toEqual({ topics: ["sharing"], rest: "" })
  })

  test("a burst of changes is read at most once a second", () => {
    vi.useFakeTimers()
    const read = vi.fn()
    const other = vi.fn()
    const stops = [listen(["memory"], read), listen(["models"], other)]
    for (let i = 0; i < 50; i++) changed("memory")
    vi.advanceTimersByTime(10)
    expect(read).toHaveBeenCalledTimes(1)
    changed("memory")
    changed("memory")
    vi.advanceTimersByTime(500)
    expect(read).toHaveBeenCalledTimes(1)
    vi.advanceTimersByTime(600)
    expect(read).toHaveBeenCalledTimes(2)
    expect(other).not.toHaveBeenCalled()
    stops.forEach((stop) => stop())
    changed("memory")
    vi.advanceTimersByTime(2000)
    expect(read).toHaveBeenCalledTimes(2)
    vi.useRealTimers()
  })
})

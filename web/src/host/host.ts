import { Problem, type Refused } from "../api/problem"

// The MCP Apps protocol, 2026-01-26: JSON-RPC between a page and the app that shows it.
// https://github.com/modelcontextprotocol/ext-apps

const PROTOCOL = "2026-01-26"
/** What MCP answers when a resource does not exist. */
const NOT_THERE = -32002
/** Apps refuse a crowd of requests: T3 Code answers 16 at a time. */
const AT_ONCE = 8
/** The result of an old call comes right after its arguments. */
const AT_THE_SAME_TIME = 120

export type DisplayMode = "inline" | "fullscreen" | "pip"

export type HostContext = {
  theme?: "light" | "dark"
  styles?: { variables?: Record<string, string | undefined> }
  displayMode?: DisplayMode
  availableDisplayModes?: string[]
  containerDimensions?: { width?: number; maxWidth?: number; height?: number; maxHeight?: number }
  safeAreaInsets?: { top: number; right: number; bottom: number; left: number }
  /** Not in the protocol: an app that may change the memory, such as Vixi, says so here. */
  "vixi-memory"?: { write?: boolean }
  /** The same, from a Vixi that knows only the former name. */
  nightbook?: { write?: boolean }
}

/** The call this page belongs to, as the app tells it: what the agent asked for, and then what came of it. */
export type ToolCall = {
  arguments: Record<string, unknown> | null
  result: ToolResult | null
  /** It was ended before there was a result. */
  stopped: boolean
  /** The result came while somebody could already watch. */
  live: boolean
}

export type ToolResult = {
  content?: { type: string; text?: string }[]
  isError?: boolean
  _meta?: Record<string, unknown>
}

type Message = {
  jsonrpc: "2.0"
  id?: string | number
  method?: string
  params?: Record<string, unknown>
  result?: unknown
  /** Vixi passes on all that the program said. Other apps pass on the sentence. */
  error?: { code: number; message: string; data?: Refused }
}

type Waiting = { resolve: (result: unknown) => void; reject: (problem: Problem) => void }

export class Host {
  context: HostContext = {}
  call: ToolCall = { arguments: null, result: null, stopped: false, live: false }

  private begun = 0
  private last = 0
  private waiting = new Map<number, Waiting>()
  private queue: (() => void)[] = []
  private listeners = new Set<() => void>()

  constructor() {
    addEventListener("message", (event: MessageEvent<Message>) => {
      if (event.source === window.parent && event.data?.jsonrpc === "2.0") this.receive(event.data)
    })
  }

  /** Introduces the window. It never settles when nobody is there to answer. */
  async meet() {
    const { hostContext } = (await this.ask("ui/initialize", {
      protocolVersion: PROTOCOL,
      appInfo: { name: "Vixi Memory", version: "1" },
      appCapabilities: { availableDisplayModes: ["inline", "fullscreen"] },
    })) as { hostContext?: HostContext }
    this.context = hostContext ?? {}
    this.tell("ui/notifications/initialized")
  }

  ask(method: string, params: Record<string, unknown>, patience?: number): Promise<unknown> {
    return new Promise((resolve, reject) => {
      const send = () => {
        const id = ++this.last
        this.waiting.set(id, { resolve, reject })
        this.post({ id, method, params })
        if (patience)
          setTimeout(() => this.settle(id, new Problem("Vixi Memory does not answer.", null, 0)), patience)
      }
      if (this.waiting.size < AT_ONCE) send()
      else this.queue.push(send)
    })
  }

  tell(method: string, params: Record<string, unknown> = {}) {
    this.post({ method, params })
  }

  listen(listener: () => void) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  // An opaque origin cannot know its parent's, so messages go to whoever shows the page.
  private post(message: Omit<Message, "jsonrpc">) {
    window.parent.postMessage({ jsonrpc: "2.0", ...message }, "*")
  }

  private settle(id: number, answer: unknown) {
    const waiting = this.waiting.get(id)
    if (!waiting) return
    this.waiting.delete(id)
    if (answer instanceof Problem) waiting.reject(answer)
    else waiting.resolve(answer)
    this.queue.shift()?.()
  }

  private receive({ id, method, params = {}, result, error }: Message) {
    if (method === undefined) {
      const status = error?.code === NOT_THERE ? 404 : 400
      const answer = error ? Problem.from(error.data, error.message, status) : (result ?? {})
      return this.settle(Number(id), answer)
    }
    if (id !== undefined) {
      const known = method === "ping" || method === "ui/resource-teardown"
      const refusal = { code: -32601, message: `Method not found: ${method}` }
      return this.post(known ? { id, result: {} } : { id, error: refusal })
    }
    if (method === "ui/notifications/host-context-changed") {
      this.context = { ...this.context, ...(params as HostContext) }
    } else if (method === "ui/notifications/tool-input") {
      this.begun = performance.now()
      this.call = { ...this.call, arguments: (params.arguments ?? {}) as Record<string, unknown> }
    } else if (method === "ui/notifications/tool-result") {
      const live = this.begun > 0 && performance.now() - this.begun > AT_THE_SAME_TIME
      this.call = { ...this.call, result: params as ToolResult, live }
    } else if (method === "ui/notifications/tool-cancelled") {
      this.call = { ...this.call, stopped: true }
    } else return
    this.listeners.forEach((listener) => listener())
  }
}

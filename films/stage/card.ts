// The real card of Vixi Memory, as an app shows it in a chat. The stage is that app: it tells the card what the agent asked
// for and what the program answered.

import type { Activity, Plan } from "../../web/src/api/types"
import { element, HEIGHT, WIDTH } from "./parts"
import { between, during } from "./time"

export type Call = {
  input: Record<string, unknown>
  did: Activity
  plan: Plan
}

/** How wide the card is for itself, and how large it may be on the stage: under the captions, with some air around it. */
const WIDE = 480
const ROOM = { top: 166, high: 692, near: 2 }

type Asked = {
  id?: number
  method?: string
  params?: { uri?: string; height?: number }
}

export class Card {
  readonly root = element("div", "card")
  private frame = document.createElement("iframe")
  private high = 0
  private moves: { at: number; isThere: boolean; length: number }[] = []

  constructor(
    stage: HTMLElement,
    private call: Call,
  ) {
    this.root.append(this.frame)
    stage.append(this.root)
  }

  /** Lets it read what it is about. A card out of sight does not, so it is done where it will stand. */
  async open() {
    const { frame } = this
    addEventListener("message", (event: MessageEvent<Asked>) => {
      if (event.source === frame.contentWindow) this.answer(event.data)
    })
    frame.width = `${WIDE}`
    frame.src = "card.html"
    this.place(1)
    const end = performance.now() + 10_000
    while (!frame.contentDocument?.querySelector(".call-foot .button")) {
      if (performance.now() > end) throw new Error("The card did not open")
      await new Promise((done) => setTimeout(done, 20))
    }
    await frame.contentDocument.fonts.ready
  }

  private answer({ id, method, params }: Asked) {
    const post = (message: object) => this.frame.contentWindow!.postMessage({ jsonrpc: "2.0", ...message }, "*")
    const { input, did, plan } = this.call
    if (method === "ui/notifications/size-changed") {
      this.high = params!.height!
      this.frame.height = `${this.high}`
      this.place(1)
    } else if (method === "ui/notifications/initialized") {
      post({
        method: "ui/notifications/tool-input",
        params: { arguments: input },
      })
      const result = { content: [], _meta: { "vixi-memory/activity": did } }
      post({ method: "ui/notifications/tool-result", params: result })
    } else if (method === "ui/initialize") {
      const hostContext = {
        theme: "dark",
        displayMode: "inline",
        availableDisplayModes: ["inline", "fullscreen"],
        styles: { variables: { "--color-background-primary": "#080910" } },
        containerDimensions: { width: WIDE, maxHeight: 2000 },
      }
      post({
        id,
        result: {
          protocolVersion: "2026-01-26",
          hostCapabilities: {},
          hostContext,
        },
      })
    } else if (method === "resources/read" && params!.uri!.endsWith("/api/this")) {
      post({ id, result: { contents: [{ text: JSON.stringify(plan) }] } })
    } else if (id !== undefined)
      post({
        id,
        error: { code: -32601, message: `The film has no ${method}` },
      })
  }

  /** Comes up, or goes down again. */
  move(at: number, isThere: boolean, length = 1600) {
    this.moves.push({ at, isThere, length })
  }

  /** Where this is on the stage. */
  where(selector: string) {
    const { x, y, width, height } = this.frame.contentDocument!.querySelector(selector)!.getBoundingClientRect()
    const { near, left, top } = this.at
    return {
      x: left + x * near,
      y: top + y * near,
      w: width * near,
      h: height * near,
    }
  }

  private get at() {
    const near = Math.min(ROOM.near, ROOM.high / (this.high || 1))
    return {
      near,
      left: (WIDTH - WIDE * near) / 2,
      top: ROOM.top + (ROOM.high - this.high * near) / 2,
    }
  }

  private place(there: number) {
    const { near, left, top } = this.at
    this.root.style.transform = `translate(${left}px, ${top + (1 - there) * HEIGHT}px) scale(${near})`
    this.root.style.visibility = there ? "" : "hidden"
  }

  draw(now: number) {
    const there = this.moves.reduce((is, { at, isThere, length }) => between(is, +isThere, during(now, at, length)), 0)
    this.place(there)
  }
}

// The one film: a memory is saved, found and changed, its topic is put in order, and then the whole map, on two computers. Each step
// begins when everything of the one before has been read, and the map reacts at the moment when the agent acts. At the
// end the film goes back to where it began, with the name beside the map.

import type { Activity, Note, Plan, State } from "../../web/src/api/types"
import { Card } from "./card"
import { Computer, FULL, type View } from "./computer"
import { Captions, element, HEIGHT, LOGO, Pointer, Terminal, WIDTH } from "./parts"
import { paintNight, paintOn, shine, thread, TRAVEL, type Point } from "./sky"
import { during, land, reading } from "./time"

type Event = {
  kind: "person" | "call" | "result" | "agent"
  tool?: string
  text?: string
  input?: Record<string, unknown>
}
type Session = { agent: string; model: string; events: Event[] }
export type Log = {
  at: number
  state: State
  /** The map before the film begins, and the memory of the film after each session. */
  before: Note[]
  own: Note[]
  /** What Claude put in order, the memories that it changed or wrote, and those that are gone. */
  tidy: { call: Activity; plan: Plan; notes: Note[]; gone: string[] }
  sessions: Session[]
  second: { state: State; terminal: { kind: string; text: string }[] }
}

const CAPTIONS = {
  tell: "Tell Claude something once",
  ask: "Codex, from another provider, knows it too",
  change: "The fact changes, and so does the memory",
  tidy: "Claude tidies up, and one button undoes it",
  whole: "One map of what your AI knows about you",
  second: "Your other device has it too",
}
const TITLE = ["Vixi Memory", "Open-source memory,\nshared across your AI\nproviders and devices"]

const SHOP = "/projects/fernleaf shop"
const TO_SHOP = "#/topic/Projects/Fernleaf%20shop"
const OTHER = "/me"
/** How long the map and the film take to go somewhere else. */
const GOES = 1800
/** How much of its own time the map needs for that: to zoom, and to open or close something. */
const ZOOM = 130
const OPEN = 460

/** How long a memory takes to go into another one or away, and to another topic, and that with the others closing up. */
const LEAVES = 1100
const GOES_OVER = 1300
const ONE_CHANGE = 2000

/** The title ends here, and the terminals, beside which every name needs its room. */
const BESIDE = 672
const TERMINALS = 648
const views = {
  first: {
    x: 30,
    y: 204,
    w: 680,
    h: 490,
    near: 1.72,
    left: 386,
    top: 156,
    frame: 1,
    seen: 1,
  },
} satisfies Record<string, View>

export type Film = {
  length: number
  poster: number
  captions: { text: string; from: number; until: number }[]
  /** One picture for each step. */
  moments: number[]
  seek: (now: number) => Promise<string>
}

export async function story(stage: HTMLElement, log: Log): Promise<Film> {
  const night = paintOn(stage, WIDTH, HEIGHT)
  paintNight(night, WIDTH, HEIGHT)
  const pro = new Computer(stage, log.state.computer.name, log.state)
  const air = new Computer(stage, log.second.state.computer.name, log.second.state)
  const title = stage.appendChild(element("div", "title"))
  title.append(element("h1", "", TITLE[0]), element("p", "", TITLE[1]))
  title.insertAdjacentHTML("afterbegin", LOGO)
  stage.append(element("div", "shade"))
  const captions = new Captions(stage)
  const brand = stage.appendChild(element("div", "brand", TITLE[0]))
  brand.insertAdjacentHTML("afterbegin", LOGO)

  const [told, asked, changed, messy] = log.sessions
  const claude = new Terminal(stage, "Claude Code", "Anthropic, Opus 5.6")
  const codex = new Terminal(stage, "Codex", "OpenAI, GPT-6.3, new chat")
  const again = new Terminal(stage, "Claude Code", "Anthropic, Opus 5.6")
  const shell = new Terminal(stage, log.second.state.computer.name, "", "$")
  shell.root.classList.add("wide")
  const { tidy } = log
  const input = messy.events.find(({ tool }) => tool === "rearrange")!.input!
  const card = new Card(stage, { input, did: tidy.call, plan: tidy.plan })
  const above = paintOn(stage, WIDTH, HEIGHT)
  const pointer = new Pointer(stage)

  const { own } = log
  const after = (step: number) => [...log.before, own[step]]
  /** The memory of the film as it is now. The new fact is a memory of its own, and takes over the dot of the old one. */
  let star = own[0].id

  const cues: { at: number; do: () => void | Promise<void> }[] = []
  const cue = (at: number, act: () => void | Promise<void>) => cues.push({ at, do: act })
  const lights: { at: number; from: () => Point; to: () => Point }[] = []
  /** When the memory of the film shines, and until when. */
  const shines: { from: number; until: number; on?: Computer; id?: string; fades?: number }[] = []
  const moments: number[] = []
  let time = 0

  const words = (session: Session, kind: Event["kind"]) => {
    const found = session.events.filter((event) => event.kind === kind).at(kind === "person" ? 0 : -1)
    if (!found?.text) throw new Error(`${session.agent} has no ${kind}`)
    return found.text
  }
  /** Where the memory is, or as long as it is not there, where it will grow. */
  const dot = () => pro.where(pro.shown.where(star) ? star : SHOP, time)
  const besides = (line: HTMLElement) => () => {
    const { right, top, height } = line.getBoundingClientRect()
    return { x: right + 14, y: top + height / 2 }
  }

  // The title, beside the whole map
  pro.look(0, FULL, 0)
  let t = reading(...TITLE)
  const leaves = t
  moments.push(t - 200)

  /** The agent answers. Gives when that can have been read, with what else there is to read. */
  const answer = (terminal: Terminal, session: Session, at: number, ...more: string[]) => {
    terminal.say(words(session, "agent"), at)
    return at + reading(words(session, "agent"), ...more) - 300
  }
  /** Somebody says something to an agent, and it uses its memory. Gives when that was. */
  const say = (
    terminal: Terminal,
    session: Session,
    tool: string,
    from: number,
    saves: boolean,
    to = dot,
    hurry = 0.5,
  ) => {
    const sent = terminal.type(words(session, "person"), from, hurry)
    const used = sent + 600
    const line = terminal.call(tool, used)
    const end = used + 600
    const arrives = end + TRAVEL
    lights.push({
      at: end,
      from: saves ? besides(line) : to,
      to: saves ? to : besides(line),
    })
    return { lit: saves ? arrives : end, arrives }
  }

  // 1. Something is saved
  const begins = [t]
  captions.say(CAPTIONS.tell, t)
  cue(t, async () => {
    await pro.shown.cover(TERMINALS / FULL.near)
    pro.go(TO_SHOP)
  })
  pro.slowly(t, OPEN, GOES)
  claude.move(0, 0, HEIGHT)
  claude.move(t + 200, 0, 0, GOES - 200)
  const saved = say(claude, told, "remember", t + GOES + 300, true)
  cue(saved.lit, () => pro.know(after(0)))
  pro.slowly(saved.lit, OPEN, 1100)
  t = answer(claude, told, saved.arrives + 700, own[0].title)
  shines.push({ from: saved.lit, until: t })
  moments.push(t - 300)

  // 2. Another agent finds it
  begins.push(t)
  captions.say(CAPTIONS.ask, t)
  claude.move(t, -WIDTH, 0, 1500)
  codex.move(0, 0, HEIGHT)
  codex.move(t + 250, 0, 0, 1500)
  const found = say(codex, asked, "recall", t + 2000, false)
  cue(found.lit, () => pro.know(after(1)))
  t = answer(codex, asked, found.arrives + 700, own[1].title)
  shines.push({ from: found.lit, until: t })
  moments.push(t - 300)

  // 3. It changes
  begins.push(t)
  const read = captions.say(CAPTIONS.change, t)
  const other = say(codex, changed, "remember", read - 2400, true)
  cue(other.lit, () => {
    pro.know(after(2))
    star = own[2].id
  })
  t = answer(codex, changed, other.arrives + 700, own[2].title)
  shines.push({ from: other.lit, until: t })
  moments.push(t - 300)

  // 4. Claude puts the topic in order: one thing after the other, for the eye to follow
  begins.push(t)
  captions.say(CAPTIONS.tidy, t)
  codex.move(t, -WIDTH, 0, 1500)
  again.move(0, 0, HEIGHT)
  again.move(t + 250, 0, 0, 1500)
  const ordered = say(again, messy, "rearrange", t + 1300, true, () => pro.where(SHOP, time), 1.3)
  const { groups } = tidy.plan
  moments.push(ordered.lit - 1600)
  const isGone = new Set(tidy.gone)
  // First what was there twice, then what is over, and then what belongs somewhere else.
  const kinds = (["merge", "forget", "move"] as const)
    .map((kind) => groups.filter((group) => group.kind === kind))
    .filter((some) => some.length)
  if (kinds.flat().length !== groups.length) throw new Error("Claude did something that the film does not show")
  let notes = after(2)
  kinds.forEach((some, i) => {
    const at = ordered.lit + i * ONE_CHANGE
    const old = new Set(some.flatMap(({ before }) => before.map(({ id }) => id)))
    const made = new Set(some.flatMap((group) => group.after.map(({ id }) => id)))
    notes = notes.filter(({ id }) => !old.has(id)).concat(tidy.notes.filter(({ id }) => made.has(id)))
    const next = notes
    const ways = some.flatMap(({ kind, before: [first, ...others] }) => {
      if (kind === "merge") return others.map(({ id }) => ({ id, into: first.id }))
      // To every other topic it goes past the person.
      if (kind === "move") return [{ id: first.id, into: "/" }]
      return isGone.has(first.id) ? [{ id: first.id }] : []
    })
    const knows = at + (some[0].kind === "move" ? GOES_OVER : LEAVES)
    cue(at, () => pro.shown.leave(ways))
    pro.slowly(at, OPEN, knows - at)
    cue(knows, () => pro.know(next))
    pro.slowly(knows, OPEN, at + ONE_CHANGE - 200 - knows)
    if (some[0].kind === "merge")
      for (const id of made) shines.push({ from: knows - 400, until: at + ONE_CHANGE - 600, id, fades: 600 })
    if (some[0].kind === "move") for (const id of made) shines.push({ from: at, until: knows - 800, id, fades: 800 })
    moments.push((at + knows) / 2, at + ONE_CHANGE - 300)
  })
  t = answer(again, messy, ordered.lit + kinds.length * ONE_CHANGE - 200) - 700
  moments.push(t - 300)

  // Then only the card, as it is in a chat
  again.move(t, -WIDTH, 0, GOES)
  pro.look(t, { ...FULL, seen: 0 }, 900)
  card.move(t + 200, true)
  const undo = (): [number, number] => {
    const { x, y, w, h } = card.where(".call-foot .button")
    return [x + w * 0.84, y + h * 0.7]
  }
  const undoes = pointer.go(t + 4600, undo)
  const rows = groups.map(({ before, after }) => (after[0] ?? before[0]).title)
  // Nobody sees how the map takes the room of the terminals.
  cue(t + 2000, () => pro.shown.cover(0))
  moments.push(t + 4400)
  t = Math.max(t + 200 + reading(...rows), undoes + 2400)
  moments.push(t - 300)

  // 5. The whole map, and into another topic
  begins.push(t)
  const seen = captions.say(CAPTIONS.whole, t)
  // It goes straight down with the card, so it does not pass over another button.
  pointer.go(t, () => [undo()[0], HEIGHT + 60], 900)
  card.move(t, false)
  pro.look(t + 500, FULL, 900)
  cue(t, () => pro.go("#/"))
  cue(t + 30, () => pro.shown.map.fit())
  pro.slowly(t, OPEN + 40, 2200)
  const nears = Math.max(seen, t + 2200 + 2600)
  moments.push(nears - 200)
  cue(nears, () => pro.shown.aim(OTHER, 2.1, 560, 206))
  pro.slowly(nears, ZOOM, 2800)
  // What Claude put somewhere else is there.
  const moved = groups.find(({ kind }) => kind === "move")
  if (moved)
    shines.push({
      from: nears + 2800,
      until: nears + 2800 + 2500,
      id: moved.after[0].id,
    })
  t = nears + 2800 + 3000
  moments.push(t - 300)

  // 6. The second computer
  begins.push(t)
  const learned = captions.say(CAPTIONS.second, t)
  // Each map has half of its window, and the film looks only at that half. So its names are large enough to read.
  cue(t, async () => {
    await pro.shown.cover(BESIDE / FULL.near)
    pro.shown.map.fit()
  })
  pro.slowly(t, OPEN, 2200)
  pro.look(t, views.first, 2200)
  air.look(0, { ...views.first, x: WIDTH + 60 }, 0)
  air.look(t + 200, { ...views.first, x: 730 }, 2000)
  shell.move(0, 0, 300)
  shell.move(t + 400, 0, 0, 1800)
  const join = log.second.terminal.find(({ kind }) => kind === "typed")!
  const entered = shell.type(join.text, Math.max(t + 2500, learned - 2400), 0.8)
  const done = log.second.terminal
    .at(-1)!
    .text.split("\n")
    .find((line) => line.includes("share"))!
  const shares = entered + 700
  const middle = (one: Computer) => () => one.where("/", time)
  lights.push({ at: shares, from: middle(pro), to: middle(air) })
  cue(shares + TRAVEL, () => {
    air.know(notes)
    return air.shown.measure()
  })
  air.slowly(shares + TRAVEL, OPEN + 40, 1900)
  shell.say(done, shares + TRAVEL)
  const ends = shares + TRAVEL + 1900 + reading(done) + 700
  for (const on of [pro, air]) shines.push({ from: shares + TRAVEL + 2400, until: ends, on })
  moments.push(ends - 300)

  // The name again, beside the same map, which has one more memory than at the beginning
  captions.leave(ends)
  shell.move(ends, 0, 300, 1400)
  air.look(ends, { ...views.first, x: WIDTH + 60 }, 1800)
  pro.look(ends, FULL, 2200)
  const length = ends + 2200 + reading(...TITLE) + 600
  moments.push(length - 300)

  await card.open()
  await pro.open(log.at, log.before)
  await pro.shown.cover(BESIDE / FULL.near)
  for (let i = 0; i < 60; i++) await pro.shown.run(1000 / 60)
  await air.open(log.at, [])
  await air.shown.cover(BESIDE / FULL.near)
  // The film sees less of the height than the window has.
  const { x, y } = air.shown.where("/")
  air.shown.map.zoom(0.6, { x: x - 30, y })
  for (let i = 0; i < 60; i++) await air.shown.run(1000 / 60)
  cues.sort((a, b) => a.at - b.at)

  const TICK = 1000 / 60
  let played = 0
  let last = ""

  const draw = () => {
    for (const one of [pro, air, captions, claude, codex, again, card, shell, pointer]) one.draw(time)
    const gone = during(time, leaves, 1500) - during(time, ends + 500, 1700)
    title.style.transform = `translateX(${-gone * 900}px)`
    brand.style.transform = `translateY(${(during(time, leaves, 1200) - during(time, ends, 1200) - 1) * 160}px)`
    above.clearRect(0, 0, WIDTH, HEIGHT)
    const drawn: unknown[] = []
    for (const { at, from, to } of lights) {
      const [part, tail] = [during(time, at, TRAVEL), during(time, at + TRAVEL * 0.75, 1000)]
      if (!part || tail === 1) continue
      const ways = [from(), to()] as const
      drawn.push(ways, part, tail)
      thread(above, ...ways, part, tail)
    }
    for (const { from, until, on = pro, id, fades = 1100 } of shines) {
      const lit = during(time, from, 400, land) * (1 - during(time, until, fades))
      if (!lit) continue
      if (id && !on.shown.where(id)) continue
      const at = id ? on.where(id, time) : on === pro ? dot() : on.where(star, time)
      drawn.push(at, lit, time - from < 1400 && time)
      // Its light lies around the dot, which has to be seen: hollow or not.
      shine(above, at, at.r, lit, time, from)
    }
    return JSON.stringify(drawn)
  }

  /** Shows this moment, which has to come after the one before. Answers the same for the same picture. */
  const seek = async (now: number) => {
    if (now < time) throw new Error("The film only goes on")
    let isStill = true
    while (played < now) {
      time = Math.min(now, played + TICK)
      while (cues[0]?.at <= time) await cues.shift()!.do()
      await pro.play(time)
      if (time >= begins[5]) await air.play(time)
      isStill &&= pro.shown.isStill() && air.shown.isStill()
      played = time
    }
    const drawn = draw()
    last = isStill ? `${stage.innerHTML}${drawn}` : `${now}`
    return last
  }
  await seek(0)
  const all = captions.all.map(({ text, from }, i) => ({ text, from, until: begins[i + 1] ?? ends }))
  return { length, poster: moments[3], captions: all, moments, seek }
}

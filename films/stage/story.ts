// The one film: a memory is saved, found, changed and approved, and then the whole map, on two computers. Each step
// begins when everything of the one before has been read, and the map reacts at the moment when the agent acts. At the
// end the film goes back to where it began, with the name beside the map.

import type { Note, NoteStory, State } from "../../web/src/api/types"
import { Computer, FULL, type View } from "./computer"
import { Captions, element, HEIGHT, LOGO, Pointer, Terminal, WIDTH } from "./parts"
import { paintNight, paintOn, shine, thread, TRAVEL, type Point } from "./sky"
import { during, land, reading } from "./time"

type Event = { kind: "person" | "call" | "result" | "agent"; tool?: string; text?: string }
type Session = { agent: string; model: string; events: Event[] }
export type Log = {
  at: number
  state: State
  /** The map before the film begins, and the memory of the film after each session. */
  before: Note[]
  own: Note[]
  story: NoteStory
  sessions: Session[]
  second: { state: State; terminal: { kind: string; text: string }[] }
}

const CAPTIONS = {
  tell: "Tell Claude something once",
  ask: "Codex, from another provider, knows it too",
  change: "The fact changes, and so does the memory",
  decide: "A hollow dot waits for your yes",
  whole: "One map of what your AI knows about you",
  second: "Your other device has it too",
}
const TITLE = ["Vixi Memory", "Open-source memory,\nshared across your AI\nproviders and devices"]

const SHOP = "/projects/fernleaf shop"
const TO_SHOP = "#/topic/Projects/Fernleaf%20shop"
const OTHER = "/me"
/** The button that approves a memory. */
const YES = ".ask .button.strong"

/** How long the map and the film take to go somewhere else. */
const GOES = 1800
/** How much of its own time the map needs for that: to zoom, and to open or close something. */
const ZOOM = 130
const OPEN = 460

/** The title and the terminals end here. */
const BESIDE = 672
const views = {
  first: { x: 30, y: 204, w: 680, h: 490, near: 1.72, left: 386, top: 156, frame: 1 },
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

  const [told, asked, changed] = log.sessions
  const claude = new Terminal(stage, "Claude Code", "Anthropic, Opus 5.6")
  const codex = new Terminal(stage, "Codex", "OpenAI, GPT-6.3, new chat")
  const shell = new Terminal(stage, log.second.state.computer.name, "", "$")
  shell.root.classList.add("wide")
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
  const shines: { from: number; until: number; on?: Computer }[] = []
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

  /** Somebody says something to an agent, and it uses its memory. Answers when that was. */
  const say = (terminal: Terminal, session: Session, tool: string, from: number, saves: boolean) => {
    const sent = terminal.type(words(session, "person"), from)
    const used = sent + 600
    const line = terminal.call(tool, used)
    const end = used + 600
    const arrives = end + TRAVEL
    lights.push({ at: end, from: saves ? besides(line) : dot, to: saves ? dot : besides(line) })
    terminal.say(words(session, "agent"), arrives + 700)
    return { lit: saves ? arrives : end, arrives, done: arrives + 700 }
  }

  // 1. Something is saved
  const begins = [t]
  captions.say(CAPTIONS.tell, t)
  cue(t, () => pro.go(TO_SHOP))
  pro.slowly(t, OPEN, GOES)
  claude.move(0, 0, HEIGHT)
  claude.move(t + 200, 0, 0, GOES - 200)
  const saved = say(claude, told, "remember", t + GOES + 300, true)
  cue(saved.lit, () => pro.know(after(0)))
  pro.slowly(saved.lit, OPEN, 1100)
  t = saved.done + reading(own[0].title, words(told, "agent")) - 300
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
  t = found.done + reading(words(asked, "agent"), own[1].title) - 300
  shines.push({ from: found.lit, until: t })
  moments.push(t - 300)

  // 3. It changes
  begins.push(t)
  const read = captions.say(CAPTIONS.change, t)
  const other = say(codex, changed, "remember", read - 2400, true)
  cue(other.lit, () => {
    pro.know(after(2), log.story)
    star = own[2].id
  })
  t = other.done + reading(words(changed, "agent"), own[2].title) - 300
  shines.push({ from: other.lit, until: t })
  moments.push(t - 300)

  // 4. The person decides
  begins.push(t)
  const hollow = captions.say(CAPTIONS.decide, t)
  codex.move(t, -WIDTH, 0, GOES)
  cue(t, () => pro.shown.cover(0))
  pro.slowly(t, OPEN, GOES)
  const reaches = pointer.go(Math.max(t + GOES, hollow - 2100), () => [dot().x, dot().y], 1100) + 250
  pointer.click(reaches)
  cue(reaches, () => pro.press(star))
  // It shines only for a moment, so that everybody sees that it is hollow.
  shines.push({ from: t + GOES, until: t + GOES + 500 })
  pro.slowly(reaches, OPEN, 1400)
  const open = reaches + 1400
  const asks = open + reading(own[2].text, "Is this right?")
  // The button is gone after the click, and the pointer stays.
  // It goes out of the way of the dot.
  pointer.go(reaches + 500, () => [WIDTH * 0.72, HEIGHT * 0.86], 1100)
  let button: [number, number] | undefined
  const overYes = (): [number, number] => {
    const { x, y, width, height } = pro.find(YES).getBoundingClientRect()
    const at = pro.toStage({ x: x + width * 0.62, y: y + height * 0.66 }, time)
    return [at.x, at.y]
  }
  const yes = pointer.go(asks, () => button ?? overYes()) + 250
  pointer.click(yes)
  cue(yes, () => {
    button = overYes()
    pro.find(YES).click()
  })
  t = yes + 2000
  pointer.go(yes + 300, () => [WIDTH * 0.8, HEIGHT * 0.78], 900)
  shines.push({ from: yes, until: t - 500 })
  moments.push(yes - 300, yes + 1200)

  cue(t - 700, () => pro.shown.leave())
  // 5. The whole map, and into another topic
  begins.push(t)
  const seen = captions.say(CAPTIONS.whole, t)
  pointer.go(t, () => [WIDTH * 0.62, HEIGHT + 60], 900)
  cue(t, () => pro.go("#/"))
  cue(t + 30, () => pro.shown.map.fit())
  pro.slowly(t, OPEN + 40, 2200)
  const nears = Math.max(seen, t + 2200 + 2600)
  moments.push(nears - 200)
  cue(nears, () => pro.shown.aim(OTHER, 2.1, 560, 206))
  pro.slowly(nears, ZOOM, 2800)
  t = nears + 2800 + 4000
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
  // The film was played when the program had its former name. The command is the same.
  const entered = shell.type(join.text.replaceAll("nightbook", "vixi-memory"), Math.max(t + 2500, learned - 2400), 0.8)
  const done = log.second.terminal
    .at(-1)!
    .text.split("\n")
    .find((line) => line.includes("share"))!
  const shares = entered + 700
  const middle = (one: Computer) => () => one.where("/", time)
  lights.push({ at: shares, from: middle(pro), to: middle(air) })
  cue(shares + TRAVEL, () => {
    air.know([...log.before, { ...own[2], confirmed: true }])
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
    for (const one of [pro, air, captions, claude, codex, shell, pointer]) one.draw(time)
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
    for (const { from, until, on = pro } of shines) {
      const lit = during(time, from, 400, land) * (1 - during(time, until, 1100))
      if (!lit) continue
      const at = on === pro ? dot() : on.where(star, time)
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

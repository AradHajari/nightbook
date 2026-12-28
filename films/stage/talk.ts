// A film of short sessions, one large chat at a time, and what Nightbook keeps of them as stars beside it. The words
// come from the logs of the real sessions.

import { element, GLIDE, HEIGHT, HOLD, letters, LOGO, showLetters, Strip, WIDTH, type Film } from "./parts"
import { Night, type Star, type Thread } from "./sky"
import { between, during, land, reading } from "./time"

type Event =
  | { kind: "person" | "agent" | "result"; at: number; text: string }
  | { kind: "call"; at: number; tool: string; input: Record<string, string> }
export type Log = { sessions: { agent: string; model: string; events: Event[] }[] }

export type Kept = {
  /** The sentence as it was saved. */
  text: string
  /** The scene that saves it, and the one that puts another in its place. */
  saved: number
  replaced?: number
  /** What is said about it after that. */
  after?: string
  x: number
  y: number
  /** Where it goes when another takes its place, or when the scene `aside` begins. */
  then?: number
  aside?: number
}
export type Script = {
  title: string
  small: string
  /** One for each session. */
  captions: string[]
  notes: Kept[]
  /** The note each session finds, if it finds one. */
  finds: (number | null)[]
  /** Which tool call of a session is shown. The words of the call come from the log. */
  shows: string[]
}

const MIDDLE: [number, number] = [1175, 400]
const LETTER = 42
const LIGHT = 750

export function talk(stage: HTMLElement, log: Log, script: Script): Film {
  const behind = stage.appendChild(document.createElement("canvas"))
  const strip = new Strip(script.title, script.small)
  stage.append(strip.root)
  const above = stage.appendChild(document.createElement("canvas"))
  const night = new Night(behind, above, WIDTH, HEIGHT)

  let clock = strip.begin
  const scenes = log.sessions.map((session, i) => {
    const page = strip.page(script.captions[i], clock)
    const chat = page.appendChild(element("section", "chat"))
    chat.append(element("header", "", session.agent))

    const said = session.events.find((event) => event.kind === "person") as { text: string }
    const person = chat.appendChild(element("p", "person asked"))
    const typed = letters(person, said.text)

    const call = session.events.findLast((event) => event.kind === "call" && event.tool === script.shows[i])
    if (call?.kind !== "call") throw new Error(`Session ${i + 1} did not use ${script.shows[i]}`)
    const row = chat.appendChild(element("p", "call"))
    row.innerHTML = LOGO
    row.append(call.tool)

    const answer = session.events.findLast((event) => event.kind === "agent") as { text: string }
    const agent = chat.appendChild(element("p", "agent", answer.text))

    // When everything happens. The whole sentence can be read before the Enter key comes.
    const enter = clock
    const type = enter + GLIDE + 600
    const sent = type + typed.length * LETTER + reading(said.text)
    const used = sent + 600
    const light = used + 700
    const arrive = light + LIGHT
    const answered = arrive + 700
    // All that is new can be read before the next page comes.
    const fresh = script.notes.flatMap(({ text, saved, replaced, after = "" }) =>
      saved === i ? [text] : replaced === i ? [after] : [],
    )
    clock = answered + reading(answer.text, ...fresh) + 700
    return { enter, type, sent, used, light, arrive, answered, person, typed, row, agent }
  })
  const length = clock - 700 + HOLD

  const sky = stage.appendChild(element("div", "keeper", "Nightbook"))
  sky.insertAdjacentHTML("afterbegin", LOGO)
  const labels = script.notes.map((note) => {
    const label = stage.appendChild(element("p", "note", note.text))
    const after = label.appendChild(element("small", "", note.after))
    label.style.left = `${note.x}px`
    return { label, after }
  })

  const ends = scenes.map(({ row }) => {
    const box = row.getBoundingClientRect()
    const page = row.closest(".page")!.getBoundingClientRect()
    return [box.right + 14, box.top - page.top + box.height / 2] as [number, number]
  })

  const thread = (i: number, note: Kept, now: number): Thread => {
    const saves = note.saved === i
    const [x, y] = ends[i]
    // Level below what the person wrote, then up between the chat and the words of the note.
    const path: Thread["path"] = [
      [x, y],
      [note.x + 45, y],
      [note.x - 385, note.y],
      [note.x - 16, note.y],
    ]
    if (!saves) path.reverse()
    const { light, arrive } = scenes[i]
    return {
      path,
      from: during(now, arrive - 150, 900),
      to: during(now, light, LIGHT),
      strength: 1 - during(now, arrive + 300, 450),
    }
  }

  const draw = (now: number) => {
    strip.draw(now)
    sky.style.opacity = `${during(now, scenes[0].enter + 500, 700)}`

    for (const scene of scenes) {
      showLetters(scene.typed, (now - scene.type) / LETTER)
      scene.person.style.opacity = `${during(now, scene.type - 150, 200)}`
      scene.person.style.setProperty("--open", `${1 - during(now, scene.sent, 250)}`)
      for (const [part, from] of [
        [scene.row, scene.used],
        [scene.agent, scene.answered],
      ] as const) {
        const there = during(now, from, 420, land)
        part.style.opacity = `${there}`
        part.style.transform = `translateY(${(1 - there) * 14}px)`
      }
    }

    const threads: Thread[] = []
    const stars = script.notes.map((note, n): Star => {
      const here = during(now, scenes[note.saved].arrive - 60, 500, land)
      const aside = note.replaced === undefined ? scenes[note.aside ?? -1]?.enter : scenes[note.replaced].arrive
      const old = aside === undefined ? 0 : during(now, aside, 900)
      let lit = 0
      let ring: number | undefined
      scenes.forEach((scene, i) => {
        const saves = note.saved === i
        if (!saves && script.finds[i] !== n) return
        threads.push(thread(i, note, now))
        // It shines when the light reaches it, or before the light leaves it.
        const from = saves ? scene.arrive : scene.light - 200
        const until = scenes[i + 1]?.enter ?? length + 5000
        lit = Math.max(lit, during(now, from, 380, land) * (1 - during(now, until, 900) * 0.8))
        if (now >= from) ring = during(now, from, 1500, land)
      })
      const { label, after } = labels[n]
      const y = between(note.y, note.then ?? note.y, old)
      label.style.top = `${y + 64}px`
      label.style.opacity = `${during(now, scenes[note.saved].arrive + 100, 600) * between(1, 0.7, old)}`
      after.style.opacity = `${old}`
      return {
        x: note.x,
        y,
        r: between(12, 8, old),
        here: here * between(1, 0.6, old),
        lit: lit * (1 - old),
        ring,
      }
    })
    night.draw(MIDDLE, stars, threads)
  }

  const moments = [
    strip.begin / 2,
    ...scenes.flatMap((scene) => [scene.sent - 100, scene.light + LIGHT / 2, scene.answered + 1000]),
  ]
  return { length, enters: strip.enters, poster: moments.at(-1)!, moments, draw }
}

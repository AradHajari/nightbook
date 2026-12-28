// Several films one after another, as one: a title, where it happens, the chapters, and an end. Between them only the next
// page glides up. The night stays where it is, and so do the name of the chapter and the dots that count them.

import { element, GLIDE, HEIGHT, HOLD, Strip, WIDTH, type Film } from "./parts"
import { Night } from "./sky"
import { during, reading } from "./time"

export type Part = {
  film: Film
  layer: HTMLElement
  /** Each begins with one of the pages of this film. */
  chapters?: { title: string; page: number }[]
}

type Card = [title: string, small: string]

/** Pages with only words on them. The first one is there from the beginning. */
export function cards(stage: HTMLElement, first: Card, ...others: Card[]): Film {
  const night = new Night(
    stage.appendChild(element("canvas") as HTMLCanvasElement),
    element("canvas") as HTMLCanvasElement,
    WIDTH,
    HEIGHT,
  )
  const strip = new Strip(...first)
  stage.append(strip.root)
  let clock = strip.begin
  for (const [title, small] of others) {
    const card = strip.page(null, clock)
    card.classList.add("card")
    card.append(element("h1", "", title), element("p", "", small))
    clock += GLIDE + reading(title, small)
  }
  const draw = (now: number) => {
    strip.draw(now)
    night.draw([WIDTH / 2, 510], [], [])
  }
  return { length: clock, enters: strip.enters, poster: clock, moments: [strip.begin / 2, clock], draw }
}

export function whole(stage: HTMLElement, parts: Part[], poster: number): Film {
  let clock = 0
  const films = parts.map(({ film, layer }, i) => {
    // The others begin where their title would leave.
    const begins = i ? film.enters[0] : 0
    const start = clock - begins
    if (i) (layer.querySelector(".card") as HTMLElement).style.visibility = "hidden"
    clock = start + film.length
    const [night, ...rest] = [...layer.children].map(
      (part) => (part.matches(".pages") ? part.firstElementChild : part) as HTMLElement,
    )
    return { film, layer, night, rest, start, begins: start + begins, end: clock }
  })
  const length = clock + HOLD

  const chapters = parts.flatMap(({ chapters = [], film }, i) =>
    chapters.map(({ title, page }) => ({ title, from: films[i].start + film.enters[page] })),
  )
  const last = films.at(-1)!.begins
  const header = stage.appendChild(element("div", "chapters"))
  const dots = chapters.map(() => header.appendChild(element("i")))
  const titles = chapters.map(({ title }) => header.appendChild(element("span", "", title)))

  const draw = async (now: number) => {
    await Promise.all(
      films.map(async ({ film, layer, night, rest, start, begins, end }, i) => {
        const isLast = i === films.length - 1
        const isThere = now >= begins && (isLast || now < end + GLIDE)
        layer.style.display = isThere ? "" : "none"
        if (!isThere) return
        await film.draw(now - start)
        if (i) night.style.opacity = `${during(now, begins, GLIDE)}`
        const gone = isLast ? 0 : during(now, end, GLIDE)
        for (const part of rest) part.style.translate = `0 ${-gone * HEIGHT}px`
      }),
    )
    header.style.opacity = `${during(now, chapters[0].from + 300, 600) - during(now, last, 400)}`
    chapters.forEach(({ from }, i) => {
      const next = chapters[i + 1]?.from ?? Infinity
      const here = during(now, from + 450, 450) - during(now, next, 450)
      titles[i].style.opacity = `${i ? here : 1 - during(now, next, 450)}`
      dots[i].style.setProperty("--here", `${during(now, from, GLIDE) - during(now, next, GLIDE)}`)
      dots[i].style.setProperty("--been", `${during(now, from, GLIDE)}`)
    })
  }
  const moments = films.flatMap(({ film, start, begins }) =>
    film.moments.map((moment) => start + moment).filter((moment) => moment > begins),
  )
  return { length, enters: [], poster: films[poster].start + films[poster].film.poster, moments, draw }
}

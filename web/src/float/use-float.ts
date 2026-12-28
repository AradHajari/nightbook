import { useEffect, useRef, useState } from "react"
import { changed, listen } from "../api/changes"
import { api, followChanges } from "../api/client"
import { MOST } from "../fan/fan-of"
import { writeRoute, type Route } from "../route"
import { read, type Content } from "./content"
import { Line } from "./line"
import { ask } from "./native"
import { useVisible } from "./use-window"

/** What an agent did before this window had started counts too, if it was the reason to start it. */
const JUST_NOW = 15_000
const FADE = 160
/** A lookup nobody could see for this long is not news any more. One that was seen and then was in the way has longer. */
const MISSED = 5_000
const LEFT = 60_000
/** The process ends when there was nothing to show for this long. */
const IDLE = 3 * 60_000
const HOUR = 60 * 60_000

/** What is shown now, and what comes after it. */
export function useFloat() {
  const [shown, setShown] = useState<Content | null>(null)
  const known = useRef(new Set<string>())
  const near = useRef<number | undefined>(undefined)
  const [leaving, setLeaving] = useState(false)
  const line = useRef(new Line())
  const newest = useRef(Date.now() - JUST_NOW)
  /** Two can come in the same millisecond, so the time alone does not tell which are known. */
  const heard = useRef(new Set<string>())
  const idle = useRef(0)
  const turn = useRef(0)
  const visible = useVisible()

  const rest = () => {
    clearTimeout(idle.current)
    idle.current = window.setTimeout(() => ask({ do: "end" }), IDLE)
  }

  const put = (content: Content) => {
    known.current = new Set(content.own.keys())
    setShown(content)
  }
  /** The same turn again, with what has come to it. */
  const readAgain = async () => {
    const [mine, now] = [turn.current, line.current.current]
    const content = now && (await read(now, known.current, near.current).catch(() => null))
    if (!content || mine !== turn.current) return null
    put(content)
    return content.around
  }
  /** Also all that lies around it in a large project. */
  const readAll = () => {
    near.current = MOST
    return readAgain()
  }

  const next = async () => {
    const mine = ++turn.current
    let content: Content | null = null
    near.current = undefined
    while (!content) {
      const now = line.current.next()
      if (!now) break
      // What cannot be read any more is not shown. It is in the big window.
      content = await read(now, new Set()).catch(() => null)
      if (mine !== turn.current) return
    }
    if (content) {
      clearTimeout(idle.current)
      setLeaving(false)
      ask({ do: "pictures", show: content.inPictures })
      return put(content)
    }
    const fade = matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : FADE
    setLeaving(true)
    ask({ do: "hide", fade: fade / 1000 })
    rest()
    setTimeout(() => mine === turn.current && setShown(null), fade)
  }

  const look = async () => {
    const { activity } = await api.activity()
    const news = activity.filter(({ id, at }) => at >= newest.current && !heard.current.has(id)).reverse()
    newest.current = Math.max(newest.current, ...news.map((one) => one.at))
    heard.current = new Set(activity.map(({ id }) => id))
    const changes = news.map((one) => line.current.add(one, Date.now()))
    if (changes.includes("next")) void next()
    else if (changes.includes("more")) void readAgain()
  }

  useEffect(() => {
    const lookNow = () => void look().catch(() => {})
    const stops = [listen(["activity"], lookNow), followChanges(() => {})]
    changed("activity")
    rest()
    return () => {
      stops.forEach((stop) => stop())
      clearTimeout(idle.current)
    }
  }, [])

  useEffect(() => {
    window.gone = () => void next()
    return () => {
      delete window.gone
    }
  }, [])

  const seen = useRef("")
  const lookup = shown?.kind === "found" ? shown.key : null
  useEffect(() => {
    if (!lookup) return
    if (visible) return void (seen.current = lookup)
    const missed = setTimeout(next, seen.current === lookup ? LEFT : MISSED)
    return () => clearTimeout(missed)
  }, [lookup, visible])

  const open = async (route: Route) => {
    const { url } = await api.ticket()
    ask({ do: "open", url: `${url}${writeRoute(route).slice(1)}` })
    void next()
  }
  const turnOff = async (settings: Parameters<typeof api.settings>[0]) => {
    line.current = new Line()
    void next()
    await api.settings(settings)
    ask({ do: "end" })
  }
  const showInPictures = async (show: boolean) => {
    setShown((now) => now && { ...now, inPictures: show })
    ask({ do: "pictures", show })
    await api.settings({ floatingInPictures: show })
  }
  return {
    shown,
    leaving,
    visible,
    next,
    readAll,
    open,
    showInPictures,
    hideForAnHour: () => turnOff({ floatingAfter: Date.now() + HOUR }),
    turnOff: () => turnOff({ floating: false }),
  }
}

export type FloatActions = ReturnType<typeof useFloat>

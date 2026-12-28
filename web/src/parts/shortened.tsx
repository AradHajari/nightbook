import { useLayoutEffect, useRef, type ReactNode, type RefObject } from "react"
import { apart, mayEnd, onlyItsOwn } from "../words"

const words = new Intl.Segmenter(undefined, { granularity: "word" })
const letters = new Intl.Segmenter()
/** So much is looked at. No line of a card holds more. */
const MOST = 1000

/** Runs `fit` when an element is there, when the typeface has come, and when there is more or less room for it. */
function useFit(box: RefObject<HTMLElement | null>, fit: () => void, on: unknown[]) {
  useLayoutEffect(() => {
    fit()
    void document.fonts.ready.then(fit)
    let width = 0
    const resized = new ResizeObserver(([{ contentRect }]) => {
      if (Math.round(contentRect.width) === width) return
      width = Math.round(contentRect.width)
      fit()
    })
    resized.observe(box.current!.parentElement!)
    return () => resized.disconnect()
  }, on)
}

type Props = {
  text: string
  lines: number
  /** So many letters another text begins with too. What is left says more than these, if there is room for it. */
  shared?: number
  onCut?: (isCut: boolean) => void
}

/** Text in at most so many lines. What does not fit is cut after a word, in any script, or else after a letter. */
export function Shortened({ text, lines, shared = 0, onCut }: Props) {
  const box = useRef<HTMLSpanElement>(null)
  const fit = () => {
    if (!box.current) return
    const span = box.current
    const left = cut(span, text, lines)
    if (left <= shared && left < text.length) {
      const ways = [apart(text, shared), onlyItsOwn(text, shared)]
      if (!ways.some((way) => way && cut(span, way.text, lines) >= way.least)) cut(span, text, lines)
    }
    onCut?.(left < text.length)
  }
  useFit(box, fit, [text, lines, shared])
  return <span className="shortened" dir="auto" ref={box} />
}

/** Says how many letters are left. */
function cut(span: HTMLElement, text: string, lines: number) {
  const most = lines * Number.parseFloat(getComputedStyle(span).lineHeight) + 1
  const fits = (shown: string) => {
    span.textContent = shown
    return span.scrollHeight <= most
  }
  if (fits(text)) return text.length
  const start = text.slice(0, MOST)
  for (const parts of [words, letters]) {
    const ends = [...parts.segment(start)].filter(mayEnd).map(({ index, segment }) => index + segment.length)
    let [low, high] = [0, ends.length - 1]
    while (low < high) {
      const middle = Math.ceil((low + high) / 2)
      if (fits(`${text.slice(0, ends[middle])}…`)) low = middle
      else high = middle - 1
    }
    if (fits(`${text.slice(0, ends[low])}…`)) return ends[low]
  }
  return 0
}

/** Facts in one line, the most important first. Those at the end go when there is no room, but never `last`. */
export function Facts({ facts, last }: { facts: string[]; last?: ReactNode }) {
  const box = useRef<HTMLElement>(null)
  const fit = () => {
    const line = box.current
    if (!line) return
    const parts = [...line.children].slice(0, facts.length) as HTMLElement[]
    for (const part of parts) part.hidden = false
    for (const part of parts.slice(last ? 0 : 1).reverse()) {
      if (line.scrollWidth <= line.clientWidth) return
      part.hidden = true
    }
  }
  useFit(box, fit, [facts.join(), last])
  return (
    <small className="facts" ref={box}>
      {facts.map((fact) => (
        <span key={fact}>{fact}</span>
      ))}
      {last}
    </small>
  )
}

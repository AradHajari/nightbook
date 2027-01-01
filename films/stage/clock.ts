// The time of the window. It only moves when the film says so, so that every picture is sharp and none is missing,
// however long it takes to draw.

const begin = Number(new URLSearchParams(location.search).get("at"))
const later = setTimeout.bind(window)
let now = 0
let last = 0
const timers = new Map<number, { at: number; run: () => void; every?: number }>()
let frames = new Map<number, FrameRequestCallback>()

const wait = (run: TimerHandler, time = 0, every?: number, ...rest: unknown[]) => {
  timers.set(++last, {
    at: now + Math.max(0, time),
    run: () => (run as (...all: unknown[]) => void)(...rest),
    every,
  })
  return last
}
const stop = (id?: number) => void timers.delete(id!)

performance.now = () => now
Date.now = () => begin + now
Object.assign(window, {
  setTimeout: (run: TimerHandler, time?: number, ...rest: unknown[]) => wait(run, time, undefined, ...rest),
  setInterval: (run: TimerHandler, time = 0, ...rest: unknown[]) => wait(run, time, Math.max(1, time), ...rest),
  clearTimeout: stop,
  clearInterval: stop,
  requestAnimationFrame: (run: FrameRequestCallback) => (frames.set(++last, run), last),
  cancelAnimationFrame: (id: number) => void frames.delete(id),
})

const known = new WeakSet<Animation>()

/** What styles animate has a clock of its own. */
function moveStyles(step: number) {
  for (const animation of document.getAnimations()) {
    const { endTime } = animation.effect!.getComputedTiming()
    if (!known.has(animation)) {
      known.add(animation)
      animation.pause()
      animation.currentTime = 0
    }
    const next = Number(animation.currentTime) + step
    if (next >= Number(endTime)) animation.finish()
    else animation.currentTime = next
  }
}

/** Lets everything happen that waits for no time, such as an answer of the program. */
export const settle = () => new Promise<void>((done) => later(done, 0))

/** Goes on by so many milliseconds, and draws once. */
export async function run(step: number) {
  const end = now + step
  for (;;) {
    const next = [...timers].filter(([, { at }]) => at <= end).sort(([, a], [, b]) => a.at - b.at)[0]
    if (!next) break
    const [id, { at, run, every }] = next
    now = Math.max(now, at)
    if (every) timers.set(id, { at: at + every, run, every })
    else timers.delete(id)
    run()
    await settle()
  }
  now = end
  const some = frames
  frames = new Map()
  for (const draw of some.values()) draw(now)
  moveStyles(step)
}

/** Whether nothing moves. */
export const isStill = () => !frames.size && !document.getAnimations().some(({ playState }) => playState !== "finished")

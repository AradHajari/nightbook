// Draws the film from its log: node film.mjs
// With --small it is half as large, has 12 pictures a second and lies in /tmp/mara-small, to try something out.
// With --stills it only draws one picture for each step, or those at the seconds that follow: --stills 3 12.5
// With --gif it only makes the GIF again, from the film that is there.

import { execFileSync, spawn } from "node:child_process"
import { once } from "node:events"
import { mkdirSync, rmSync, statSync, writeFileSync } from "node:fs"
import { createRequire } from "node:module"
import { tmpdir } from "node:os"
import { join } from "node:path"
import ffmpeg from "ffmpeg-static"

const here = import.meta.dirname
const web = createRequire(join(here, "../web/package.json"))
const { chromium } = web("@playwright/test")
const { build, preview } = await import(web.resolve("vite"))

const [flag, ...rest] = process.argv.slice(2)
const isSmall = flag === "--small"
const FRAMES = isSmall ? 12 : 60
const SMALL = "/tmp/mara-small"
const folder = isSmall ? SMALL : join(here, "out")
const out = (kind) => join(folder, `one-map.${kind}`)

/** The stage as a page, on a port of its own. */
async function serve() {
  const outDir = join(tmpdir(), "vixi-memory-stage")
  const root = join(here, "stage")
  const input = ["index.html", "window.html", "card.html"].map((page) => join(root, page))
  const options = { root, configFile: false, logLevel: "warn" }
  const size = { chunkSizeWarningLimit: 5000, modulePreload: false }
  await build({ ...options, build: { outDir, emptyOutDir: true, rollupOptions: { input }, ...size } })
  const port = Number(process.env.PORT ?? 4207)
  const server = await preview({ ...options, build: { outDir }, preview: { host: "127.0.0.1", port } })
  return { address: server.resolvedUrls.local[0], stop: () => server.close() }
}

async function open(browser, address) {
  const page = await browser.newPage({
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: isSmall ? 0.5 : 1,
    colorScheme: "dark",
    locale: "en-US",
  })
  page.on("pageerror", (error) => console.error(error))
  page.on("console", (said) => said.type() === "error" && console.error(said.text()))
  await page.goto(address)
  return { page, film: await page.evaluate(() => window.film) }
}

const seek = (page, now) => page.evaluate((now) => window.seek(now), now)

/** The window is played in order, so one page draws all pictures. Where nothing moves, the one before is taken again. */
async function draw(page, film) {
  const count = Math.round((film.length / 1000) * FRAMES)
  const input = ["-f", "image2pipe", "-framerate", FRAMES, "-c:v", "png", "-i", "-"]
  const picture = ["-c:v", "libx264", "-preset", "slow", "-crf", 17, "-pix_fmt", "yuv420p", "-movflags", "+faststart"]
  // The colours of the page are sRGB. Said plainly, every player shows the same night.
  const colour = ["-vf", "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int"]
  colour.push("-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "iec61966-2-1")
  const args = ["-y", "-v", "error", ...input, ...colour, ...picture, "-threads", 2, out("mp4")]
  const made = spawn(ffmpeg, args.map(String), { stdio: ["pipe", "inherit", "inherit"] })
  let before = { mark: null, shot: null }
  let isPoster = false
  for (let frame = 0; frame < count; frame++) {
    const now = (frame / FRAMES) * 1000
    const mark = await seek(page, now)
    if (mark !== before.mark) before = { mark, shot: await page.screenshot({ type: "png" }) }
    if (!isPoster && now >= film.poster) {
      isPoster = true
      await page.screenshot({ path: out("jpg"), type: "jpeg", quality: 92 })
    }
    if (!made.stdin.write(before.shot)) await once(made.stdin, "drain")
  }
  made.stdin.end()
  await once(made, "close")
}

/** For the README, which cannot play a film by itself. First its colours, then the pictures, so that it needs little memory. */
function makeGif() {
  const colours = join(tmpdir(), "vixi-memory-stage-colours.png")
  const film = ["-y", "-v", "error", "-i", out("mp4")]
  // As smooth and with as many colours as fit into a file that a page shows at once.
  for (const [rate, width, count, grain] of [
    [12, 900, 128, 4],
    [10, 900, 128, 4],
    [8, 800, 128, 5],
    [8, 800, 96, 5],
    [6, 720, 96, 5],
  ]) {
    const small = `fps=${rate},scale=${width}:-1:flags=lanczos+accurate_rnd+full_chroma_int`
    const use = `paletteuse=dither=bayer:bayer_scale=${grain}:diff_mode=rectangle`
    const best = `palettegen=max_colors=${count}:stats_mode=diff`
    execFileSync(ffmpeg, [...film, "-vf", `${small},${best}`, "-frames:v", "1", colours])
    execFileSync(ffmpeg, [...film, "-i", colours, "-filter_complex", `[0]${small}[a];[a][1]${use}`, out("gif")])
    if (statSync(out("gif")).size < 8_000_000) return
  }
  throw new Error("The GIF is larger than 8 MB")
}

mkdirSync(folder, { recursive: true })
if (flag === "--gif") {
  makeGif()
  process.exit()
}
const stage = await serve()
const browser = await chromium.launch()
try {
  const { page, film } = await open(browser, stage.address)
  const seconds = (time) => (time / 1000).toFixed(1)
  for (const { text, from, until } of film.captions)
    console.log(`${seconds(from).padStart(5)}  ${seconds(until - from).padStart(5)} s  ${text}`)
  console.log(`The film takes ${seconds(film.length)} s.`)
  if (flag === "--stills") {
    const stills = join(SMALL, "stills")
    rmSync(stills, { recursive: true, force: true })
    mkdirSync(stills, { recursive: true })
    for (const now of rest.length ? rest.map((second) => second * 1000) : film.moments) {
      await seek(page, now)
      writeFileSync(join(stills, `${seconds(now).padStart(5, "0")}.png`), await page.screenshot({ type: "png" }))
    }
    console.log(stills)
  } else {
    await draw(page, film)
    if (!isSmall) makeGif()
    for (const kind of isSmall ? ["mp4"] : ["mp4", "jpg", "gif"])
      console.log(`${out(kind)}  ${(statSync(out(kind)).size / 1e6).toFixed(2)} MB`)
  }
} finally {
  await browser.close()
  await stage.stop()
}

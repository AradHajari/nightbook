// Draws a film from its log: node films/film.mjs tell-one-ask-another
// "whole-story" is made of the others, as they were drawn the last time.
// With --same it takes the window as it was filmed the last time.
// With --gif it only makes the GIF again, from the film that is there.
// With --stills it only draws the key frames, large and as small as a README shows them, into /tmp/harbor-stills.

import { execFileSync, spawn } from "node:child_process"
import { once } from "node:events"
import { existsSync, mkdirSync, statSync, writeFileSync } from "node:fs"
import { createRequire } from "node:module"
import { cpus, tmpdir } from "node:os"
import { join } from "node:path"
import ffmpeg from "ffmpeg-static"
import { TAKES } from "./takes.mjs"
import { FRAMES as PICTURES } from "./window.mjs"

const here = import.meta.dirname
const web = createRequire(join(here, "../web/package.json"))
const { chromium } = web("@playwright/test")
const { build, preview } = await import(web.resolve("vite"))

const FRAMES = 60
/** Made of the others, and too long for a GIF. Its poster says that it can be played. */
const LONG = "whole-story"
const [name, ...flags] = process.argv.slice(2)
const out = (kind) => join(here, "out", `${name}.${kind}`)

const PLAY = `
  #stage::before { content: ""; position: absolute; z-index: 4; inset: 350px 620px; background: #080910d9; border-radius: 50%;
    outline: 2px solid var(--accent); }
  #stage::after { content: ""; position: absolute; z-index: 5; inset: 400px 678px 400px 692px; background: var(--accent);
    clip-path: polygon(0 0, 100% 50%, 0 100%); }`

/** The stage as a page, on a port of its own. */
async function serve() {
  const outDir = join(tmpdir(), "nightbook-stage", name)
  const options = {
    root: join(here, "stage"),
    configFile: false,
    logLevel: "warn",
    build: { outDir, emptyOutDir: true },
  }
  await build(options)
  const server = await preview({ ...options, preview: { host: "127.0.0.1", port: 0 } })
  return { address: `${server.resolvedUrls.local[0]}?film=${name}`, stop: () => server.close() }
}

async function open(browser, address) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, colorScheme: "dark" })
  await page.route("**/frames/**", (route) =>
    route.fulfill({ path: join(PICTURES, new URL(route.request().url()).pathname.replace("/frames/", "")) }),
  )
  page.on("pageerror", (error) => console.error(error))
  await page.goto(address)
  return { page, film: await page.evaluate(() => window.film) }
}

/** What it looks like at this moment. */
const shot = async (page, now, options = { type: "png" }) => {
  await page.evaluate((now) => window.seek(now), now)
  return page.screenshot(options)
}

/** Several pages draw at once, each every n-th frame, and the film gets them in order. */
async function draw(browser, address, length) {
  const count = Math.round((length / 1000) * FRAMES)
  // HANDS=1 leaves room for what else this computer does.
  const hands = Number(process.env.HANDS) || Math.max(2, Math.min(4, Math.floor(cpus().length / 2)))
  const pages = await Promise.all(Array.from({ length: hands }, () => open(browser, address)))
  const input = ["-f", "image2pipe", "-framerate", FRAMES, "-c:v", "png", "-i", "-"]
  // In the long one a whole picture comes only every ten seconds: most of the time nothing moves.
  const quality = name === LONG ? [23, "-g", 10 * FRAMES] : [17]
  const picture = ["-c:v", "libx264", "-preset", "slow", "-crf", ...quality, "-pix_fmt", "yuv420p", "-movflags", "+faststart"]
  // The colours of the page are sRGB. Said plainly, every player shows the same night.
  const colour = [
    "-vf",
    "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int",
    "-colorspace",
    "bt709",
  ]
  colour.push("-color_primaries", "bt709", "-color_trc", "iec61966-2-1")
  const film = spawn(ffmpeg, ["-y", "-v", "error", ...input, ...colour, ...picture, out("mp4")].map(String), {
    stdio: ["pipe", "inherit", "inherit"],
  })
  // While words are read nothing moves, and the picture from before is taken again.
  let before = new Map()
  for (let frame = 0; frame < count; frame += hands) {
    const some = pages.slice(0, count - frame)
    const marks = await Promise.all(
      some.map(({ page }, i) => page.evaluate((now) => window.seek(now), ((frame + i) / FRAMES) * 1000)),
    )
    const drawn = new Map()
    marks.forEach((mark, i) => {
      if (!drawn.has(mark)) drawn.set(mark, before.get(mark) ?? some[i].page.screenshot({ type: "png" }))
    })
    for (const mark of marks) if (!film.stdin.write(await drawn.get(mark))) await once(film.stdin, "drain")
    before = drawn
  }
  film.stdin.end()
  await once(film, "close")
}

/** For the README, which cannot play a film by itself. First its colours, then the pictures, so that it needs little memory. */
function makeGif() {
  const colours = join(tmpdir(), "nightbook-stage", `${name}.png`)
  const film = ["-y", "-v", "error", "-i", out("mp4")]
  // As smooth and with as many colours as fit into a file that a page shows at once.
  for (const [rate, count, grain] of [[20, 160, 4], [15, 160, 4], [12, 160, 4], [10, 160, 4], [8, 128, 5]]) {
    const small = `fps=${rate},scale=900:562:flags=lanczos+accurate_rnd+full_chroma_int`
    const use = `paletteuse=dither=bayer:bayer_scale=${grain}:diff_mode=rectangle`
    const best = `palettegen=max_colors=${count}:stats_mode=diff`
    execFileSync(ffmpeg, [...film, "-vf", `${small},${best}`, "-frames:v", "1", colours])
    execFileSync(ffmpeg, [...film, "-i", colours, "-filter_complex", `[0]${small}[a];[a][1]${use}`, out("gif")])
    if (statSync(out("gif")).size < 3_900_000) return
  }
  throw new Error("The GIF is larger than 3.9 MB")
}

// The window changes, so it is filmed again. What agents say costs something and stays as it was.
if (["the-window", "two-computers"].includes(name) && !flags.length)
  execFileSync("node", [join(here, "act.mjs"), name], { stdio: "inherit" })
// A take needs the screen of this computer for itself, so it is only recorded again when somebody asks for that.
if (TAKES.includes(name) && !existsSync(join(PICTURES, name, "0.png")))
  throw new Error(`There is no take of this film. Record it: node films/act.mjs ${name}`)
if (flags.includes("--gif")) {
  makeGif()
  process.exit()
}
const stage = await serve()
const browser = await chromium.launch()
try {
  const { page, film } = await open(browser, stage.address)
  if (flags.includes("--stills")) {
    const folder = join("/tmp/harbor-stills", name)
    mkdirSync(folder, { recursive: true })
    for (const [i, now] of film.moments.entries()) {
      const file = join(folder, `${i + 1}.png`)
      writeFileSync(file, await shot(page, now))
      execFileSync(ffmpeg, ["-y", "-v", "error", "-i", file, "-vf", "scale=700:-1", join(folder, `${i + 1}-small.png`)])
    }
    console.log(`${film.moments.length} frames in ${folder}. The film takes ${(film.length / 1000).toFixed(1)} s.`)
  } else {
    if (name === LONG) await page.addStyleTag({ content: PLAY })
    writeFileSync(out("jpg"), await shot(page, film.poster, { type: "jpeg", quality: 92 }))
    await draw(browser, stage.address, film.length)
    if (name !== LONG) makeGif()
    for (const kind of name === LONG ? ["mp4", "jpg"] : ["mp4", "jpg", "gif"])
      console.log(`${out(kind)}  ${(statSync(out(kind)).size / 1e6).toFixed(2)} MB`)
  }
} finally {
  await browser.close()
  await stage.stop()
}

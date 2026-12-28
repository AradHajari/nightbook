// Takes of the small window on a real screen: Claude Code works in the terminal of VS Code, and Nightbook shows what it
// does. Only these two are in the picture. It begins when nobody used the computer for 15 minutes, and at the first key
// or movement everything it opened is closed.

import { execFileSync, spawn, spawnSync } from "node:child_process"
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
import { join, resolve } from "node:path"
import { createInterface } from "node:readline"
import { setTimeout as sleep } from "node:timers/promises"
import ffmpeg from "ffmpeg-static"
import { FRAMES } from "./window.mjs"
import {
  ask,
  BRIEF,
  claude,
  claudeEnv,
  claudeTools,
  closeWorld,
  makeWorld,
  nightbook,
  onlyTheShop,
  welcome,
  which,
} from "./world.mjs"

const root = resolve(import.meta.dirname, "..")
const tools = join(import.meta.dirname, "screen")
/** A copy of the program whose small window takes the pointer from the film. The pointer of the computer stays still. */
const SOURCE = "/tmp/harbor-src"
const TARGET = "/tmp/harbor-target"
const BUILD = join(TARGET, "release/nightbook")
const SCREEN = join(TARGET, "screen")

/** Where the window of VS Code is on the screen, in points. */
const WINDOW = { x: 364, y: 180, width: 1000, height: 680 }
/** Where the pointer rests at first: beside the place of the small window. */
const START = [560, 300]
const QUIET = Number(process.env.QUIET ?? 900)

const FILES = {
  "CLAUDE.md": BRIEF,
  "README.md": "# Harbor Coffee\n\nOur online store.\n",
  "package.json": '{ "name": "online-store" }\n',
  "src/beans.ts": "export type Bean = { name: string; price: number }\n",
  "src/orders.ts": "export {}\n",
  "src/cart.ts": `import type { Bean } from "./beans"

type Line = { bean: Bean; bags: number }

/** What is in the cart of one customer. */
export class Cart {
  private lines: Line[] = []

  add(bean: Bean, bags = 1) {
    const line = this.lines.find((line) => line.bean === bean)
    if (line) line.bags += bags
    else this.lines.push({ bean, bags })
  }

  get total() {
    return this.lines.reduce((sum, { bean, bags }) => sum + bean.price * bags, 0)
  }
}
`,
}

const SETTINGS = {
  "chat.disableAIFeatures": true,
  "editor.fontSize": 13,
  "editor.minimap.enabled": false,
  "extensions.autoCheckUpdates": false,
  "files.exclude": { "**/.vscode": true, "**/.git": true },
  "git.enabled": false,
  "js/ts.validate.enabled": false,
  "security.workspace.trust.enabled": false,
  "task.allowAutomaticTasks": "on",
  "telemetry.telemetryLevel": "off",
  "terminal.integrated.fontSize": 13,
  "terminal.integrated.initialHint": false,
  "terminal.integrated.tabs.enabled": false,
  "typescript.validate.enable": false,
  "update.mode": "none",
  "window.commandCenter": false,
  "window.restoreWindows": "none",
  "window.title": "online-store",
  "workbench.colorTheme": "Default Dark Modern",
  "workbench.enableExperiments": false,
  "workbench.layoutControl.enabled": false,
  "workbench.secondarySideBar.defaultVisibility": "hidden",
  "workbench.startupEditor": "none",
  "workbench.tips.enabled": false,
}

const plays = {
  "approves-itself": async ({ say, saved, accepted, gone, wait }) => {
    await say("We never release on a Friday. Remember that.")
    await saved()
    await accepted()
    await gone()
    await wait(600)
  },
  undo: async ({ say, saved, accepted, card, move, click, mark, wait }) => {
    await say("Gift cards never expire. Remember that.")
    await saved()
    await accepted()
    await wait(500)
    const { x, y, height } = card()
    await move(x + 52, y + height - 36)
    await wait(250)
    mark("undone")
    await click()
    await wait(3200)
  },
  finds: async ({ say, found, card, move, mark, wait }) => {
    await say("From how many dollars is shipping free?")
    await found()
    await wait(1600)
    const { x, y } = card()
    mark("pointed")
    await move(x + 225, y + 76)
    await wait(2600)
  },
}

/** What other sessions were told before `finds` begins. */
const told = [
  "Shipping is free from 40 dollars. Remember that.",
  "We ship on Tuesdays and Thursdays. Remember that.",
  "Shipping abroad costs 9 dollars. Remember that.",
  "Gift boxes ship free. Remember that.",
]

export const TAKES = Object.keys(plays)

const write = (file, data) => {
  mkdirSync(join(file, ".."), { recursive: true })
  writeFileSync(file, typeof data === "string" ? data : JSON.stringify(data))
}

export function buildTools() {
  const patch = readFileSync(join(tools, "pointer.patch"), "utf8")
  const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8" })
  const stamp = join(TARGET, "built.txt")
  const now = git("rev-parse", "HEAD:src", "HEAD:web/src") + patch
  if (!existsSync(stamp) || readFileSync(stamp, "utf8") !== now) {
    const copy = `git ls-files -z | rsync -a --from0 --files-from=- . ${SOURCE}/ && rsync -a --delete web/dist/ ${SOURCE}/web/dist/`
    mkdirSync(SOURCE, { recursive: true })
    execFileSync("sh", ["-c", copy], { cwd: root })
    execFileSync("patch", ["-p1", "-s"], { cwd: SOURCE, input: patch })
    const args = ["build", "--release", "--features", "objc2-app-kit/NSGraphicsContext"]
    execFileSync("cargo", args, {
      cwd: SOURCE,
      env: { ...process.env, CARGO_TARGET_DIR: TARGET },
      stdio: "inherit",
    })
    writeFileSync(stamp, now)
  }
  execFileSync("swiftc", ["-O", "-suppress-warnings", join(tools, "screen.swift"), "-o", SCREEN])
}

const processOf = (words) => Number(spawnSync("pgrep", ["-f", words], { encoding: "utf8" }).stdout.split("\n")[0])

async function until(what, isSo, seconds = 60) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(40)) {
    const found = await isSo()
    if (found) return found
  }
  throw new Error(`Waited too long until ${what}`)
}

/** Ends when nobody used the computer for a while. From then on the first key or movement ends it all. */
async function whenNobodyIsThere(close) {
  const watch = spawn(SCREEN, ["watch", QUIET], { stdio: ["ignore", "pipe", "inherit"] })
  let isOver = false
  await new Promise((quiet) => {
    createInterface({ input: watch.stdout }).on("line", (line) => line === "quiet" && quiet())
    watch.on("exit", () => {
      if (isOver) return
      close()
      console.error("Somebody is there. Everything is closed.")
      process.exit(3)
    })
  })
  return () => {
    isOver = true
    watch.kill()
  }
}

/** Plays a take and films it. Gives what the stage needs: the pointer in each picture, and when things happened. */
export async function recordTake(name) {
  buildTools()
  const world = makeWorld(name, undefined, BUILD)
  const editor = join(world.home, "vscode")
  const line = join(world.home, "terminal")
  for (const [file, text] of Object.entries(FILES)) write(join(world.work, file), text)
  spawnSync("git", ["init", "-q"], { cwd: world.work })
  const pointerFile = join(world.home, "pointer")
  world.env = { NIGHTBOOK_FILM: pointerFile }
  nightbook(world, "status")
  await welcome(world, [world.work])

  const close = () => {
    const ours = [`--user-data-dir[ =]${editor}`, `${SCREEN} record`, `${BUILD} float`, `relay.py ${line}`]
    spawnSync("pkill", ["-9", "-f", "--", [...ours, `${world.home}/servers.json`].join("|")])
    closeWorld(world)
  }
  let stopWatching = () => {}
  try {
    if (name === "finds") {
      await Promise.all(told.map((words) => claude(world, world.work, words)))
      const { notes } = await ask(world, "/api/map")
      if (notes.length < told.length) throw new Error("A session did not save what it was told")
      await ask(world, "/api/marks", { marks: notes.map(({ id }) => ({ id, field: "confirmed", on: true })) })
      // What was just done would be shown too.
      await sleep(16_000)
    }
    write(join(world.work, ".vscode/tasks.json"), {
      version: "2.0.0",
      tasks: [
        {
          label: "claude",
          type: "process",
          command: "/usr/bin/python3",
          args: [join(tools, "relay.py"), line],
          presentation: {
            echo: false,
            reveal: "always",
            focus: true,
            panel: "shared",
            showReuseMessage: false,
          },
          runOptions: { runOn: "folderOpen" },
        },
      ],
    })
    write(join(line, "command.json"), {
      folder: world.work,
      command: [which("claude"), "--model", "claude-opus-5-6", ...claudeTools(world)],
      env: claudeEnv(world),
    })
    write(join(editor, "User/settings.json"), SETTINGS)
    write(join(editor, "User/globalStorage/storage.json"), {
      windowsState: { lastActiveWindow: { uiState: { mode: 1, ...WINDOW } }, openedWindows: [] },
    })

    await onlyTheShop(world, [world.work])
    stopWatching = await whenNobodyIsThere(close)
    const flags = ["--user-data-dir", editor, "--extensions-dir", join(editor, "ext"), "--skip-welcome"]
    flags.push("--skip-release-notes", "--disable-workspace-trust", world.work, join(world.work, "src/cart.ts"))
    execFileSync("open", ["-n", "-a", "Visual Studio Code", "--args", ...flags])
    await until("Claude Code is there", () => existsSync(join(line, "ready")))
    const code = processOf(`MacOS/[A-Za-z]+ .*--user-data-dir ${editor}`)
    await sleep(3000)

    // The pointer is always on its way from one place to another, so that it can be drawn for any moment.
    const ways = [{ at: 0, long: 0, from: START, to: START }]
    const presses = []
    const pointerAt = (now) => {
      const { at, long, from, to } = ways.findLast((way) => way.at <= now) ?? ways[0]
      const part = long ? Math.min(1, (now - at) / long) : 1
      const eased = part < 0.5 ? 4 * part ** 3 : 1 - (-2 * part + 2) ** 3 / 2
      return from.map((value, i) => value + (to[i] - value) * eased)
    }
    const tellPointer = setInterval(() => {
      const [x, y] = pointerAt(Date.now())
      writeFileSync(`${pointerFile}.new`, `${WINDOW.x + x} ${WINDOW.y + y} ${presses.length}`)
      renameSync(`${pointerFile}.new`, pointerFile)
    }, 8)

    await ask(world, "/api/settings", { floating: true, floatingInPictures: true, autoApprove: true })
    const file = join(world.home, "take.mov")
    const { x, y, width, height } = WINDOW
    const camera = spawn(SCREEN, ["record", code, BUILD, x, y, width, height, file].map(String))
    camera.stderr.pipe(process.stderr)
    let first = 0
    createInterface({ input: camera.stdout }).on("line", (said) => {
      if (said.startsWith("first ")) first = Number(said.slice(6))
      else console.log(said)
    })
    await until("the camera runs", () => first)

    const marks = {}
    const mark = (what) => (marks[what] = Date.now())
    const activity = async (tool) => (await ask(world, "/api/activity")).activity.find((one) => one.tool === tool)
    let place
    /** The small window, or nothing. Its shadow is a window too. */
    const card = () => {
      const float = processOf(`${BUILD} float`)
      if (!float) return null
      const all = execFileSync(SCREEN, ["windows", String(float)], { encoding: "utf8" }).split("\n")
      const [x, y, width, height] = (all.find((one) => one.split(" ")[2] === "360") ?? "").split(" ").map(Number)
      if (!width) return null
      place = { x: x - WINDOW.x, y: y - WINDOW.y, width, height }
      return place
    }
    const accepted = async () => (await ask(world, "/api/notes")).notes.every((note) => note.accepted)
    const stopCamera = async () => {
      const end = Date.now()
      const isClosed = new Promise((done) => camera.on("close", done))
      camera.stdin.end()
      await isClosed
      clearInterval(tellPointer)
      return end
    }
    await sleep(700)
    const actor = {
      mark,
      card,
      wait: sleep,
      say: async (words) => {
        mark("asked")
        writeFileSync(join(line, "type.new"), `${words}\r`)
        renameSync(join(line, "type.new"), join(line, "type.txt"))
        await until("the Enter key is typed", () => existsSync(join(line, "sent")))
        mark("sent")
      },
      saved: async () => {
        await until("a note is saved", () => activity("remember"))
        await until("the small window shows it", card)
        mark("saved")
      },
      found: async () => {
        await until("something is found", () => activity("recall"))
        await until("the small window shows it", card)
        mark("found")
      },
      accepted: async () => {
        await until("the note approves itself", accepted)
        mark("approved")
      },
      gone: () => until("the small window is gone", () => !card()),
      move: async (x, y) => {
        const now = Date.now()
        ways.push({ at: now, long: 900, from: pointerAt(now), to: [x, y] })
        await sleep(900)
      },
      click: async () => {
        presses.push(Date.now())
        await sleep(120)
      },
    }
    // Also a take that went wrong can be looked at, in take.mov.
    const problem = await plays[name](actor).catch((error) => error)
    const end = await stopCamera()
    if (problem) throw problem
    await onlyTheShop(world, [world.work])
    const { activity: did } = await ask(world, "/api/activity")
    const { notes } = await ask(world, "/api/map")
    stopWatching()

    const folder = join(FRAMES, name)
    rmSync(folder, { recursive: true, force: true })
    mkdirSync(folder, { recursive: true })
    const pictures = ["-vf", "fps=60,setparams=color_primaries=bt709:color_trc=iec61966-2-1", "-start_number", "0"]
    execFileSync(ffmpeg, [
      "-y",
      "-v",
      "error",
      "-i",
      file,
      ...pictures,
      "-compression_level",
      "1",
      join(folder, "%d.png"),
    ])
    const frame = (time) => Math.round(((time - first) * 60) / 1000)
    const isDown = (time) => presses.some((press) => time >= press && time < press + 100)
    const length = Math.min(frame(end), readdirSync(folder).length)
    const pointer = Array.from({ length }, (_, i) => {
      const time = first + (i * 1000) / 60
      return [...pointerAt(time).map((value) => Math.round(value * 100) / 100), Number(isDown(time))]
    })
    const at = Object.fromEntries(Object.entries(marks).map(([what, time]) => [what, frame(time)]))
    const { width: w, height: h } = WINDOW
    return {
      width: w,
      height: h,
      marks: at,
      card: [place.x, place.y, place.width, place.height],
      pointer,
      activity: did,
      notes,
    }
  } finally {
    stopWatching()
    close()
  }
}

import type { Former, Lost, Offer, Sharing, SharingRoute } from "../src/api/types.ts"
import { now } from "./clock.ts"
import { AIR, MINI, PRO } from "./memory.ts"

const MINUTE = 60_000
const DAY = 86_400_000

/** Two computers made themselves the owner, and the new words of this one are not on paper yet. */
export const STOPPED: Partial<Sharing> = {
  on: false,
  owner: true,
  routes: [],
  hasWords: true,
  recoverySaved: false,
  wordsWait: true,
  stopped: "twoOwners",
  problems: [
    "Two computers made different lists of who shares this memory. Sharing stopped. On the computer that you want to keep as the owner, bring the memory back with its recovery words. If this stays here after that, add this computer again with a code.",
  ],
}

/** The folder with the keys came from an old backup. The owner's still has the recovery words. */
export const restored = (owner: boolean): Sharing => ({
  on: false,
  owner,
  computers: [],
  routes: [],
  hasWords: owner,
  recoverySaved: false,
  stopped: "restored",
  problems: [
    "Sharing stopped here, because the folder with its keys does not fit the memory on this computer. Most likely one of them came from an old backup. Everything you had is still here.",
  ],
  known: [],
  former: [],
  removed: [],
  newOwner: null,
  wordsWait: false,
})

const former = (id: string, name: string, more: Partial<Former>): Former => ({
  id,
  name,
  had: false,
  notes: 0,
  sessions: 0,
  erasures: 0,
  files: 0,
  ...more,
})

const way = (kind: SharingRoute["kind"], label: string, more: Partial<SharingRoute>): SharingRoute => ({
  id: `route-${label}`,
  kind,
  label,
  ok: now() - 3 * MINUTE,
  error: null,
  busy: false,
  by: null,
  only: [],
  ...more,
})

/** Everything that can be the matter at once, in the words of the program. */
export const manyTroubles = (): Partial<Sharing> => ({
  on: true,
  owner: true,
  hasWords: true,
  recoverySaved: true,
  computers: [
    { ...PRO, you: true, owner: true, seen: now(), waits: false },
    { ...AIR, you: false, owner: false, seen: now() - 41 * MINUTE, waits: false },
    { ...MINI, you: false, owner: false, seen: now() - 9 * DAY, waits: true },
  ],
  routes: [
    way("git", "GitHub", { busy: true }),
    way("folder", "Syncthing: Shared notes of the harbour office", {
      only: [MINI.name],
      ok: now() - 5 * DAY,
      error: {
        text: "Your files get no further than this folder: No space left on device.",
        help: "Nothing is lost. Sharing goes on by itself when the cloud drive takes files again.",
        needs: null,
      },
    }),
    way("s3", "vixi-memory at storage.example", {
      ok: null,
      error: {
        text: "This computer's clock is wrong.",
        help: "Set the time, then try again.",
        needs: null,
      },
    }),
    way("tailscale", "Tailscale", { ok: null }),
  ],
  problems: [
    "12 files in OneDrive cannot be read yet. What is in them may be missing here.",
    "A newer version of Vixi Memory shares here too. Update Vixi Memory on this computer.",
    "Google Drive loses files. Choose another place.",
    "4 things that MacBook Air wrote are left out here, because they are not valid.",
    "MacBook Air stopped sharing here and may still have what you erased last.",
    "1 text is too long to share, so it is only on this computer.",
    "This computer and Mac mini have no way in common, also not through another computer. Use the same place on both.",
    "Dropbox does not answer, so the others there do not know yet that this computer left. Vixi Memory tries again by itself.",
    "iCloud Drive has not answered since you stopped using it. An old copy of this memory may still be there.",
  ],
  former: [
    former("computer-studio", "Mac Studio", { had: true, notes: 1 }),
    former("computer-old", "ThinkPad", { files: 1 }),
  ],
})

/** Two memories that the same words open, and neither is whole. */
export function twoMemories(): Lost[] {
  const [pro, air, mini] = [PRO, AIR, MINI].map((one) => ({ ...one, you: false, owner: false, waits: false }))
  return [
    {
      vault: "vault",
      computers: [
        { ...pro, owner: true, seen: now() - 3 * DAY },
        { ...air, seen: now() - 4 * DAY },
      ],
      sessions: 500,
      notes: 58,
      missing: [
        "3 files in Google Drive cannot be read yet. What is in them may be missing here.",
        "The git server cannot be reached.",
      ],
    },
    {
      vault: "vault-2",
      computers: [{ ...mini, owner: true, seen: now() - 400 * DAY }],
      sessions: 1,
      notes: 0,
      missing: [],
    },
  ]
}

/** A computer without git, that is not signed in to Tailscale, with three programs that bring folders to others. */
export function fewWays([git, folder, tailscale, bucket]: Offer[]): Offer[] {
  const choice = (label: string, value: string) => ({ label, value: `/home/mara/${value}` })
  const choices = [
    choice("Google Drive", "Google Drive"),
    choice("OneDrive", "OneDrive"),
    choice("Syncthing: Shared notes of the harbour office", "Shared notes of the harbour office"),
  ]
  return [
    { ...git, ready: false, detail: "Git is not installed.", help: "Get it from git-scm.com." },
    { ...folder, detail: choices.map(({ label }) => label).join(", "), choices },
    {
      ...tailscale,
      ready: false,
      choices: [],
      detail: "Tailscale is not connected.",
      help: "Open Tailscale and sign in.",
    },
    bucket,
  ]
}

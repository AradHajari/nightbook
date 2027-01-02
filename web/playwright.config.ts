import { defineConfig } from "@playwright/test"

// Another PORT for each checkout, so that two at once do not test each other.
const address = `http://127.0.0.1:${process.env.PORT ?? 4199}`

// The flows run against the build, with its strict policy, and a made-up program behind it.
export default defineConfig({
  testDir: "test/flows",
  fullyParallel: true,
  timeout: 15_000,
  forbidOnly: !!process.env.CI,
  reporter: "list",
  use: { baseURL: address, viewport: { width: 1440, height: 900 }, colorScheme: "dark" },
  projects: [
    { name: "screens", testIgnore: "speed.test.ts" },
    // Copying, giving up on a request: here Safari is not like the others.
    { name: "safari", testMatch: "states.test.ts", use: { browserName: "webkit" } },
    // Alone and last, so that nothing else takes the computer's time while it measures.
    { name: "speed", testMatch: "speed.test.ts", dependencies: ["screens"], workers: 1 },
  ],
  webServer: {
    command: "npm run build && npm run demo -- --host 127.0.0.1 --strictPort",
    url: address,
    reuseExistingServer: !process.env.CI,
    env: { VIXI_MEMORY_CLOCK: "2026-06-17T15:00" },
  },
})

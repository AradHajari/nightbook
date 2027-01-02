import react from "@vitejs/plugin-react"
import type { Plugin } from "vite"
import { defineConfig } from "vitest/config"
import { oneFile } from "./embedded.ts"
import { madeUpProgram } from "./mock/plugin.ts"

const STRICT = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self'",
  "font-src 'self'",
  "img-src 'self'",
  "connect-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
].join("; ")

/** Only in the build: the development server needs scripts inside the page. */
function strictPolicy(): Plugin {
  return {
    name: "strict-policy",
    apply: "build",
    transformIndexHtml: () => [
      {
        tag: "meta",
        attrs: { "http-equiv": "Content-Security-Policy", content: STRICT },
        injectTo: "head-prepend",
      },
    ],
  }
}

/** `--mode float` adds the page of the floating window to the build. It shares nothing, so that it starts quickly. */
export default defineConfig(({ mode }) => ({
  plugins: [react(), strictPolicy(), mode !== "float" && oneFile(), madeUpProgram()],
  // The made-up program itself says who may ask.
  server: { port: Number(process.env.PORT ?? 4199) + 1000, cors: false },
  preview: { port: Number(process.env.PORT ?? 4199), cors: false },
  // Files stay files: the policy allows nothing inside the page itself.
  build: {
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    ...(mode === "float"
      ? { emptyOutDir: false, rolldownOptions: { input: "float.html" } }
      : { license: { fileName: "licenses.md" } }),
  },
  test: { include: ["test/unit/**/*.test.ts"] },
}))

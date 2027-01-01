import type { Plugin } from "vite"

const POLICY = [
  "default-src 'none'",
  "script-src 'unsafe-inline'",
  "style-src 'unsafe-inline'",
  "font-src data:",
  "img-src data: blob:",
  "connect-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
].join("; ")

/**
 * Writes the same window once more as one file, `embedded.html`, for apps that show it in a frame without a network.
 * Of the typefaces only the Latin letters come along. Others are drawn with the system's.
 */
export function oneFile(): Plugin {
  return {
    name: "one-file",
    apply: "build",
    generateBundle: {
      order: "post",
      handler(_, bundle) {
        const files = Object.values(bundle)
        const script = files.find((file) => file.type === "chunk" && file.isEntry)
        const style = files.find((file) => file.type === "asset" && file.fileName.endsWith(".css"))
        if (script?.type !== "chunk" || style?.type !== "asset")
          return this.error("Nothing to put into one file")

        const letters = (face: string) => {
          const file = files.find((one) => face.includes(one.fileName))
          if (file?.type !== "asset" || !file.fileName.includes("-latin-wght-normal")) return ""
          const data = Buffer.from(file.source).toString("base64")
          return face.replace(/url\([^)]*\)/, `url(data:font/woff2;base64,${data})`)
        }
        const css = String(style.source).replace(/@font-face\s*\{[^}]*\}/g, letters)
        // Inside a page these two would end the script, or hide the rest of it.
        const code = script.code.replaceAll("</script", "<\\/script").replaceAll("<!--", "<\\!--")
        this.emitFile({ type: "asset", fileName: "embedded.html", source: page(css, code) })
      },
    },
  }
}

const page = (css: string, code: string) => `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta http-equiv="Content-Security-Policy" content="${POLICY}" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <meta name="color-scheme" content="dark light" />
    <title>Vixi Memory</title>
    <style>${css}</style>
  </head>
  <body>
    <div id="root"></div>
    <script type="module">${code}</script>
  </body>
</html>
`

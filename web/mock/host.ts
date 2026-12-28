import { readFileSync } from "node:fs"
import type { IncomingMessage, ServerResponse } from "node:http"

const POLICY =
  "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; connect-src 'none'"

/** A made-up chat at /host that shows the built `embedded.html` as other apps do. host.html says what it can be asked for. */
export function showInChat(request: IncomingMessage, response: ServerResponse, next: () => void) {
  const { pathname, searchParams } = new URL(request.url ?? "/", "http://localhost")
  if (pathname === "/host") {
    response.writeHead(200, { "Content-Type": "text/html", "Cache-Control": "no-store" })
    response.end(readFileSync("mock/host.html"))
  } else if (pathname === "/host/window") {
    response.writeHead(200, {
      "Content-Type": "text/html",
      "Cache-Control": "no-store",
      "Content-Security-Policy": POLICY,
    })
    const page = readFileSync("dist/embedded.html", "utf8")
    // The program marks the page of a card in the same way.
    response.end(searchParams.has("call") ? page.replace("<html", "<html data-call") : page)
  } else next()
}

import { readFileSync } from "node:fs"
import type { IncomingMessage, ServerResponse } from "node:http"

const POLICY =
  "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; connect-src "

/** A made-up chat at /host that shows the built `embedded.html` as other apps do. host.html says what it can be asked for. */
export function showInChat(request: IncomingMessage, response: ServerResponse, next: () => void) {
  const { pathname, searchParams } = new URL(request.url ?? "/", "http://localhost")
  if (pathname === "/host") {
    response.writeHead(200, { "Content-Type": "text/html", "Cache-Control": "no-store" })
    response.end(readFileSync("mock/host.html"))
  } else if (pathname === "/host/window") {
    const isCall = searchParams.has("call")
    const program = `http://${request.headers.host}`
    response.writeHead(200, {
      "Content-Type": "text/html",
      "Cache-Control": "no-store",
      "Content-Security-Policy": POLICY + (isCall ? program : "'none'"),
    })
    const page = readFileSync("dist/embedded.html", "utf8")
    // The program marks the page of a card in the same way, and lets it ask at its address.
    const own = "connect-src 'self'"
    response.end(
      isCall ? page.replace("<html", "<html data-call").replace(own, `connect-src ${program}`) : page,
    )
  } else next()
}

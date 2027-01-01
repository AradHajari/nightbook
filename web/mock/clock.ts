import type { IncomingMessage, ServerResponse } from "node:http"

/** The tests begin at the same moment each time, so that nothing looks different in the morning and at night. */
const start = process.env.VIXI_MEMORY_CLOCK
const ahead = start ? Date.parse(start) - Date.now() : 0

export const now = () => Date.now() + ahead

/** A test sets the clock of its page by this. */
export function tellClock(request: IncomingMessage, response: ServerResponse, next: () => void) {
  if (request.url !== "/clock") return next()
  response.end(String(ahead))
}

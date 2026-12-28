import { Component, type ReactNode } from "react"
import { go } from "../route"
import { Stage } from "./stage"

/** The last resort: a mistake in this window shows a sentence, not an empty page. */
export class Broken extends Component<{ again: () => void; children: ReactNode }, { broken: boolean }> {
  state = { broken: false }

  static getDerivedStateFromError() {
    return { broken: true }
  }

  render() {
    if (!this.state.broken) return this.props.children
    const startOver = () => {
      go({ page: "home" })
      this.props.again()
    }
    return (
      <Stage
        title="This window made a mistake"
        lead="Your memory is safe. Starting over helps most of the time."
      >
        <div className="actions">
          <button className="button strong big" onClick={startOver}>
            Start over
          </button>
        </div>
      </Stage>
    )
  }
}

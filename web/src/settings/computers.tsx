import { useState } from "react"
import { api } from "../api/client"
import type { Computer, Sharing, SharingRoute } from "../api/types"
import { Icon } from "../parts/icon"
import { Failed, Said } from "../parts/parts"
import { go } from "../route"
import { ago, silence } from "../words"
import { RemoveComputer, StopRoute } from "./leaving"
import { Questions } from "./questions"
import { Section } from "./settings"
import { useAct } from "./use-act"

export function Computers({ sharing }: { sharing: Sharing }) {
  const { act, problem } = useAct()
  const adding = useAct()
  const [leaving, setLeaving] = useState<Computer | null>(null)
  const [stopping, setStopping] = useState<SharingRoute | null>(null)
  const owner = sharing.computers.find((computer) => computer.owner)
  const mayAdd = sharing.on ? sharing.owner : sharing.stopped !== "restored" || sharing.owner
  // What is the matter says so above, and nobody has lost a computer then.
  const lacksWords = sharing.on && sharing.owner && !sharing.hasWords
  const lost = sharing.on ? (owner?.name ?? "that computer") : "my other computers"
  // The ways back after sharing stopped. The one that most need is the first.
  const code = { text: "I have a code", take: () => go({ page: "join" }) }
  const words = { text: "I have my recovery words", take: () => go({ page: "lost" }) }
  const anew = { text: "Start anew", take: () => go({ page: "add" }) }
  const back = () => {
    if (!mayAdd) return [code, words]
    if (sharing.owner && sharing.stopped === "declined") return [anew, code, words]
    const isOwn = sharing.owner && (sharing.stopped === "restored" || sharing.stopped === "twoOwners")
    return isOwn ? [words, anew, code] : [code, words, anew]
  }
  // Those that nobody tries any more are of no interest.
  const routes = sharing.routes.filter((route) => sharing.on || route.error)

  // With a way already in place, the code is the first thing to see.
  const add = async () => {
    if (!sharing.on || (await adding.act(api.invite))) go({ page: "add" })
  }

  return (
    <>
      <Section
        id="computers"
        title="Computers"
        lead={sharing.on ? undefined : "The same memory on all of them, encrypted on the way."}
      >
        <Questions sharing={sharing} />
        {sharing.on && (
          <ul className="lines">
            {sharing.computers.map((computer) => (
              <li className="line" key={computer.id}>
                <Icon name="computer" />
                <span className="line-text">
                  {computer.name}
                  <small>
                    {computer.you
                      ? "This computer"
                      : computer.waits
                        ? "Waits for your yes there"
                        : silence(computer.seen)}
                  </small>
                </span>
                {sharing.owner && !computer.you && (
                  <button
                    className="link"
                    aria-label={`Remove ${computer.name}`}
                    onClick={() => setLeaving(computer)}
                  >
                    Remove
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
        {sharing.on && !mayAdd && !sharing.newOwner && (
          <p className="quiet">You add computers on {owner?.name ?? "the first one"}.</p>
        )}
        {sharing.stopped && mayAdd && (
          <p className="quiet">
            Starting anew makes a new shared memory from what is here. Your other computers need a new code
            then.
          </p>
        )}
        <div className="actions">
          {mayAdd && !sharing.stopped && (
            <button className="button strong" disabled={adding.busy} onClick={add}>
              Add a computer
            </button>
          )}
          {(sharing.stopped ? back() : [code]).map(({ text, take }, n) => (
            <button key={text} className={sharing.stopped && !n ? "button strong" : "button"} onClick={take}>
              {text}
            </button>
          ))}
        </div>
        {adding.problem && <Failed problem={adding.problem} />}
        {!sharing.stopped && (!mayAdd || !sharing.on || lacksWords) && (
          <button className="link below" onClick={() => go({ page: "lost" })}>
            {lacksWords ? "Bring the memory back" : `I lost ${lost}`}
          </button>
        )}
        {sharing.hasWords && sharing.recoverySaved && (
          <button className="link below" onClick={() => go({ page: "recovery" })}>
            Show the recovery words
          </button>
        )}
      </Section>

      {(sharing.on || routes.length > 0) && (
        <Section
          id="ways"
          title="How they reach each other"
          action={
            <button className="link" onClick={() => act(api.shareNow)}>
              Share now
            </button>
          }
        >
          <ul className="lines">
            {routes.map((route) => (
              <li className="line" key={route.id}>
                <Icon name={route.kind} />
                <span className="line-text">
                  {route.label}
                  <small>
                    {route.busy ? "Sharing" : route.ok ? `Worked ${ago(route.ok)}` : "Not used yet"}
                    {route.by && `, added by ${route.by}`}
                  </small>
                </span>
                <button
                  className="link"
                  aria-label={`Stop using ${route.label}`}
                  onClick={() => setStopping(route)}
                >
                  Stop
                </button>
                {route.error && (
                  <div className="attention">
                    <p>
                      <Said>{route.error.text}</Said>
                    </p>
                    {route.error.help && (
                      <p className="quiet">
                        <Said>{route.error.help}</Said>
                      </p>
                    )}
                  </div>
                )}
              </li>
            ))}
            {sharing.known.map(({ kind, label, computer }) => (
              <li className="line" key={`${kind} ${label}`}>
                <Icon name={kind} />
                <span className="line-text">
                  {label}
                  <small>{computer} uses it. Here it needs a key.</small>
                </span>
                <button
                  className="link"
                  aria-label={`Add ${label}`}
                  onClick={() => go({ page: "way", known: label })}
                >
                  Add
                </button>
              </li>
            ))}
          </ul>
          {sharing.on && (
            <button className="link add-way" onClick={() => go({ page: "way", known: null })}>
              Add another way
            </button>
          )}
        </Section>
      )}
      {problem && <Failed problem={problem} />}
      {leaving && <RemoveComputer computer={leaving} sharing={sharing} onClose={() => setLeaving(null)} />}
      {stopping && (
        <StopRoute route={stopping} isLast={sharing.routes.length === 1} onClose={() => setStopping(null)} />
      )}
    </>
  )
}

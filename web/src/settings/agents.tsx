import { useState } from "react"
import { changedHere } from "../api/changes"
import { api, asProblem, type Problem } from "../api/client"
import type { Agent } from "../api/types"
import { Failed, Switch } from "../parts/parts"
import { join } from "../words"

/** `canStop`: the chats of an agent that is not connected can be left alone. */
export function Agents({ agents, canStop = false }: { agents: Agent[]; canStop?: boolean }) {
  // One that is gone, or only on another computer, may still have chats here.
  const isKnown = (agent: Agent) => agent.installed || agent.sessions > 0
  const here = agents.filter(isKnown).sort((a, b) => b.sessions - a.sessions)
  const missing = agents
    .filter((agent) => !isKnown(agent))
    .map(({ id, name }) => (id === "codex" ? `${name} (also in the ChatGPT desktop app)` : name))
  return (
    <>
      <ul className="lines">
        {here.map((agent) => (
          <AgentLine key={agent.id} agent={agent} canStop={canStop} />
        ))}
      </ul>
      {!here.length && (
        <p className="quiet">
          {`Vixi Memory found none of the AI apps it works with on this computer: ${missing.join(", ")}, and T3 Code through the apps it runs. Another app that can start an MCP server can use it too, with this command: `}
          <code>vixi-memory mcp</code>
        </p>
      )}
      {here.length > 0 && missing.length > 0 && (
        <p className="quiet missing">Not on this computer: {join(missing)}.</p>
      )}
    </>
  )
}

function AgentLine({ agent, canStop }: { agent: Agent; canStop: boolean }) {
  // The switch follows the hand at once, and the program when it has answered.
  const [wanted, setWanted] = useState<boolean | null>(null)
  const [problem, setProblem] = useState<Problem | null>(null)

  const change = async (made: Promise<unknown>) => {
    setProblem(null)
    try {
      await made
      changedHere("agents")
    } catch (cause) {
      setWanted(null)
      setProblem(asProblem(cause))
    }
  }
  const connect = (on: boolean) => {
    setWanted(on)
    void change(api.connect(agent.id, on))
  }
  const isOn = wanted ?? agent.connected
  // One whose chats cannot be read says so, but not in the first steps, where nobody has heard of past chats yet.
  const note = canStop || agent.read !== null ? agent.note : null
  const mayStop = canStop && agent.installed && agent.read && !isOn
  return (
    <li className="line">
      <span className="line-text">
        {agent.name}
        {agent.installed ? note && <small>{note}</small> : <small>Not on this computer</small>}
        {(mayStop || agent.read === false) && (
          <small>
            {agent.read ? "Its chats are read. " : "Its chats are not read. "}
            <button className="link" onClick={() => change(api.readAgent(agent.id, !agent.read))}>
              {agent.read ? "Leave them out" : "Read them"}
            </button>
          </small>
        )}
      </span>
      {agent.installed && <Switch label={`Connect ${agent.name}`} on={isOn} onChange={connect} />}
      {problem && <Failed problem={problem} />}
    </li>
  )
}

import { useState } from "react"
import { changedHere } from "../api/changes"
import { api, asProblem, type Problem } from "../api/client"
import type { Agent } from "../api/types"
import { useNightbook } from "../nightbook"
import { Failed, Switch } from "../parts/parts"
import { count, join } from "../words"

/** `canStop`: the conversations of an agent that is not connected can be left alone. */
export function Agents({ agents, canStop = false }: { agents: Agent[]; canStop?: boolean }) {
  // One that is gone, or only on another computer, may still have conversations here.
  const isKnown = (agent: Agent) => agent.installed || agent.sessions > 0
  const here = agents.filter(isKnown).sort((a, b) => b.sessions - a.sessions)
  const missing = agents.filter((agent) => !isKnown(agent)).map((agent) => agent.name)
  return (
    <>
      <ul className="lines">
        {here.map((agent) => (
          <AgentLine key={agent.id} agent={agent} canStop={canStop} />
        ))}
      </ul>
      {!here.length && <p className="quiet">No coding agent was found on this computer.</p>}
      {here.length > 0 && missing.length > 0 && (
        <p className="quiet missing">Not on this computer: {join(missing)}.</p>
      )}
    </>
  )
}

function AgentLine({ agent, canStop }: { agent: Agent; canStop: boolean }) {
  const { state } = useNightbook()
  const isReading = state.value?.indexing.reading ?? false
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
  const mayStop = canStop && agent.installed && agent.read && !isOn
  return (
    <li className="line">
      <span className="line-text">
        {agent.name}
        {(agent.sessions > 0 || !(agent.note || isReading)) && (
          <small>{count(agent.sessions, "conversation") + (isReading ? " so far" : "")}</small>
        )}
        {agent.installed ? agent.note && <small>{agent.note}</small> : <small>Not on this computer</small>}
        {(mayStop || agent.read === false) && (
          <small>
            {agent.read ? "New ones are read too. " : "New ones are not read. "}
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

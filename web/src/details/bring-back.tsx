import { useNightbook } from "../nightbook"
import { MemoryButtons } from "../parts/memory-buttons"
import { NO_PROJECT } from "../words"

type Props = { id: string; project: string | null; onErase: () => void }

/** For something that was forgotten. What went with its project comes back only with it. */
export function BringBack({ id, project, onErase }: Props) {
  const { memory, names, actions } = useNightbook()
  const away = memory.value?.projects.find((one) => one.name === project && one.hidden)
  const name = names.project(project)
  const whole =
    project === NO_PROJECT
      ? "all other chats, and this with them"
      : `the whole project ${name}, and this with it`
  return (
    <>
      <p className="forgotten-why">You forgot {away ? whole : "this"}.</p>
      <MemoryButtons>
        <button className="button strong" onClick={() => actions.bringBack(away?.id ?? id)}>
          {away ? `Bring back ${name}` : "Bring back"}
        </button>
        <button className="button" onClick={onErase}>
          Erase for good
        </button>
      </MemoryButtons>
    </>
  )
}

import { Branches } from "../branch/branch"
import { branchesOf } from "../branch/branch-of"
import type { Plan } from "../api/types"
import { becameOf, headOf, leafOfOne, ONE, oneOf, rowsOfPlan, sumOf } from "./plain"
import { Rows } from "./rows"

/** So many changes are all on a card, and of more only the first ones. */
const MOST = 5
const FEW = 3

type Props = { plan: Plan; agent: string; head: "h1" | "h2"; arrives?: boolean }

/** What an agent changed with one call: the one memory at its place on the map, or a row for each. */
export function Changed({ plan, agent, head: Head, arrives }: Props) {
  const isUndone = plan.state === "undone"
  const one = oneOf(plan)
  const rows = rowsOfPlan(plan)
  const isAll = rows.length <= MOST
  // Nothing that comes with every answer from now on is only counted.
  const first = isAll ? rows : rows.slice(0, Math.max(FEW, rows.filter(({ isOpen }) => isOpen).length))
  const others = sumOf(rows) - sumOf(first)
  return (
    <div data-undone={isUndone || undefined}>
      <header aria-live="polite">
        <Head>{isUndone ? "Undone" : headOf(plan, agent)}</Head>
      </header>
      {one ? (
        <Branches of={branchesOf([leafOfOne(one)])} open={new Set([ONE])} arrives={arrives} />
      ) : (
        <>
          {!isAll && becameOf(plan) && <p className="became">{becameOf(plan)}</p>}
          <Rows of={first} isStill />
          {others > 0 && <p className="rows-more">and {others.toLocaleString("en")} more</p>}
        </>
      )}
    </div>
  )
}

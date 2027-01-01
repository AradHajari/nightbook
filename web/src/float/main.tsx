import { createRoot } from "react-dom/client"
import { enter } from "../api/direct"
import { applyTheme } from "../theme"
import "@fontsource-variable/inter/wght.css"
import "@fontsource-variable/inter-tight/wght.css"
import "../styles/base.css"
import "../styles/branch.css"
import "../styles/change.css"
import "../styles/float.css"
import { Float } from "./card"

applyTheme()
if (await enter()) createRoot(document.getElementById("root")!).render(<Float />)

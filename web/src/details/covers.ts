/** Whether the open panel lies over the list. The width decides that, in the styles. */
export function coversList() {
  const panel = document.querySelector(".details")
  return panel !== null && getComputedStyle(panel).getPropertyValue("--covers-list").trim() === "1"
}

// Before anything is drawn, or a reload would show the other colours for a moment. src/theme.ts does the rest.
try {
  const look = sessionStorage.getItem("vixi-memory.look")
  if (look === "dark" || look === "light") document.documentElement.dataset.theme = look
} catch {
  // Inside another app the browser gives no storage, and that app says which colours it has.
}

/**
 * Marks the page with the kind of the last input (`data-input="pointer" | "keyboard"` on
 * <html>). A focus ring should only show for keyboard focus, but browsers also match
 * `:focus-visible` when a script moves focus during a click (Radix tabs do). The `kbd:`
 * variant and the global focus rule in `index.css` read this attribute.
 */
export function trackInputModality() {
  const root = document.documentElement
  const set = (value: "pointer" | "keyboard") => () => {
    if (root.dataset.input !== value) root.dataset.input = value
  }
  document.addEventListener("pointerdown", set("pointer"), true)
  document.addEventListener("keydown", set("keyboard"), true)
}

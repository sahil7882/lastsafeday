// Changes between light and dark without loading the page again. Without this
// file, the button loads it.
//
// Light comes out of the button like a sunrise, and goes back into it like a
// sunset. The edge is soft, see "sunrise" and "sunset" in the style.
const root = document.documentElement;

function choose(theme) {
  root.dataset.theme = theme;
  document.cookie = `lastsafeday-theme=${theme}; Path=/; Max-Age=31536000; SameSite=Strict`;
  // The button that was pressed is gone now, so the other one gets the focus.
  document.querySelector(`.theme [value="${theme === "dark" ? "light" : "dark"}"]`).focus();
}

document.querySelector(".theme").addEventListener("submit", async (e) => {
  e.preventDefault();
  const theme = e.submitter.value;
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (!document.startViewTransition || calm) return choose(theme);

  const button = e.submitter.getBoundingClientRect();
  const x = button.x + button.width / 2;
  const y = button.y + button.height / 2;
  // Large enough for the full light to reach the farthest corner.
  const far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y)) * 1.7;
  const name = theme === "light" ? "sunrise" : "sunset";
  root.classList.remove("sunrise", "sunset");
  root.classList.add(name);
  const change = document.startViewTransition(() => choose(theme));
  // The page can't be used meanwhile, so a slow computer goes to the end.
  const limit = setTimeout(() => change.skipTransition(), 1800);
  try {
    await change.ready;
    const small = { maskSize: "0px 0px", maskPosition: `${x}px ${y}px` };
    const large = { maskSize: `${far * 2}px ${far * 2}px`, maskPosition: `${x - far}px ${y - far}px` };
    root.animate(theme === "light" ? [small, large] : [large, small], {
      duration: 1000,
      easing: "cubic-bezier(0.45, 0, 0.25, 1)",
      // The style has the last frame. Keeping it here would never end the change.
      fill: "backwards",
      pseudoElement: `::view-transition-${theme === "light" ? "new" : "old"}(root)`,
    });
    await change.finished;
  } catch {
    // Pressed again before it ended. The next change goes on from here.
  }
  clearTimeout(limit);
  if (root.dataset.theme === theme) root.classList.remove(name);
});

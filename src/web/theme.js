// Changes between light and dark without loading the page again. Without this
// file, the button loads it.
document.querySelector(".theme").addEventListener("submit", (e) => {
  e.preventDefault();
  const theme = e.submitter.value;
  document.documentElement.dataset.theme = theme;
  document.cookie = `lastsafeday-theme=${theme}; Path=/; Max-Age=31536000; SameSite=Strict`;
  // The button that was pressed is gone now, so the other one gets the focus.
  document.querySelector(`.theme [value="${theme === "dark" ? "light" : "dark"}"]`).focus();
});

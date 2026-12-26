// The page works without this. On a wide screen the document has its own scroll
// area, so this shows the sentence that decides the date.
const main = document.querySelector("mark.main");
if (main && !location.hash && matchMedia("(min-width: 1100px)").matches) {
  main.scrollIntoView({ block: "center" });
}

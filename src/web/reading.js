// Moves the progress along. Without this file, the page loads itself again.
const main = document.querySelector("main");
const names = [...document.querySelectorAll(".files li")];

async function look() {
  let p;
  try {
    p = await (await fetch("read/state")).json();
  } catch {
    document.querySelector(".progress").textContent = "The program isn't running anymore. Start it again to go on.";
    return;
  }
  if (p.finished) return location.assign("./");
  if (!p.running) return location.reload();
  document.querySelector("[data-done]").textContent = p.done;
  document.querySelector("[data-left]").textContent = p.left;
  document.querySelector("progress").value = p.done;
  names.forEach((li, i) => {
    li.className = i < p.done ? "done" : i === p.done ? "now" : "";
    const word = i < p.done ? "read" : i === p.done ? "reading" : "";
    li.querySelector("span")?.remove();
    if (word) li.append(" ", Object.assign(document.createElement("span"), { textContent: word }));
  });
  setTimeout(look, 1000);
}

if (main.dataset.running !== undefined) setTimeout(look, 1000);

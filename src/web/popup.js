// Opens the form for a reminder over the page. Without this file, the link goes
// to the same form on a page of its own.
const saved = "lastsafeday-saved";
const popup = document.createElement("dialog");
popup.className = "popup";
popup.setAttribute("aria-labelledby", "adding");
document.body.append(popup);

const parse = async (reply) => new DOMParser().parseFromString(await reply.text(), "text/html");

/** Takes the form, and the problem if there is one, from that page. */
function fill(page, address) {
  popup.replaceChildren(...page.querySelector("main").children);
  const cancel = document.createElement("button");
  cancel.type = "button";
  cancel.className = "button";
  cancel.textContent = "Cancel";
  cancel.addEventListener("click", () => popup.close());
  popup.querySelector(".back").remove();
  const form = popup.querySelector("form");
  form.append(cancel);
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    save(form, address);
  });
}

async function save(form, address) {
  const button = form.querySelector(".primary");
  if (button.disabled) return;
  button.disabled = true;
  try {
    const reply = await fetch(address, { method: "POST", body: new URLSearchParams(new FormData(form)) });
    // Another folder was opened in the meantime.
    if (reply.status === 409) return tell(form, await reply.text());
    const page = await parse(reply);
    if (reply.ok && reply.redirected) {
      const [name, day] = ["#title", ".until strong"].map((s) => page.querySelector(s).textContent);
      sessionStorage.setItem(saved, JSON.stringify({ name, day, address: reply.url }));
      // The same page again, now with the reminder.
      location.replace(location.pathname + location.search);
      return;
    }
    fill(page, address);
    popup.querySelector("[name=title]").focus();
  } catch {
    button.disabled = false;
    tell(form, "This couldn't be saved. Is lastsafeday still running?");
  }
}

function tell(form, text) {
  popup.querySelector(".problem")?.remove();
  const p = document.createElement("p");
  p.className = "problem";
  p.role = "alert";
  p.textContent = text;
  form.before(p);
}

for (const link of document.querySelectorAll("[data-popup]")) {
  link.addEventListener("click", async (e) => {
    if (e.ctrlKey || e.metaKey || e.shiftKey || location.pathname === link.pathname) return;
    e.preventDefault();
    try {
      const reply = await fetch(link.href);
      if (!reply.ok) throw reply;
      fill(await parse(reply), link.href);
      popup.showModal();
      popup.querySelector("[name=title]").focus();
    } catch {
      location.href = link.href;
    }
  });
}

// A press outside closes it. A click would also count when a selection of text
// ends there.
popup.addEventListener("pointerdown", (e) => {
  const box = popup.getBoundingClientRect();
  const inside = e.clientX >= box.left && e.clientX <= box.right && e.clientY >= box.top && e.clientY <= box.bottom;
  if (e.target === popup && !inside) popup.close();
});

const done = JSON.parse(sessionStorage.getItem(saved));
if (done) {
  sessionStorage.removeItem(saved);
  const note = document.createElement("p");
  note.className = "saved";
  note.role = "status";
  const link = document.createElement("a");
  link.href = done.address;
  link.textContent = "See it";
  document.body.append(note);
  note.append(`Saved: ${done.name}, ${done.day} `, link);
  setTimeout(() => note.remove(), 8000);
}

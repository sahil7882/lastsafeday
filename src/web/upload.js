// Files can be dropped anywhere on the page, and are sent as soon as they are
// chosen. Without this file, the form on the page with the documents has a button.
{
  const target = new URL("upload", document.querySelector(".menu a[href$=read]").href);
  const form = document.querySelector(".drop");
  const veil = document.createElement("div");
  veil.className = "veil";
  veil.hidden = true;
  veil.textContent = "Drop the files to add them to the folder";
  document.body.append(veil);

  const say = (text) => {
    veil.textContent = text;
    veil.hidden = false;
  };

  const send = async (files) => {
    if (!files.length) return;
    const data = new FormData();
    for (const f of files) data.append("files", f);
    say(files.length === 1 ? "Adding 1 file" : `Adding ${files.length} files`);
    try {
      const reply = await fetch(target, { method: "POST", body: data, redirect: "manual" });
      // Such as when another folder was opened in the meantime.
      if (reply.type !== "opaqueredirect") throw new Error(await reply.text());
      // The page with the documents says what happened to each file.
      location.assign(new URL("read", target));
    } catch (e) {
      say(e instanceof TypeError ? "The files couldn't be added. Is lastsafeday still running?" : e.message);
      setTimeout(() => (veil.hidden = true), 5000);
    }
  };

  if (form) {
    form.classList.add("live");
    form.querySelector("input").addEventListener("change", (e) => send([...e.target.files]));
  }

  const has = (e) => e.dataTransfer?.types.includes("Files");
  let inside = 0;
  addEventListener("dragenter", (e) => {
    if (!has(e)) return;
    e.preventDefault();
    inside += 1;
    say("Drop the files to add them to the folder");
  });
  addEventListener("dragover", (e) => has(e) && e.preventDefault());
  addEventListener("dragleave", (e) => {
    if (has(e) && --inside === 0) veil.hidden = true;
  });
  addEventListener("drop", (e) => {
    if (!has(e)) return;
    e.preventDefault();
    inside = 0;
    veil.hidden = true;
    // A folder looks like a file here, but can't be read.
    const items = [...e.dataTransfer.items].filter((i) => i.kind === "file");
    const files = items.filter((i) => !i.webkitGetAsEntry?.()?.isDirectory).map((i) => i.getAsFile());
    if (files.length) return send(files);
    say("Drop files, not a folder");
    setTimeout(() => (veil.hidden = true), 3000);
  });
}

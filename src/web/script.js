// The horizon, the time left in the calendar, and the beam from a fact to its
// sentence. The pages also work without this file: the calendar, the list, the
// dates and the marks are plain HTML.

const $ = (s) => document.querySelector(s);
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const wide = matchMedia("(min-width: 1180px)");
const rows = [...document.querySelectorAll(".row, .other")];
const dated = rows.filter((r) => r.dataset.days !== undefined);
const current = $("a[data-chosen]");
const canvas = $("#horizon");
const sky = $("#beacons");

// Time runs from today to the last date. Near days get more room than far ones.
const last = Math.max(365, ...dated.map((r) => +r.dataset.days));
const share = (days) => Math.log1p(Math.max(0, days) / 7) / Math.log1p(last / 7);
let left, right, width, height;

function measure() {
  width = canvas.clientWidth;
  height = canvas.clientHeight;
  left = width < 760 ? 24 : 416;
  right = width - (width < 760 ? 24 : 120);
}
const across = (days) => left + share(days) * (right - left);

// The planet's edge: a very large circle.
const small = () => width < 760;
// On a small screen, the horizon has the lowest part of the card for itself.
const top0 = () => (small() ? height - 56 : height * 0.72);
// Flat enough that today is always above the lower edge.
const radius = () => Math.max(width * 1.2, (width * 0.62 - left) ** 2 / (small() ? 48 : height * 0.3));
function edge(x) {
  const r = radius();
  return top0() + r - Math.sqrt(r * r - (x - width * 0.62) ** 2);
}

// --- Light -------------------------------------------------------------------

const gl = canvas?.getContext("webgl", { antialias: false, alpha: false });
let light;
if (gl) light = shader();

function shader() {
  const vertex = "attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}";
  const fragment = `precision highp float;
    uniform vec2 size; uniform float scale, radius, top, start, end, on;
    float hash(vec2 p){ return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
    void main(){
      vec2 p = vec2(gl_FragCoord.x, size.y * scale - gl_FragCoord.y) / scale;
      float d = radius - length(p - vec2(size.x * .62, top + radius));
      float air = -d;
      // Lit from today to the last safe day, with dawn and dusk at both ends.
      float w = size.x;
      float day = smoothstep(start - w * .10, start + w * .03, p.x) * (1. - smoothstep(end - w * .012, end + w * .05, p.x)) * on;
      float dusk = smoothstep(end - w * .22, end, p.x);
      vec3 hot = vec3(1., .93, .80), sun = vec3(1., .66, .24), ember = vec3(1., .32, .13);
      vec3 tone = mix(sun, ember, dusk * .85);
      vec3 c = vec3(.031, .031, .039);
      if (air > 0.) {
        c += mix(hot, tone, clamp(air / 7., 0., 1.)) * exp(-air / 3.5) * day * 1.1;
        c += tone * exp(-air / 26.) * day * .42;
        c += mix(tone, ember, .5) * exp(-air / 110.) * day * .17;
      } else {
        c *= .72 + .28 * exp(-d / 40.);
        c += tone * exp(-d / 9.) * day * .50;
        c += ember * exp(-d / 70.) * day * .10;
      }
      // Night: only the edge itself can be seen.
      c += vec3(.42, .45, .52) * exp(-abs(air) / 1.1) * (1. - day) * .42;
      // The last light, where the safe days end.
      vec2 q = p - vec2(end, top + radius - sqrt(radius * radius - pow(end - size.x * .62, 2.)));
      float flare = exp(-abs(q.y) / 5. - abs(q.x) / 46.) + .55 * exp(-dot(q, q) / 1800.);
      flare *= air > 0. ? 1. : exp(air / 16.);
      c += mix(hot, sun, .35) * flare * on * .95;
      c = mix(vec3(.031, .031, .039), c, smoothstep(0., 48., size.y - p.y));
      c += (hash(gl_FragCoord.xy) - .5) / 160.;
      gl_FragColor = vec4(c, 1.);
    }`;
  const program = gl.createProgram();
  for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const s = gl.createShader(kind);
    gl.shaderSource(s, text);
    gl.compileShader(s);
    gl.attachShader(program, s);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.bindAttribLocation(program, 0, "p");
  gl.vertexAttribPointer(gl.getAttribLocation(program, "p"), 2, gl.FLOAT, false, 0, 0);
  const at = (name) => gl.getUniformLocation(program, name);
  const u = Object.fromEntries(["size", "scale", "radius", "top", "start", "end", "on"].map((n) => [n, at(n)]));
  return (end, on) => {
    const scale = Math.min(devicePixelRatio || 1, 2);
    if (canvas.width !== Math.round(width * scale) || canvas.height !== Math.round(height * scale)) {
      canvas.width = Math.round(width * scale);
      canvas.height = Math.round(height * scale);
      gl.viewport(0, 0, canvas.width, canvas.height);
    }
    gl.uniform2f(u.size, width, height);
    gl.uniform1f(u.scale, scale);
    gl.uniform1f(u.radius, radius());
    gl.uniform1f(u.top, top0());
    gl.uniform1f(u.start, left);
    gl.uniform1f(u.end, end);
    gl.uniform1f(u.on, on);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}

// The light moves only when something was chosen, so it costs nothing at rest.
const store = { get: () => JSON.parse(sessionStorage.getItem("light") || "null"), set: (v) => sessionStorage.setItem("light", JSON.stringify(v)) };
let shown = store.get() ?? { t: 0, on: 0 };
let moving = 0;

function aim(row, remember) {
  const days = row?.dataset.days;
  for (const e of sky.children) e.classList.toggle("aimed", !!row && row !== current && e.href === row.href);
  // The same time in the calendar.
  const other = row !== current && days >= 0;
  $("table")?.classList.toggle("aiming", other);
  for (const day of document.querySelectorAll("td")) {
    day.classList.toggle("aim", other && +day.dataset.day >= 0 && +day.dataset.day <= +days);
  }
  const goal = days === undefined || +days < 0 ? { t: shown.t, on: 0 } : { t: share(+days), on: row.dataset.status === "CHECK" || row.classList.contains("check") || $(".hero.check") && row === current ? 0.45 : 1 };
  if (remember) store.set(goal);
  const from = shown.on ? { ...shown } : { t: goal.on ? 0 : shown.t, on: 0 };
  const began = performance.now();
  cancelAnimationFrame(moving);
  const step = (now) => {
    const k = calm.matches ? 1 : Math.min(1, (now - began) / 900);
    const eased = 1 - (1 - k) ** 4;
    shown = { t: from.t + (goal.t - from.t) * eased, on: from.on + (goal.on - from.on) * Math.min(1, eased * 1.4) };
    light?.(left + shown.t * (right - left), shown.on);
    if (k < 1) moving = requestAnimationFrame(step);
  };
  step(began);
}

// --- Beacons -----------------------------------------------------------------

const place = (e, x, y) => {
  e.style.left = `${x}px`;
  e.style.top = `${y}px`;
};

function beacons() {
  sky.replaceChildren();
  const soon = current?.dataset.days;
  const tick = (days, text, now) => {
    const x = across(days);
    // The light there would hide it.
    if (!now && soon >= 0 && Math.abs(x - across(+soon)) < 56) return;
    const e = document.createElement("i");
    e.textContent = text;
    if (now) e.className = "now";
    place(e, x, edge(x) + 14);
    sky.append(e);
  };
  tick(0, "today", true);
  let free = across(0) + 56;
  for (const [days, text] of [[7, "1 week"], [30, "1 month"], [91, "3 months"], [182, "6 months"], [365, "1 year"], [730, "2 years"], [1826, "5 years"], [3652, "10 years"]]) {
    if (days > last || across(days) < free) continue;
    tick(days, text);
    free = across(days) + 72;
  }
  const later = dated.filter((r) => +r.dataset.days >= 0).sort((a, b) => a.dataset.days - b.dataset.days);
  const all = later.map((row) => {
    const e = document.createElement("a");
    e.href = row.href;
    e.tabIndex = -1;
    if (row === current) e.setAttribute("aria-current", "page");
    for (const text of [row.dataset.name, row.dataset.when]) {
      const line = document.createElement("span");
      line.textContent = text;
      e.append(line);
    }
    sky.append(e);
    e.addEventListener("pointerenter", () => aim(row));
    e.addEventListener("pointerleave", () => aim(current));
    const x = across(+row.dataset.days);
    const w = e.offsetWidth + 12;
    const flip = x + w > width - 16;
    return { row, e, x, w, flip, from: flip ? x - w : x, to: flip ? x : x + w };
  });
  // The chosen label comes first, just above the horizon. Then, from right to
  // left, a label stands above everything that begins under it. So no line
  // crosses a label. If there is no room, the name appears when it's pointed at.
  // Labels on the left of their line come last, because lines rise under them.
  const chosen = all.find((o) => o.row === current);
  const others = all.filter((o) => o !== chosen);
  const order = [...others.filter((o) => !o.flip).reverse(), ...others.filter((o) => o.flip)];
  for (const b of chosen ? [chosen, ...order] : order) {
    const under = all.filter((o) => o !== b && o.named && o.from < b.to + 16 && o.to + 16 > b.from);
    let y = Math.min(edge(b.x) - 60, ...under.map((o) => o.y - 40));
    const crosses = chosen?.named && b !== chosen && b.x > chosen.from - 4 && b.x < chosen.to + 4;
    b.named = !small() && (b === chosen || (y >= 16 && !crosses && b.from >= left - 8));
    if (!b.named) {
      b.e.classList.add("bare");
      y = edge(b.x) - 16;
    }
    b.y = y;
    place(b.e, b.x, y);
    b.e.style.setProperty("--stem", `${edge(b.x) - y}px`);
    if (b.flip) b.e.querySelectorAll("span").forEach((l) => (l.style.transform = `translateX(-${b.w}px)`));
  }
}

// Pointing at an answer shows the time that it would leave.
const many = $(".many");
const then = document.createElement("p");
if (many) {
  then.className = "then";
  then.setAttribute("aria-live", "polite");
  many.after(then);
}
for (const choice of document.querySelectorAll(".choices button")) {
  choice.dataset.status = "CHECK";
  const preview = (on) => () => {
    aim(on ? choice : current);
    then.textContent = on ? (choice.querySelector("span")?.textContent ?? "") : "";
  };
  for (const event of ["pointerenter", "focus"]) choice.addEventListener(event, preview(true));
  for (const event of ["pointerleave", "blur"]) choice.addEventListener(event, preview(false));
}

for (const row of [...rows, ...document.querySelectorAll(".event")]) {
  row.addEventListener("pointerenter", () => aim(row));
  row.addEventListener("pointerleave", () => aim(current));
}

// --- The beam ----------------------------------------------------------------

const beam = $("#beam");
const facts = [...document.querySelectorAll("a[data-mark]")];
const papers = $(".documents");
let held;

const markOf = (link) => {
  let e = document.getElementById(link.dataset.mark);
  while (e && e.tagName !== "MARK") e = e.nextElementSibling;
  return e;
};

function draw() {
  const mark = held && markOf(held);
  if (!mark || !wide.matches) return beam?.classList.remove("on");
  const a = held.getClientRects()[0];
  const b = mark.getClientRects()[0];
  const seen = (r) => r.top > 0 && r.bottom < innerHeight;
  if (!seen(a) || !seen(b)) return beam.classList.remove("on");
  // It ends in the margin, so it never runs through the words.
  const sheet = mark.closest(".sheet").getBoundingClientRect();
  const [x1, y1, x2, y2] = [a.right + 8, a.top + a.height / 2, sheet.left + 24, b.top + b.height / 2];
  const bend = Math.max(40, (x2 - x1) / 2);
  beam.querySelector("path").setAttribute("d", `M${x1} ${y1}C${x1 + bend} ${y1} ${x2 - bend} ${y2} ${x2} ${y2}`);
  const [p, q] = beam.querySelectorAll("circle");
  p.setAttribute("cx", x1);
  p.setAttribute("cy", y1);
  q.setAttribute("cx", x2);
  q.setAttribute("cy", y2);
  beam.classList.add("on");
}

function hold(link, follow) {
  held = link;
  facts.forEach((f) => f.classList.toggle("lit", f === link));
  document.querySelectorAll("mark").forEach((m) => m.classList.toggle("lit", !!link && m === markOf(link)));
  papers?.classList.toggle("dim", !!link);
  const mark = link && markOf(link);
  if (mark && follow && wide.matches) mark.scrollIntoView({ block: "nearest", behavior: calm.matches ? "auto" : "smooth" });
  draw();
}

for (const link of facts) {
  link.addEventListener("pointerenter", () => hold(link, true));
  link.addEventListener("focus", () => hold(link, true));
}
addEventListener("scroll", draw, { passive: true });

// --- Keys: left and right go to the previous and next deadline or month ------

addEventListener("keydown", (e) => {
  if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.target.closest("input, select")) return;
  const rel = { ArrowRight: "next", ArrowLeft: "prev" }[e.key];
  if (rel) $(`a[rel=${rel}]`)?.click();
});

function layout() {
  measure();
  beacons();
  light?.(left + shown.t * (right - left), shown.on);
  draw();
}

if (canvas) {
  layout();
  aim(current, true);
}
document.fonts?.ready.then(() => {
  if (canvas) layout();
  const main = document.querySelector("mark.main");
  const first = facts.find((f) => markOf(f) === main) ?? facts[0];
  if (first) hold(first);
});
if (canvas) addEventListener("resize", layout);

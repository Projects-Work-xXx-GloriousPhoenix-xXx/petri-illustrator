// The canvas with a solution's drawings: one shown at a time, to zoom and to pan.
"use strict";

// The drawings the program exports, called as its views are.
const DRAWINGS = {
  "petri-object-model-folded": "Згорнуто",
  "petri-object-model": "Об'єкти",
  "petri-net": "Мережа Петрі",
};
const drawingName = (p, i) => DRAWINGS[p.file.replace(/\.\w+$/, "")] || `Рисунок ${i + 1}`;

const ICONS = {
  full: "M3 8V3h5M12 3h5v5M17 12v5h-5M8 17H3v-5",
  small: "M8 3v5H3M17 8h-5V3M12 17v-5h5M3 12h5v5",
  add: "M10 4v12M4 10h12",
  close: "M5 5l10 10M15 5 5 15",
  up: "M10 16.5V4M5 9l5-5 5 5",
  down: "M10 3.5V16M5 11l5 5 5-5",
  enter: "M11 3h5v14h-5M3 10h9M8.5 6.5 12 10l-3.5 3.5",
  leave: "M9 3H4v14h5M8 10h9M13.5 6.5 17 10l-3.5 3.5",
};
const icon = (path, size = "1.25rem") =>
  `<svg viewBox="0 0 20 20" width="${size}" height="${size}" aria-hidden="true"><path d="${path}" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>`;

// The program fills a drawing's whole background; without it the grid shows between the elements,
// and they keep their own fill.
const svgSource = (svg) => URL.createObjectURL(
  new Blob([svg.replace(/<rect width="100%" height="100%"[^>]*\/>/, "")], { type: "image/svg+xml" }));
// The black bars of transitions, turned light in the dark theme, would be white: there they are
// outlines, as in the program.
const outlined = (svg) => svg.replace(
  /(<rect [^>]*rx="2(?:\.0+)?" fill=")#000000(" stroke=")none"/g, '$1#ffffff$2#000000" stroke-width="1.5"');
const darkTheme = () => document.documentElement.dataset.theme === "dark";

const sources = new Map();
async function pictureSource(address) {
  if (!sources.has(address)) {
    sources.set(address, fetch(address).then(async (r) => {
      if (!r.ok) throw new Error(r.status);
      const svg = await r.text();
      return { light: svgSource(svg), dark: svgSource(outlined(svg)) };
    }));
    sources.get(address).catch(() => sources.delete(address));
  }
  return (await sources.get(address))[darkTheme() ? "dark" : "light"];
}

// Shows the picture at `address`. One that is no SVG is laid over the grid as it is.
async function setPicture(img, address) {
  img.dataset.picture = address;
  const svg = /\.svg$/i.test(address);
  const source = svg ? await pictureSource(address).catch(() => address) : address;
  // Another may have been asked for meanwhile.
  if (img.dataset.picture !== address) return;
  img.classList.toggle("flat", source === address);
  img.src = source;
}

// Pictures of a list are read as they come near the window.
const nearWindow = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries) {
    if (!isIntersecting) continue;
    nearWindow.unobserve(target);
    setPicture(target, target.dataset.picture);
  }
}, { rootMargin: "400px" });

// The kind of drawing the visitor chose last: another solution opens with the same. Until they
// choose, each opens with its main picture.
let lastDrawing = "";

function canvasHtml(t, s) {
  const names = s.pictures.map(drawingName);
  return `
    <section class="canvas" id="canvas" aria-label="Схема">
      <div class="canvas-bar">
        <div class="segments" role="group" aria-label="Вигляд схеми">${names.map((name, i) =>
          `<button type="button" aria-pressed="false" data-drawing="${i}">${escapeHtml(name)}</button>`).join("")}</div>
        <button type="button" class="icon" data-do="full"></button>
      </div>
      <div class="stage"><img alt="" draggable="false"><p class="muted" hidden>Не вдалося завантажити схему.</p></div>
      <p class="caption"></p>
      <div class="canvas-bar">
        <a class="button" href="${escapeHtml(s.download)}" download title="Файл моделі для Petri Illustrator">Завантажити модель</a>
        <div class="zoom" role="group" aria-label="Масштаб">
          <button type="button" data-do="out" aria-label="Зменшити">−</button>
          <button type="button" data-do="fit" title="Умістити схему" aria-label="Умістити схему"></button>
          <button type="button" data-do="in" aria-label="Збільшити">+</button>
        </div>
      </div>
    </section>`;
}

let leaveCanvas = () => {};

// The button `button` spreads `root`, the right part of a task, over the whole window; `then` is
// called after each change.
function fullWindow(root, button, then = () => {}) {
  const full = () => root.classList.contains("full");
  const setFull = (on) => {
    root.classList.toggle("full", on);
    document.body.classList.toggle("still", on);
    for (const e of [document.getElementById("top"), ...document.querySelectorAll(".about, .rest")]) e.inert = on;
    const title = on ? "Згорнути (Esc)" : "На весь екран";
    button.innerHTML = icon(on ? ICONS.small : ICONS.full);
    button.title = title;
    button.setAttribute("aria-label", title);
    then();
  };
  setFull(false);
  return { full, setFull };
}

function startCanvas(t, s) {
  const root = document.getElementById("canvas");
  const stage = root.querySelector(".stage");
  const img = stage.querySelector("img");
  const part = (name) => root.querySelector(`[data-do=${name}]`);
  let scale = 1, x = 0, y = 0;
  let fitted = true;

  const draw = () => {
    img.style.width = `${img.naturalWidth * scale}px`;
    img.style.height = `${img.naturalHeight * scale}px`;
    img.style.left = `${x}px`;
    img.style.top = `${y}px`;
    part("fit").textContent = `${Math.round(scale * 100)}%`;
  };
  const fitScale = () => Math.min((stage.clientWidth - 24) / img.naturalWidth, (stage.clientHeight - 16) / img.naturalHeight, 1.5);
  const fit = () => {
    if (!img.naturalWidth || !stage.clientWidth) return;
    scale = Math.max(fitScale(), 0.02);
    x = (stage.clientWidth - img.naturalWidth * scale) / 2;
    y = (stage.clientHeight - img.naturalHeight * scale) / 2;
    fitted = true;
    draw();
  };
  // Some of the drawing always stays in sight.
  const keep = () => {
    const side = (at, size, room) => Math.min(Math.max(at, 60 - size), room - 60);
    x = side(x, img.naturalWidth * scale, stage.clientWidth);
    y = side(y, img.naturalHeight * scale, stage.clientHeight);
  };
  // Zooms by `by`, the point (px, py) of the stage staying where it is.
  const zoom = (by, px = stage.clientWidth / 2, py = stage.clientHeight / 2) => {
    if (!img.naturalWidth) return;
    const next = Math.min(Math.max(scale * by, Math.min(fitScale(), 0.2)), 5);
    x = px - (px - x) * (next / scale);
    y = py - (py - y) * (next / scale);
    scale = next;
    fitted = false;
    keep();
    draw();
  };
  const show = (i) => {
    const p = s.pictures[i];
    if (!p) return;
    root.querySelectorAll("[data-drawing]").forEach((b, k) => b.setAttribute("aria-pressed", k === i));
    fitted = true;
    img.style.visibility = "hidden";
    setPicture(img, s.file(p.file));
    img.alt = p.caption || t.title;
    stage.querySelector("p").hidden = true;
    root.querySelector(".caption").textContent = p.caption || "";
  };
  img.addEventListener("load", () => { if (fitted) fit(); else draw(); img.style.visibility = ""; });
  img.addEventListener("error", () => { stage.querySelector("p").hidden = false; });

  const { full, setFull } = fullWindow(root, part("full"), fit);

  root.addEventListener("click", (e) => {
    const button = e.target.closest("button");
    if (!button) return;
    if (button.dataset.drawing) {
      const i = Number(button.dataset.drawing);
      lastDrawing = drawingName(s.pictures[i], i);
      show(i);
    } else ({ full: () => setFull(!full()), fit, in: () => zoom(1.25), out: () => zoom(0.8) })[button.dataset.do]();
  });
  stage.addEventListener("dblclick", () => setFull(!full()));
  // Over the page the wheel scrolls it, unless with Ctrl; on the whole screen it zooms.
  stage.addEventListener("wheel", (e) => {
    if (!full() && !e.ctrlKey) return;
    e.preventDefault();
    const r = stage.getBoundingClientRect();
    zoom(Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0015)), e.clientX - r.left, e.clientY - r.top);
  }, { passive: false });

  // One pointer pans, two pinch. A finger over the page scrolls it instead.
  const pointers = new Map();
  stage.addEventListener("pointerdown", (e) => {
    if (e.button || (e.pointerType === "touch" && !full())) return;
    stage.setPointerCapture(e.pointerId);
    pointers.set(e.pointerId, [e.clientX, e.clientY]);
  });
  stage.addEventListener("pointermove", (e) => {
    const was = pointers.get(e.pointerId);
    if (!was) return;
    const now = [e.clientX, e.clientY];
    const other = [...pointers].find(([id]) => id !== e.pointerId)?.[1];
    pointers.set(e.pointerId, now);
    if (other) {
      const far = (p) => Math.hypot(p[0] - other[0], p[1] - other[1]) || 1;
      const r = stage.getBoundingClientRect();
      zoom(far(now) / far(was), (now[0] + other[0]) / 2 - r.left, (now[1] + other[1]) / 2 - r.top);
    } else {
      x += now[0] - was[0];
      y += now[1] - was[1];
      fitted = false;
      keep();
      draw();
    }
  });
  for (const end of ["pointerup", "pointercancel"]) stage.addEventListener(end, (e) => pointers.delete(e.pointerId));

  const onKey = (e) => {
    if (!full()) return;
    if (e.key === "Escape") setFull(false);
    else if (e.key === "+" || e.key === "=") zoom(1.25);
    else if (e.key === "-") zoom(0.8);
    else if (e.key === "0") fit();
  };
  document.addEventListener("keydown", onKey);
  const resized = new ResizeObserver(() => { if (fitted) fit(); });
  resized.observe(stage);
  leaveCanvas = () => {
    document.removeEventListener("keydown", onKey);
    resized.disconnect();
    if (full()) setFull(false);
    leaveCanvas = () => {};
  };
  const chosen = s.pictures.findIndex((p, i) => drawingName(p, i) === lastDrawing);
  show(chosen < 0 ? s.pictures.indexOf(mainPicture(s)) : chosen);
}

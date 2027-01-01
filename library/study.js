// The study of a solution (#/<id>/1/study): its words stand where those of the model do, and in the
// place of the drawing are its charts, tables and pictures, one at a time. The charts are drawn from
// the results of the runs kept with it.
// A study is { files: [{ name, path }], blocks: [{ type, … }] }; path is that in the bucket. Blocks:
//   text, result   text
//   chart          file, quantity, names, palette, log, picked (the values of a point), look (how near),
//                  marks (what is marked on a line, see LINE_MARKS), caption
//   table          file, quantities, names, rows, caption
//   picture        file, caption
// names are those the reader sees in place of the program's, by the keys of the quantities; title is
// that of the button which shows a chart, a table or a picture.
"use strict";

const BLOCKS = { text: "Текст", chart: "Графік", table: "Таблиця", picture: "Картинка", result: "Висновок" };
// What the author may have marked on a line; the errors alone if nothing was chosen.
const LINE_MARKS = { error: "Похибки", ends: "Мінімум і максимум", sure: "Похибка найкращої точки" };
const marksOn = (block) => block.marks || ["error"];
const hasStudy = (s) => Boolean(s.study?.blocks?.length || s.study?.files?.length);
const isRuns = (file) => /\.runs$/i.test(file.name);

// The address of a file of a study; one just chosen in the form is not in the bucket yet.
const studyAddress = (file, download) => (file.blob ? (file.address ||= URL.createObjectURL(file.blob))
  : `${SUPABASE.url}/storage/v1/object/public/${BUCKET}/${encodePath(file.path)}${download ? `?download=${encodeURIComponent(file.name)}` : ""}`);

const readFiles = new WeakMap();
function runsOf(file) {
  if (!readFiles.has(file)) {
    const blob = file.blob ? Promise.resolve(file.blob) : fetch(studyAddress(file)).then((r) => {
      if (!r.ok) throw new Error("файл не завантажився");
      return r.blob();
    });
    readFiles.set(file, blob.then(readRuns));
    readFiles.get(file).catch(() => readFiles.delete(file));
  }
  return readFiles.get(file);
}

// What the visitor may switch between: the quantity of the block, and those the series was run for.
const choicesOf = (runs, key) => runs.quantities.filter((q) => keyOf(q) === key ||
  runs.setup.columns.some((c) => c.kind === q.kind && c.of === q.of && !c.one_copy === !q.one_copy && (q.colour === c.colour || isTime(q))));
const optionsHtml = (all, chosen) => all.map(([value, text]) =>
  `<option value="${escapeHtml(value)}"${value === chosen ? " selected" : ""}>${escapeHtml(text)}</option>`).join("");

const nameIn = (block, q) => block.names?.[keyOf(q)] || "";

// `onChange` is told what the chart shows when that changes: the form keeps it.
function chartBlock(block, file, runs, onChange = () => {}) {
  const root = document.createElement("figure");
  root.className = "chart-box";
  const map = runs.parameters.length > 1;
  const slices = [...new Map(runs.points.map((p) => [sliceOf(p), p])).values()];
  const pointAt = (at) => (at ? runs.points.findIndex((p) => p.at.every((v, i) => v === at[i])) : -1);
  const now = {
    q: quantityOf(runs, block.quantity), palette: block.palette || "blue", log: Boolean(block.log),
    picked: pointAt(block.picked), look: 0,
  };
  now.slice = sliceOf(runs.points[now.picked] || runs.points[runs.found?.best] || runs.points[0]);
  // How many times the runs went nearer to the best point.
  const nearest = runs.found ? looksOf(runs).length - 1 : 0;
  now.look = Math.min(Math.max(Number(block.look) || 0, 0), nearest);
  root.innerHTML = `
    <div class="chart-bar"><select class="pick" data-is="quantity" aria-label="Величина">${
      optionsHtml(choicesOf(runs, keyOf(now.q)).map((q) => [keyOf(q), nameIn(block, q) || quantityTitle(q)]), keyOf(now.q))}</select>
      ${map && slices.length > 1 ? `<select class="pick" data-is="slice" aria-label="Значення третього параметра">${
        optionsHtml(slices.map((p) => [sliceOf(p), pointText({ parameters: runs.parameters.slice(2) }, { at: p.at.slice(2) })]), now.slice)}</select>` : ""}
      ${map ? `<button type="button" class="chip" data-do="log" aria-pressed="${now.log}" title="Коли кілька значень значно більші за решту">Логарифм</button>` : ""}
      ${nearest ? `<div class="zoom looks" role="group" aria-label="Уточнення">
        <button type="button" data-do="wider" aria-label="Ширше" title="Ширше">−</button><output></output>
        <button type="button" data-do="nearer" aria-label="Ближче до найкращої точки" title="Ближче до найкращої точки">+</button></div>` : ""}</div>
    <div class="pair"><div class="plot"></div><div class="spread" aria-live="polite"></div></div>
    <p class="found"></p>
    <figcaption><span>${inline(block.caption || "")}</span>
      <span class="muted">Розігрів ${shortNumber(runs.setup.warmup)}, до ${shortNumber(runs.setup.end)}, зерно ${escapeHtml(runs.setup.seed)} ·
        <a href="${escapeHtml(studyAddress(file, true))}" download="${escapeHtml(file.name)}" title="Відкривається в Petri Illustrator">${escapeHtml(file.name)}</a></span></figcaption>`;
  root.about = (i) => `<strong>${escapeHtml(pointText(runs, runs.points[i]))}</strong><br>${estimateText(now.q.known[i])}<br><small>Прогонів: ${runs.points[i].count}</small>`;
  const plot = root.querySelector(".plot");
  const spread = root.querySelector(".spread");
  // Beside the words the charts share the height of the window.
  const room = (part) => (root.closest(".charts") ? part.clientHeight : 0);
  const drawSpread = () => {
    spread.hidden = !isTime(now.q);
    const point = runs.points[now.picked];
    const times = isTime(now.q) && point?.times[now.q.colour === null ? 0 : now.q.colour + 1]?.[now.q.of];
    if (!times || !times.values.length) {
      spread.innerHTML = `<p class="muted">Натисніть точку, щоб побачити розподіл часу в ній.</p>`;
      return;
    }
    spread.innerHTML = `<button type="button" class="icon shut" data-do="shut" title="Сховати розподіл" aria-label="Сховати розподіл">${icon(ICONS.close, "1rem")}</button><p><strong>Розподіл часу</strong><br><span class="muted">${escapeHtml(pointText(runs, point))}</span></p><div class="bars"></div>
      <p class="muted">Маркерів: ${times.count.toLocaleString("uk")}, відхилення ${shortNumber(times.deviation)}, від ${shortNumber(times.least)} до ${shortNumber(times.most)}</p>`;
    const bars = spread.querySelector(".bars");
    bars.innerHTML = histogram(times, bars.clientWidth, room(bars));
  };
  const draw = () => {
    if (!plot.clientWidth) return;
    const best = runs.found && runs.goal && keyOf(runs.goal.quantity) === keyOf(now.q) && runs.points[runs.found.best];
    const told = best
      ? [`${runs.goal.greatest ? "Найбільше" : "Найменше"}: ${estimateText(now.q.known[runs.found.best])}, при ${pointText(runs, best)}.`] : [];
    if (best && runs.found.alike) told.push(`Через похибку від неї не відрізнити інших точок останнього уточнення: ${runs.found.alike}.`);
    if (best && !map && marksOn(block).includes("sure")) told.push(`Смуга – похибка ${runs.goal.greatest ? "найбільшої" : "найменшої"} точки на графіку.`);
    if (nearest) {
      const steps = looksOf(runs)[now.look];
      told.push(`Крок на графіку: ${runs.parameters.slice(0, 2).map((name, k) => `${name} ${valueText(steps[k], steps[k])}`).join(", ")}.`);
      root.querySelector(".looks output").textContent = now.look ? `Уточнення ${now.look} з ${nearest}` : `Уточнень: ${nearest}`;
      root.querySelector("[data-do=wider]").disabled = now.look === 0;
      root.querySelector("[data-do=nearer]").disabled = now.look === nearest;
    }
    root.querySelector(".found").textContent = told.join(" ");
    // Before the chart, which has the height it leaves.
    drawSpread();
    plot.innerHTML = (map ? mapChart : lineChart)(runs, now.q, { ...now, name: nameIn(block, now.q), marks: marksOn(block) }, plot.clientWidth, room(plot));
  };
  const changed = () => {
    draw();
    onChange({ quantity: keyOf(now.q), log: now.log, look: now.look, picked: runs.points[now.picked]?.at || null });
  };
  root.addEventListener("change", (e) => {
    if (e.target.dataset.is === "quantity") now.q = quantityOf(runs, e.target.value);
    else if (e.target.dataset.is === "slice") now.slice = e.target.value;
    else return;
    changed();
  });
  root.addEventListener("click", (e) => {
    const mark = e.target.closest(".plot .mark");
    const what = e.target.closest("[data-do]")?.dataset.do;
    // The point shown already is let go.
    if (mark) now.picked = now.picked === Number(mark.dataset.point) ? -1 : Number(mark.dataset.point);
    else if (what === "shut") now.picked = -1;
    else if (what === "log") now.log = !now.log;
    else if (what === "wider" || what === "nearer") {
      now.look += what === "nearer" ? 1 : -1;
      // The best point is in one of the maps.
      now.slice = sliceOf(runs.points[runs.found.best]);
      const slice = root.querySelector("[data-is=slice]");
      if (slice) slice.value = now.slice;
    } else return;
    if (what === "log") e.target.setAttribute("aria-pressed", Boolean(now[what]));
    changed();
  });
  let size = "";
  new ResizeObserver(() => {
    const next = [root.clientWidth, room(root)].join();
    if (next === size) return;
    size = next;
    draw();
  }).observe(root);
  root.redraw = draw;
  return root;
}

function tableBlock(block, file, runs) {
  const root = document.createElement("figure");
  const all = (block.quantities?.length ? block.quantities : [null]).map((key) => quantityOf(runs, key));
  const rows = runs.points.map((_, i) => i).sort((a, b) => all[0].known[b].mean - all[0].known[a].mean).slice(0, block.rows || 10);
  root.innerHTML = `<table><thead><tr>${runs.parameters.map((name) => `<th>${escapeHtml(name)}</th>`).join("")}${
    all.map((q) => `<th>${nameIn(block, q) ? escapeHtml(nameIn(block, q)) : `${KINDS[q.kind][0]}<br><small>${escapeHtml(q.name)}</small>`}</th>`).join("")}</tr></thead>
    <tbody>${rows.map((i) => `<tr>${runs.points[i].at.map((v) => `<td>${shortNumber(v)}</td>`).join("")}${
      all.map((q) => `<td>${estimateText(q.known[i])}</td>`).join("")}</tr>`).join("")}</tbody></table>
    ${block.caption ? `<figcaption>${inline(block.caption)}</figcaption>` : ""}`;
  return root;
}

// A block as the visitor sees it.
function blockHtml(block, files, onChange) {
  const root = document.createElement("div");
  if (isWords(block)) {
    root.className = block.type === "text" ? "words" : "words result";
    root.innerHTML = (block.type === "text" ? "" : "<h2>Висновок</h2>") + markdown(block.text);
    return root;
  }
  const file = files.find((f) => f.name === block.file);
  const say = (text) => { root.innerHTML = `<p class="muted">${escapeHtml(text)}</p>`; };
  if (!file) say(`Немає файлу «${block.file || ""}»`);
  else if (block.type === "picture") {
    root.innerHTML = `<figure><img src="${escapeHtml(studyAddress(file))}" alt="${escapeHtml(block.caption || "")}" loading="lazy">${
      block.caption ? `<figcaption>${inline(block.caption)}</figcaption>` : ""}</figure>`;
    root.querySelector("img").addEventListener("error", () => say(`${file.name}: картинка не завантажилася`));
  } else {
    say("Завантаження");
    runsOf(file).then((runs) => root.replaceChildren((block.type === "chart" ? chartBlock : tableBlock)(block, file, runs, onChange)))
      .catch((e) => say(`${file.name}: ${e.message}`));
  }
  return root;
}

const isWords = (block) => block.type === "text" || block.type === "result";
const narrow = matchMedia("(max-width: 900px)");

// Puts the words of `study` into `root` and what they tell of into `pane`, the right part of the
// page. In a narrow window all of it stands among the words.
function showStudy(root, pane, study) {
  const shown = study.blocks.filter((b) => !isWords(b));
  const names = shown.map((b, i) => b.title || (shown.length > 1 ? `${BLOCKS[b.type]} ${i + 1}` : BLOCKS[b.type]));
  const buttonHtml = (i) => `<button type="button" data-show="${i}">${escapeHtml(names[i])}</button>`;
  const parts = shown.map((b) => blockHtml(b, study.files));
  const places = [];
  root.replaceChildren(...study.blocks.map((b) => {
    if (isWords(b)) return blockHtml(b, study.files);
    const place = document.createElement("div");
    place.className = "place";
    place.innerHTML = buttonHtml(places.length);
    places.push(place);
    return place;
  }));
  // The files of runs that no block shows can only be taken.
  const apart = study.files.filter((f) => isRuns(f) && !study.blocks.some((b) => b.file === f.name));
  if (apart.length) {
    const links = document.createElement("p");
    links.innerHTML = `Ще прогони: ${apart.map((f) => `<a href="${escapeHtml(studyAddress(f, true))}" download="${escapeHtml(f.name)}">${escapeHtml(f.name)}</a>`).join(", ")}`;
    root.append(links);
  }
  pane.innerHTML = `<div class="canvas-bar"><div class="segments" role="group" aria-label="Графіки й таблиці">${shown.map((_, i) => buttonHtml(i)).join("")}</div>
    <button type="button" class="icon" data-do="full"></button></div><div class="shown"></div>`;
  const stage = pane.querySelector(".shown");
  const { full, setFull } = fullWindow(pane, pane.querySelector("[data-do=full]"));

  const show = (i) => {
    parts.forEach((part, k) => { part.hidden = !narrow.matches && k !== i; });
    for (const b of [...pane.querySelectorAll("[data-show]"), ...root.querySelectorAll("[data-show]")]) b.setAttribute("aria-pressed", Number(b.dataset.show) === i);
    stage.scrollTop = 0;
  };
  // What the words being read tell of is shown. The line it is found by goes down with the page, so
  // that the last one is reached too.
  let read = 0;
  const follow = () => {
    const way = document.documentElement.scrollHeight - window.innerHeight;
    if (narrow.matches || full() || way < 40) return;
    const line = window.innerHeight * (0.35 + 0.65 * Math.min(window.scrollY / way, 1));
    const next = Math.max(places.findLastIndex((p) => p.getBoundingClientRect().top < line), 0);
    if (next !== read) show(read = next);
  };
  const lay = () => {
    if (full()) setFull(false);
    parts.forEach((part, i) => (narrow.matches ? places[i] : stage).append(part));
    show(read);
  };
  const press = (e) => {
    const b = e.target.closest("[data-show]");
    if (b) show(Number(b.dataset.show));
  };
  pane.addEventListener("click", (e) => { if (e.target.closest("[data-do=full]")) setFull(!full()); else press(e); });
  root.addEventListener("click", press);
  const onKey = (e) => { if (e.key === "Escape" && full()) setFull(false); };
  document.addEventListener("keydown", onKey);
  window.addEventListener("scroll", follow, { passive: true });
  narrow.addEventListener("change", lay);
  leaveCanvas = () => {
    document.removeEventListener("keydown", onKey);
    window.removeEventListener("scroll", follow);
    narrow.removeEventListener("change", lay);
    if (full()) setFull(false);
    leaveCanvas = () => {};
  };
  lay();
}

// What is under the pointer in any of the charts.
const chartTip = document.createElement("div");
chartTip.className = "tip";
chartTip.hidden = true;
document.body.append(chartTip);
document.addEventListener("pointermove", (e) => {
  const mark = e.target.closest?.(".chart .mark");
  chartTip.hidden = !mark || e.pointerType === "touch";
  if (chartTip.hidden) return;
  chartTip.innerHTML = mark.dataset.text || mark.closest(".chart-box").about(Number(mark.dataset.point));
  const { width, height } = chartTip.getBoundingClientRect();
  chartTip.style.left = `${Math.max(Math.min(e.clientX + 14, document.documentElement.clientWidth - width - 8), 8)}px`;
  chartTip.style.top = `${e.clientY + 18 + height > window.innerHeight ? e.clientY - height - 10 : e.clientY + 18}px`;
});
window.addEventListener("hashchange", () => { chartTip.hidden = true; });

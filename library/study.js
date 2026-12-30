// The study of a solution (#/<id>/1/study): blocks of text, charts, tables and pictures. The charts
// are drawn from the results of the runs kept with it.
// A study is { files: [{ name, path }], blocks: [{ type, … }] }; path is that in the bucket. Blocks:
//   text, result   text
//   chart          file, quantity, names, palette, log, picked (the values of a point), caption
//   table          file, quantities, names, rows, caption
// names are those the reader sees in place of the program's, by the keys of the quantities.
//   picture        file, caption
"use strict";

const BLOCKS = { text: "Текст", chart: "Графік", table: "Таблиця", picture: "Картинка", result: "Висновок" };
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
  runs.setup.columns.some((c) => c.kind === q.kind && c.of === q.of && (q.colour === c.colour || isTime(q))));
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
    picked: pointAt(block.picked), near: null,
  };
  now.slice = sliceOf(runs.points[now.picked] || runs.points[runs.found?.best] || runs.points[0]);
  const near = map && nearTheBest(runs);
  root.innerHTML = `
    <div class="chart-bar"><select class="pick" data-is="quantity" aria-label="Величина">${
      optionsHtml(choicesOf(runs, keyOf(now.q)).map((q) => [keyOf(q), nameIn(block, q) || quantityTitle(q)]), keyOf(now.q))}</select>
      ${map && slices.length > 1 ? `<select class="pick" data-is="slice" aria-label="Значення третього параметра">${
        optionsHtml(slices.map((p) => [sliceOf(p), pointText({ parameters: runs.parameters.slice(2) }, { at: p.at.slice(2) })]), now.slice)}</select>` : ""}
      ${map ? `<button type="button" class="chip" data-do="log" aria-pressed="${now.log}" title="Коли кілька значень значно більші за решту">Логарифм</button>` : ""}
      ${near ? `<button type="button" class="chip" data-do="near" aria-pressed="false">Біля найкращої</button>` : ""}</div>
    <div class="pair"><div class="plot"></div><div class="spread" aria-live="polite"></div></div>
    <p class="found"></p>
    <figcaption><span>${inline(block.caption || "")}</span>
      <span class="muted">Розігрів ${shortNumber(runs.setup.warmup)}, до ${shortNumber(runs.setup.end)}, зерно ${escapeHtml(runs.setup.seed)} ·
        <a href="${escapeHtml(studyAddress(file, true))}" download="${escapeHtml(file.name)}" title="Відкривається в Petri Illustrator">${escapeHtml(file.name)}</a></span></figcaption>`;
  root.about = (i) => `<strong>${escapeHtml(pointText(runs, runs.points[i]))}</strong><br>${estimateText(now.q.known[i])}<br><small>Прогонів: ${runs.points[i].count}</small>`;
  const plot = root.querySelector(".plot");
  const spread = root.querySelector(".spread");
  const draw = () => {
    spread.hidden = !isTime(now.q);
    if (!plot.clientWidth) return;
    plot.innerHTML = (map ? mapChart : lineChart)(runs, now.q, { ...now, name: nameIn(block, now.q) }, plot.clientWidth);
    const best = runs.found && runs.goal && keyOf(runs.goal.quantity) === keyOf(now.q) && runs.points[runs.found.best];
    root.querySelector(".found").textContent = best
      ? `${runs.goal.greatest ? "Найбільше" : "Найменше"}: ${estimateText(now.q.known[runs.found.best])}, при ${pointText(runs, best)}.` : "";
    const point = runs.points[now.picked];
    const times = isTime(now.q) && point?.times[now.q.colour === null ? 0 : now.q.colour + 1]?.[now.q.of];
    if (!times || !times.values.length) {
      spread.innerHTML = `<p class="muted">Натисніть точку, щоб побачити розподіл часу в ній.</p>`;
      return;
    }
    spread.innerHTML = `<p><strong>Розподіл часу</strong><br><span class="muted">${escapeHtml(pointText(runs, point))}</span></p><div class="bars"></div>
      <p class="muted">Маркерів: ${times.count.toLocaleString("uk")}, відхилення ${shortNumber(times.deviation)}, від ${shortNumber(times.least)} до ${shortNumber(times.most)}</p>`;
    const bars = spread.querySelector(".bars");
    bars.innerHTML = histogram(times, bars.clientWidth);
  };
  const changed = () => {
    draw();
    onChange({ quantity: keyOf(now.q), log: now.log, picked: runs.points[now.picked]?.at || null });
  };
  root.addEventListener("change", (e) => {
    if (e.target.dataset.is === "quantity") now.q = quantityOf(runs, e.target.value);
    else if (e.target.dataset.is === "slice") now.slice = e.target.value;
    else return;
    changed();
  });
  root.addEventListener("click", (e) => {
    const mark = e.target.closest(".plot .mark");
    const what = e.target.dataset.do;
    if (mark) now.picked = Number(mark.dataset.point);
    else if (what === "log") now.log = !now.log;
    else if (what === "near") now.near = now.near ? null : near;
    else return;
    if (what) e.target.setAttribute("aria-pressed", Boolean(now[what]));
    changed();
  });
  let width = 0;
  new ResizeObserver(() => {
    if (root.clientWidth === width) return;
    width = root.clientWidth;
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
  if (block.type === "text" || block.type === "result") {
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

function showStudy(root, study) {
  root.replaceChildren(...study.blocks.map((block) => blockHtml(block, study.files)));
  // The files of runs that no block shows can only be taken.
  const apart = study.files.filter((f) => isRuns(f) && !study.blocks.some((b) => b.file === f.name));
  if (!apart.length) return;
  const links = document.createElement("p");
  links.innerHTML = `Ще прогони: ${apart.map((f) => `<a href="${escapeHtml(studyAddress(f, true))}" download="${escapeHtml(f.name)}">${escapeHtml(f.name)}</a>`).join(", ")}`;
  root.append(links);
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

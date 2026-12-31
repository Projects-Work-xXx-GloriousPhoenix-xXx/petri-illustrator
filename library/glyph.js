// The small drawing of a task, the outline of its net, and the hearts of the visitors.
"use strict";

// A glyph is text, drawn in a square of 64 by 64, a figure on each line:
//   line 4,22 22,22 38,10   a line through these points
//   run 4,22 22,22          the way of a token when pointed at; without any, the lines are the ways
//   run 4,22@0.5 22,22@2    the same with the seconds at which it is there: it is seen from the first
//                           to the last, waits where a point is told twice, and all begin again
//                           together after the latest second of the drawing
//   dot 4,22 22,22          places at these points
//   big 32,32               the same, larger
// Only numbers get into the drawing, whatever the text is.
const FIGURES = ["line", "run", "dot", "big"];
const MOST_SECONDS = 60;
const wayOf = (points) => `M${points.map((p) => p.join(" ")).join("L")}`;
function readGlyph(text) {
  const glyph = { line: [], run: [], dot: [], big: [] };
  for (const row of String(text || "").split("\n").map((r) => r.trim()).filter(Boolean)) {
    const [kind, ...points] = row.split(/\s+/);
    const [places, times] = [points.map((p) => p.split("@")[0]), points.map((p) => p.split("@")[1])];
    const read = places.map((p) => p.split(",").map(Number));
    const least = kind === "line" || kind === "run" ? 2 : 1;
    if (!FIGURES.includes(kind) || read.length < least ||
      !places.every((p) => /^\d+(\.\d+)?,\d+(\.\d+)?$/.test(p)) || read.flat().some((n) => n > 64)) {
      throw new Error(`Значок: рядок «${row}» має бути як «line 4,22 38,10» або «dot 4,22», числа від 0 до 64`);
    }
    if (times.some((t) => t !== undefined)) {
      const told = times.filter((t) => t !== undefined);
      if (kind !== "run" || times[0] === undefined || times.at(-1) === undefined ||
        !points.every((p) => /^[^@]+(@\d+(\.\d+)?)?$/.test(p)) || told.some((t, i) => t > MOST_SECONDS || (i && Number(t) < Number(told[i - 1])))) {
        throw new Error(`Значок: у рядку «${row}» час потрібен у першій і останній точках, від 0 до ${MOST_SECONDS} с, і не має йти назад`);
      }
    }
    if (kind === "run") glyph.run.push({ points: read, times: times.map((t) => (t === undefined ? null : Number(t))) });
    else if (kind === "line") glyph.line.push(wayOf(read));
    else glyph[kind].push(...read);
  }
  return glyph;
}

// How far along its way a token is and whether it is seen, as easings of the whole time.
function timing({ points, times }, cycle) {
  if (times[0] === null) return "";
  let length = 0;
  const far = points.map((p, i) => (length += i ? Math.hypot(p[0] - points[i - 1][0], p[1] - points[i - 1][1]) : 0));
  const at = (t) => `${Number(((t / cycle) * 100).toFixed(3))}%`;
  const stops = points.flatMap((_, i) => (times[i] === null ? [] : [`${Number((length ? far[i] / length : 0).toFixed(4))} ${at(times[i])}`]));
  const [from, to] = [at(times[0]), at(times.at(-1))];
  return `;--go:linear(0 0%,${stops.join()},1 100%);--show:linear(${from === "0%" ? "" : `0 0%,0 ${from},`}1 ${from},1 ${to}${to === "100%" ? "" : `,0 ${to},0 100%`})`;
}

function glyphHtml(text) {
  let glyph;
  try { glyph = readGlyph(text); } catch { return ""; }
  if (!glyph.line.length) return "";
  const ways = glyph.run.length ? glyph.run.map((run) => [wayOf(run.points), run]) : glyph.line.map((way) => [way]);
  const cycle = Math.max(0, ...glyph.run.map((run) => run.times.at(-1)));
  const dots = (list, r) => list.map(([x, y]) => `<circle class="place" cx="${x}" cy="${y}" r="${r}"/>`).join("");
  // A token waits in its place, so it is drawn over it.
  return `<svg class="glyph${cycle ? " timed" : ""}" viewBox="0 0 64 64" aria-hidden="true"${cycle ? ` style="--cycle:${cycle}s"` : ""}><path d="${glyph.line.join("")}"/>${
    dots(glyph.dot, 3.6)}${dots(glyph.big, 6)}${
    ways.map(([way, run]) => `<circle class="runner" r="2" style="offset-path:path('${way}')${cycle && run ? timing(run, cycle) : ""}"/>`).join("")}</svg>`;
}

// Hearts: one a browser for each task. Which are given is remembered here, how many there are in
// the database; without its part of the hearts (upgrade-3-glyphs-hearts.sql) none are shown.
const hearts = {
  counts: null, // a promise of a Map from a task to its hearts, or of null
  busy: new Set(),
  given: () => new Set(JSON.parse(localStorage.getItem("hearts") || "[]")),
  visitor() {
    const id = localStorage.getItem("visitor") || crypto.randomUUID();
    localStorage.setItem("visitor", id);
    return id;
  },
};

function loadHearts() {
  hearts.counts ||= request("/rest/v1/rpc/library_heart_counts", { signal: AbortSignal.timeout(10000) })
    .then((rows) => new Map(rows.map((r) => [r.task_id, r.hearts])))
    .catch(() => null);
  return hearts.counts;
}

// Hidden until the numbers are read.
const heartHtml = (t) => `<button type="button" class="heart" data-heart="${escapeHtml(t.id)}" hidden>
  <svg viewBox="0 0 24 24" width="1.25rem" height="1.25rem" aria-hidden="true"><path d="M12 20.5 4.2 12.8a5 5 0 0 1 7.1-7.1l.7.7.7-.7a5 5 0 0 1 7.1 7.1Z"/></svg><span></span></button>`;

function showHeart(button, count, given) {
  button.querySelector("span").textContent = count || "";
  button.setAttribute("aria-pressed", given);
  button.setAttribute("aria-label", `Подобається${count ? `: ${count}` : ""}`);
  button.title = given ? "Прибрати сердечко" : "Подобається";
  button.hidden = false;
}

async function showHearts() {
  const counts = await loadHearts();
  if (!counts) return;
  const given = hearts.given();
  document.querySelectorAll("[data-heart]").forEach((b) =>
    showHeart(b, counts.get(b.dataset.heart) || 0, given.has(b.dataset.heart)));
}

document.addEventListener("click", async (e) => {
  const button = e.target.closest("[data-heart]");
  if (!button) return;
  const id = button.dataset.heart;
  if (hearts.busy.has(id)) return;
  hearts.busy.add(id);
  const counts = await loadHearts();
  const was = counts.get(id) || 0;
  const liked = !hearts.given().has(id);
  const set = (count, on) => {
    const given = hearts.given();
    if (on) given.add(id);
    else given.delete(id);
    localStorage.setItem("hearts", JSON.stringify([...given]));
    counts.set(id, count);
    showHearts();
  };
  // Shown at once; taken back when it could not be saved.
  set(Math.max(was + (liked ? 1 : -1), 0), liked);
  try {
    set(await request("/rest/v1/rpc/library_heart",
      json("POST", { p_task: id, p_visitor: hearts.visitor(), p_liked: liked })), liked);
  } catch {
    set(was, !liked);
  }
  hearts.busy.delete(id);
});

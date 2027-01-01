// The page of the progress (#/progress): every place of the plan as a tile, those with a solution
// filled, and how much of each section is done. The plan is the table library_plan; what is solved
// is told by the tasks themselves.
"use strict";

const planStore = { rows: null };
function loadPlan() {
  planStore.rows ||= request("/rest/v1/library_plan?select=*", { signal: AbortSignal.timeout(10000) })
    .catch((e) => { planStore.rows = null; throw e; });
  return planStore.rows;
}

// The places a task stands at, as the plan has them.
const placesOf = (t) => (t.section === "exam" ? t.tickets : t.section === "labs" ? labPlaces(t).map((p) => p.join("."))
  : t.level && t.number ? [`${t.level}${t.number}`] : []);

// The coursework lies in a row for each level, the easy one first; the exam's tickets by ten.
const LEVELS = ["D", "B", "A"];
const rowOf = {
  labs: () => 0,
  coursework: (mark) => LEVELS.indexOf(mark[0]),
  exam: (mark) => Math.ceil(parseInt(mark, 10) / 10),
};
const byMark = (a, b) => a.mark.localeCompare(b.mark, "en", { numeric: true });

// The cells of a section: the plan's places, and those of tasks the plan does not tell of.
function planCells(section, plan, tasks) {
  const solved = new Map(tasks.filter((t) => t.solutions.length).flatMap((t) => placesOf(t).map((mark) => [`${sectionOf(t).id} ${mark}`, t])));
  const alike = (mark) => SECTIONS.map((s) => solved.get(`${s.id} ${mark}`)).find(Boolean);
  const cells = plan.filter((p) => p.section === section.id);
  const told = new Set(cells.map((p) => p.mark));
  for (const [place, t] of solved) {
    const [id, mark] = place.split(" ");
    if (id === section.id && !told.has(mark)) cells.push({ mark, title: t.title, aside: "", alike: "" });
  }
  return cells.sort(byMark).map((p) => {
    const task = solved.get(`${section.id} ${p.mark}`);
    const near = !task && p.alike ? alike(p.alike) : null;
    return { ...p, task, near, counted: Boolean(task) || !p.aside, studied: task ? task.solutions.filter(hasStudy).length : 0 };
  });
}

const stateOf = (c) => (c.task ? "done" : c.near ? "near" : c.aside ? "aside" : "open");
// Of several solutions, how many have a study.
const studyText = (c) => (!c.studied ? "" : c.studied === c.task.solutions.length ? "є дослідження"
  : `дослідження є в ${c.studied} з ${c.task.solutions.length}`);
const stateText = (c) => (c.task
  ? ["розв'язано", several(c.task) && solutionsText(c.task), studyText(c)].filter(Boolean).join(", ")
  : c.near ? `є схожа задача – ${c.alike}` : c.aside ? `не рахується – ${c.aside}` : "ще не розв'язано");

// The strip under a tile is as long as the part of its solutions that have a study.
const shareOf = (c) => c.studied / (c.task?.solutions.length || 1);
// A tile has only its mark; the line under the plan tells the rest of the one pointed at.
function tileHtml(c, i) {
  const to = c.task || c.near;
  const share = shareOf(c);
  const told = `class="tile ${stateOf(c)}${share ? " studied" : ""}${share && share < 1 ? " part" : ""}" style="--studied:${100 * share}%" data-cell="${i}"
    aria-label="${escapeHtml(`${c.mark}. ${c.title}: ${stateText(c)}`)}"`;
  return to ? `<a ${told} href="#/${encodeURIComponent(to.id)}">${escapeHtml(c.mark)}</a>`
    : `<button type="button" ${told}>${escapeHtml(c.mark)}</button>`;
}
const LEGEND = [["done", "розв'язано"], ["done studied", "є й дослідження"],
  ["done studied part", "дослідження не в усіх розв'язків"], ["near", "є схожа задача"],
  ["open", "ще ні"], ["aside", "не рахується: модель не потрібна"]]
  .map(([kind, text]) => `<span class="sign"><i class="tile ${kind}"></i>${text}</span>`).join("");

async function showProgress() {
  document.title = "Прогрес – Бібліотека розв'язків";
  const [tasks, plan] = await Promise.all([loadTasks(), loadPlan()]);
  view.className = "list";
  showSections("progress", tasks);
  const all = [];
  const parts = SECTIONS.map((section) => {
    const cells = planCells(section, plan, tasks);
    const counted = cells.filter((c) => c.counted).length;
    const done = cells.filter((c) => c.task).length;
    const rows = new Map();
    for (const c of cells) {
      const row = rowOf[section.id](c.mark);
      rows.set(row, (rows.get(row) || "") + tileHtml(c, all.push(c) - 1));
    }
    return `<section class="plan-part" id="plan-${section.id}">
      <div><h2>${section.short}</h2><p class="done-of"><b>${done}</b> з ${counted}</p>
        <span class="share"><i style="width:${counted ? (100 * done) / counted : 0}%"></i></span></div>
      <div class="rows">${[...rows].sort((a, b) => a[0] - b[0]).map(([, tiles]) => `<div class="tiles">${tiles}</div>`).join("")}</div>
    </section>`;
  });
  view.innerHTML = `<h1 class="unseen">Прогрес</h1><div class="plan">${parts.join("")}</div>
    <p class="told">${LEGEND}</p>`;
  const told = view.querySelector(".told");
  const tell = (e) => {
    const c = all[e.target.closest(".tile")?.dataset.cell];
    told.innerHTML = c ? `<b>${escapeHtml(c.mark)}</b><span>${escapeHtml(c.title)}</span><span class="muted">${escapeHtml(stateText(c))}</span>` : LEGEND;
  };
  const box = view.querySelector(".plan");
  for (const kind of ["pointerover", "focusin", "click"]) box.addEventListener(kind, tell);
  box.addEventListener("pointerleave", (e) => { if (e.pointerType === "mouse") told.innerHTML = LEGEND; });
}

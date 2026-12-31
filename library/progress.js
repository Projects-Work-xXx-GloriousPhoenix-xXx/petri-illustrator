// The page of the progress (#/progress): every place of the plan as a cell, those with a solution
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

// How a section's cells lie in rows, each with a name; the exam's in one, by the tickets.
const LEVELS = ["D", "B", "A"];
const planGroups = {
  labs: (mark) => [Number(mark.split(".")[0]), `Лабораторна ${mark.split(".")[0]}`],
  coursework: (mark) => [LEVELS.indexOf(mark[0]), `Рівень ${mark[0]}`],
  exam: () => [0, ""],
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
    return { ...p, task, near, counted: Boolean(task) || !p.aside, study: Boolean(task?.solutions.some(hasStudy)) };
  });
}

const TICK = "M4 10.5 8.2 14.5 16 6";
const STUDY = "M3 17h14M5.5 14v-4M10 14V4M14.5 14V8";
function cellHtml(c) {
  const kind = c.task ? "done" : c.near ? "near" : c.aside ? "aside" : "open";
  const note = c.task ? (c.study ? "є дослідження" : several(c.task) ? solutionsText(c.task) : "") : c.near ? `схожа – ${c.alike}` : c.aside;
  const inside = `<span class="cell-head"><b>${escapeHtml(c.mark)}</b>${
    c.study ? icon(STUDY, "1rem") : ""}${c.task ? icon(TICK, "1rem") : ""}</span>
    <span class="cell-title">${escapeHtml(c.title)}</span>${note ? `<span class="cell-note">${escapeHtml(note)}</span>` : ""}`;
  const to = c.task || c.near;
  return `<li>${to ? `<a class="cell ${kind}" href="#/${encodeURIComponent(to.id)}" title="${escapeHtml(c.title)}">${inside}</a>`
    : `<span class="cell ${kind}" title="${escapeHtml(c.title)}">${inside}</span>`}</li>`;
}

async function showProgress() {
  document.title = "Прогрес – Бібліотека розв'язків";
  const [tasks, plan] = await Promise.all([loadTasks(), loadPlan()]);
  view.className = "list";
  showSections("progress", tasks);
  const parts = SECTIONS.map((section) => {
    const cells = planCells(section, plan, tasks);
    const counted = cells.filter((c) => c.counted);
    const done = counted.filter((c) => c.task).length;
    const groups = new Map();
    for (const c of cells) {
      const [order, name] = planGroups[section.id](c.mark);
      if (!groups.has(order)) groups.set(order, { name, cells: [] });
      groups.get(order).cells.push(c);
    }
    return { section, all: counted.length, done, near: counted.filter((c) => c.near).length,
      studies: counted.filter((c) => c.study).length, groups: [...groups].sort((a, b) => a[0] - b[0]).map(([, g]) => g) };
  });
  const share = (n, all) => (all ? (100 * n) / all : 0);
  view.innerHTML = `
    <h1>Прогрес</h1>
    <div class="shares">${parts.map(({ section, all, done, near, studies }) => `
      <button type="button" class="share" data-to="${section.id}">
        <span class="share-head"><b>${section.short}</b><span>${done} з ${all}</span></span>
        <span class="share-bar"><i style="width:${share(done, all)}%"></i><i class="near" style="width:${share(near, all)}%"></i></span>
        <span class="muted">${Math.round(share(done, all))} %${studies ? ` · з дослідженням ${studies}` : ""}${near ? ` · схожих ${near}` : ""}</span>
      </button>`).join("")}</div>
    <p class="legend"><span><i class="cell done"></i>розв'язано</span><span><i class="cell near"></i>є схожа задача</span>
      <span><i class="cell open"></i>ще ні</span><span><i class="cell aside"></i>не рахується: модель не потрібна</span></p>
    ${parts.map(({ section, groups }) => `
      <section class="plan" id="plan-${section.id}"><h2>${escapeHtml(section.short)}</h2>${groups.map((g) => {
        const counted = g.cells.filter((c) => c.counted);
        return `${g.name ? `<h3>${escapeHtml(g.name)} <span class="count">${counted.filter((c) => c.task).length} з ${counted.length}</span></h3>` : ""}
        <ul class="cells">${g.cells.map(cellHtml).join("")}</ul>`;
      }).join("")}</section>`).join("")}`;
  view.querySelector(".shares").addEventListener("click", (e) => {
    const to = e.target.closest(".share")?.dataset.to;
    if (to) document.getElementById(`plan-${to}`).scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  });
}

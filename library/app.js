// The library of solutions: a list of tasks (#) and a page for each (#/<id>, and #/<id>/2 for its
// second solution).
// store.js reads the tasks; edit.js has the editor's pages.
"use strict";

const view = document.getElementById("view");

// The sections of the list; a task says which it is in with "section".
const SECTIONS = [
  { id: "labs", title: "Схеми з лабораторних" },
  { id: "coursework", title: "Теми з курсових" },
  { id: "exam", title: "Задачі з екзамену" },
];
const sectionOf = (t) => SECTIONS.find((s) => s.id === t.section) || SECTIONS[0];

// Dark by default; the switch in the header remembers the choice.
const themeButton = document.getElementById("theme");
function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  themeButton.textContent = theme === "dark" ? "Світла тема" : "Темна тема";
}
setTheme(localStorage.getItem("theme") === "light" ? "light" : "dark");
themeButton.addEventListener("click", () => {
  const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
  localStorage.setItem("theme", next);
  setTheme(next);
});

function escapeHtml(text) {
  return String(text).replace(/[&<>"']/g, (c) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
  })[c]);
}

// A small Markdown subset: paragraphs, "-" and "1." lists, ### headings, pipe tables,
// **bold**, *italic* and `code`.
function inline(text) {
  return escapeHtml(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/\*([^*]+)\*/g, "<em>$1</em>");
}

function markdown(source) {
  const out = [];
  for (const block of String(source || "").trim().split(/\n\s*\n/)) {
    const lines = block.split("\n");
    if (/^#{1,6}\s/.test(lines[0])) {
      const level = Math.min(lines[0].match(/^#+/)[0].length + 1, 6);
      out.push(`<h${level}>${inline(lines[0].replace(/^#+\s*/, ""))}</h${level}>`);
    } else if (lines.every((l) => /^\s*[-*]\s/.test(l))) {
      out.push("<ul>" + lines.map((l) => `<li>${inline(l.replace(/^\s*[-*]\s/, ""))}</li>`).join("") + "</ul>");
    } else if (lines.every((l) => /^\s*\d+[.)]\s/.test(l))) {
      out.push("<ol>" + lines.map((l) => `<li>${inline(l.replace(/^\s*\d+[.)]\s/, ""))}</li>`).join("") + "</ol>");
    } else if (lines.length >= 2 && lines.every((l) => l.trim().startsWith("|"))) {
      const cells = (l) => l.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
      const rows = lines.filter((l) => !/^\s*\|[\s:|-]+\|\s*$/.test(l)).map(cells);
      const [head, ...body] = rows;
      out.push(
        "<table><thead><tr>" + head.map((c) => `<th>${inline(c)}</th>`).join("") + "</tr></thead><tbody>" +
        body.map((r) => "<tr>" + r.map((c) => `<td>${inline(c)}</td>`).join("") + "</tr>").join("") +
        "</tbody></table>",
      );
    } else {
      out.push(`<p>${lines.map(inline).join("<br>")}</p>`);
    }
  }
  return out.join("\n");
}

// "B11" of the level and the number, or a mark of another form.
const markOf = (t) => t.label || `${t.level}${t.number ?? ""}`;
const several = (t) => t.solutions.length > 1;
const ticketOf = (place) => Number(place.split(".")[0]);
const byTicket = (a, b) => ticketOf(a) - ticketOf(b) || a.localeCompare(b);

function badges(t) {
  return (several(t) ? `<span class="tag strong">${t.solutions.length} ${t.solutions.length < 5 ? "розв'язки" : "розв'язків"}</span>` : "") +
    t.tags.map((g) => `<span class="tag">${escapeHtml(g)}</span>`).join("");
}

// The filters over a section's list: a group is shown when it tells its tasks apart. Within a
// group any of the chosen values fits, and a task must fit every group.
const FILTERS = [
  { title: "Рівень", of: (t) => (t.level ? [t.level] : []) },
  { title: "Номер", of: (t) => (t.number ? [t.number] : []) },
  { title: "Білет", of: (t) => t.tickets.map(ticketOf) },
  { title: "Розв'язки", of: (t) => (several(t) ? ["Кілька"] : []) },
  { title: "Теги", of: (t) => t.tags },
];
const inOrder = (a, b) => (typeof a === "number" ? a - b : a.localeCompare(b, "uk"));

async function showList(section) {
  document.title = `${section.title} — Бібліотека розв'язків`;
  const all = await loadTasks();
  const tasks = all.filter((t) => sectionOf(t) === section).sort((a, b) =>
    a.level.localeCompare(b.level) || (a.number ?? Infinity) - (b.number ?? Infinity) ||
    markOf(a).localeCompare(markOf(b), "uk", { numeric: true }) || a.title.localeCompare(b.title, "uk") || 0);
  const tabs = SECTIONS.map((s) => {
    const count = all.filter((t) => sectionOf(t) === s).length;
    return `<a class="tab${s === section ? " active" : ""}" href="#/${s.id}">${escapeHtml(s.title)} <span class="count">${count}</span></a>`;
  }).join("");
  const groups = FILTERS.map((f) => ({ ...f, chosen: new Set(), values: [...new Set(tasks.flatMap(f.of))].sort(inOrder) }))
    .filter((g) => g.values.some((v) => tasks.some((t) => !g.of(t).includes(v))));
  view.innerHTML = `
    <nav class="tabs">${tabs}</nav>
    <input id="filter" class="filter" type="search" placeholder="Пошук за назвою, умовою чи тегом">
    <div class="groups" id="groups">${groups.map((g, i) => `
      <div class="group" role="group" aria-label="${g.title}"><span class="group-title">${g.title}</span>
        ${g.values.map((v, k) => `<button type="button" class="chip" aria-pressed="false" data-group="${i}" data-value="${k}">${escapeHtml(v)}</button>`).join("")}
      </div>`).join("")}</div>
    <ul class="cards" id="cards"></ul>
    <p class="muted" id="empty" hidden>${tasks.length ? "Нічого не знайдено." : "Тут поки нічого немає."}</p>`;
  const list = document.getElementById("cards");
  const search = document.getElementById("filter");
  const draw = () => {
    const q = search.value.trim().toLowerCase();
    const shown = tasks.filter((t) =>
      groups.every((g) => !g.chosen.size || g.of(t).some((v) => g.chosen.has(v))) &&
      (!q || [t.title, markOf(t), t.condition, ...t.tags, ...t.solutions.map((s) => s.name)].join(" ").toLowerCase().includes(q)));
    list.innerHTML = shown.map((t) => {
      const [first] = t.solutions;
      const picture = first && first.pictures[0];
      const mark = markOf(t);
      return `<li class="card"><a href="#/${encodeURIComponent(t.id)}">
        ${picture ? `<span class="thumb"><img src="${escapeHtml(first.file(picture.file))}" alt="" loading="lazy"></span>` : ""}
        <span class="card-text">
          ${mark ? `<span class="label">${escapeHtml(mark)}</span>` : ""}
          <span class="card-title">${escapeHtml(t.title)}</span>
          ${t.tickets.length ? `<span class="muted small">${ticketsText(t)}</span>` : ""}
          <span class="tags">${badges(t)}</span>
        </span></a></li>`;
    }).join("");
    document.getElementById("empty").hidden = shown.length > 0;
  };
  search.addEventListener("input", draw);
  document.getElementById("groups").addEventListener("click", (e) => {
    const chip = e.target.closest(".chip");
    if (!chip) return;
    const group = groups[chip.dataset.group];
    const value = group.values[chip.dataset.value];
    const on = !group.chosen.delete(value);
    if (on) group.chosen.add(value);
    chip.setAttribute("aria-pressed", on);
    draw();
  });
  draw();
}

// "Білети: 3 (завд. 1), 40 (завд. 2)"
const ticketsText = (t) => `${t.tickets.length > 1 ? "Білети" : "Білет"}: ` +
  [...t.tickets].sort(byTicket).map((p) => p.split(".")).map(([ticket, place]) => `${escapeHtml(ticket)} (завд. ${escapeHtml(place)})`).join(", ");

function solutionHtml(t, s) {
  const pictures = s.pictures.map((p) => `
    <figure><a href="${escapeHtml(s.file(p.file))}" target="_blank" rel="noopener">
      <img src="${escapeHtml(s.file(p.file))}" alt="${escapeHtml(p.caption || t.title)}"></a>
      ${p.caption ? `<figcaption>${escapeHtml(p.caption)}</figcaption>` : ""}</figure>`).join("");
  const answers = s.answers.length ? `
    <section><h2>Відповіді</h2>
      <table class="answers"><thead><tr><th>Що визначити</th><th>Результат</th><th>Перевірка</th></tr></thead>
      <tbody>${s.answers.map((a) => `<tr><td>${inline(a.question)}</td><td class="num">${inline(a.answer)}</td><td class="muted">${inline(a.check || "")}</td></tr>`).join("")}</tbody></table>
      ${s.simulation ? `<p class="muted">${inline(s.simulation)}</p>` : ""}
    </section>` : "";
  return `
    <section><h2>Схема</h2>${pictures}
      <p><a class="button" href="${escapeHtml(s.download)}" download>Завантажити ${escapeHtml(s.model)}</a>
      <span class="muted">файл моделі для Petri Illustrator</span></p>
    </section>
    ${s.text ? `<section><h2>Як побудована модель</h2>${markdown(s.text)}</section>` : ""}
    ${answers}`;
}

async function showTask(id, chosen) {
  const t = (await loadTasks()).find((one) => one.id === id);
  if (!t) throw new Error(`немає задачі «${id}»`);
  document.title = `${t.title} — Бібліотека розв'язків`;
  const section = sectionOf(t);
  const mark = markOf(t);
  const at = Math.min(Math.max(Number(chosen) || 1, 1), t.solutions.length) - 1;
  const tabs = several(t) ? `
    <h2 class="solutions-title" id="solutions">Розв'язки</h2>
    <nav class="tabs" aria-label="Розв'язки">${t.solutions.map((s, i) =>
      `<a class="tab${i === at ? " active" : ""}"${i === at ? ` aria-current="page"` : ""} href="#/${encodeURIComponent(id)}/${i + 1}">${escapeHtml(s.name || `Розв'язок ${i + 1}`)}</a>`).join("")}</nav>` : "";
  view.innerHTML = `
    <p><a href="#/${section.id}">← ${escapeHtml(section.title)}</a>
      ${session.get() ? `· <a href="#/edit/${encodeURIComponent(id)}">Змінити</a>` : ""}</p>
    <article class="task">
      <h1>${mark ? `<span class="label">${escapeHtml(mark)}</span> ` : ""}${escapeHtml(t.title)}</h1>
      ${t.tickets.length ? `<p class="muted small">${ticketsText(t)}</p>` : ""}
      <div class="tags">${badges(t)}</div>
      <section><h2>Умова</h2>${markdown(t.condition)}</section>
      ${tabs}
      ${t.solutions.length ? solutionHtml(t, t.solutions[at]) : ""}
    </article>`;
}

let page = "";
async function route() {
  const [id, more] = location.hash.replace(/^#\/?/, "").split("/").map(decodeURIComponent);
  const section = SECTIONS.find((s) => s.id === id);
  // Another solution of the same task: the page stays where it is.
  const same = id === page && more;
  page = id;
  try {
    if (id === "login") showLogin();
    else if (id === "new") await showEditor();
    else if (id === "edit") await showEditor(more);
    else await (id && !section ? showTask(id, more) : showList(section || SECTIONS[0]));
  } catch (e) {
    view.innerHTML = `<p><a href="#">← До списку</a></p><p class="error">Не вдалося завантажити: ${escapeHtml(e.message)}</p>`;
  }
  showAccount();
  if (!same) window.scrollTo(0, 0);
}

// The editor's links in the header.
const account = document.getElementById("account");
function showAccount() {
  account.innerHTML = session.get()
    ? `<a href="#/new">Додати задачу</a> <button class="theme" type="button">Вийти</button>`
    : `<a href="#/login">Увійти</a>`;
  account.querySelector("button")?.addEventListener("click", async () => {
    await signOut().catch(() => {});
    location.hash = "#";
    route();
  });
}

window.addEventListener("hashchange", route);
route();

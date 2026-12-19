// The library of solutions: a list of tasks (#) and a page for each (#/<id>).
// Tasks are listed in tasks.json; each lives in tasks/<id>/ with task.json, the model and its
// pictures.
"use strict";

const view = document.getElementById("view");

// The sections of the list; a task says which it is in with "section".
const SECTIONS = [
  { id: "labs", title: "Схеми з лабораторних" },
  { id: "coursework", title: "Теми з курсових" },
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
const cache = new Map();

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

async function getJson(url) {
  if (!cache.has(url)) {
    cache.set(url, fetch(url).then((r) => {
      if (!r.ok) throw new Error(`${url}: ${r.status}`);
      return r.json();
    }));
  }
  return cache.get(url);
}

const task = (id) => getJson(`tasks/${encodeURIComponent(id)}/task.json`);

async function showList(section) {
  document.title = `${section.title} — Бібліотека розв'язків`;
  const ids = await getJson("tasks.json");
  const all = await Promise.all(ids.map(async (id) => ({ id, ...(await task(id)) })));
  const tasks = all.filter((t) => sectionOf(t) === section);
  const tabs = SECTIONS.map((s) => {
    const count = all.filter((t) => sectionOf(t) === s).length;
    return `<a class="tab${s === section ? " active" : ""}" href="#/${s.id}">${escapeHtml(s.title)} <span class="count">${count}</span></a>`;
  }).join("");
  view.innerHTML = `
    <nav class="tabs">${tabs}</nav>
    <input id="filter" class="filter" type="search" placeholder="Пошук за назвою, умовою чи тегом">
    <ul class="cards" id="cards"></ul>
    <p class="muted" id="empty" hidden>${tasks.length ? "Нічого не знайдено." : "Тут поки нічого немає."}</p>`;
  const list = document.getElementById("cards");
  const draw = (query) => {
    const q = query.trim().toLowerCase();
    const shown = tasks.filter((t) =>
      !q || [t.title, t.label, t.condition, ...(t.tags || [])].join(" ").toLowerCase().includes(q));
    list.innerHTML = shown.map((t) => {
      const picture = t.pictures && t.pictures[0];
      return `<li class="card"><a href="#/${encodeURIComponent(t.id)}">
        ${picture ? `<span class="thumb"><img src="tasks/${encodeURIComponent(t.id)}/${encodeURIComponent(picture.file)}" alt="" loading="lazy"></span>` : ""}
        <span class="card-text">
          ${t.label ? `<span class="label">${escapeHtml(t.label)}</span>` : ""}
          <span class="card-title">${escapeHtml(t.title)}</span>
          <span class="tags">${(t.tags || []).map((g) => `<span class="tag">${escapeHtml(g)}</span>`).join("")}</span>
        </span></a></li>`;
    }).join("");
    document.getElementById("empty").hidden = shown.length > 0;
  };
  document.getElementById("filter").addEventListener("input", (e) => draw(e.target.value));
  draw("");
}

async function showTask(id) {
  const t = await task(id);
  const base = `tasks/${encodeURIComponent(id)}/`;
  document.title = `${t.title} — Бібліотека розв'язків`;
  const pictures = (t.pictures || []).map((p) => `
    <figure><a href="${base}${encodeURIComponent(p.file)}" target="_blank" rel="noopener">
      <img src="${base}${encodeURIComponent(p.file)}" alt="${escapeHtml(p.caption || t.title)}"></a>
      ${p.caption ? `<figcaption>${escapeHtml(p.caption)}</figcaption>` : ""}</figure>`).join("");
  const answers = (t.answers || []).length ? `
    <section><h2>Відповіді</h2>
      <table class="answers"><thead><tr><th>Що визначити</th><th>Результат</th><th>Перевірка</th></tr></thead>
      <tbody>${t.answers.map((a) => `<tr><td>${inline(a.question)}</td><td class="num">${inline(a.answer)}</td><td class="muted">${inline(a.check || "")}</td></tr>`).join("")}</tbody></table>
      ${t.simulation ? `<p class="muted">${inline(t.simulation)}</p>` : ""}
    </section>` : "";
  const section = sectionOf(t);
  view.innerHTML = `
    <p><a href="#/${section.id}">← ${escapeHtml(section.title)}</a></p>
    <article class="task">
      <h1>${t.label ? `<span class="label">${escapeHtml(t.label)}</span> ` : ""}${escapeHtml(t.title)}</h1>
      <div class="tags">${(t.tags || []).map((g) => `<span class="tag">${escapeHtml(g)}</span>`).join("")}</div>
      <section><h2>Умова</h2>${markdown(t.condition)}</section>
      <section><h2>Схема</h2>${pictures}
        <p><a class="button" href="${base}${encodeURIComponent(t.model)}" download>Завантажити ${escapeHtml(t.model)}</a>
        <span class="muted">файл моделі для Petri Illustrator</span></p>
      </section>
      ${t.solution ? `<section><h2>Як побудована модель</h2>${markdown(t.solution)}</section>` : ""}
      ${answers}
    </article>`;
}

async function route() {
  const id = decodeURIComponent(location.hash.replace(/^#\/?/, ""));
  const section = SECTIONS.find((s) => s.id === id);
  try {
    await (id && !section ? showTask(id) : showList(section || SECTIONS[0]));
  } catch (e) {
    view.innerHTML = `<p><a href="#">← До списку</a></p><p class="error">Не вдалося завантажити: ${escapeHtml(e.message)}</p>`;
  }
  window.scrollTo(0, 0);
}

window.addEventListener("hashchange", route);
route();

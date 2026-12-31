// The library of solutions: a list of tasks (#) and a page for each (#/<id>, and #/<id>/2 for its
// second solution, #/<id>/2/study for the study of it).
// store.js reads the tasks; glyph.js has their small drawings and the hearts;
// study.js shows the studies, runs.js reads the results of runs for them and charts.js draws these;
// blocks.js is the form of a study; edit.js has the editor's pages; canvas.js shows the drawings;
// templates.js has the pages of the templates; progress.js tells how much of the plan is solved.
"use strict";

const view = document.getElementById("view");

// The sections of the list; a task says which it is in with "section".
const SECTIONS = [
  { id: "labs", short: "Лабораторні", title: "Схеми з лабораторних" },
  { id: "coursework", short: "Курсові", title: "Теми з курсових" },
  { id: "exam", short: "Екзамен", title: "Задачі з екзамену" },
];
const sectionOf = (t) => SECTIONS.find((s) => s.id === t.section) || SECTIONS[0];

// Dark by default; the switch in the header remembers the choice.
const themeButton = document.getElementById("theme");
function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  const title = theme === "dark" ? "Світла тема" : "Темна тема";
  themeButton.innerHTML = `<svg viewBox="0 0 20 20" width="1.25rem" height="1.25rem" aria-hidden="true">${theme === "dark"
    ? `<circle cx="10" cy="10" r="3.6" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M10 1.5v2.6M10 15.9v2.6M1.5 10h2.6M15.9 10h2.6M4 4l1.8 1.8M14.2 14.2 16 16M16 4l-1.8 1.8M5.8 14.2 4 16" stroke="currentColor" stroke-width="1.8"/>`
    : `<path d="M16.5 12.2A7 7 0 0 1 7.8 3.5a7 7 0 1 0 8.7 8.7z" fill="none" stroke="currentColor" stroke-width="1.8"/>`}</svg>`;
  themeButton.title = title;
  themeButton.setAttribute("aria-label", title);
}
setTheme(localStorage.getItem("theme") === "light" ? "light" : "dark");
themeButton.addEventListener("click", () => {
  const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
  localStorage.setItem("theme", next);
  setTheme(next);
  // The pictures shown are drawn for the theme.
  document.querySelectorAll("img[data-picture][src]").forEach((img) => setPicture(img, img.dataset.picture));
  document.querySelectorAll(".chart-box").forEach((box) => box.redraw());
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
  // A heading ends at its line, with or without an empty one after it.
  for (const block of String(source || "").trim().replace(/^(#{1,6}\s.*)$/gm, "$1\n").split(/\n\s*\n/)) {
    const lines = block.trim().split("\n");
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

// The places of a lab task, [lab, task] each: one condition may be set in several labs, "5.2, 7.2".
// The mark of a single one may also be in words: "Лаб. 5, завд. 1".
function labPlaces(t) {
  if (t.section !== "labs") return [];
  const places = t.label.match(/\d+\.\d+/g) || [t.label.match(/^\D*(\d+)\D+(\d+)\D*$/)?.slice(1).join(".")].filter(Boolean);
  return [...new Set(places)].map((p) => p.split(".").map(Number)).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
}
// "B11" of the level and the number, "5.2, 7.2" of a lab task, or a mark of another form.
const markOf = (t) => labPlaces(t).map((p) => p.join(".")).join(", ") || t.label || `${t.level}${t.number ?? ""}`;
const marksOf = (t) => markOf(t).split(", ").filter(Boolean);
// Each mark leads to its section's list with the mark in the search.
function markHtml(t) {
  const { id } = sectionOf(t);
  const marks = marksOf(t).map((mark) => {
    const title = id === "labs" && /^\d+\.\d+$/.test(mark) ? `Лабораторна ${mark.replace(".", ", завдання ")}` : `Знайти ${mark}`;
    return `<a class="label" href="${listAddress(id, mark)}" title="${escapeHtml(title)}">${escapeHtml(mark)}</a>`;
  });
  return marks.length ? `<span class="marks">${marks.join("")}</span>` : "";
}
const listAddress = (section, asked) => `#/${section}${asked ? `/${encodeURIComponent(asked)}` : ""}`;
const several = (t) => t.solutions.length > 1;
const ticketOf = (place) => Number(place.split(".")[0]);
const byTicket = (a, b) => ticketOf(a) - ticketOf(b) || a.localeCompare(b);

const solutionsText = (t) => (several(t) ? `${t.solutions.length} ${t.solutions.length < 5 ? "розв'язки" : "розв'язків"}` : "");

// The sections in the header, with how many tasks each has once they are read.
const sections = document.getElementById("sections");
function showSections(active, tasks, templates) {
  sections.innerHTML = SECTIONS.map((s) => `<a href="#/${s.id}"${s === active ? ` aria-current="true"` : ""}>${s.short}${
    tasks ? ` <span class="count">${tasks.filter((t) => sectionOf(t) === s).length}</span>` : ""}</a>`).join("") +
    `<a class="apart" href="#/progress"${active === "progress" ? ` aria-current="true"` : ""}>Прогрес</a>
    <a href="#/templates"${active === "templates" ? ` aria-current="true"` : ""}>Шаблони${
      templates === undefined ? "" : ` <span class="count">${templates}</span>`}</a>`;
}
showSections();

// The filters over a section's list: a group is shown when it tells its tasks apart. Within a
// group any of the chosen values fits, and a task must fit every group.
const FILTERS = [
  { title: "Рівень", of: (t) => (t.level ? [t.level] : []) },
  { title: "Номер", of: (t) => (t.number ? [t.number] : []) },
  { title: "Лабораторна", of: (t) => [...new Set(labPlaces(t).map(([lab]) => lab))] },
  { title: "Білет", of: (t) => t.tickets.map(ticketOf) },
  { title: "Розв'язки", of: (t) => (several(t) ? ["Кілька розв'язків"] : []) },
  { title: "Теги", of: (t) => t.tags },
];
const inOrder = (a, b) => (typeof a === "number" ? a - b : a.localeCompare(b, "uk"));

// What each section's list was left with, to come back from a task to the same: the words of the
// search, the values chosen in the filters and the place on the page. `asked` are the words that
// came with the address, as #/labs/5.3, for as long as the search has them.
const left = Object.fromEntries(SECTIONS.map((s) => [s.id, { search: "", asked: "", chosen: {}, scroll: 0 }]));
function ask(section, asked = "") {
  const was = left[section.id];
  if (was.asked !== asked) Object.assign(was, { search: asked, asked, chosen: {}, scroll: 0 });
}

async function showList(section) {
  document.title = `${section.title} – Бібліотека розв'язків`;
  const all = await loadTasks();
  const tasks = all.filter((t) => sectionOf(t) === section).sort((a, b) =>
    a.level.localeCompare(b.level) || (a.number ?? Infinity) - (b.number ?? Infinity) ||
    markOf(a).localeCompare(markOf(b), "uk", { numeric: true }) || a.title.localeCompare(b.title, "uk") || 0);
  view.className = "list";
  showSections(section, all);
  if (!tasks.length) {
    view.innerHTML = `
      <h1>${escapeHtml(section.title)}</h1>
      <div class="nothing">
        <svg viewBox="0 0 44 24" width="6.875rem" height="3.75rem" aria-hidden="true"><path d="M20 12h12m-4-3.5 4 3.5-4 3.5M37 3v18" fill="none" stroke="currentColor" stroke-width="1.5"/><circle cx="11" cy="12" r="8.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-dasharray="3 2"/></svg>
        <p>Тут поки нічого немає.</p>
        ${session.get() ? `<a class="button" href="#/new">Додати задачу</a>` : ""}
      </div>`;
    return;
  }
  const was = left[section.id];
  const groups = FILTERS.map((f) => ({ ...f, values: [...new Set(tasks.flatMap(f.of))].sort(inOrder) }))
    .filter((g) => g.values.some((v) => tasks.some((t) => !g.of(t).includes(v))))
    .map((g) => ({ ...g, chosen: new Set(g.values.filter((v) => was.chosen[g.title]?.has(v))) }));
  view.innerHTML = `
    <h1>${escapeHtml(section.title)}</h1>
    <div class="toolbar" id="groups">
      <input id="filter" class="filter" type="search" aria-label="Пошук" placeholder="Пошук за назвою, умовою чи тегом">
      ${groups.map((g, i) => {
        const chips = g.values.map((v, k) => `<button type="button" class="chip" aria-pressed="false" data-group="${i}" data-value="${k}">${escapeHtml(v)}</button>`);
        // One value needs no menu: its button is the filter.
        return chips.length === 1 ? chips[0] : `
          <details class="menu"><summary>${g.title}<span class="count" hidden></span></summary><div>${chips.join("")}</div></details>`;
      }).join("")}
      <button type="button" class="quiet" id="reset" hidden>Скинути</button>
    </div>
    <ul class="cards${tasks.length === 1 ? " single" : ""}" id="cards"></ul>
    <p class="muted" id="empty" hidden>Нічого не знайдено.</p>`;
  const list = document.getElementById("cards");
  const search = document.getElementById("filter");
  const bar = document.getElementById("groups");
  const reset = document.getElementById("reset");
  search.value = was.search;
  const draw = () => {
    was.search = search.value;
    was.chosen = Object.fromEntries(groups.map((g) => [g.title, g.chosen]));
    if (was.asked && was.search !== was.asked) {
      was.asked = "";
      history.replaceState(null, "", listAddress(section.id));
    }
    const q = search.value.trim().toLowerCase();
    // A whole mark finds its own tasks only: "B1" is not "B12".
    const marked = tasks.filter((t) => marksOf(t).some((mark) => mark.toLowerCase() === q));
    const shown = tasks.filter((t) =>
      groups.every((g) => !g.chosen.size || g.of(t).some((v) => g.chosen.has(v))) &&
      (!q || (marked.length ? marked.includes(t) : [t.title, markOf(t), t.label, t.condition, ...t.tags, ...t.solutions.map((s) => s.name)].join(" ").toLowerCase().includes(q))));
    list.innerHTML = shown.map((t) => {
      const [first] = t.solutions;
      // The outline of the net; a task without one shows its picture.
      const glyph = glyphHtml(t.glyph);
      const picture = !glyph && first && mainPicture(first);
      return `<li><article class="card">
        <span class="thumb${glyph ? " drawn" : ""}">${glyph}${picture ? `<img data-picture="${escapeHtml(first.file(picture.file))}" alt="">` : ""}</span>
        <span class="card-text">
          <span class="card-head">${markHtml(t)}<span class="muted">${solutionsText(t)}</span></span>
          <a class="card-title" href="#/${encodeURIComponent(t.id)}">${escapeHtml(t.title)}</a>
          ${t.tickets.length ? `<span class="muted">${ticketsText(t)}</span>` : ""}
          <span class="excerpt">${escapeHtml(plain(t.condition))}</span>
          <span class="card-foot"><span class="muted">${t.tags.map(escapeHtml).join(" · ")}</span>${heartHtml(t)}</span>
        </span></article></li>`;
    }).join("");
    showHearts();
    list.querySelectorAll("[data-picture]").forEach((img) => nearWindow.observe(img));
    document.getElementById("empty").hidden = shown.length > 0;
    reset.hidden = !q && !groups.some((g) => g.chosen.size);
    bar.querySelectorAll(".chip").forEach((c) => {
      const g = groups[c.dataset.group];
      c.setAttribute("aria-pressed", g.chosen.has(g.values[c.dataset.value]));
    });
    bar.querySelectorAll(".menu").forEach((m) => {
      const count = m.querySelector(".count");
      count.textContent = m.querySelectorAll("[aria-pressed=true]").length;
      count.hidden = count.textContent === "0";
    });
  };
  search.addEventListener("input", draw);
  bar.addEventListener("click", (e) => {
    const chip = e.target.closest(".chip");
    if (chip) {
      const { chosen, values } = groups[chip.dataset.group];
      const value = values[chip.dataset.value];
      if (!chosen.delete(value)) chosen.add(value);
    } else if (e.target === reset) {
      groups.forEach((g) => g.chosen.clear());
      search.value = "";
      search.focus();
    } else return;
    draw();
  });
  list.addEventListener("click", () => { was.scroll = window.scrollY; });
  draw();
}

// The words of a Markdown text, for the few lines of a card.
const plain = (source) => source.replace(/[*`#|]/g, "").replace(/\s+/g, " ").trim().slice(0, 2000);

// "Білети: 3 (завд. 1), 40 (завд. 2)"
const ticketsText = (t) => `${t.tickets.length > 1 ? "Білети" : "Білет"}: ` +
  [...t.tickets].sort(byTicket).map((p) => p.split(".")).map(([ticket, place]) => `${escapeHtml(ticket)} (завд. ${escapeHtml(place)})`).join(", ");

function solutionHtml(s) {
  return `
    ${s.answers.length ? `<section><h2>Відповіді</h2>
      <dl class="answers">${s.answers.map((a) => `<div><dt>${inline(a.question)}${a.check ? `<small>${inline(a.check)}</small>` : ""}</dt><dd>${inline(a.answer)}</dd></div>`).join("")}</dl>
      ${s.simulation ? `<p class="muted">${inline(s.simulation)}</p>` : ""}</section>` : ""}
    ${s.text ? `<section><h2>Як побудована модель</h2>${markdown(s.text)}</section>` : ""}`;
}

async function showTask(id, chosen, part) {
  const all = await loadTasks();
  const t = all.find((one) => one.id === id);
  if (!t) throw new Error(`немає задачі «${id}»`);
  document.title = `${t.title} – Бібліотека розв'язків`;
  const section = sectionOf(t);
  const at = Math.min(Math.max(Number(chosen) || 1, 1), t.solutions.length) - 1;
  const solution = t.solutions[at];
  const tabs = several(t) ? `
      <nav class="segments solutions-of" aria-label="Розв'язки">${t.solutions.map((s, i) =>
        `<a${i === at ? ` aria-current="page"` : ""} href="#/${encodeURIComponent(id)}/${i + 1}">${escapeHtml(s.name || `Розв'язок ${i + 1}`)}</a>`).join("")}</nav>` : "";
  showSections(section, all);
  const address = `#/${encodeURIComponent(id)}/${at + 1}`;
  const study = part === "study" && solution && hasStudy(solution);
  const parts = solution && hasStudy(solution) ? `
      <nav class="segments parts-of" aria-label="Частини розв'язку"><a href="${address}">Модель</a><a href="${address}/study">Дослідження</a></nav>` : "";
  // The other part of the same solution comes under the same head.
  const of = `${id}/${at}`;
  let about = view.querySelector(".about");
  if (about?.dataset.of !== of) {
    view.className = "task";
    view.innerHTML = `
    <div class="about">
      <p class="crumbs"><a class="link back" href="${listAddress(section.id, left[section.id].asked)}">${escapeHtml(section.title)}</a>
        ${session.get() ? `<a class="link" href="#/edit/${encodeURIComponent(id)}${chosen && several(t) ? `/${at + 1}` : ""}">Змінити</a>` : ""}</p>
      <div class="named"><div>
        ${markHtml(t)}
        <h1>${escapeHtml(t.title)}</h1>
        ${t.tickets.length ? `<p class="muted">${ticketsText(t)}</p>` : ""}
        <p class="muted">${t.tags.map(escapeHtml).join(" · ")}</p>
        ${heartHtml(t)}
      </div>${glyphHtml(t.glyph)}</div>
      ${tabs}${parts}
      <div class="words-of"></div>
    </div>`;
    about = view.querySelector(".about");
    about.dataset.of = of;
    showHearts();
  }
  about.querySelectorAll(".parts-of a").forEach((a, i) => (i === Number(study) ? a.setAttribute("aria-current", "page") : a.removeAttribute("aria-current")));
  about.querySelectorAll(".solutions-of a").forEach((a, i) => { a.hash = `/${encodeURIComponent(id)}/${i + 1}${study && hasStudy(t.solutions[i]) ? "/study" : ""}`; });
  while (about.nextSibling) about.nextSibling.remove();
  const words = about.querySelector(".words-of");
  if (study) {
    const pane = document.createElement("section");
    pane.className = "canvas charts";
    pane.setAttribute("aria-label", "Дослідження");
    about.after(pane);
    words.className = "words-of study";
    showStudy(words, pane, solution.study);
    return;
  }
  words.className = "words-of";
  words.innerHTML = `<section><h2>Умова</h2>${markdown(t.condition)}</section>`;
  if (!solution) return;
  about.insertAdjacentHTML("afterend", `${canvasHtml(t, solution)}<div class="rest">${solutionHtml(solution)}</div>`);
  startCanvas(t, solution);
}

let page = "";
let pagePart;
let beforeLogin = "#";
async function route() {
  const [id, more, part] = location.hash.replace(/^#\/?/, "").split("/").map(decodeURIComponent);
  const section = SECTIONS.find((s) => s.id === id);
  // Another solution of the same task: the page stays where it is.
  const same = id === page && more && id !== "templates" && !section && part === pagePart;
  [page, pagePart] = [id, part];
  if (id !== "login") beforeLogin = location.hash || "#";
  leaveCanvas();
  if (["login", "new", "edit", "new-template"].includes(id)) {
    view.className = "form-page";
    showSections();
  }
  try {
    if (id === "login") showLogin();
    else if (id === "new") await showEditor();
    else if (id === "edit") await showEditor(more, part);
    else if (id === "new-template") await showTemplateEditor();
    else if (id === "templates") await (more ? showTemplateEditor(more) : showTemplates());
    else if (id === "progress") await showProgress();
    else if (id && !section) await showTask(id, more, part);
    else {
      ask(section || SECTIONS[0], more);
      await showList(section || SECTIONS[0]);
    }
  } catch (e) {
    view.className = "list";
    view.innerHTML = `<p><a class="link back" href="#">До списку</a></p><p class="error">Не вдалося завантажити: ${escapeHtml(e.message)}</p>`;
  }
  showAccount();
  const list = left[(id ? section : SECTIONS[0])?.id];
  if (!same) window.scrollTo(0, list ? list.scroll : 0);
  if (list) list.scroll = 0;
}

// The editor's links in the header.
const account = document.getElementById("account");
function showAccount() {
  const [to, what] = page === "templates" ? ["new-template", "Додати шаблони"] : ["new", "Додати задачу"];
  account.innerHTML = session.get()
    ? `<a class="icon" href="#/${to}" title="${what}" aria-label="${what}">${icon(ICONS.add)}</a>
      <button class="icon" type="button" title="Вийти" aria-label="Вийти">${icon(ICONS.leave)}</button>`
    : `<a class="icon" href="#/login" title="Увійти" aria-label="Увійти">${icon(ICONS.enter)}</a>`;
  account.querySelector("button")?.addEventListener("click", async () => {
    await signOut().catch(() => {});
    location.hash = "#";
    route();
  });
}

// A filter's menu closes when another opens, by a click elsewhere and by Escape.
document.addEventListener("click", (e) => {
  document.querySelectorAll(".menu[open]").forEach((m) => { if (!m.contains(e.target)) m.open = false; });
});
document.addEventListener("keydown", (e) => {
  const open = document.querySelector(".menu[open]");
  if (e.key !== "Escape" || !open) return;
  open.open = false;
  open.querySelector("summary").focus();
});

window.addEventListener("hashchange", route);
route();

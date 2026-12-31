// The templates of Petri objects: their list (#/templates), and for the editor adding them from a
// library file of the program (#/new-template) and changing one (#/templates/<name>).
"use strict";

const FILE_FORMAT = "petri-illustrator-library";
const templateStore = { list: null };

function loadTemplates() {
  templateStore.list ||= request("/rest/v1/library_templates?select=*&order=name", { signal: AbortSignal.timeout(10000) })
    .catch((e) => { templateStore.list = null; throw e; });
  return templateStore.list;
}

const templateAddress = (name) => `/rest/v1/library_templates?name=eq.${encodeURIComponent(name)}`;

// The names of the templates `template` holds instances of.
const usedBy = (template) =>
  [...new Set((template.net.objects || []).map((o) => o.template).filter(Boolean))];

// Of a library file: each template that no other holds, as a file of its own with those it is made
// of before it, and its picture.
function wholeTemplates(file) {
  if (!file || file.format !== FILE_FORMAT || !Array.isArray(file.templates)) {
    throw new Error("це не файл бібліотеки шаблонів. Його записує програма: Library → Export templates");
  }
  const byName = new Map(file.templates.map((t) => [t.name, t]));
  const inner = new Set(file.templates.flatMap(usedBy));
  const withInner = (name, found = []) => {
    const template = byName.get(name);
    if (!template) throw new Error(`у файлі немає шаблону «${name}», який є частиною іншого`);
    if (found.includes(template)) return found;
    usedBy(template).forEach((n) => withInner(n, found));
    return found.includes(template) ? found : [...found, template];
  };
  return file.templates.filter((t) => !inner.has(t.name)).map((t) => {
    let templates = [];
    for (const n of usedBy(t)) templates = withInner(n, templates);
    templates = [...templates, t];
    return {
      name: t.name,
      file: { format: file.format, version: file.version, templates },
      picture: file.pictures?.[t.name] || "",
    };
  });
}

// The places a template gets from outside are grey in its picture: here they are dashed, as in the
// program.
const dashed = (svg) => svg.replace(/(<circle [^>]*fill=")#c8c8c8"/g, '$1#ffffff" stroke-dasharray="5 4"');

// An SVG in an <img> cannot run scripts. The style shows the one for the theme.
const drawn = new Map();
function pictureHtml(svg) {
  if (!svg) return "";
  if (!drawn.has(svg)) {
    const own = dashed(svg);
    drawn.set(svg, `<img class="by-day" src="${svgSource(own)}" alt=""><img class="by-night" src="${svgSource(outlined(own))}" alt="">`);
  }
  return drawn.get(svg);
}

function saveFile(t) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([JSON.stringify(t.file, null, 2)], { type: "application/json" }));
  link.download = `${t.name.replace(/[<>:"/\\|?*]/g, "_")}.json`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

async function showTemplates() {
  document.title = "Шаблони – Бібліотека розв'язків";
  const tasks = await loadTasks().catch(() => null);
  showSections("templates", tasks);
  view.className = "list";
  const all = await loadTemplates();
  showSections("templates", tasks, all.length);
  if (!all.length) {
    view.innerHTML = `
      <h1>Шаблони Петрі-об'єктів</h1>
      <div class="nothing"><p>Тут поки нічого немає.</p>
        ${session.get() ? `<a class="button" href="#/new-template">Додати шаблони</a>` : ""}</div>`;
    return;
  }
  view.innerHTML = `
    <h1>Шаблони Петрі-об'єктів</h1>
    <p class="lead">Додати шаблон можна просто з програми: <b>Library → Templates online</b>.
      Або завантажте файл і відкрийте його там же: <b>Import templates</b>.</p>
    <div class="toolbar">
      <input id="filter" class="filter" type="search" aria-label="Пошук" placeholder="Пошук за назвою чи описом">
    </div>
    <ul class="cards" id="cards"></ul>
    <p class="muted" id="empty" hidden>Нічого не знайдено.</p>`;
  const cards = document.getElementById("cards");
  const search = document.getElementById("filter");
  const draw = () => {
    const q = search.value.trim().toLowerCase();
    const shown = all.filter((t) => `${t.name} ${t.description}`.toLowerCase().includes(q));
    cards.innerHTML = shown.map((t) => {
      const glyph = glyphHtml(t.glyph);
      const parts = t.file.templates.slice(0, -1).map((p) => p.name);
      return `<li><article class="card still-card">
        <span class="thumb${glyph ? " drawn" : ""}">${glyph}${pictureHtml(t.picture)}</span>
        <span class="card-text">
          <h2 class="card-title">${escapeHtml(t.name)}</h2>
          <span class="excerpt">${escapeHtml(t.description)}</span>
          ${parts.length ? `<span class="muted">Разом із: ${parts.map(escapeHtml).join(", ")}</span>` : ""}
          <span class="card-actions">
            <button type="button" class="button" data-save="${all.indexOf(t)}">Завантажити</button>
            ${glyph && t.picture ? `<button type="button" class="theme" data-net aria-pressed="false">Схема</button>` : ""}
            ${session.get() ? `<a class="link" href="#/templates/${encodeURIComponent(t.name)}">Змінити</a>` : ""}
          </span>
        </span></article></li>`;
    }).join("");
    document.getElementById("empty").hidden = shown.length > 0;
  };
  search.addEventListener("input", draw);
  cards.addEventListener("click", (e) => {
    const button = e.target.closest("[data-save], [data-net]");
    if (!button) return;
    if (button.dataset.save) return saveFile(all[button.dataset.save]);
    const net = button.closest(".card").querySelector(".thumb").classList.toggle("drawn");
    button.setAttribute("aria-pressed", !net);
  });
  draw();
}

async function changed(rows) {
  // A change the policies do not allow is no error: it changes nothing.
  if ((await rows).length < 1) throw new Error("Не збережено: немає прав або шаблон уже видалено");
  templateStore.list = null;
}

const WANTED = { Prefer: "return=representation" };

// Adding from a file; with `name`, changing the description of that template or its file.
async function showTemplateEditor(name) {
  if (!session.get()) return showLogin();
  const all = await loadTemplates();
  const old = name ? all.find((t) => t.name === name) : null;
  if (name && !old) throw new Error(`немає шаблону «${name}»`);
  document.title = `${old ? "Змінити шаблон" : "Нові шаблони"} – Бібліотека розв'язків`;
  view.className = "form-page";
  view.innerHTML = `
    <form class="form" id="form"><h1>${old ? escapeHtml(old.name) : "Нові шаблони"}</h1>
      ${old ? "" : `<label>Файл бібліотеки${fileField(`id="file" accept=".json" required`, "Вибрати файл")}
        <small>Його записує програма: Library → Export templates, або стрілка біля шаблону. Шаблон з такою ж назвою буде замінено.</small></label>`}
      <div id="chosen" class="pictures-form"></div>
      <p class="error" role="alert"></p>
      <p class="actions"><button class="button" type="submit">Зберегти</button>
        ${old ? `<button type="button" class="theme danger" id="delete">Видалити</button>` : ""}</p>
    </form>`;
  const form = document.getElementById("form");
  const chosen = document.getElementById("chosen");
  let found = [];
  const show = (list) => {
    found = list;
    chosen.innerHTML = list.map((t, i) => {
      const known = all.find((o) => o.name === t.name);
      return `<div class="solution template-form">
        <span class="thumb">${pictureHtml(t.picture)}</span>
        <div>
          ${old ? "" : `<label class="check"><input type="checkbox" data-take="${i}" checked>${escapeHtml(t.name)}${known ? " (замінить наявний)" : ""}</label>`}
          <label>Опис<textarea data-about="${i}" rows="4">${escapeHtml(known ? known.description : "")}</textarea></label>
          <div class="glyph-form"><label>Значок<textarea data-glyph="${i}" rows="4" spellcheck="false" placeholder="line 4,22 22,22 38,10&#10;dot 4,22 38,10">${escapeHtml(known?.glyph || "")}</textarea>
            <small>Як у задачі: line – лінія, dot і big – позиції, run – шлях маркера.</small></label>
            <span class="glyph-shown">${glyphHtml(known?.glyph)}</span></div>
        </div></div>`;
    }).join("");
  };
  if (old) show([old]);
  chosen.addEventListener("input", (e) => {
    if (e.target.dataset.glyph) e.target.closest(".glyph-form").querySelector(".glyph-shown").innerHTML = glyphHtml(e.target.value);
  });
  document.getElementById("file")?.addEventListener("change", async (e) => {
    const error = form.querySelector(".error");
    error.textContent = "";
    show([]);
    const [file] = e.target.files;
    if (!file) return;
    try {
      show(wholeTemplates(JSON.parse(await file.text())));
    } catch (problem) {
      error.textContent = `${file.name}: ${problem.message}`;
    }
  });
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    busy(form, async () => {
      if (!session.get()) throw new Error("Час входу минув. Скопіюйте незбережений текст і увійдіть знову");
      const about = (i) => chosen.querySelector(`[data-about="${i}"]`).value.trim();
      const glyphs = found.map((_, i) => chosen.querySelector(`[data-glyph="${i}"]`).value.trim());
      glyphs.forEach(readGlyph);
      // A database without the column (upgrade-6-template-glyphs.sql) saves the rest.
      const withGlyphs = glyphs.some(Boolean) || all.some((t) => t.glyph);
      const glyph = (i) => (withGlyphs ? { glyph: glyphs[i] } : {});
      if (old) {
        await changed(request(templateAddress(old.name), json("PATCH", { description: about(0), ...glyph(0) }, WANTED)));
      } else {
        const rows = found.map((t, i) => ({ ...t, description: about(i), ...glyph(i) }))
          .filter((_, i) => chosen.querySelector(`[data-take="${i}"]`).checked);
        if (!rows.length) throw new Error("Немає що зберігати: виберіть файл і шаблони в ньому");
        await changed(request("/rest/v1/library_templates",
          json("POST", rows, { Prefer: "return=representation,resolution=merge-duplicates" })));
      }
      location.hash = "#/templates";
    });
  });
  document.getElementById("delete")?.addEventListener("click", () => {
    if (!confirm(`Видалити шаблон «${old.name}»? Повернути буде не можна.`)) return;
    busy(form, async () => {
      await changed(request(templateAddress(old.name), { method: "DELETE", headers: WANTED }));
      location.hash = "#/templates";
    });
  });
}

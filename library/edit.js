// The editor's pages: signing in (#/login), adding (#/new) and changing (#/edit/<id>, and
// #/edit/<id>/2 at its second solution) a task.
"use strict";

const CAPTIONS = {
  "petri-object-model-folded.svg": "Петрі-об'єктна модель: об'єкти згорнуті, зв'язки між ними через спільні місця",
  "petri-object-model.svg": "Петрі-об'єктна модель: об'єкти розгорнуті, пунктир з'єднує позиції, які є одним спільним місцем",
  "petri-net.svg": "Модель як одна мережа Петрі",
};
const TYPES = { pnml: "application/xml", svg: "image/svg+xml", png: "image/png" };

// Runs a button's work once at a time and shows its error in the form.
async function busy(form, work) {
  const button = form.querySelector("[type=submit]");
  const error = form.querySelector(".error");
  button.disabled = true;
  error.textContent = "";
  try {
    await work();
  } catch (e) {
    error.textContent = e.message;
  } finally {
    button.disabled = false;
  }
}

function showLogin() {
  document.title = "Вхід – Бібліотека розв'язків";
  view.innerHTML = `
    <form class="form narrow" id="form"><h1>Вхід</h1>
      <label>Пошта<input name="email" type="email" autocomplete="username" required></label>
      <label>Пароль<input name="password" type="password" autocomplete="current-password" required></label>
      <p class="error" role="alert"></p>
      <button class="button" type="submit">Увійти</button>
    </form>`;
  const form = document.getElementById("form");
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    busy(form, async () => {
      await signIn(form.elements.email.value, form.elements.password.value);
      // Back to the page left for the login; an editor's page asks for it at its own address.
      if (location.hash === "#/login") location.replace(beforeLogin);
      else route();
    });
  });
}

// File names go into addresses: only latin letters, digits, "-", "_" and ".".
const safeName = (name) => name.toLowerCase().replace(/[^a-z0-9._-]+/g, "-");

const input = (key, title, value) =>
  `<input data-key="${key}" aria-label="${title}" placeholder="${title}" value="${escapeHtml(value || "")}">`;

// A field for files with a button of the site's own: the browser's one has its own look and
// language. The field itself lies over it, unseen, so files can also be dropped here.
const fileField = (attributes, button) => `<span class="files"><span class="theme">${button}</span>
  <span class="files-chosen" aria-live="polite">або перетягніть сюди</span><input type="file" ${attributes}></span>`;
document.addEventListener("change", (e) => {
  const chosen = e.target.type === "file" && e.target.parentElement.querySelector(".files-chosen");
  if (chosen) chosen.textContent = [...e.target.files].map((f) => f.name).join(", ") || "або перетягніть сюди";
});

// The part of the form for one solution. `old` is the saved one; `onAbout` gets a chosen task.json.
function solutionForm(old, onAbout) {
  const root = document.createElement("div");
  root.className = "solution";
  root.innerHTML = `
    <div class="solution-head"><span class="theme main-mark" data-is="main">★ Основний</span>
      <button type="button" class="theme" data-do="main" title="Він відкриватиметься першим">Зробити основним</button>
      <button type="button" class="theme danger" data-do="remove">Прибрати розв'язок</button></div>
    <label>Назва розв'язку<input data-field="name" placeholder="Чиста мережа Петрі"></label>
    <label>Файли${old ? " (нові замінять усі теперішні)" : ""}
      ${fileField(`data-field="files" multiple accept=".pnml,.svg,.png,.json,.runs"`, "Вибрати файли")}
      <small>Модель .pnml і картинки з «Експорту». Якщо додати task.json, порожні поля заповняться з нього, а заповнені можна замінити. Файли .runs ідуть у дослідження, його блоки можна взяти з task.json.</small></label>
    <p class="other-texts" role="status" hidden><span></span><button type="button" class="theme" data-do="replace">Замінити</button></p>
    <div class="pictures-form"></div>
    <label>Як побудована модель<textarea data-field="text" rows="8"></textarea></label>
    <fieldset><legend>Відповіді</legend><div class="answers-form"></div>
      <button type="button" class="theme" data-do="answer">＋ Рядок</button></fieldset>
    <label>Як отримано відповіді<textarea data-field="simulation" rows="2"></textarea></label>`;
  const study = studyForm(old?.study);
  root.append(study.root);
  const field = Object.fromEntries([...root.querySelectorAll("[data-field]")].map((e) => [e.dataset.field, e]));
  const answers = root.querySelector(".answers-form");
  const pictures = root.querySelector(".pictures-form");
  let files = null; // the new files, or null to keep the saved ones
  let main = ""; // the file of the main picture; none of those shown: the first

  const addAnswer = (a = {}) => {
    const row = document.createElement("div");
    row.className = "answer";
    row.innerHTML = input("question", "Що визначити", a.question) + input("answer", "Результат", a.answer) +
      input("check", "Перевірка", a.check) + `<button type="button" class="theme" aria-label="Прибрати рядок">${icon(ICONS.close, "1rem")}</button>`;
    row.querySelector("button").addEventListener("click", () => row.remove());
    answers.append(row);
  };
  const readAnswers = () => [...answers.children]
    .map((row) => Object.fromEntries([...row.querySelectorAll("input")].map((i) => [i.dataset.key, i.value.trim()])))
    .filter((a) => a.question || a.answer);
  const markMain = () => {
    const rows = [...pictures.children];
    const chosen = rows.find((row) => row.dataset.file === main) || rows[0];
    for (const row of rows) {
      row.querySelector("[data-is=main]").hidden = row !== chosen || rows.length === 1;
      row.querySelector("[data-do=main]").hidden = row === chosen;
    }
  };
  const showPictures = (list) => {
    pictures.innerHTML = list.map((p) => `<div class="picture" data-file="${escapeHtml(p.file)}">
      <label>${escapeHtml(p.file)}<input placeholder="Підпис" value="${escapeHtml(p.caption || "")}"></label>
      <span class="theme main-mark" data-is="main">★ Головна</span>
      <button type="button" class="theme" data-do="main" title="З неї відкривається розв'язок; у списку вона, якщо в задачі немає значка">Зробити головною</button></div>`).join("");
    markMain();
  };
  pictures.addEventListener("click", (e) => {
    const button = e.target.closest("[data-do=main]");
    if (!button) return;
    main = button.parentElement.dataset.file;
    markMain();
  });
  const fill = (s) => {
    for (const key of ["name", "text", "simulation"]) field[key].value ||= s[key] || "";
    if (!readAnswers().length) {
      answers.replaceChildren();
      (s.answers || []).forEach(addAnswer);
    }
    if (!answers.children.length) addAnswer();
  };

  // A chosen task.json fills only what is empty; what it has otherwise is offered in its place.
  const others = root.querySelector(".other-texts");
  const replace = root.querySelector("[data-do=replace]");
  let about = null;
  const same = (a, b) => {
    const plainText = (text) => (text || "").replace(/\r\n/g, "\n").trim();
    const list = (answers) => JSON.stringify((answers || []).map((x) => [x.question, x.answer, x.check].map(plainText)));
    return ["text", "simulation"].every((key) => plainText(a[key]) === plainText(b[key])) && list(a.answers) === list(b.answers);
  };
  const say = (text, offered) => {
    others.querySelector("span").textContent = text;
    others.hidden = !text;
    replace.hidden = !offered;
  };
  const offer = () => {
    const now = { text: field.text.value, simulation: field.simulation.value, answers: readAnswers() };
    if (about && !same(about, now)) say("Тексти й відповіді в task.json інші, ніж тут.", true);
    else say("");
  };
  replace.addEventListener("click", () => {
    field.text.value = about.text || "";
    field.simulation.value = about.simulation || "";
    answers.replaceChildren();
    (about.answers || []).forEach(addAnswer);
    if (!answers.children.length) addAnswer();
    say("Тексти й відповіді взято з task.json.", false);
  });

  fill(old || {});
  if (old) {
    main = old.pictures.find((p) => p.main)?.file || "";
    showPictures(old.pictures);
  }
  root.querySelector("[data-do=answer]").addEventListener("click", () => addAnswer());

  field.files.addEventListener("change", async () => {
    const all = [...field.files.files];
    let forStudy = all.filter(isRuns);
    let chosen = all.filter((f) => !isRuns(f));
    let captions = {};
    let order = Object.keys(CAPTIONS);
    const json = chosen.find((f) => f.name.toLowerCase().endsWith(".json"));
    about = null;
    if (json) {
      try {
        const t = JSON.parse(await json.text());
        // One with a study alone says nothing of the rest.
        if (t.solution !== undefined || t.answers) {
          about = { name: t.name, text: t.solution, simulation: t.simulation, answers: t.answers };
          fill(about);
        }
        order = (t.pictures || []).map((p) => safeName(p.file));
        captions = Object.fromEntries((t.pictures || []).map((p) => [safeName(p.file), p.caption]));
        main ||= safeName((t.pictures || []).find((p) => p.main)?.file || "");
        if (t.study && study.isEmpty()) {
          study.set(t.study);
          const own = t.study.filter((b) => b.type === "picture").map((b) => b.file);
          forStudy = all.filter((f) => isRuns(f) || own.includes(f.name));
          chosen = all.filter((f) => !forStudy.includes(f));
        }
        onAbout(t);
      } catch (e) {
        alert(`${json.name}: ${e.message}`);
      }
    }
    offer();
    if (forStudy.length) await study.take(forStudy);
    const rest = chosen.filter((f) => f !== json);
    files = rest.length ? rest.map((f) => {
      const ending = f.name.split(".").pop().toLowerCase();
      return { name: ending === "pnml" ? "model.pnml" : safeName(f.name), type: TYPES[ending], blob: f };
    }) : null;
    const place = (name) => (order.includes(name) ? order.indexOf(name) : order.length);
    showPictures(files
      ? files.filter((f) => f.name !== "model.pnml").map((f) => f.name).sort((a, b) => place(a) - place(b))
        .map((name) => ({ file: name, caption: captions[name] ?? CAPTIONS[name] }))
      : old ? old.pictures : []);
  });

  // The solution as saved, with `files` when they are new; `title` names it in the errors.
  const read = (title) => {
    const wrong = (text) => new Error(`${title}: ${text}`);
    if (!old && !files) throw wrong("додайте файл моделі .pnml і картинки");
    if (files) {
      const names = files.map((f) => f.name);
      if (files.some((f) => !f.type)) throw wrong("підходять лише файли .pnml, .svg, .png і task.json");
      if (new Set(names).size !== names.length) throw wrong("потрібна одна модель .pnml і картинки з різними назвами");
      if (!names.includes("model.pnml") || names.length < 2) throw wrong("потрібні модель .pnml і хоча б одна картинка");
    }
    let studied;
    try { studied = study.read(); } catch (e) { throw wrong(e.message); }
    return {
      name: field.name.value.trim(),
      ...(studied ? { study: studied } : {}),
      model: files ? "model.pnml" : old.model,
      pictures: [...pictures.children].map((row) => ({
        file: row.dataset.file,
        caption: row.querySelector("input").value.trim(),
        ...(row.dataset.file === main ? { main: true } : {}),
      })),
      text: field.text.value.trim(),
      simulation: field.simulation.value.trim(),
      answers: readAnswers(),
      ...(files ? { files } : { folder: old.folder }),
    };
  };
  return { root, read, name: field.name };
}

// "3.1, 40.2" as places in tickets, each free of other tasks.
function readTickets(text, id, tasks) {
  const places = text.split(/[\s,;]+/).filter(Boolean);
  for (const place of places) {
    if (!/^[1-9]\d*\.[1-9]$/.test(place)) throw new Error(`Білети: «${place}» треба записати як номер білета, крапка, номер завдання: 40.2`);
    const other = tasks.find((t) => t.id !== id && t.tickets.includes(place));
    if (other) throw new Error(`Білети: на місці ${place} вже є «${other.title}»`);
  }
  return [...new Set(places)].sort(byTicket);
}

// "7.2, 5.2" as the places of a lab task.
function readLabs(text) {
  const places = text.split(/[\s,;]+/).filter(Boolean);
  const wrong = places.find((place) => !/^[1-9]\d*\.[1-9]\d*$/.test(place));
  if (wrong) throw new Error(`Завдання лабораторних: «${wrong}» треба записати як номер роботи, крапка, номер завдання: 5.2`);
  return labPlaces({ section: "labs", label: places.join(", ") }).map((p) => p.join(".")).join(", ");
}

// An example of an address in each section.
const ADDRESSES = { labs: "lab-5-task-2", coursework: "coursework-b12", exam: "exam-40-2" };

// `part` is the number of the solution to begin with; without it the form begins with the task.
async function showEditor(id, part) {
  if (!session.get()) return showLogin();
  const tasks = await loadTasks();
  const old = id ? tasks.find((t) => t.id === id) : null;
  if (id && !old) throw new Error(`немає задачі «${id}»`);
  document.title = `${old ? "Змінити задачу" : "Нова задача"} – Бібліотека розв'язків`;
  view.innerHTML = `
    <form class="form editor" id="form"><h1>${old ? "Змінити задачу" : "Нова задача"}</h1>
      <div class="parts"><div class="segments" id="parts" role="group" aria-label="Частини задачі"></div>
        <button type="button" class="theme" id="add-solution">＋ Розв'язок</button></div>
      <div class="part" id="task-form">
      <div class="row">
        <label>Адреса<input name="id" required pattern="[a-z0-9]+(-[a-z0-9]+)*"${old ? " readonly" : ""}>
          <small>Малі латинські літери, цифри та «-»</small></label>
        <label>Розділ<select name="section">${SECTIONS.map((s) => `<option value="${s.id}">${escapeHtml(s.title)}</option>`).join("")}</select></label>
      </div>
      <label>Назва<input name="title" required></label>
      <div class="row">
        <label data-of="labs">Завдання лабораторних<input name="label" required placeholder="5.2, 7.2">
          <small>Номер роботи, крапка, номер завдання; кілька через кому</small></label>
        <label data-of="coursework">Рівень<input name="level" pattern="[A-Z]" maxlength="1" placeholder="B"><small>Одна велика латинська літера</small></label>
        <label data-of="coursework">Номер<input name="number" type="number" min="1" step="1" placeholder="12"></label>
        <label data-of="exam">Білети<input name="tickets" placeholder="3.1, 40.2">
          <small>Де трапляється задача: номер білета, крапка, номер завдання в ньому</small></label>
      </div>
      <label>Теги, через кому<input name="tags"></label>
      <label>Умова<textarea name="condition" rows="8" required></textarea>
        <small>Markdown: **жирний**, списки з «-», таблиці з «|». Абзаци розділяє порожній рядок.</small></label>
      <div class="glyph-form"><label>Значок<textarea name="glyph" rows="5" spellcheck="false" placeholder="line 4,22 22,22 38,10&#10;dot 4,22 38,10"></textarea>
        <small>Силует схеми в квадраті 64 на 64. Кожен рядок – фігура й точки: line – лінія, dot і big – малі та великі позиції, run – шлях маркера (без нього маркери йдуть лініями). У run можна вказати секунди: «run 4,22@0 22,22@1 22,22@3» – дійшов за секунду і дві чекає.</small></label>
        <span class="glyph-shown" id="glyph-shown"></span></div>
      </div>
      <div id="solutions-form"></div>
      <div class="actions"><button class="button" type="submit">Зберегти</button>
        <p class="error" role="alert"></p>
        ${old ? `<button type="button" class="theme danger" id="delete">Видалити задачу</button>` : ""}</div>
    </form>`;
  const form = document.getElementById("form");
  const field = form.elements;
  const taskForm = document.getElementById("task-form");
  const parts = document.getElementById("parts");
  const holder = document.getElementById("solutions-form");
  let solutions = []; // the first is the main one
  let open = null; // the solution shown, or null for the task itself

  // Each section has marks of its own: only its fields are shown, checked and saved.
  const isOf = (section) => field.section.value === section;
  const showSection = () => {
    for (const label of form.querySelectorAll("[data-of]")) {
      label.hidden = !isOf(label.dataset.of);
      label.querySelector("input").disabled = label.hidden;
    }
    field.id.placeholder = ADDRESSES[field.section.value];
  };
  const showGlyph = () => { document.getElementById("glyph-shown").innerHTML = glyphHtml(field.glyph.value); };
  field.glyph.addEventListener("input", showGlyph);
  const fill = (t) => {
    for (const name of ["title", "label", "level", "number", "condition", "glyph"]) field[name].value ||= t[name] ?? "";
    field.tags.value ||= (t.tags || []).join(", ");
    showGlyph();
  };
  const titleOf = (s) => s.name.value.trim() || (solutions.length > 1 ? `Розв'язок ${solutions.indexOf(s) + 1}` : "Розв'язок");
  // The task and each solution are parts of the form, one shown at a time.
  const refresh = () => {
    const one = solutions.length === 1;
    parts.replaceChildren(...[null, ...solutions].map((s) => {
      const tab = document.createElement("button");
      tab.type = "button";
      tab.textContent = s ? `${!one && s === solutions[0] ? "★ " : ""}${titleOf(s)}` : "Задача";
      tab.setAttribute("aria-pressed", s === open);
      tab.addEventListener("click", () => show(s));
      return tab;
    }));
    taskForm.hidden = open !== null;
    solutions.forEach((s, i) => {
      s.root.hidden = s !== open;
      s.root.querySelector("[data-is=main]").hidden = one || i > 0;
      s.root.querySelector("[data-do=main]").hidden = i === 0;
      s.root.querySelector("[data-do=remove]").hidden = one;
    });
  };
  const show = (s) => {
    const focused = parts.contains(document.activeElement);
    open = s;
    refresh();
    if (focused) parts.querySelector("[aria-pressed=true]").focus({ preventScroll: true });
    // From far down in one part to the beginning of another.
    if (form.getBoundingClientRect().top < 0) form.scrollIntoView();
  };
  const addSolution = (saved) => {
    const one = solutionForm(saved, (t) => {
      if (!old && t.section && !field.title.value) field.section.value = sectionOf(t).id;
      fill(t);
      showSection();
      refresh();
    });
    one.name.addEventListener("input", refresh);
    one.root.querySelector("[data-do=main]").addEventListener("click", () => {
      solutions = [one, ...solutions.filter((s) => s !== one)];
      refresh();
    });
    one.root.querySelector("[data-do=remove]").addEventListener("click", () => {
      const at = solutions.indexOf(one);
      solutions = solutions.filter((s) => s !== one);
      one.root.remove();
      show(solutions[Math.min(at, solutions.length - 1)]);
    });
    solutions.push(one);
    holder.append(one.root);
    return one;
  };

  if (old) {
    field.id.value = old.id;
    field.section.value = old.section;
    field.tickets.value = old.tickets.join(", ");
    fill(old);
    old.solutions.forEach((s) => addSolution(s));
  }
  if (!solutions.length) addSolution();
  open = solutions[Number(part) - 1] || null;
  refresh();
  showSection();
  field.section.addEventListener("change", showSection);
  document.getElementById("add-solution").addEventListener("click", () => {
    show(addSolution());
    open.name.focus();
  });
  // The browser can point only at a field that is shown; all it checks are of the task.
  form.addEventListener("invalid", () => { if (open) show(null); }, true);

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    busy(form, async () => {
      if (!session.get()) throw new Error("Час входу минув. Скопіюйте незбережений текст і увійдіть знову");
      const glyph = field.glyph.value.trim();
      try {
        readGlyph(glyph);
      } catch (e) {
        show(null);
        throw e;
      }
      const task = {
        id: field.id.value,
        section: field.section.value,
        title: field.title.value.trim(),
        level: isOf("coursework") ? field.level.value : "",
        number: isOf("coursework") && field.number.value ? Number(field.number.value) : null,
        label: isOf("labs") ? readLabs(field.label.value) : "",
        tags: tagsOf(field.tags.value.split(",")),
        tickets: isOf("exam") ? readTickets(field.tickets.value, field.id.value, tasks) : [],
        condition: field.condition.value.trim(),
        // A database without the column (upgrade-3-glyphs-hearts.sql) saves the rest.
        ...(glyph || old?.glyph ? { glyph } : {}),
        solutions: solutions.map((s) => {
          try {
            const solution = s.read(titleOf(s));
            if (solutions.length > 1 && !solution.name) throw new Error("Коли розв'язків кілька, у кожного має бути назва");
            return solution;
          } catch (e) {
            show(s);
            throw e;
          }
        }),
      };
      await saveTask(task, old);
      // To the solution just changed.
      const at = solutions.indexOf(open);
      location.hash = `#/${task.id}${at > 0 ? `/${at + 1}` : ""}`;
    });
  });

  if (old) {
    document.getElementById("delete").addEventListener("click", () => {
      if (!confirm(`Видалити «${old.title}» разом із файлами? Повернути буде не можна.`)) return;
      busy(form, async () => {
        await deleteTask(old);
        location.hash = `#/${sectionOf(old).id}`;
      });
    });
  }
}

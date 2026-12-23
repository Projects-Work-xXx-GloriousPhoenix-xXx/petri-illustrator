// The editor's pages: signing in (#/login), adding (#/new) and changing (#/edit/<id>) a task.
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
  document.title = "Вхід — Бібліотека розв'язків";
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
      location.hash = "#/new";
    });
  });
}

// File names go into addresses: only latin letters, digits, "-", "_" and ".".
const safeName = (name) => name.toLowerCase().replace(/[^a-z0-9._-]+/g, "-");

async function showEditor(id) {
  if (!session.get()) return showLogin();
  const old = id ? (await loadTasks()).find((t) => t.id === id) : null;
  if (id && !old) throw new Error(`немає задачі «${id}»`);
  document.title = `${old ? "Змінити задачу" : "Нова задача"} — Бібліотека розв'язків`;
  view.innerHTML = `
    <form class="form" id="form"><h1>${old ? "Змінити задачу" : "Нова задача"}</h1>
      <label>Файли${old ? " (нові замінять усі теперішні)" : ""}
        <input name="files" type="file" multiple accept=".pnml,.svg,.png,.json">
        <small>Модель .pnml і картинки з «Експорту». Якщо додати task.json, поля заповняться з нього.</small></label>
      <div id="pictures"></div>
      <div class="row">
        <label>Адреса<input name="id" required pattern="[a-z0-9]+(-[a-z0-9]+)*" placeholder="coursework-b12"${old ? " readonly" : ""}>
          <small>Малі латинські літери, цифри та «-»</small></label>
        <label>Розділ<select name="section">${SECTIONS.map((s) => `<option value="${s.id}">${escapeHtml(s.title)}</option>`).join("")}</select></label>
        <label>Позначка<input name="label" placeholder="B12"></label>
      </div>
      <label>Назва<input name="title" required></label>
      <label>Теги, через кому<input name="tags"></label>
      <label>Умова<textarea name="condition" rows="8" required></textarea>
        <small>Markdown: **жирний**, списки з «-», таблиці з «|». Абзаци розділяє порожній рядок.</small></label>
      <label>Як побудована модель<textarea name="solution" rows="8"></textarea></label>
      <fieldset><legend>Відповіді</legend><div id="answers"></div>
        <button type="button" class="theme" id="add-answer">＋ Рядок</button></fieldset>
      <label>Як отримано відповіді<textarea name="simulation" rows="2"></textarea></label>
      <p class="error" role="alert"></p>
      <p class="actions"><button class="button" type="submit">Зберегти</button>
        ${old ? `<button type="button" class="theme danger" id="delete">Видалити</button>` : ""}</p>
    </form>`;
  const form = document.getElementById("form");
  const field = form.elements;
  const answers = document.getElementById("answers");
  const pictures = document.getElementById("pictures");
  let files = null; // the new files, or null to keep the old ones

  const addAnswer = (a = {}) => {
    const row = document.createElement("div");
    row.className = "answer";
    row.innerHTML = ["question|Що визначити", "answer|Результат", "check|Перевірка"].map((f) => {
      const [name, title] = f.split("|");
      return `<input data-key="${name}" aria-label="${title}" placeholder="${title}" value="${escapeHtml(a[name] || "")}">`;
    }).join("") + `<button type="button" class="theme" aria-label="Прибрати рядок">×</button>`;
    row.querySelector("button").addEventListener("click", () => row.remove());
    answers.append(row);
  };
  const showPictures = (list) => {
    pictures.innerHTML = list.map((p) =>
      `<label>${escapeHtml(p.file)}<input data-file="${escapeHtml(p.file)}" placeholder="Підпис" value="${escapeHtml(p.caption || "")}"></label>`).join("");
  };
  const fill = (t) => {
    for (const name of ["title", "label", "condition", "solution", "simulation"]) field[name].value = t[name] || "";
    field.section.value = sectionOf(t).id;
    field.tags.value = (t.tags || []).join(", ");
    answers.replaceChildren();
    (t.answers || []).forEach(addAnswer);
  };

  if (old) {
    field.id.value = old.id;
    fill(old);
    showPictures(old.pictures);
  }
  if (!answers.children.length) addAnswer();
  document.getElementById("add-answer").addEventListener("click", () => addAnswer());

  field.files.addEventListener("change", async () => {
    const error = form.querySelector(".error");
    error.textContent = "";
    const chosen = [...field.files.files];
    let captions = {};
    let order = Object.keys(CAPTIONS);
    const about = chosen.find((f) => f.name.toLowerCase().endsWith(".json"));
    if (about) {
      try {
        const t = JSON.parse(await about.text());
        fill(t);
        order = (t.pictures || []).map((p) => safeName(p.file));
        captions = Object.fromEntries((t.pictures || []).map((p) => [safeName(p.file), p.caption]));
      } catch (e) {
        error.textContent = `${about.name}: ${e.message}`;
      }
    }
    const rest = chosen.filter((f) => f !== about);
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

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    busy(form, async () => {
      if (!session.get()) throw new Error("Час входу минув. Скопіюйте незбережений текст і увійдіть знову");
      if (!old && !files) throw new Error("Додайте файл моделі .pnml і картинки");
      if (files) {
        const names = files.map((f) => f.name);
        if (files.some((f) => !f.type)) throw new Error("Підходять лише файли .pnml, .svg, .png і task.json");
        if (new Set(names).size !== names.length) throw new Error("Потрібна одна модель .pnml і картинки з різними назвами");
        if (!names.includes("model.pnml") || names.length < 2) throw new Error("Потрібні модель .pnml і хоча б одна картинка");
      }
      const task = {
        id: field.id.value,
        section: field.section.value,
        title: field.title.value.trim(),
        label: field.label.value.trim(),
        tags: field.tags.value.split(",").map((t) => t.trim()).filter(Boolean),
        condition: field.condition.value.trim(),
        solution: field.solution.value.trim(),
        simulation: field.simulation.value.trim(),
        answers: [...answers.children]
          .map((row) => Object.fromEntries([...row.querySelectorAll("input")].map((i) => [i.dataset.key, i.value.trim()])))
          .filter((a) => a.question || a.answer),
        model: files ? "model.pnml" : old.model,
        pictures: [...pictures.querySelectorAll("input")].map((i) => ({ file: i.dataset.file, caption: i.value.trim() })),
      };
      await saveTask(task, files, old);
      location.hash = `#/${task.id}`;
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

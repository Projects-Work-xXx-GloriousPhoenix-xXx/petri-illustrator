// The part of the form for the study of a solution: its files and its blocks (see study.js).
"use strict";

const STUDY_TYPES = { runs: "application/gzip", svg: "image/svg+xml", png: "image/png" };
const MOST_FILE_BYTES = 5242880; // as the bucket in supabase/library.sql
const endingOf = (name) => name.split(".").pop().toLowerCase();

function studyForm(old) {
  const root = document.createElement("fieldset");
  root.className = "study-form";
  root.innerHTML = `<legend>Дослідження</legend>
    <div class="study-files"></div>
    ${fileField(`multiple accept=".runs,.svg,.png" aria-label="Файли дослідження"`, "Додати файли")}
    <small>Результати серії .runs («Зберегти результати» в програмі) і картинки. Великі .runs полегшуються для сторінки: середні й похибки лишаються точними.</small>
    <p class="error study-error" role="alert"></p>
    <div class="blocks"></div>
    <div class="add-block"><span class="muted">Додати блок:</span>${Object.entries(BLOCKS).map(([type, name]) =>
      `<button type="button" class="chip" data-add="${type}">＋ ${name}</button>`).join("")}</div>`;
  const part = (name) => root.querySelector(`.${name}`);
  let files = [...(old?.files || [])];
  let blocks = structuredClone(old?.blocks || []);
  const open = new Set(); // the blocks shown as the visitor sees them
  let dragged = null;

  const say = (text) => { part("study-error").textContent = text; };
  const known = new Map(); // the runs read, or null while they are read or if that failed
  const learn = (file) => {
    if (known.has(file) || !isRuns(file)) return;
    known.set(file, null);
    runsOf(file).then((runs) => { known.set(file, runs); draw(); }, (e) => say(`${file.name}: ${e.message}`));
  };

  const fieldsHtml = (b) => {
    const set = (name, title, inside) => `<label>${title}${inside.replace(/^<(\w+)/, `<$1 data-set="${name}"`)}</label>`;
    if (b.type === "text" || b.type === "result") {
      return `<textarea data-set="text" rows="${b.type === "text" ? 6 : 3}" aria-label="${BLOCKS[b.type]}">${escapeHtml(b.text || "")}</textarea>`;
    }
    const own = files.filter((f) => isRuns(f) !== (b.type === "picture"));
    if (!own.length) return `<p class="muted">Спершу додайте ${b.type === "picture" ? "картинку" : "файл .runs"} вище.</p>`;
    const file = own.find((f) => f.name === b.file);
    const fileSelect = set("file", b.type === "picture" ? "Картинка" : "Прогони",
      `<select>${file ? "" : `<option value="">Виберіть файл</option>`}${optionsHtml(own.map((f) => [f.name, f.name]), b.file)}</select>`);
    const caption = `<div class="row">${set("title", "Назва кнопки", `<input value="${escapeHtml(b.title || "")}" placeholder="${BLOCKS[b.type]}">`)}${
      set("caption", "Підпис", `<input value="${escapeHtml(b.caption || "")}">`)}</div>`;
    const runs = known.get(file);
    if (b.type === "picture" || !runs) return `<div class="row">${fileSelect}</div>${caption}`;
    const all = Object.keys(KINDS).map((kind) => [KINDS[kind][0], runs.quantities.filter((q) => q.kind === kind)]).filter(([, list]) => list.length);
    const quantities = (chosen) => all.map(([title, list]) => `<optgroup label="${title}">${optionsHtml(list.map((q) => [keyOf(q), quantityTitle(q)]), chosen)}</optgroup>`).join("");
    const nameField = (key, title) => `<label>${title}<input data-name="${escapeHtml(key)}" value="${escapeHtml(b.names?.[key] || "")}" placeholder="${escapeHtml(quantityTitle(quantityOf(runs, key)))}"></label>`;
    if (b.type === "chart") {
      return `<div class="row">${fileSelect}${set("quantity", "Величина", `<select>${quantities(keyOf(quantityOf(runs, b.quantity)))}</select>`)}${
        runs.parameters.length > 1 ? set("palette", "Кольори", `<select>${optionsHtml(Object.entries(PALETTES).map(([id, p]) => [id, p.name]), b.palette || "blue")}</select>`) : ""}</div>
        ${nameField(keyOf(quantityOf(runs, b.quantity)), "Назва величини для читача")}${runs.parameters.length > 1 ? "" : `<div class="marks" role="group" aria-label="Позначити на графіку"><span>Позначити</span>${
          Object.entries(LINE_MARKS).filter(([id]) => id !== "sure" || runs.found).map(([id, title]) =>
            `<label class="check"><input type="checkbox" data-mark="${id}"${marksOn(b).includes(id) ? " checked" : ""}>${title}</label>`).join("")}</div>`}${caption}<small>Величину, логарифм і точку з розподілом можна вибрати просто в перегляді: з ними графік і відкриється.</small>`;
    }
    return `<div class="row">${fileSelect}${set("rows", "Скільки рядків", `<input type="number" min="1" max="1000" value="${b.rows || 10}">`)}</div>
      <div class="columns">${(b.quantities || []).map((key) => `<button type="button" class="chip" data-column="${escapeHtml(key)}" title="Прибрати стовпець">${escapeHtml(quantityTitle(quantityOf(runs, key)))} ${icon(ICONS.close, "0.8rem")}</button>`).join("")}
        <select data-set="column" aria-label="Додати стовпець"><option value="">＋ Стовпець</option>${quantities()}</select></div>
      ${b.quantities?.length ? `<div class="row">${b.quantities.map((key, i) => nameField(key, `Назва стовпця ${i + 1}`)).join("")}</div>` : ""}
      <small>Рядки впорядковано за першим стовпцем, від більшого.</small>${caption}`;
  };

  function draw() {
    files.forEach(learn);
    part("study-files").innerHTML = files.map((f, i) => {
      const runs = known.get(f);
      return `<span class="file">${escapeHtml(f.name)}${runs ? ` <small>${runs.parameters.length ? `${escapeHtml(runs.parameters.join(", "))}: ${runs.points.length}` : "без параметрів"}</small>` : ""}
        <button type="button" class="quiet danger" data-drop="${i}" aria-label="Прибрати ${escapeHtml(f.name)}">${icon(ICONS.close, "1rem")}</button></span>`;
    }).join("");
    part("blocks").replaceChildren(...blocks.map((b, i) => {
      const card = document.createElement("div");
      card.className = "block";
      card.innerHTML = `<div class="block-head"><span class="handle" draggable="true" title="Перетягніть, щоб переставити" aria-hidden="true">⠿</span><strong>${BLOCKS[b.type]}</strong>
        <span class="block-buttons"><button type="button" class="link" data-do="view" aria-pressed="${open.has(b)}">Перегляд</button>
          <button type="button" class="icon" data-do="up" aria-label="Вище" title="Вище"${i ? "" : " disabled"}>${icon(ICONS.up, "1rem")}</button>
          <button type="button" class="icon" data-do="down" aria-label="Нижче" title="Нижче"${i < blocks.length - 1 ? "" : " disabled"}>${icon(ICONS.down, "1rem")}</button>
          <button type="button" class="icon danger" data-do="remove" aria-label="Прибрати блок" title="Прибрати блок">${icon(ICONS.close, "1rem")}</button></span></div><div class="fields"></div>`;
      const fields = card.querySelector(".fields");
      if (open.has(b)) fields.append(blockHtml(b, files, (now) => Object.assign(b, now)));
      else fields.innerHTML = fieldsHtml(b);
      return card;
    }));
  }
  const blockAt = (e) => {
    const card = e.target.closest(".block");
    const i = card ? [...part("blocks").children].indexOf(card) : -1;
    return i < 0 ? null : { card, i, b: blocks[i] };
  };
  const move = (from, to) => { blocks.splice(to, 0, ...blocks.splice(from, 1)); draw(); };

  root.addEventListener("input", (e) => {
    const at = blockAt(e);
    const { set: name, name: named, mark } = e.target.dataset;
    if (at && mark) at.b.marks = Object.keys(LINE_MARKS).filter((id) => (id === mark ? e.target.checked : marksOn(at.b).includes(id)));
    if (at && named) {
      at.b.names = { ...at.b.names, [named]: e.target.value.trim() };
      if (!at.b.names[named]) delete at.b.names[named];
    }
    if (!at || !name) return;
    if (name === "column") {
      if (e.target.value && !at.b.quantities?.includes(e.target.value)) (at.b.quantities ||= []).push(e.target.value);
      draw();
    } else {
      at.b[name] = name === "rows" ? Number(e.target.value) || 10 : e.target.value;
      if (name === "quantity") draw();
      if (name === "file") {
        // The quantities and the points are of the other runs.
        for (const key of ["quantity", "quantities", "names", "picked", "look"]) delete at.b[key];
        draw();
      }
    }
  });
  root.addEventListener("click", (e) => {
    const at = blockAt(e);
    const { add, drop, column, do: what } = e.target.dataset;
    if (add) {
      const file = files.find((f) => isRuns(f) !== (add === "picture"))?.name;
      blocks.push(add === "text" || add === "result" ? { type: add, text: "" } : { type: add, file: file || "", caption: "" });
      draw();
      part("blocks").lastElementChild.scrollIntoView({ block: "nearest" });
      part("blocks").lastElementChild.querySelector("textarea, select, input")?.focus({ preventScroll: true });
    } else if (drop) {
      files.splice(Number(drop), 1);
      draw();
    } else if (column) {
      at.b.quantities = at.b.quantities.filter((key) => key !== column);
      draw();
    } else if (at && what === "view") {
      if (!open.delete(at.b)) open.add(at.b);
      draw();
      part("blocks").children[at.i].querySelector("[data-do=view]").focus({ preventScroll: true });
    } else if (at && what === "remove") {
      blocks.splice(at.i, 1);
      draw();
    } else if (at && (what === "up" || what === "down")) {
      const to = at.i + (what === "up" ? -1 : 1);
      move(at.i, to);
      const buttons = part("blocks").children[to].querySelectorAll("[data-do=up], [data-do=down]");
      [...buttons].sort((a) => (a.dataset.do === what ? -1 : 1)).find((b) => !b.disabled)?.focus();
    }
  });
  const unmark = () => part("blocks").querySelectorAll(".over").forEach((c) => c.classList.remove("over"));
  root.addEventListener("dragstart", (e) => {
    if (!e.target.closest?.(".handle")) return;
    dragged = blockAt(e).i;
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("text/plain", "");
  });
  root.addEventListener("dragover", (e) => {
    const at = dragged === null ? null : blockAt(e);
    if (!at) return;
    e.preventDefault();
    unmark();
    at.card.classList.add("over");
  });
  root.addEventListener("drop", (e) => {
    const at = dragged === null ? null : blockAt(e);
    if (!at) return;
    e.preventDefault();
    move(dragged, at.i);
  });
  root.addEventListener("dragend", () => { dragged = null; unmark(); });

  // Takes new files in; one of a name that is there takes its place.
  const take = async (chosen) => {
    const problems = [];
    for (const f of chosen) {
      try {
        const type = STUDY_TYPES[endingOf(f.name)];
        if (!type) throw new Error("підходять лише .runs, .svg і .png");
        const blob = isRuns(f) ? await lightRuns(f) : f;
        if (blob.size > MOST_FILE_BYTES) throw new Error("файл більший за 5 МБ");
        const file = { name: f.name, blob, type };
        const at = files.findIndex((one) => one.name === f.name);
        if (at < 0) files.push(file);
        else files[at] = file;
      } catch (e) {
        problems.push(`${f.name}: ${e.message}`);
      }
    }
    say(problems.join("; "));
    draw();
  };
  const field = root.querySelector("input[type=file]");
  field.addEventListener("change", async () => {
    await take([...field.files]);
    field.value = "";
    root.querySelector(".files-chosen").textContent = "або перетягніть сюди";
  });

  draw();
  return {
    root,
    take,
    isEmpty: () => !blocks.length,
    set: (list) => { blocks = structuredClone(list); open.clear(); draw(); },
    // As it is saved; null if there is none.
    read() {
      const all = blocks.filter((b) => (b.type !== "text" && b.type !== "result") || b.text?.trim())
        .map((b) => ({ ...b, ...(b.text === undefined ? {} : { text: b.text.trim() }) }));
      const lost = all.find((b) => "file" in b && !files.some((f) => f.name === b.file));
      if (lost) throw new Error(`у блоці «${BLOCKS[lost.type]}» дослідження не вибрано файл`);
      return all.length || files.length ? { files, blocks: all } : null;
    },
  };
}

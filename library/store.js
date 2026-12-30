// The tasks: read from and written to the Supabase project named in config.js.
"use strict";

const BUCKET = "library";
const encodePath = (path) => path.split("/").map(encodeURIComponent).join("/");

// The signed-in editor; forgotten when the tab is closed.
const session = {
  get() {
    const s = JSON.parse(sessionStorage.getItem("session") || "null");
    return s && s.until > Date.now() ? s : null;
  },
  set(s) {
    if (s) sessionStorage.setItem("session", JSON.stringify(s));
    else sessionStorage.removeItem("session");
  },
};

async function request(path, options = {}) {
  const s = session.get();
  const headers = { apikey: SUPABASE.key, ...options.headers };
  if (s) headers.Authorization = `Bearer ${s.token}`;
  const r = await fetch(SUPABASE.url + path, { ...options, headers });
  const text = await r.text();
  let body = null;
  try { body = text ? JSON.parse(text) : null; } catch { /* not JSON: an error page */ }
  if (!r.ok) {
    const error = new Error((body && (body.message || body.msg || body.error_description)) || `${r.status}`);
    error.code = body && body.code;
    throw error;
  }
  return body;
}

const json = (method, body, headers = {}) =>
  ({ method, headers: { "Content-Type": "application/json", ...headers }, body: JSON.stringify(body) });

async function signIn(email, password) {
  session.set(null);
  const s = await request("/auth/v1/token?grant_type=password", json("POST", { email, password }));
  if (((s.user || {}).app_metadata || {}).role !== "library_editor") {
    throw new Error("Цей користувач не має права змінювати бібліотеку");
  }
  session.set({ token: s.access_token, until: Date.now() + (s.expires_in - 60) * 1000 });
}

async function signOut() {
  try { await request("/auth/v1/logout", { method: "POST" }); } finally { session.set(null); }
}

// The tasks of the last read.
const store = { tasks: null };

// Tags begin with a capital letter, however they were typed.
const tagsOf = (list) => [...new Set(list.map((tag) => tag.trim()).filter(Boolean)
  .map((tag) => tag[0].toUpperCase() + tag.slice(1)))];

async function readTasks() {
  const rows = await request("/rest/v1/library_tasks?select=*&order=created_at,id",
    { signal: AbortSignal.timeout(10000) });
  return rows.map((t) => ({
    ...t,
    tags: tagsOf(t.tags),
    solutions: t.solutions.map((s, i) => {
      const file = (name) => `${SUPABASE.url}/storage/v1/object/public/${BUCKET}/${encodePath(`${s.folder}/${name}`)}`;
      // A file of another site is saved, not opened, only when its server says so.
      const name = `${t.id}${t.solutions.length > 1 ? `-${i + 1}` : ""}.pnml`;
      return { ...s, file, download: `${file(s.model)}?download=${encodeURIComponent(name)}` };
    }),
  }));
}

function loadTasks() {
  store.tasks ||= readTasks().catch((e) => { store.tasks = null; throw e; });
  return store.tasks;
}

// The picture of a solution that stands for it: the one marked, or else the first.
const mainPicture = (s) => s.pictures.find((p) => p.main) || s.pictures[0];

const paths = (s) => [...[s.model, ...s.pictures.map((p) => p.file)].map((name) => `${s.folder}/${name}`),
  ...(s.study?.files || []).map((f) => f.path)];

async function removeFiles(list) {
  if (list.length) await request(`/storage/v1/object/${BUCKET}`, json("DELETE", { prefixes: list }));
}

// Saves a task. A solution with `files` ([{ name, type, blob }]) gets them in a new folder; one
// without keeps its folder. The new files of a study ({ name, type, blob }) get a folder too, and
// numbers for names there: theirs may be of any letters. The row is written after the files, so that visitors never see a task
// without them; what the row no longer names is deleted last.
async function saveTask(task, old) {
  const sent = [];
  const solutions = [];
  const send = async (path, f) => {
    await request(`/storage/v1/object/${BUCKET}/${encodePath(path)}`,
      { method: "POST", headers: { "Content-Type": f.type }, body: f.blob });
    sent.push(path);
  };
  try {
    for (const [i, { files, ...solution }] of task.solutions.entries()) {
      if (files) {
        solution.folder = `${task.id}/${Date.now() + i}`;
        for (const f of files) await send(`${solution.folder}/${f.name}`, f);
      }
      if (solution.study) {
        const folder = `${task.id}/${Date.now() + i}-study`;
        const kept = [];
        for (const [k, f] of solution.study.files.entries()) {
          const path = f.path || `${folder}/${k + 1}.${endingOf(f.name)}`;
          if (!f.path) await send(path, f);
          kept.push({ name: f.name, path });
        }
        solution.study = { ...solution.study, files: kept };
      }
      solutions.push(solution);
    }
    await writeRow({ ...task, solutions }, old);
  } catch (e) {
    await removeFiles(sent).catch(() => {});
    throw e;
  }
  const kept = new Set(solutions.flatMap(paths));
  const unused = old ? old.solutions.flatMap(paths).filter((path) => !kept.has(path)) : [];
  await removeFiles(unused).catch(() => {});
  store.tasks = null;
}

async function writeRow(row, old) {
  const wanted = { Prefer: "return=representation" };
  let rows;
  try {
    rows = await request(
      `/rest/v1/library_tasks${old ? `?id=eq.${encodeURIComponent(old.id)}` : ""}`,
      json(old ? "PATCH" : "POST", row, wanted));
  } catch (e) {
    throw e.code === "23505" ? new Error(`Задача «${row.id}» вже є`) : e;
  }
  // A change the policies do not allow is no error: it changes nothing.
  if (rows.length !== 1) throw new Error("Не збережено: немає прав або задачу вже видалено");
}

async function deleteTask(t) {
  const rows = await request(`/rest/v1/library_tasks?id=eq.${encodeURIComponent(t.id)}`,
    { method: "DELETE", headers: { Prefer: "return=representation" } });
  if (rows.length !== 1) throw new Error("Не видалено: немає прав або задачу вже видалено");
  await removeFiles(t.solutions.flatMap(paths)).catch(() => {});
  store.tasks = null;
}

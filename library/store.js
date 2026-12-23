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

async function readTasks() {
  const rows = await request("/rest/v1/library_tasks?select=*&order=created_at,id",
    { signal: AbortSignal.timeout(10000) });
  return rows.map((t) => {
    const file = (name) => `${SUPABASE.url}/storage/v1/object/public/${BUCKET}/${encodePath(`${t.folder}/${name}`)}`;
    // A file of another site is saved, not opened, only when its server says so.
    return { ...t, file, download: `${file(t.model)}?download=${encodeURIComponent(t.id)}.pnml` };
  });
}

function loadTasks() {
  store.tasks ||= readTasks().catch((e) => { store.tasks = null; throw e; });
  return store.tasks;
}

const paths = (t) => [t.model, ...t.pictures.map((p) => p.file)].map((name) => `${t.folder}/${name}`);

async function removeFiles(list) {
  await request(`/storage/v1/object/${BUCKET}`, json("DELETE", { prefixes: list }));
}

// Saves a task. `files` ([{ name, type, blob }]) replaces all its files; without it they stay.
// The row is written after the files, so that visitors never see a task without them.
async function saveTask(task, files, old) {
  const row = { ...task };
  if (files) {
    row.folder = `${task.id}/${Date.now()}`;
    const sent = [];
    try {
      for (const f of files) {
        const path = `${row.folder}/${f.name}`;
        await request(`/storage/v1/object/${BUCKET}/${encodePath(path)}`,
          { method: "POST", headers: { "Content-Type": f.type }, body: f.blob });
        sent.push(path);
      }
      await writeRow(row, old);
    } catch (e) {
      if (sent.length) await removeFiles(sent).catch(() => {});
      throw e;
    }
    if (old) await removeFiles(paths(old)).catch(() => {});
  } else {
    await writeRow(row, old);
  }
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
  await removeFiles(paths(t)).catch(() => {});
  store.tasks = null;
}

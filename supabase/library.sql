-- The library of solutions: one table of tasks and one public bucket with their files.
-- Run the whole file in the SQL editor of a new Supabase project; running it again is safe.
-- Everybody reads; only a user whose app_metadata has "role": "library_editor" writes
-- (app_metadata, unlike user_metadata, cannot be changed by the user). To make somebody the
-- editor, add them in Authentication > Users, then:
--   update auth.users set raw_app_meta_data = raw_app_meta_data || '{"role": "library_editor"}'
--   where email = '...';
-- "permission denied for table users" means the editor runs as another role: put "reset role;" first.
-- The project's address and publishable key go to library/config.js.

begin;

create table if not exists public.library_tasks (
  id text primary key check (
    id ~ '^[a-z0-9]+(-[a-z0-9]+)*$' and id not in ('labs', 'coursework', 'exam', 'new', 'edit', 'login')),
  section text not null check (section in ('labs', 'coursework', 'exam')),
  title text not null check (title <> ''),
  -- "B11" is shown from the level and the number; label is a mark of another form.
  level text not null default '' check (level ~ '^[A-Z]?$'),
  number integer check (number > 0),
  label text not null default '',
  tags text[] not null default '{}',
  -- Where an exam task is met: "40.2" is task 2 of ticket 40.
  tickets text[] not null default '{}'
    check (array_to_string(tickets, ',') ~ '^([1-9][0-9]*\.[1-9](,[1-9][0-9]*\.[1-9])*)?$'),
  condition text not null,
  -- [{ name, folder, model, pictures: [{ file, caption }], text, simulation,
  --    answers: [{ question, answer, check }] }]; the files lie in the bucket under folder/, and
  -- every new set of files gets a new folder.
  solutions jsonb not null default '[]' check (jsonb_typeof(solutions) = 'array'),
  created_at timestamptz not null default now()
);

alter table public.library_tasks enable row level security;

-- New tables are not open to the Data API by themselves, and older projects open too much.
revoke all on public.library_tasks from anon, authenticated;
grant select on public.library_tasks to anon, authenticated;
grant insert, update, delete on public.library_tasks to authenticated;

drop policy if exists "Everybody reads tasks" on public.library_tasks;
create policy "Everybody reads tasks" on public.library_tasks
  for select to anon, authenticated using (true);

drop policy if exists "Editors add tasks" on public.library_tasks;
create policy "Editors add tasks" on public.library_tasks
  for insert to authenticated
  with check ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

drop policy if exists "Editors change tasks" on public.library_tasks;
create policy "Editors change tasks" on public.library_tasks
  for update to authenticated
  using ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor')
  with check ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

drop policy if exists "Editors delete tasks" on public.library_tasks;
create policy "Editors delete tasks" on public.library_tasks
  for delete to authenticated
  using ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

-- A public bucket: its files open by their address; listing and changing them is for editors.
insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('library', 'library', true, 5242880, array['application/xml', 'image/svg+xml', 'image/png'])
on conflict (id) do update set
  public = excluded.public,
  file_size_limit = excluded.file_size_limit,
  allowed_mime_types = excluded.allowed_mime_types;

drop policy if exists "Editors see library files" on storage.objects;
create policy "Editors see library files" on storage.objects
  for select to authenticated
  using (bucket_id = 'library' and (select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

drop policy if exists "Editors add library files" on storage.objects;
create policy "Editors add library files" on storage.objects
  for insert to authenticated
  with check (bucket_id = 'library' and (select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

drop policy if exists "Editors delete library files" on storage.objects;
create policy "Editors delete library files" on storage.objects
  for delete to authenticated
  using (bucket_id = 'library' and (select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

commit;

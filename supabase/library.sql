-- The library of solutions: a table of tasks, one public bucket with their files, and a
-- table of templates.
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
    id ~ '^[a-z0-9]+(-[a-z0-9]+)*$' and id not in ('labs', 'coursework', 'exam', 'new', 'edit', 'login', 'templates', 'new-template')),
  section text not null check (section in ('labs', 'coursework', 'exam')),
  title text not null check (title <> ''),
  -- Coursework has a level and a number, shown as "B11"; a lab task has its places in label, "5.2, 7.2".
  level text not null default '' check (level ~ '^[A-Z]?$'),
  number integer check (number > 0),
  label text not null default '',
  tags text[] not null default '{}',
  -- Where an exam task is met: "40.2" is task 2 of ticket 40.
  tickets text[] not null default '{}'
    check (array_to_string(tickets, ',') ~ '^([1-9][0-9]*\.[1-9](,[1-9][0-9]*\.[1-9])*)?$'),
  condition text not null,
  -- [{ name, folder, model, pictures: [{ file, caption, main }], text, simulation,
  --    answers: [{ question, answer, check }] }]; main: true is on the picture shown in the list
  -- (none: the first). The files lie in the bucket under folder/, and every new set of files
  -- gets a new folder.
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

-- Templates of Petri objects, for the program's window "Templates online" and the site's page.
create table if not exists public.library_templates (
  name text primary key check (name <> '' and name = btrim(name) and length(name) <= 200),
  description text not null default '' check (length(description) <= 5000),
  -- A library file of the program: the template itself last, those it is made of before it.
  file jsonb not null check (
    file ->> 'format' is not distinct from 'petri-illustrator-library'
    and file #>> '{templates,-1,name}' is not distinct from name
    and length(file::text) <= 2000000),
  -- SVG, shown by the site; the program draws its own.
  picture text not null default '' check (length(picture) <= 2000000),
  created_at timestamptz not null default now()
);

alter table public.library_templates enable row level security;

revoke all on public.library_templates from anon, authenticated;
grant select on public.library_templates to anon, authenticated;
grant insert, update, delete on public.library_templates to authenticated;

drop policy if exists "Everybody reads templates" on public.library_templates;
create policy "Everybody reads templates" on public.library_templates
  for select to anon, authenticated using (true);

drop policy if exists "Editors add templates" on public.library_templates;
create policy "Editors add templates" on public.library_templates
  for insert to authenticated
  with check ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

drop policy if exists "Editors change templates" on public.library_templates;
create policy "Editors change templates" on public.library_templates
  for update to authenticated
  using ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor')
  with check ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

drop policy if exists "Editors delete templates" on public.library_templates;
create policy "Editors delete templates" on public.library_templates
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

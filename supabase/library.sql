-- The library of solutions: a table of tasks, one public bucket with their files, a table of
-- templates, the hearts of the visitors, and the plan of what is to be solved.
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
    id ~ '^[a-z0-9]+(-[a-z0-9]+)*$' and id not in ('labs', 'coursework', 'exam', 'new', 'edit', 'login', 'templates', 'new-template', 'progress')),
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
  --    answers: [{ question, answer, check }], study: { files: [{ name, path }], blocks } }]; the
  -- blocks of a study are told in library/study.js. main: true is on the picture shown first
  -- (none: the first). The files lie in the bucket under folder/, and every new set of files
  -- gets a new folder.
  solutions jsonb not null default '[]' check (jsonb_typeof(solutions) = 'array'),
  -- The outline of the net, a small drawing: see library/glyph.js.
  glyph text not null default '' check (length(glyph) <= 2000),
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

-- Hearts of the visitors, one a browser for each task. Nobody signs in for them, so they are a kind
-- word and no rating. The table itself is closed: only these two functions reach it, so that the
-- names of the browsers stay unseen and one cannot take back the hearts of others.
create table if not exists public.library_hearts (
  task_id text not null references public.library_tasks (id) on update cascade on delete cascade,
  visitor uuid not null,
  primary key (task_id, visitor)
);

alter table public.library_hearts enable row level security;
revoke all on public.library_hearts from anon, authenticated;

create or replace function public.library_heart_counts()
returns table (task_id text, hearts bigint)
language sql stable security definer set search_path = ''
as $$
  select h.task_id, count(*) from public.library_hearts h group by h.task_id;
$$;

-- Gives or takes back a heart, and says how many the task has now.
create or replace function public.library_heart(p_task text, p_visitor uuid, p_liked boolean)
returns bigint
language plpgsql volatile security definer set search_path = ''
as $$
begin
  if p_liked then
    -- The limit keeps a script from filling the database.
    insert into public.library_hearts (task_id, visitor)
    select p_task, p_visitor
    where (select count(*) from public.library_hearts h where h.task_id = p_task) < 10000
    on conflict do nothing;
  else
    delete from public.library_hearts h where h.task_id = p_task and h.visitor = p_visitor;
  end if;
  return (select count(*) from public.library_hearts h where h.task_id = p_task);
end;
$$;

revoke all on function public.library_heart_counts() from public;
revoke all on function public.library_heart(text, uuid, boolean) from public;
grant execute on function public.library_heart_counts() to anon, authenticated;
grant execute on function public.library_heart(text, uuid, boolean) to anon, authenticated;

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
  -- A small drawing of the net, as of a task: see library/glyph.js.
  glyph text not null default '' check (length(glyph) <= 2000),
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

-- The plan of the library: every place a task may be solved for, for the page of the progress.
create table if not exists public.library_plan (
  section text not null check (section in ('labs', 'coursework', 'exam')),
  -- As the marks of the tasks: "B11", "5.2" of a lab, "40.2" of a ticket.
  mark text not null check (mark ~ '^([A-Z][1-9][0-9]*|[1-9][0-9]*\.[1-9])$'),
  title text not null check (title <> '' and length(title) <= 200),
  -- Why it is not counted, in a word: a topic that asks for no model. Empty: it is counted.
  aside text not null default '' check (length(aside) <= 100),
  -- The mark of nearly the same task elsewhere.
  alike text not null default '' check (length(alike) <= 20),
  primary key (section, mark)
);

alter table public.library_plan enable row level security;

revoke all on public.library_plan from anon, authenticated;
grant select on public.library_plan to anon, authenticated;
grant insert, update, delete on public.library_plan to authenticated;

drop policy if exists "Everybody reads the plan" on public.library_plan;
create policy "Everybody reads the plan" on public.library_plan
  for select to anon, authenticated using (true);

drop policy if exists "Editors add to the plan" on public.library_plan;
create policy "Editors add to the plan" on public.library_plan
  for insert to authenticated
  with check ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

drop policy if exists "Editors change the plan" on public.library_plan;
create policy "Editors change the plan" on public.library_plan
  for update to authenticated
  using ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor')
  with check ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

drop policy if exists "Editors delete from the plan" on public.library_plan;
create policy "Editors delete from the plan" on public.library_plan
  for delete to authenticated
  using ((select auth.jwt() -> 'app_metadata' ->> 'role') = 'library_editor');

-- A public bucket: its files open by their address; listing and changing them is for editors.
insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('library', 'library', true, 5242880, array['application/xml', 'image/svg+xml', 'image/png', 'application/gzip'])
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

-- For a project made by library.sql before 1.1.0: a table of templates of Petri objects, and their
-- pages' addresses kept from tasks. A new project needs only library.sql. Running it again is safe;
-- nothing there is changed or deleted.

reset role;

begin;

alter table public.library_tasks
  drop constraint if exists library_tasks_id_check,
  add constraint library_tasks_id_check check (
    id ~ '^[a-z0-9]+(-[a-z0-9]+)*$' and id not in
      ('labs', 'coursework', 'exam', 'new', 'edit', 'login', 'templates', 'new-template'));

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

commit;

select count(*) as templates from public.library_templates;

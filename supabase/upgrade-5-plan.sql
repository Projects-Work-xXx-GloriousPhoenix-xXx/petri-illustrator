-- For a project made by library.sql before 2026-12-31: the plan of the library, for the page of the
-- progress, and that page's address kept from tasks. A new project needs only library.sql. Running
-- it again is safe; nothing there is changed or deleted.

reset role;

begin;

alter table public.library_tasks
  drop constraint if exists library_tasks_id_check,
  add constraint library_tasks_id_check check (
    id ~ '^[a-z0-9]+(-[a-z0-9]+)*$' and id not in
      ('labs', 'coursework', 'exam', 'new', 'edit', 'login', 'templates', 'new-template', 'progress'));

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

commit;

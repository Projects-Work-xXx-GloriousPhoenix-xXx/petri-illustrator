-- For a project made by library.sql of 2026-12-23 (PR #40): several solutions of a task, its level
-- and number, exam tickets. A new project needs only library.sql. Running it again is safe.
-- It only adds: the former columns stay, so the site before the upgrade keeps reading the tasks.

reset role;

begin;

alter table public.library_tasks
  add column if not exists level text not null default '' check (level ~ '^[A-Z]?$'),
  add column if not exists number integer check (number > 0),
  add column if not exists tickets text[] not null default '{}'
    check (array_to_string(tickets, ',') ~ '^([1-9][0-9]*\.[1-9](,[1-9][0-9]*\.[1-9])*)?$'),
  add column if not exists solutions jsonb not null default '[]' check (jsonb_typeof(solutions) = 'array');

alter table public.library_tasks
  drop constraint if exists library_tasks_section_check,
  add constraint library_tasks_section_check check (section in ('labs', 'coursework', 'exam')),
  drop constraint if exists library_tasks_id_check,
  add constraint library_tasks_id_check check (
    id ~ '^[a-z0-9]+(-[a-z0-9]+)*$' and id not in ('labs', 'coursework', 'exam', 'new', 'edit', 'login')),
  -- New tasks do not fill the former columns.
  alter column folder drop not null,
  alter column model drop not null;

-- What a task had becomes its first solution.
update public.library_tasks
set solutions = jsonb_build_array(jsonb_build_object(
  'name', '', 'folder', folder, 'model', model, 'pictures', pictures,
  'text', solution, 'simulation', simulation, 'answers', answers))
where solutions = '[]' and folder is not null;

-- The mark of a coursework task, "B11", becomes its level and number.
update public.library_tasks
set level = left(label, 1), number = substr(label, 2)::integer, label = ''
where section = 'coursework' and level = '' and label ~ '^[A-Z][1-9][0-9]{0,3}$';

commit;

select id, level, number, jsonb_array_length(solutions) as solutions from public.library_tasks order by id;

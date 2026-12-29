-- For a project made by library.sql before 2026-12-29: the small drawings of the tasks and the hearts
-- of the visitors. A new project needs only library.sql. Running it again is safe; nothing there is
-- changed or deleted.

reset role;

begin;

alter table public.library_tasks
  add column if not exists glyph text not null default '' check (length(glyph) <= 2000);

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

commit;

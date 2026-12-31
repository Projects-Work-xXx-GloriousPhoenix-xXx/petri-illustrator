-- For a project made by library.sql before 2026-12-31: the small drawings of the templates. A new
-- project needs only library.sql. Running it again is safe; nothing there is changed or deleted.

reset role;

alter table public.library_templates
  add column if not exists glyph text not null default '' check (length(glyph) <= 2000);

notify pgrst, 'reload schema';

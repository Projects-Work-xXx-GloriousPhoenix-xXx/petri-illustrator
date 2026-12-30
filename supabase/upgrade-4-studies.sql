-- For a project made by library.sql before 2026-12-30: lets the bucket keep the results of runs
-- (.runs, packed by gzip) for the studies of the solutions. A new project needs only library.sql.
-- Running it again is safe; nothing there is changed or deleted.

update storage.buckets
set allowed_mime_types = array_append(allowed_mime_types, 'application/gzip')
where id = 'library' and not ('application/gzip' = any (allowed_mime_types));

-- Shows what is allowed now: application/gzip should be in it.
select id, file_size_limit, allowed_mime_types from storage.buckets where id = 'library';

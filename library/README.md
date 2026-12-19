# Library of solutions

Tasks solved with Petri Illustrator, published to GitHub Pages by `.github/workflows/pages.yml`
on every push to `main` that changes this folder. Each task shows its condition, the net and a
download of its `.pnml`.

## Adding a task

1. Make a folder `tasks/<id>/` (`<id>`: lowercase latin letters, digits and `-`).
2. Save the model there as `model.pnml`.
3. Draw its pictures into the same folder: `just library` (or
   `petri-illustrator --export tasks/<id>/model.pnml tasks/<id>`). This writes `petri-net.svg`,
   and `petri-object-model.svg` and `petri-object-model-folded.svg` when the model has Petri
   objects, each drawn in its own view (Petri net, Objects, Folded) with that view's layout.
4. Write `tasks/<id>/task.json`:

   | Field | |
   |---|---|
   | `section` | `labs` (Схеми з лабораторних) or `coursework` (Теми з курсових) |
   | `title` | the task's name |
   | `label` | optional: a short mark, such as a variant number |
   | `tags` | optional: words to search by |
   | `condition` | the condition, in Markdown |
   | `model` | `model.pnml` |
   | `pictures` | `[{ "file": "petri-net.svg", "caption": "…" }]`, the first is shown in the list |
   | `solution` | optional: how the model is built, in Markdown |
   | `simulation` | optional: how the answers were got (time, runs, seed) |
   | `answers` | optional: `[{ "question", "answer", "check" }]`; `check` is a known value to compare with |

5. Add `<id>` to `tasks.json`.

Markdown here means paragraphs, `-` and `1.` lists, `###` headings, pipe tables, `**bold**`,
`*italic*` and `` `code` ``.

Look at it locally with `just library-serve` and open http://localhost:8000.

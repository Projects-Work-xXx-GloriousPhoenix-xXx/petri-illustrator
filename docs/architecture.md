# Architecture

Petri Illustrator is a Cargo workspace. The model, the simulation and the file formats know
nothing about the GUI, so they can be tested on their own and reused from the command line.

```text
crates/
  petri-core/         model: places, transitions, arcs, markings, firing rules,
                      arc kinds (ArcKind trait + ArcKindRegistry)
  petri-sim/          simulation: token game now; event-driven stochastic engine next
  petri-io/           files: native JSON format and PNML
  petri-illustrator/  desktop app (egui/eframe): canvas editor, simulation runs, charts
```

Dependencies only point down: `petri-illustrator` → `petri-sim`, `petri-io` → `petri-core`.

## Extensions of the formalism

The meaning of an input arc is not hard-coded. Each arc stores the id of an *arc kind*; the kind is
looked up in an `ArcKindRegistry` and answers:

| Question | Method | Standard | All | Inhibitor | Information, hold | Dynamic priority |
|---|---|---|---|---|---|---|
| Does the arc allow firing? | `enables(w, M(p))` | `M(p) ≥ w` | `M(p) ≥ w` | `M(p) < w` | `M(p) ≥ w` | always |
| How many tokens does firing take? | `consumes(w, M(p))` | `w` | `M(p)` | 0 | 0 | 0 |
| What does it add to the priority? | `priority_bonus(w, M(p))` | 0 | 0 | 0 | 0 | `w · M(p)` |

Conflicts between enabled transitions are resolved by dynamic priority (the sum of bonuses), then
by static priority, then at random.

The built-in kinds use the same mechanism as new ones. Behaviour that depends on time – such as the
*holding arc*, which interrupts a transition in progress when its place loses its token (the kind is
registered already; for now it acts as an information arc) – will add
hooks that the simulation engine calls; those hooks belong to the arc kind, not to the engine.

## Simulation

`petri_sim::Simulation` is event-driven and stochastic, with the rules of the coursework engine
(`PetriObj`):

- a firing starts by taking the input tokens and ends, after the transition's delay, by putting
  the output tokens;
- a transition may have several firings in progress, up to its *channels* (no limit by default,
  as in PetriObjModelPaint; set 1 for the coursework engine's behaviour); a transition that takes
  no tokens has one at a time, or it would start without end;
- at each moment the firings due then end first; then, while some idle transition is enabled, the
  most preferred one starts (dynamic priority, then static priority), chosen among equals at
  random by their probabilities as in PetriObjModelPaint (`Transition::probability`; 1 is an
  equal share, and probabilities that do not add up to 1 are taken in proportion);
- a firing of zero delay ends in the next round at the same moment; a cycle of zero delays that
  never lets time move on is reported as an error;
- after each start, firings in progress whose hold arcs (`ArcKind::holds`) no longer allow them
  are interrupted and their tokens go back;
- `step` does one thing at a time (one firing starts or ends), in the same order as a full run;
- a seeded xoshiro256** generator, so a run with the same seed is repeated exactly;
- statistics after an optional warm-up: time-weighted mean and max tokens per place; busy share,
  ended and interrupted firings per transition; a trace of events.

What goes beyond counts of tokens is kept only where a net asks for it (`engine/tokens.rs`): a place
whose tokens have numbers (`Place::numbers`) or lie on the way of a measured time
(`Net::token_times`) holds a queue of them, each with its number and the starts of the times it
carries; the other places stay plain counts. A firing keeps what it took until it ends, and its
output arcs say what the new tokens get (`Arc::number`; the k-th put, of the k-th taken).
`Collected` gathers the times with a generator of its own, so measuring changes nothing in the run,
and `fit` compares laws with them. `Series` runs many nets with many seeds on several threads; its
results do not depend on how many. `Estimate` is a mean with its 95 % error by Student's
distribution.

Petri objects: a net may be divided into objects (`Net::objects`; each place and transition
names its object, or none). Objects share tokens only through reference places: a place with
`reference` set stands for another place and uses its tokens (`Net::resolve`), so the firing rules
see one place. In a conflict the object priority decides first, then dynamic and static priority,
then chance. Statistics and the trace name transitions and places `Object.Name`.

An object may lie inside another (`PetriObject::parent`); `Net::validate` refuses an object inside
itself. A node names the innermost object it is in; the nodes of an object are its own and those
of the objects inside it (`diagram::nodes_within`). Nesting is structure only, as in
PetriObjModelPaint: in a conflict each transition's own object priority counts, not those of the
objects around it. Names take the whole path, `Bank.Hall.Cashier 3.Serve`. A frame goes round the
frames inside it; a folded object hides everything inside it, and its ports are its places, at any
depth, linked to places outside it. Links are drawn as lines (`links.rs`): `Place::line` of a
reference place holds the place its line goes to, if not the one it stands for (any place standing
for the same one; `Net::link_end` never lets the lines make a ring), and for each view of the
objects its bends and the spots on the boxes chosen for its ends. The firing rules ignore it. An
object with no place in the view shown yet gets one beside its like, clear of the others
(`views::settle`). An arc keeps the points it bends at as steps from its transition (`Arc::bends`), so
they follow it through folding, copies and turned instances; the view of the net has its own.
Where the user has chosen the points at which it meets its nodes (`ArcEnds`), these are steps from the
middles of the nodes. `beside`, there and in `Route` of a link, says that the lines next to the
one moved keep the places they had; files of older versions are without it and drawn as before. Removing an object leaves its nodes and the objects inside it
to the object around it. `diagram::group` makes an object of objects and nodes and puts it in the
innermost object around all of them; copying an object copies the objects inside it, and
deleting one deletes them.

Copies in the view of the net: with an object ×N of at most 300 nodes in all, `net_copies` shows
a net made by `petri_sim::write_out`, and the model waits in `App::stash` with `App::copies_from`
telling which copy of what each node is. After every edit the drawing goes back to the model
(`net_copies/keep.rs`): `Layouts::copies`, `ArcBends::copies` and `CrossingLook::copies` hold the
look of each copy; anything else done to a copy is undone. `App::document` is always the model.
Of more than 300 nodes `petri_sim::write_out_ends` gives the first two copies and the last; that
drawing is only looked at and moved, and a run takes the model (`App::leave_sample`).

Templates: `Net::templates` holds each `Template`, a small net of its own with its inputs (roles
of places each instance connects outside) and parameters (`ParameterTarget`: a field of a node or
arc, by role). An object whose `template` names one is an instance; its `values` set parameters.
The editor derives instances from their templates (`templates::derive`) after every edit: the
same nodes, arcs, fields and layout, then the instance's values; an edit of an instance itself is
undone. While a template is open in a tab, `App::net` is the template's net and the whole net
waits in `App::stash`. Older files with linked copies get a template made of the first copy. The
firing rules ignore templates.

A template's net may hold objects (`PetriObject::role` tells them apart), instances of other
templates among them. An instance of it holds an object for each, made by `derive` with the
template's name, priority, template and values; a node corresponds to the template's node with the
same role in the object with the same role (the instance's own nodes, like the template's, in
none). Objects inside an instance are part of it: they move and are derived with it
(`templates::instance_root`). `derive_all` first makes the instances inside templates' nets what
their templates say, a template after those it holds (`template_order`; templates in a cycle are
left alone, and the editor refuses to make one), then the net's instances. Inputs and parameters
are the template's own places. A parameter is a field of the template's own nodes, or, with
`Parameter::objects`, of the nodes with the target's roles in each of these objects of it (the
editor puts every instance of the same template there): an instance's value then sets them over
what their own templates say. Making a template of an object with objects inside
(`from_object`) copies them; a place inside that stood for a place outside becomes a reference to
a new input of the template.

Delay laws (`Delay`): constant, uniform (mean ± spread), exponential, normal (negative samples
count as 0), Erlang (the sum of `shape` exponential phases with the mean in all) and empirical
(points of the distribution function, linear between them, sampled by its inverse). `sample`
draws as many uniform numbers as its law needs from the engine's generator.

Symbolic parameters (`Net::symbols`, `petri_core::Symbol`): named numbers of the model. A place's
initial tokens, a transition's delay mean, priority, probability and channels, an arc's weight and
the count of an object ×N can be bound to one by name (`Place::tokens_symbol`,
`Transition::symbols`, `Arc::weight_symbol`, `PetriObject::count_symbol`).
`Net::apply_symbols` writes the values into the bound fields, so the simulation, the files and
everything else read plain fields; the editor runs it after every edit with the templates
(`templates::derive_all`), after the instances' own values. `validate` reports a missing
parameter or a value that does not fit its field (tokens that are not whole, a probability above
1, the mean of an empirical law). Renaming a parameter renames its bindings; removing it frees
them. A copied fragment carries the parameters it is bound to.

## Layout

`layout::arrange` lays out nodes in layers, after Sugiyama:

- **Columns.** Cycles are cut: in a cycle through a place with tokens (a strongly connected part, found by Kosaraju), the arcs into that place are turned back, so the flow starts there; other cycles are cut by a depth-first walk. Each node then goes one column after the furthest node feeding it, and a node fed by nothing goes just before what it feeds. Only arcs that move tokens set columns; arcs that only read a place pull their ends near each other.
- **Order.** Long arcs get a hidden waypoint in every column they pass. The order in each column comes from barycentre sweeps back and forth, keeping the order with the fewest crossings.
- **Rows.** Each node moves level with its neighbours, without coming closer than one row to the node above it.
- **Spacing.** Columns are 120 apart, rows 120, on the 20-unit grid. Parts not joined by arcs are stacked.

Petri objects are blocks. Each object is laid out on its own (`layout::level`): the objects directly inside it are blocks laid out the same way, beside its own nodes; an instance keeps its template's shape. A block gets room for its frame and title, so frames inside one frame do not overlap. The blocks are then laid out the same way, by the flow between them: a block putting tokens into a shared place comes before the blocks taking them, and reading sets no direction. Each column of blocks is stacked and centred. What is arranged keeps its top-left corner. The editor's *Arrange* (`Ctrl+L`) and the MCP `arrange` operation call it.

## Files

- **Native:** JSON with a format tag and version (`petri-illustrator`, version 1). Holds everything,
  including layout and extension arcs.
- **PNML:** place/transition nets (ISO/IEC 15909-2) with the `toolspecific` elements of
  PetriObjModelPaint (`tool="PetriObjModel"`): `timeDelay`, `delayMeanValue`,
  `standardDeviation`, `distribution` (`exp`, `unif`, `norm`), `priority`, `probability`;
  arcs with `informational`, `hold` and `dynamicPriority`; parameters by name:
  `initialMarkingParameter`, `timeDelayParameter`, `priorityParameter`,
  `probabilityParameter`, `multiplicityParameter`. PetriObjModelPaint keeps no values of
  parameters: ours go to the `petri-illustrator` element of the net, and a parameter without one
  starts at the value of its first field, with a warning. What PetriObjModelPaint has no element for (inhibitor arcs and
  other kinds, channels, label positions, orientation, Erlang and empirical delays: there a
  constant of their mean, here the whole law as JSON) is written to
  `toolspecific tool="petri-illustrator"`, which other tools skip. Pages are Petri objects (with
  the `petriObject` name, priority and folding of PetriObjModelPaint; its page of free elements is
  no object), and `referencePlace` elements reference places. The page of an object inside another
  lies inside the other's page; each page has a `petriObject index` in 0..pages, which
  PetriObjModelPaint requires once pages nest, and objects are read in the order of those indices. Pages that share a `modelId` are
  instances of one template; templates and roles are written to the `petri-illustrator` element. Other distributions are read as
  constants, with a warning.

## Pictures

`export` draws a picture with the canvas's own drawing code onto an egui layer of its own, then
takes the shapes back from that layer and writes them as SVG (circles, lines, paths, rectangles,
and text at its baseline). There are two styles: as on the canvas (light theme), and *figure*,
as in a report: the canvas draws with `Palette::textbook` (black on white, places shared with
other objects shaded grey, parameters in grey italics), labels are handed back as
`export::Text` to be written as SVG text with an anchor, and the font is DejaVu Sans. A PNG is
that SVG rasterized by `resvg`, with egui's fonts and the system's. The Petri net is drawn from `export::fused`: reference places fused into their places,
objects dropped; nodes stay where they are in the model. The model is drawn with frames and link lines. A Petri object's picture is
the whole net cut to its frame; in a figure it has a title instead of the frame, and a
template's figure lists its instances. The scheme of objects, `export::draw_cards`, is a card per
object (a small picture of its net, its name, its template, its ports: the places it shares) in
columns as the frames stand, with right-angled lines between ports in lanes in the gaps.
`export::Job` writes the files on a thread of its own (rasterizing is slow) and reports its
progress to the window; the system fonts are loaded once.

## MCP server

`mcp` is the protocol: a `tiny_http` server on a thread of its own (`mcp::server`, started and
stopped from the *MCP* menu), at `127.0.0.1:8766/mcp` or the port chosen (`mcp::settings`)
(JSON-RPC 2.0 over HTTP POST, single messages and batches; requests with a foreign `Origin` are
refused). `initialize`, `ping` and `tools/list` are answered there; a `tools/call` is sent over a
channel to the window, which wakes and takes it in its next frame (`App::serve_mcp`). The tool runs
on a thread of its own (`mcp_tools::away`), on a copy of the document in an `App` that no window
shows, so the window is drawn and used however long it takes. What it changed is put into the
window's document as one entry of the history; if the user has changed the net meanwhile, the tool
runs again on the net as it is now. Only the tools about the window itself (open, save, undo, the
library) run within its frame. `--mcp-stdio` runs `mcp::bridge` instead of the window:
newline-delimited JSON-RPC from standard input is posted to the server and the replies are
written to standard output; if no window listens, it answers the greeting and the list of tools
itself, so that a client starting up opens nothing, and for a tool call it starts the window as a
detached process and waits for it.

The interface speaks eleven languages (`i18n`). The code holds the English texts, in `tr("…")`
or, with values, `trf!("… {name} …", name)`; `assets/languages` has a JSON file for each
other language that maps them to their translations. A test reads the sources and fails on a text
without one in any language, on one no longer used, on values that differ, and on a character that
the fonts lack. Japanese and Chinese are drawn with a font of the system (`i18n::fonts`), as one of
our own would be many megabytes. A new language is a file, a flag in `assets/flags` and a line in
`i18n/language.rs`. Errors of the other crates stay English there and are recognised by their fixed parts when shown
(`i18n::problem`). Tool calls run in English (`i18n::in_english`).

`update` asks GitHub for the latest release when the program starts, in a thread of its own; a
failure shows only when the user asked. The archive for the system is checked against the SHA-256
GitHub gives for it. A running program can be renamed but not overwritten on Windows: it becomes
`….old0`, the new one takes its name, and the next start removes the old one. The names of the
archives and of the folder in them are those of `.github/workflows/release.yml`; to try an update,
set `PETRI_ILLUSTRATOR_UPDATES` to an address that answers as GitHub does.

`mcp_tools` holds the tools. Elements have ids of the revision read (`p3`, `t0`, `a5`, `o1`);
the revision is a hash of the document, and an edit given an older one is refused. An
`edit_model` batch is applied to a copy, with ids mapped as removals shift indexes and new
elements named by keys; the copy is made consistent with the templates and validated, and only
then put in place: a failing batch changes nothing. With `template`, the batch edits a
template's net and its instances follow. Pictures (`render_model`, `export_pictures`) are drawn
by `export`'s code, the same as *Export picture*.

## Testing the engine

- Unit tests for each arc kind and for firing.
- Deterministic nets (constant delays, no conflicts) are checked exactly.
- Stochastic nets are checked statistically: means over many seeded runs within a tolerance,
  against analytic results (e.g. queueing models) and against results of earlier implementations
  in C# and Java.

<div align="center">

# Petri Illustrator

**A desktop editor and simulator for Petri nets — with room for your own extensions of the formalism.**

[![CI](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/actions/workflows/ci.yml/badge.svg)](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-22c55e)](#license)
[![Rust 1.95+](https://img.shields.io/badge/rust-1.95%2B-CE422B?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![egui](https://img.shields.io/badge/GUI-egui-3b82f6)](https://github.com/emilk/egui)
![Platforms](https://img.shields.io/badge/platform-Windows%20%C2%B7%20Linux%20%C2%B7%20macOS-64748b)

</div>

## What it is for

- Drawing place/transition nets on a canvas and running them, step by step or as a timed
  stochastic simulation with statistics.
- Petri-object models: a net divided into objects that share places through reference places, with object priorities, as in Petri-object modelling.
- **Extensions of the formalism.** Arc kinds are pluggable. Built in so far:
  - standard arcs (solid line, filled arrowhead);
  - inhibitor arcs (small circle) — the transition fires only while the place holds fewer tokens
    than the weight;
  - information arcs (dashed line, filled arrowhead) — need the tokens but take none;
  - holding arcs (dashed line, double open arrowhead) — like information arcs, and in a timed
    run a firing in progress is interrupted when the place loses its tokens;
  - dynamic-priority arcs (dash-dot line, open arrowhead, the weight in a circle: ⊕, ⊖, +2, −3)
    — take no tokens and add `weight × tokens` to the transition's priority; the weight may be
    negative.

  More kinds can be added the same way. See [how arc kinds work](docs/architecture.md#extensions-of-the-formalism).
- Files in PNML by default, which keeps everything and opens in PetriObjModelPaint (with delays, priorities and information, hold and dynamic-priority arcs; pages are Petri objects), or in a native JSON format.

## Download

The program for your system is on the page of [releases](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest); unpack it and start it, there is nothing to install:

- **Windows** (10 or newer): `…-windows-x64.zip`, with `petri-illustrator.exe`.
- **macOS** (11 or newer, Apple and Intel processors): `…-macos.zip`, with *Petri Illustrator.app*.
- **Linux** (x86-64, glibc 2.35 or newer, such as Ubuntu 22.04): `…-linux-x64.tar.gz`.

The builds are not signed with a paid certificate, so the system warns the first time. On Windows,
*More info → Run anyway*; on macOS, *System Settings → Privacy & Security → Open Anyway*.
`SHA256SUMS.txt` has the checksums of the files.

Files saved by one version open in every later one.

## Build from source

You need [Rust](https://rustup.rs) (on Windows, also the Visual Studio Build Tools with
*Desktop development with C++*). Then:

```sh
git clone https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator
cd petri-illustrator
cargo run --release -p petri-illustrator
```

On Linux, install the GUI libraries first — see [CONTRIBUTING.md](CONTRIBUTING.md#development-setup).

## Using the editor

| Action | How |
|---|---|
| Tools | The rail on the left of the canvas, drawn as what they add: **Select** (arrow), **Place** (circle), **Transition** (bar), **Arc** (an arc of the kind chosen), then *Make Petri object*; the triangle in the corner of *Arc* (or a right click on it) chooses the arc kind. The modes (*Edit*, *Token game*, *Simulation*) are one switch at the top (`Shift+E`, `Shift+T`, `Shift+S`), and the buttons of the view float over the canvas's corners: *Arrange* at the top left, the house (to the origin of the grid) at the top right, the zoom (a click fits the net) at the bottom right. On the left, *Templates*, *Library* and *Objects* (the Petri objects as a tree of what lies in what; a click selects one); the (i) beside each says what it is, and the icons at the right of a row (＋ an instance, the bookmark to keep it in the library, × to delete a template or remove it from the library) show under the pointer; a right click on a template's row or tab also deletes it, its instances staying as plain objects. A right click on the canvas opens a menu for the selection (a node or object not selected is selected first): *Make Petri object*, *Arrange*, *Copy*, *Duplicate*, *Select all*, *Delete*. A message in the status bar gives way to the tool's hint after a few seconds; an error stays until the next one |
| Add a place / transition | Tool **Place** (`P`) or **Transition** (`T`), click on empty space |
| Draw an arc | Tool **Arc** (`A`): drag from a place to a transition or back, or click one and then the other. The arc kind is chosen in the corner of the Arc tool (the arc on the tool shows it), or by holding `A`: after a moment the kinds come up in a wheel round the pointer, and releasing `A` over one takes it (in the middle, the kind stays); output arcs are always standard. Drawing the same arc again adds 1 to its weight |
| Select | Tool **Select** (`V`): click; `Ctrl`+click adds or removes; drag on empty space for a selection box (`Ctrl` to add); `Ctrl+A` selects everything |
| Move | Drag a selected node: the whole selection moves (snaps to the grid, hold `Alt` to move freely) |
| Copy, cut, paste, duplicate | `Ctrl+C`, `Ctrl+X`, `Ctrl+V` (pastes under the pointer, also between two windows), `Ctrl+D`; taken names get the next free number |
| Change names, tokens, priority, weight, arc kind | Panel on the right, for the selected item |
| Turn a transition (standing / lying bar) | `R`, or *Orientation* in the panel; in the view shown, the others keep theirs |
| Reverse an arc | `R` with only arcs selected, or *Reverse arc* in the panel; the reversed arc is standard |
| Tokens and weights by keys | `+` and `-`: a token more or less in the selected places; with only arcs selected, one more or less in their weight |
| Change an output arc into an input arc (to give it a kind) | *Reverse arc* in the panel |
| Language | *View → Language*, each with its flag: English, Ukrainian, German, Spanish, French, Italian, Polish, Czech, Russian, Japanese or Simplified Chinese (the last two with a font of the system). It changes at once and is remembered; nets, names in them and what AI assistants read stay as they are |
| Where a name is drawn | *Label* in the panel: one of eight arrows, or *A* (auto: the name keeps clear of arcs and other nodes). The view of the net has places of its own for the names; in the views of the objects a name in an instance is placed in its template, so in every instance |
| Petri objects | Select nodes, then `Ctrl+G` (*Edit → Make Petri object*, or a right click on the canvas): a frame with the object's name. Only a finished net becomes an object: every transition takes tokens by an arc that consumes them (an information, inhibitor, hold or dynamic-priority arc takes none) and puts tokens out, and every place has an arc; otherwise the status bar says what is missing. The same holds for making a template, keeping it in the library and placing its instances; while a template is edited in its tab it may be unfinished, and its panel says what is left. Drag the name to move the object, double-click it to fold the object into one box; its places linked to other objects stay on the box's edge as ports, on the side facing their links; a place linked to several sides has a port on each. The ports' names are inside the box, which grows to fit them. Frames and boxes lie on the grid lines. In the panel: name, priority (higher wins when objects compete for a token; with nothing selected, *Object priorities* in the net's panel lists them all), *Duplicate*, *Ungroup*, *Delete*. A node's object can also be chosen in its panel. Objects may lie inside objects: select objects (and nodes) and press `Ctrl+G` to put them in a new object, which lies where they were; or choose *Inside* in an object's panel. The outer frame goes round the inner ones, folding it hides them all, *Duplicate* and *Delete* take the objects inside along, *Ungroup* leaves them to the object around, and names in statistics take the whole path (`Bank.Cashier 3.Serve`). PNML keeps the nesting as PetriObjModelPaint does. Nesting does not change the firing rules: each object keeps its own priority, as in PetriObjModelPaint |
| Repeats | *Find repeats* (*Edit* menu, a right click, or the panel of a selection) turns a plain net into Petri objects: select one part of it, and every part built the same (nodes, arcs and their kinds, probabilities) gets a frame. Untick those to leave, name the template, and *Make objects*: they become instances of one template, with the delays, priorities, channels, tokens and weights that differ as its parameters. All that is selected goes into the object: a place in several parts lies in one object (the one that takes from it), and the others and the rest of the net get reference places for it; places not selected stay outside, with reference places in the objects; the net works as before, and its own drawing stays in the *Net* view. |
| Many equal objects | *Count* in an object's panel, say 200 cameras: it stays one object, drawn `×200`, and a run has 200 copies of it, each with its own tokens and random delays. A place joined with anything outside the object is one for all the copies, whichever side it is drawn on. During a run the canvas shows one copy, its number beside the name; choose which under *Copy on the canvas* in the panel. Statistics give a row for all the copies together and one for a single copy (the mean, and the least and the most). An object inside another counted one is there that many times in each copy. The token game plays one copy. The *Petri net* view draws every copy as nodes of its own while the net has at most 300 of them: there the copies can be moved, renamed, bent and coloured one by one, played and simulated, and exported; the net itself is changed in *Objects* |
| Copies that differ | *Differences between copies…* in the panel of an object ×N opens a table: a row for each copy, a column for each thing they differ in — parameters of its template (`t` = 2, 3.5, 4, 5; a whole column can be typed as a list, of numbers or of model parameters: `t1, t2, t3, t4`) and the outside places it is connected to (output 1, 2, 3, 4; *In turn* links the copies to places numbered one after another). So four ports with their own delays and routes are one *Port ×4*. The first row is the object itself, what the panel and the canvas show; a label such as `d = t` stands for values that differ. Lines go to the places of all the copies. A place inside the object with *Shared by all the copies* ticked in its panel (a common buffer, a common counter) is one for all of them, drawn with a double circle; without it each copy has its own |
| Arrange | `Ctrl+L` (*Edit → Arrange net*): lays the net out left to right along the flow, on the grid. A fork's branches lie evenly above and below the node they leave; a place that only loops with one transition at the start or end of the flow (a source, a resource) sits on its row, beside it; one in the middle of the flow sits under its transition. Arcs that move tokens set the columns; a cycle starts at its place with tokens; arcs that only read a place (information, inhibitor, hold, dynamic priority) keep their ends near each other. The *Petri net* view is laid out as a net without objects; elsewhere Petri objects are laid out as whole blocks in the order tokens pass between them, each laid out the same way inside (objects inside it as blocks of their own), instances of templates keeping their template's shape. With a selection, only the selected nodes and objects move. The top-left corner stays where it was; `Ctrl+Z` puts everything back. In the *Folded* view the boxes go along the flow in columns, side by side in line, and what is inside them stays as it is |
| Templates | The *Templates* panel on the left, in the *Objects* view, lists them: *New*, or *From object*: of the selected Petri object, of the selected nodes (made an object first), or, with nothing selected, of all the nodes in no object (also *Make template* in an object's panel). Click one to open it in its own tab and edit it like a net: every instance follows. In a template, *Per instance* in a node's or arc's panel marks a delay, priority, channels, initial tokens or weight as a parameter, and *Input* marks a place each instance connects to a place of another object (drawn dashed). *Place instance* adds one. On the net an instance's nodes and arcs cannot be changed, only moved as a whole; its panel sets its own name, priority, parameter values and where its inputs are connected. *Unlink* makes it a plain object. ＋ at the right of a template's row, or dragging it onto the net, adds an instance there. A template may hold objects: make one *From object* of an object with objects inside (say a hall with a queue and cashiers that are instances of a *Cashier* template), or drag a template into an open template's tab. Its instances hold such objects too, made by it; a change of *Cashier* reaches every cashier of every hall. A place of an inner object that took from a place outside becomes an input of the template. Its parameters are its own nodes' fields. A template never lies inside itself. Keeping such a template in the library keeps the templates it is made of too. *Per instance* on a node of an object inside the template makes a parameter of the whole that sets that field in the object and every other instance of the same template there: one *Serve delay* of a hall for all its cashiers, over what *Cashier* says |
| Template library | The bookmark button beside a template keeps it in the *Library* (stored with the program's settings, for every net); ＋ or dragging from the Library adds the template to the net with an instance. The bookmark button again updates it; ✕ removes it from the library |
| Code | *File → Code*, or a right click on the canvas: the function in Rust that builds the selected Petri object with [`petri-core`](crates/petri-core), such as `create_server(net: &mut Net, queue: PlaceId, mean: f64) -> Server`: places, transitions, input and output arcs of every kind, delays, channels, priorities. It adds the object to a net and returns the ids of its nodes. Places shared with other objects are arguments, so objects are joined by giving a place of one to the function of another; parameters of the model and of the object's template are arguments too. With nothing selected, or *The whole net* chosen, the function returns the whole net. The drawing (positions, bends) is not in the code. In another project: `petri-core = { git = "https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator" }`, and `petri-sim` likewise to run the net |
| Export pictures | *File → Export picture…*: tick what to export — the Petri net (references fused into their places, without objects), the Petri-object model (objects in frames, dashed links from references to their places; folded objects unfolded if asked), each template, each Petri object, and a scheme of links (a card per object with the places it shares as ports, right-angled lines between ports of one place). Two styles: *figure*, as in a report (black on white, shared places shaded, parameters in italics, DejaVu Sans, titles instead of frames), or as on the canvas. SVG, or PNG at 1–4×; white or transparent background. The words added to the pictures (“an instance of …”) are in any of the languages of the program, whatever the interface's language. Crossing lines are drawn as in the window or as chosen there, arcs and links apart: a hop, a dot, a hollow dot, a cross or nothing. One picture asks for a file name. Several go into a folder named after the net: `petri-net`, `petri-object-model`, `object-links`, `templates/…`, `objects/…`. Files are written in the background, with a progress window |
| Shared places | Select a place, then *Use in* another object; a node drawn inside an object's frame joins the object: a reference place (dashed circle) in that object shares the place's tokens, and the place itself gets a double outline. Draw its arcs like any place's. Selecting or hovering a reference place or its place shows the link as a dashed line (*View → Show links between Petri objects* shows all of them, remembered); drawing a line (Arc tool) from a reference place to another place, or back, makes it stand for that place; a line from a place of one object to a place of another links them: the first becomes a reference place standing for the second (it gives it its tokens). A reference place can have a name of its own (*Name*; empty: the name of its place), so the shared place can be called otherwise in each object; in an instance it is called as in its template. Deleting a place deletes its references |
| Bent arcs | Drag an arc with the Select tool to bend it; drag a bend (a small square on the selected arc) to move it (`Alt`: off the grid), click it to type its coordinates in the panel, press `Del` or double-click it to take it out; the panel lists the bends with their coordinates, which may be typed, and *Align to the grid* moves all of them to it; *Straighten* takes out all. A node's panel has its coordinates too. The view of the net keeps bends of its own. In the views of the objects an arc of a template's instance bends in the template, and so in every instance |
| Folded view | Only shows the model: no tools and nothing to add there. An object ×N is drawn as a stack of boxes |
| Size of a box | Select a folded object and drag an edge or a corner of its box, on the grid: the other edges and the ports you placed stay where they are. A box grows by itself for the names of its ports and gets no smaller; *Automatic* in its panel gives the size back to the program |
| Lines of links | A place shared by many objects is one place, and any two of its representatives can be joined by a line: click a link, then drag its end to another of them (they light up), choose *Goes to* in its panel, or, in *Objects*, draw a line between the two with the Arc tool. Drag a line to bend it, a bend to move it (`Alt`: off the grid), double-click a bend to take it out. Drag an end along a folded object's box to give that line an output of its own; drag a port to move all its lines. Each view of the objects keeps its own bends and ends; *Straighten* and *Reset ends* give them up. `Del` or *Delete link* takes the link apart: the reference place becomes a place of its own, without tokens. Where lines cross, one goes over the other in a small arc; *View → Crossing lines* makes it a dot, or nothing |
| Colours of lines | Click an arc, then *Colour* in the panel: five greys, a palette, or an exact colour by RGB, HEX or HSL; *Default* goes back to black. With a place or a transition selected, *Colour of arcs* paints all its arcs at once, or, with *Incoming and outgoing alike* off, those into it and those out of it apart. Several arcs selected are painted together. Colours show in every view and in the exported pictures, and are saved in PNML. Links between objects are coloured apart: a link clicked has its *Colour*, a place its *Colour of links* (the lines of all copies of an object are alike). An arc of a template's instance has the colour of its template, and so in every instance |
| Order of arcs | *Layer* in the panel of an arc (or of several) says which are drawn over which where they cross: *To front*, *To back*, or a number; the same is in the menu of the right mouse button. A line put over another also hops over it. |
| Crossings | *View → Crossing lines*: one line hops over the other, a dot, a hollow dot, a small cross, or nothing; *Size* below is that of the marks; a column for arcs, another for the dashed links between objects (and where these cross arcs). Click a single crossing (a ring shows under the pointer) to give it another style or size than the others have, or no mark, and to say which of its arcs is over the other; lines that only join at a common bend do not cross there: a click selects the bend of one, and its coordinates in the panel move those of the others along or not (*With the other lines*); the right mouse button brings up the styles at once. The choice is kept in the net, for each view; one made in a template holds in all its instances |
| Light / dark theme | *View → Theme* (remembered) |
| Help | *Help*: the keyboard and mouse shortcuts, a short guide, the documentation and the issue tracker on GitHub, and *About* (version, license) |
| Delete | `Del` or the button in the panel; deletes everything selected |
| Pan / zoom | Scroll, or drag with the right or middle button (with the Place, Transition and Arc tools also the left one); `Ctrl` + scroll to zoom; `F` fits the net to the window. The origin of the grid is marked by a small sight, with its two axes a little stronger than the grid; `H`, the house at the canvas's top right or *View → Go to the origin* puts it in the middle of the canvas |
| Unsaved work | Kept aside a few seconds after each change. If the program ends without asking (a crash, the computer switched off), the next start offers to restore it |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` |
| New document | `Ctrl+N`, and at the start: a name and a kind, *Petri net* or *Petri-object model*. A document starts with that one view; the ＋ beside the views at the top adds another (*Petri net*, *Objects* or, for objects, *Folded*), which starts from what is shown and then keeps its own layout; a right click on a view removes it, or lays it out from another one (*Take layout from…*, also in the *View* menu): the folded boxes as the objects lie, in line and closer; the objects as their boxes lie, spread so that frames stay apart; the net as the objects lie, without the room between them. A file opens in the most general view it has (*Folded*, or else *Objects*, or else *Petri net*), and showing another one is not a change to save. A model is changed in *Objects*: *Folded* and, in a document that has the *Objects* view, *Petri net* only show it (move, bend, colour, name and, but for the copies of objects ×N, set numbers there; nothing is added, deleted or joined). No view is made by itself: a plain Petri net has no objects or templates until the *Objects* view is added, and only the views a document has are exported |
| Files | `Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S`: PNML by default (pages are Petri objects), or native JSON for a `.json` file; *File → Open Recent* lists the last 10 files. A Petri-object model with places or transitions in no object is asked about first: show them, or save it as a draft; a warning sign with their number stays in the canvas's bottom left corner until they are in objects (a click selects them) |
| Tokens | Up to 9 are drawn as dots, more as a number, shortened from 1000 on: `1.5K`, `100M`, `2B`, `3T`, `4Qa`, `5Qi`. *View → Large numbers of tokens* writes them in another way, 250 000 as `2.5e5` (scientific: one digit before the point) or as `250e3` (engineering: the power divisible by three), in exported pictures too; remembered. In the panel, which shows every digit, you can type `250k`, `1.5M` or `2.5e5` |
| Token game | **Token game**: enabled transitions are green, the most preferred one brighter; click one to fire it, or **Step** |
| Channels of a transition | *Channels* in the panel: unlimited (as many firings at once as the tokens allow) or a number; a firing transition shows a dot per firing in progress, more than three as a number |
| Delay of a transition | *Delay* in the panel: constant, uniform (mean ± spread), exponential, normal (mean, deviation), Erlang (mean, number of phases) or empirical (a table of values and cumulative probabilities); drawn under the transition as `d = 2`, `d = unif(3, 1)`, `d = exp(2)`, `d = norm(5, 1)`, `d = erl(4, 3)`, `d = emp(0…10)`. PetriObjModelPaint reads the first four from PNML; Erlang and empirical delays reach it as a constant of their mean, with the priority as `p = 1` (zeros hidden unless *View → Show zero delays and priorities*, remembered); in the token game and the simulation, a transition with dynamic-priority arcs also shows its current dynamic priority, `D = −1`, which decides a conflict before `p` |
| Probability of a transition | *Probability* in the panel, 0 to 1: among enabled transitions of the same priority one is chosen at random with these probabilities, as in PetriObjModelPaint (1, the default, is an equal share; others are taken in proportion). Drawn as `r = 0.3`, as in PetriObjModelPaint; read from and written to PNML |
| Parameters of the model | *Parameters* in the *Net* section (nothing selected): named numbers such as `lambda` or `N`. The gear button beside the initial tokens of a place, the delay (its mean), priority, probability and channels of a transition and the weight of an arc binds the field to one: it takes the parameter's value, so changing one number changes the model everywhere. A renamed parameter keeps its fields; a removed one leaves them its value. In PNML the bindings are PetriObjModelPaint's `…Parameter` elements; the values are kept in the `petri-illustrator` element, and a file from PetriObjModelPaint, which keeps none, gets the values its fields have |
| Coloured tokens | Off at first, with nothing about them in the window; the three dots beside the home button turn them on. Turned off in a net that has colours, they make all its tokens plain black ones (after a question: turning them on again does not bring the colours back). *Token colours* in the *Net* section (nothing selected) lists the kinds of tokens the model tells apart, each with a colour and a name (types of parts, classes of clients). Then a place has initial tokens of each colour besides the plain ones, and *Which tokens* in an arc's panel says what it is about: plain tokens, one colour, several with a number for each, or *any colour*. A transition takes by its arcs of any colour tokens of one colour, the same by all of them, and its output arcs of any colour put tokens of that colour: a token leaves in the colour it came in. Which one it is, is chosen at random, each token in the place as likely as another. *By colour* in such a transition's panel gives a colour its own delay and priority; the channels are for all colours together. A plain token is a kind of its own, not one that fits everywhere: only arcs of plain tokens or of any colour take it. An arc that only tests a place (information, inhibitor, hold, dynamic priority) counts all colours if it is of any. In the token game *Enabled* has a button for each colour a transition may fire with; the statistics of a run and the reachability tree tell the colours apart too. A place with more than nine tokens of more than three kinds shows their number in a ring, where each kind has a part as long as its share. **Token colours are seen on dots only**, in places, on firing transitions and beside arcs (`2●`; a dot of sectors is any colour); the colour of a line is decoration and means nothing. Kept in PNML in the `petri-illustrator` element: PetriObjModelPaint, which has no colours, shows the plain tokens |
| Simulation | **Simulation**: set the end time, warm-up and seed, then **Run** (to the end time, with a progress bar; **Run** turns into **Pause** while it goes, and Run goes on from there; the *Speed* slider sets model time per second, 0.25× to 100×, or Max; at a set speed the run stops for a moment where firings end, so the tokens they put out show in the places even when another firing takes them at once: *View → Show every token move in a run*, on by default) or **Step** (one firing starts or ends; what happened is shown below). Firing transitions are green, with a dot for each firing in progress (up to three; more show as a number along the bar, short as `1.2k` and smaller if it would not fit); the panel shows mean and max tokens per place, busy share, ended and interrupted firings per transition, and a trace. A run stays responsive with tens of thousands of firings in progress; zero delays that never let time move on (a cycle of them, or ones that make more tokens than they take) stop it with a message |
| Winding to a condition | *Wind to a condition* in the panel of the simulation: rows such as `Done ≥ 3`, `Serve: ended = 10`, `Serve: in progress ≥ 2` or `Time > 100`, of which all or any must be true, and groups of rows inside for `A and (B or C)`. In a net with token colours, the dot beside a place (or a transition that takes any colour) chooses which tokens count: all together, the plain ones, or those of one colour. The two arrows after the number compare with another place or transition in its stead: `Queue` red ≥ `Queue` blue. **Wind** runs at full speed from where the run is and stops as soon as the condition comes true, or at the end time; again, it goes on to the next time it comes true. States that last no model time are seen too, and a comparison with the time stops at that very moment. A dot at a row is filled while it is true. Tokens and firings of an object ×N are of all its copies together. The condition is saved with the net |
| Reachability tree | *View → Reachability tree* (`Ctrl+T`), over the whole window: the markings the net can come to from the initial one and the transitions between them. Whole levels are shown up to about 100 states; a plus on a state opens the ones after it, a click on an open one folds them. A dashed state (`= M3`) was seen before and a click goes there; a red one is a dead end. For a finished tree the bar tells the number of states and dead ends, the bound of the places and the transitions that never fire. A place that can get any number of tokens has `ω`; with inhibitor arcs or priorities that cannot be told, and such a tree may have no end. Time, channels and probabilities do not count: a transition fires at once. *With priorities* (off at first) a transition does not fire where more preferred ones take the tokens it needs. States that differ only in which copy of an object ×N is which are one |

## AI assistants (MCP)

The open window serves the [Model Context Protocol](https://modelcontextprotocol.io), so Claude or
another MCP client can work on the net you see: read it, edit it in batches (places,
transitions, arcs, Petri objects, shared places, layout), make, rename and remove templates, place instances, keep templates in the library,
check it, run simulations (to a time or until a condition comes true) and read their statistics, build the reachability tree, make objects of the repeats in a plain net, get the Rust code of an object, look at a picture of it, open and save
files, export pictures. Every change shows at once and is one step of *Undo*. Many calls can go as one:
`run_script` runs a short [Rhai](https://rhai.rs) script that calls the tools, returns only
what it picks, and is one step of *Undo*, all or nothing. The same rules hold as in the window: arcs only within an object, and a Petri object made only of a finished net.

MCP is on for as long as the program is open; a client set up once connects by itself when
you use it, and opens the program if it is closed. The *MCP* menu in the menu bar says whether the window serves MCP and copies the command for
Claude Code or the entry for Claude Desktop; *MCP → Connect an AI assistant…* shows what to add
to the client, with this program's path.
For Claude Desktop, in `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "petri-illustrator": {
      "command": "C:\\path\\to\\petri-illustrator.exe",
      "args": ["--mcp-stdio"]
    }
  }
}
```

For Claude Code: `claude mcp add petri-illustrator -- "C:\path\to\petri-illustrator.exe" --mcp-stdio`.

The client starts the program with `--mcp-stdio`: a bridge with no window that passes messages
to the window's server at `http://127.0.0.1:8766/mcp`. Starting the client opens nothing; a tool
the assistant uses opens the window if none is running, minimized and without taking the focus. A
window already open is used whatever build it is. Working on the editor itself, point the client at
`target\release\petri-illustrator.exe` and renew that copy with `just install`. Clients that speak HTTP can use that address directly. The port can be changed with
the `PETRI_ILLUSTRATOR_MCP_PORT` environment variable; only programs on this computer can
connect.

## Project layout

| Crate | What it does |
|---|---|
| [`petri-core`](crates/petri-core) | Net model, markings, firing rules, arc kinds |
| [`petri-sim`](crates/petri-sim) | Simulation engine |
| [`petri-io`](crates/petri-io) | Native JSON format, PNML |
| [`petri-illustrator`](crates/petri-illustrator) | The desktop app (egui/eframe) |

More in [docs/architecture.md](docs/architecture.md).

## Contributing

Bug reports with a small net that shows the problem help most. Read
[CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). Security issues:
[SECURITY.md](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.

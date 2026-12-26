//! The tools the MCP server offers, and how the window runs them.
//!
//! Elements are named by ids of the revision they were read in: `p3` (place), `t0`
//! (transition), `a5` (arc), `o1` (object). A batch of edits may also name elements by unique
//! name (`Queue`, or `Cashier 1.Queue`), and new elements by keys it gives them (`$q`).

use crate::i18n::{self, tr, trf};
use std::path::PathBuf;

use eframe::egui::{self, Color32, Pos2, Vec2};
use petri_core::{
    CrossingStyle, Delay, Direction, LineId, Net, ObjectId, ParameterTarget, ParameterValue,
    Template, View,
};
use serde_json::{Map, Value, json};

use crate::app::{App, Mode};
use crate::diagram::{self, Node};
use crate::mcp::Output;

/// Told to the assistant when it connects.
pub(crate) const INSTRUCTIONS: &str = "\
Petri Illustrator: a desktop editor and simulator of Petri nets and Petri-object models. The \
tools act on the net open in its window; the user sees every change and can undo it.

SPECIAL ARCS: ASK FIRST. Ordinary arcs, as in PetriObjModelPaint, are the standard arc and \
the information arc; use them freely:
- standard: needs `weight` tokens and takes them.
- information: may fire only while the place holds at least `weight` tokens; takes nothing. \
For reading a state (a switch, a mode) without consuming it.
Besides these this program has special arc kinds that other tools lack. Before you build or change a model for the user's task, you MUST ask the user whether to \
use them, and wait for the answer. When a solution without them would be bulky (extra places \
and transitions only to test or count tokens, complement places, priority chains, polling \
loops), say so and propose the special arcs that make it short, showing what each one saves. \
Some tasks cannot be modelled faithfully without them (interrupting a service in progress, \
choosing by a priority that depends on a queue's length): say that too. The kinds (input arcs \
only; output arcs are always standard):
- inhibitor: the transition may fire only while the place holds fewer than `weight` tokens; \
takes nothing. For \"only when empty / below a limit\".
- hold: like information, and a firing in progress is interrupted (its tokens are not put out) \
when the place drops below `weight`. For work that stops when a condition ends (a breakdown, \
a shift ending, a timeout).
- dynamic-priority: never blocks, takes nothing, adds weight × tokens to the transition's \
priority (weight may be negative). For choosing by queue length or load, e.g. the shortest \
queue.

Start with get_model. Elements have ids of the revision read: p3 (place), t0 (transition), \
a5 (arc), o1 (Petri object). Pass that revision as expected_revision to edit_model: a batch \
made from an older read is refused, nothing changed, and you read again. A batch is atomic: \
any error leaves the net as it was and says which operation failed.

Petri objects group nodes (members). Objects are joined only through states, that is, \
shared places, never by an arc from a transition of one object to a place of another (that \
is not a Petri-object model). A reference place in one object stands for a place of another, \
and both are one place with one marking (the reference holds no tokens of its own). A \
reference may have a name of its own, what it is called in its object (an empty name: it is \
called as its place). Arcs \
connect a place and a transition of the same object; to use another object's place, add a \
reference place to the object (add_reference) and draw the arc from it.

Many equal objects (200 cameras, 50 users) are ONE object with a count, never copies drawn one \
by one: update {item: o1, count: 200}. A run then has 200 copies of it, each with its own \
tokens and its own random delays; a place it shares with something outside it is one for all \
the copies, whichever side holds the reference. The copies may differ in values of the \
template's parameters (update {item: o1, copies: [{t: 2}, {t: 3}, ...]}, the object an instance) \
and in the outside places their references stand for (link {reference, places: [p1, p2, ...]}), \
one entry a copy: 4 ports that differ in a delay and an output are one port ×4. A \
place inside it that all the copies must have in common (a buffer of 4 spaces for all the ports) \
is marked with update {item: p1, shared: true}, with no need of an object outside to hold it. \
Objects that differ in anything else are objects of their own.

Templates are patterns of objects. An instance (object with a template) is kept equal to its \
template: change the template (edit_model with template: <name>), not the instance's nodes. \
Template parameters (delay, priority, channels, tokens, arc weight) take values per instance \
(update an object's values). A template's inputs are places its instances get from outside, as \
reference places. insert_template places an instance; make_template turns an object into one. \
An object with objects inside (instances of other templates among them) makes a composite \
template: its instances hold such objects too, made by it (change the template, not them), and a \
change of an inner template reaches them. Build one with make_template, or put instances into a \
template's net (insert_template into: <template>) and objects there (edit_model with template: \
add_object, nodes with object). Its inputs are its own places; a place of an inner object that \
stood for a place outside becomes an input of the template. A parameter set on a node of an \
object inside it (set_parameter) reaches that object and every other instance of the same \
template there: one value of the whole, say the delay of every cashier of a hall.

Delays (a number is a constant): {\"law\":\"constant\",\"value\":v}, \
{\"law\":\"uniform\",\"mean\":m,\"spread\":s} (m ± s), {\"law\":\"exponential\",\"mean\":m}, \
{\"law\":\"normal\",\"mean\":m,\"deviation\":s} (negative samples count as 0), \
{\"law\":\"erlang\",\"mean\":m,\"shape\":k} (k exponential phases, mean m in all), \
{\"law\":\"empirical\",\"points\":[[x,F],...]} (distribution function F(x), linear between \
points; x and F do not decrease, F from 0 to 1). PetriObjModelPaint knows constant, uniform, \
exponential and normal; the others are kept in PNML for this program only.

Probability (of a transition, 0 to 1, default 1): among enabled transitions of the same \
priority, one is chosen at random with these probabilities, as in PetriObjModelPaint (1 is an \
equal share; others are taken in proportion). For a branch: a place followed by transitions \
with probabilities 0.3 and 0.7.

Model parameters are named numbers (an arrival rate, a number of machines): \
set_model_parameter adds one, and `bind` ties a field to it, so one change of the value changes \
the model everywhere. Bound fields: tokens of a place, the delay's mean, priority, probability \
and channels of a transition, the weight of an arc. get_model lists them under `parameters` \
and each element's `bind`. Prefer them when the user's task names quantities (N clients, λ, \
μ) or asks to try several values.

LAYOUT: tidy and symmetric, in levels. Lay nodes out on a 20-unit grid, left to right along \
the flow, names under the nodes:\n\
- Columns: the nodes of one stage share an x, the columns about 100-140 apart.\n\
- Rows: a chain that goes straight on stays on one y, so its arcs are horizontal.\n\
- Forks and joins: where a node feeds several branches (or several feed one), give each \
branch its own row, evenly spaced and symmetric about the row of that node (y-120, y, y+120; \
for two, y-60 and y+60), and the same stage of every branch in the same column.\n\
- Side places: a place that only loops with one transition (a resource, a counter, a source of \
arrivals) goes on that transition's row, beyond it (right of it, or left of it at the start), \
never between the branches.\n\
- Like parts alike: repeated branches or objects get the same shape and spacing.\n\
{\"op\":\"arrange\"} lays the net out by its arcs (give `items` to arrange only part of it), \
but not always symmetrically: look at it with render_model and straighten it by these rules. \
Check your work with validate_model, simulate_model (statistics of a timed run) and \
render_model (a picture you can look at).\n\n\
For many steps at once (a loop of edits, an edit then a simulation, reading only a few \
numbers back), use run_script: one Rhai script that calls the tools, one call and one undo \
step, all or nothing.

For \"how long until\" questions simulate_model takes `until`, a condition to stop at (with \
runs, the mean time to it). For what can happen at all, whatever the times (a deadlock, an \
unbounded place, a reachable marking), use reachability_tree. A plain net drawn whole becomes \
a Petri-object model by its repeats: find_repeats, then make_repeats; do it when the user asks \
for objects, not unasked. object_code gives the Rust code of an object.";

struct Tool {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    schema: fn() -> Value,
}

fn element() -> Value {
    json!({ "type": "string", "description": "An id (p3, t0, a5, o1), a key given earlier in this batch ($q), or a unique name (Queue, Cashier 1.Queue)." })
}

fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "get_model",
            title: "Read the net",
            description: "The net open in the window: places, transitions, arcs, Petri objects, templates (in the net and in the library), with ids and the revision to edit against. With `template`, that template's own net, its inputs and parameters. With format `native`, the whole document in the app's JSON format (for apply_model).",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "template": { "type": "string", "description": "Name of a template of the net to read instead of the net." },
                        "format": { "type": "string", "enum": ["summary", "native"], "default": "summary" },
                    },
                })
            },
        },
        Tool {
            name: "edit_model",
            title: "Edit the net",
            description: "Applies a batch of operations at once, as one undo step; if any fails, nothing changes. Operations (field `op`):\n\
- add_place {key?, name?, tokens?, shared?, x, y, object?}\n\
- add_transition {key?, name?, x, y, delay?, priority?, probability?, channels?, object?}\n\
- add_arc {key?, from, to, weight?, kind?, color?}: place → transition is an input arc (kind standard or information; the special kinds inhibitor, hold, dynamic-priority only after asking the user, see the instructions); transition → place an output arc.\n\
- update {item, name?, tokens?, shared?, x?, y?, label?, orientation?, bends?, color?, order?, line?, size?, delay?, priority?, probability?, channels? (null: no limit), weight?, kind?, folded?, parent?, count?, values?, copies?, rotation?, bind?}: shared (true or false) of a place in an object with a count: one place for all its copies (a common buffer or counter) and not one in each; for an instance, set it in the template. count: how many of an object there are (see the instructions). copies: for an instance with a count, a list with an entry per copy, {parameter name: value} of the values it has of its own ({} or no entry: those of values); a number for a delay is its mean, the law staying; a value may be the name of a model parameter, which it then follows (t1, t2...); the first copy is the object itself, so its entry goes to values; the list replaces the old one ([]: all alike). parent puts an object inside another (an object id, or null for the top level); nesting groups objects and does not change the firing rules (each object keeps its own priority). values of an instance's parameters, by parameter name (null: the template's own; a number for a delay is its mean, the law staying). rotation turns an instance's layout around its centre, in degrees clockwise (any angle; a turned instance's nodes are rounded to the 20-unit grid, transitions to the nearest orientation); to change the shape of every instance, move the nodes in its template. bind {field: model parameter name, or null to free it} binds fields to model parameters: tokens of a place; delay (its mean), priority, probability, channels of a transition; weight of an arc. add_place, add_transition and add_arc take bind too. How it is drawn, in the view shown: label, where a node's name is (auto, north, north-east, east, south-east, south, south-west, west, north-west; the net view has its own, objects and folded share one); orientation of a transition's bar (vertical or horizontal; each view its own); bends of an arc, [[x, y], ...], the points its line goes through from its source to its target, at multiples of 10 as the window sets them, so that parts of a line are level and upright and the user can go on by hand; give the first and the last the x or y of the node they are next to ([]: straight; the net view has its own); color of an arc, \"#rrggbb\" (null: the default ink), the same in every view and in the pictures (all arcs of an instance take theirs from its template); order of an arc, a whole number (0 at first): where lines cross, the arc of the higher order is drawn over the other; line of a reference place, the link's line in the objects or folded view: {bends?: points from the reference on, from?, to?: where it leaves the box of the reference and reaches the other one, {side: left, right, top or bottom, along: distance from the middle of the side, down or right} or null (chosen by the program), color?: \"#rrggbb\" or null (the usual blue), the same in every view}, fields left out staying; size of an object's box in the folded view, [width, height], its top left corner staying (no smaller than its names and ports need; null: chosen by the program). In the net view these may be set for nodes and arcs of instances too; elsewhere set them in the template.\n\
- set_model_parameter {name, value?, rename?}: adds a model parameter or changes its value or name (bindings follow a rename); remove_model_parameter {name}: its fields keep the value.\n\
- move {items, dx, dy}: nodes or whole objects.\n\
- show_view {view}: net, objects or folded, one of those the document has (get_model `views`). A model with objects may have three drawings, each with its own layout: the Petri net (no frames; a reference place lies under its place and is not drawn), the objects with their contents, and the objects folded into boxes (each object keeps its shape from the objects view, moved as a whole). Positions (x, y, move) are those of the view shown (get_model `view`); lay each view out in turn for pictures of all of them.\n\
- add_view {view}: adds a view the document does not have, starting from the layout shown, and shows it. The user chooses the views of a document: add one only when they asked for it. A document with only the net view is a plain Petri net: it can have no objects, references or templates until the objects view is added. remove_view {view}: takes a view out with its layout. take_layout {view}: lays a view out anew from another one and shows it: folded from objects (boxes in the same arrangement, in line, close), objects from folded (each object opens where its box is, spread so that frames stay apart), net from objects (each object keeps its shape, without the room between). Lines bent by hand there are straightened; the other views stay. A good start for a view, then look and move what needs it.\n\
- crossing {lines, at?, style?, size?}: how the crossings of two lines are drawn in the view shown, apart from the others: lines are two arcs, or reference places for their links; at [x, y]: only the crossing nearest to it; style: hops, dots, circles (hollow dots), crosses, plain (nothing), or null for that of the others, which the user chooses in the menu View; size: of the mark, across (2 to 30, at first 8), or null for that of the others.\n\
- remove {items, with_nodes?}: an object's nodes stay (ungrouped) unless with_nodes.\n\
- add_object {key?, name?, members?, priority?, parent?, count?}: without parent it lies in the innermost object around all its members. By the end of the batch it must be a finished Petri object, as one made in the window: nodes, every transition with an input arc that consumes tokens and an output arc, every place with an arc (add its nodes with `object` and their arcs in the same batch); it may be changed freely in later batches. set_owner {items, object (null: none)}\n\
- add_reference {key?, place, object, name?, x?, y?}: a reference place in `object` standing for `place`; `name`: what it is called there (without it, as `place`).\n\
- link {reference, place?, places?}: makes a reference place stand for another place. places: for one in an object with a count, the place each copy uses, in order (null: the same as place); without place the first of them is it, a place alone keeps those of the copies, and [] makes all copies use one. Between two places that are one place already, draws the line of the link from one to the other (get_model: line_to).\n\
- unlink {reference}: takes a link apart: the reference place becomes a place of its own, without tokens (an input of an instance: not connected).\n\
- duplicate_object {object, key?, dx?, dy?}\n\
- rename_model {name}\n\
- set_stop_condition {condition (as until of simulate_model; null: none)}: the condition kept with the net, to which the user can wind a run.\n\
- arrange {items?}: lays out the nodes (all of the net without items; objects count with all their members) left to right along the flow, on the grid; Petri objects as whole blocks, instances keeping their template's shape; in the folded view the boxes, in columns and in line, what is inside them staying as it is. Moves nothing else.\n\
- add_template {name}: an empty template, to be drawn by edit_model with `template`; it needs instances only once it is a finished object. rename_template {template, name}. remove_template {template}: its instances stay, as plain objects. detach {object}: makes one instance a plain object, which no longer follows its template.\n\
- with `template`, also: set_input {place, input}, set_parameter {item, field (delay, priority, channels, tokens, weight), on, name?} (an item in an object of the template: the value reaches every instance of that object's template there).",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "expected_revision": { "type": "string", "description": "The revision of the last read; the batch is refused if the net changed since." },
                        "template": { "type": "string", "description": "Edit this template's own net; its instances follow." },
                        "operations": { "type": "array", "items": { "type": "object", "properties": { "op": { "type": "string" } }, "required": ["op"] } },
                    },
                    "required": ["operations"],
                })
            },
        },
        Tool {
            name: "apply_model",
            title: "Replace the net",
            description: "Replaces the whole net with a document in the app's JSON format (as get_model format native gives), as one undo step.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "model": { "type": "object", "description": "{format: \"petri-illustrator\", version: 1, net: {...}}" },
                        "expected_revision": { "type": "string" },
                    },
                    "required": ["model"],
                })
            },
        },
        Tool {
            name: "validate_model",
            title: "Check the net",
            description: "Whether the net can run, and warnings: nodes without arcs, transitions nothing feeds, places nothing reads.",
            schema: || json!({ "type": "object", "properties": {} }),
        },
        Tool {
            name: "undo_model",
            title: "Undo",
            description: "Undoes the last change (an edit of the user's or a tool's), or redoes one.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "redo": { "type": "boolean", "default": false },
                        "steps": { "type": "integer", "minimum": 1, "default": 1 },
                    },
                })
            },
        },
        Tool {
            name: "list_templates",
            title: "List templates",
            description: "Templates of the net and of the library (kept between sessions): their inputs, parameters with their default values, size and instances.",
            schema: || json!({ "type": "object", "properties": {} }),
        },
        Tool {
            name: "insert_template",
            title: "Place an instance",
            description: "Places an instance of a template (of the net, or of the library: it is copied into the net) with its centre at x, y. Inputs of the template become reference places in the instance: link them to places with edit_model link.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "template": { "type": "string" },
                        "x": { "type": "number" },
                        "y": { "type": "number" },
                        "name": { "type": "string" },
                        "count": { "type": "integer", "minimum": 1, "description": "How many of it there are (as edit_model update count)." },
                        "values": { "type": "object", "description": "Parameter values by parameter name." },
                        "rotation": { "type": "number", "description": "Degrees clockwise to turn the template's layout (as edit_model update rotation)." },
                        "into": { "type": "string", "description": "A template of the net to place the instance in, making it a composite template; without it, the net." },
                        "expected_revision": { "type": "string" },
                    },
                    "required": ["template", "x", "y"],
                })
            },
        },
        Tool {
            name: "make_template",
            title: "Make a template",
            description: "Makes a template of a Petri object; the object becomes its first instance. Places of other objects it uses become the template's inputs.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "object": element(),
                        "name": { "type": "string" },
                        "library": { "type": "boolean", "default": false, "description": "Also keep it in the library, for other nets." },
                        "expected_revision": { "type": "string" },
                    },
                    "required": ["object"],
                })
            },
        },
        Tool {
            name: "change_library",
            title: "Change the library",
            description: "Keeps a template of the net in the library, for other nets (one of the same name there is replaced), or removes one from it (nets that use it keep their copy). The library is the user's, for all nets, and undo does not bring it back: change it only when they ask.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "keep": { "type": "string", "description": "Name of a template of the net." },
                        "remove": { "type": "string", "description": "Name of a template of the library." },
                    },
                })
            },
        },
        Tool {
            name: "simulate_model",
            title: "Simulate",
            description: "Runs the timed simulation from the initial marking up to `time` (statistics measured after `warmup`) and returns, per place (`places`: id, name), the mean and largest number of tokens and the marking at the end (mean_tokens, max_tokens, tokens_at_end); per transition (`transitions`), how busy it was (`busy`: mean firings in progress), how many `firings` ended and how many were `interrupted` (by a hold arc; only if any were). With runs > 1 these are {mean, sd}. Of an object with a count these are of all its copies together; `one_copy` gives the mean, least and most over the copies (of the last run). With `until`, a run stops when that condition comes true (`time` is then the latest end); `until` of the answer says in how many runs it did, and when, and the statistics are up to that moment. With runs > 1, the means and standard deviations over runs with seeds seed, seed+1, …",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "time": { "type": "number", "exclusiveMinimum": 0 },
                        "warmup": { "type": "number", "minimum": 0, "default": 0 },
                        "seed": { "type": "integer", "minimum": 0, "default": 1 },
                        "runs": { "type": "integer", "minimum": 1, "maximum": 100, "default": 1 },
                        "until": { "description": format!("Where to stop. {} Or \"saved\": the condition kept with the net (get_model stop_when).", crate::mcp_analysis::CONDITION) },
                    },
                    "required": ["time"],
                })
            },
        },
        Tool {
            name: "reachability_tree",
            title: "Reachability tree",
            description: "Which markings the net can come to, and by which transitions, level by level from the initial one: for questions a run cannot answer (is there a deadlock, is a place bounded, can a transition ever fire, is a marking reachable). Time, channels and probabilities do not count. Returns whether the tree is `whole` within `most` nodes, the `dead` nodes (nothing can fire), per place its `most_tokens` (ω: any number), per transition whether it `fires`, and the nodes: marking (places with tokens only), the parent and the transition that led there, `same_as` an earlier node (not followed again), `dead`, or `more` (goes on, not shown).",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "most": { "type": "integer", "minimum": 1, "maximum": 2000, "default": 100, "description": "Whole levels are opened up to about this many nodes." },
                        "priorities": { "type": "boolean", "default": false, "description": "Let priorities decide what fires, as in a run. Unbounded places (ω) are then not found: the tree may have no end." },
                        "summary": { "type": "boolean", "default": false, "description": "Leave out the nodes." },
                    },
                })
            },
        },
        Tool {
            name: "find_repeats",
            title: "Find repeats",
            description: "Finds the parts of a plain net built the same as `items` (one part: its transitions and its places): the same nodes, arcs, arc kinds, probabilities and bindings, whatever the delays, priorities, channels, tokens and weights. Changes nothing. Returns the numbered parts and what would become parameters. Then make_repeats makes Petri objects of them.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": { "items": { "type": "array", "items": element() } },
                    "required": ["items"],
                })
            },
        },
        Tool {
            name: "make_repeats",
            title: "Make objects of repeats",
            description: "Makes Petri objects of `items` and of the parts of the net built the same (see find_repeats): instances of one new template, the numbers that differ its parameters. The net works as before. All of `items` goes into the object: a place in several parts lies in one object and the others get reference places for it, as does what uses it outside; places the transitions use that are not in `items` stay outside, with reference places in the objects. Nodes get the names of the template (`renamed` in the answer). The document gets the objects view if it has none, and shows it; the drawing of the net stays in the net view.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "items": { "type": "array", "items": element() },
                        "name": { "type": "string", "default": "Object", "description": "Of the template; its objects are called `name 1`, `name 2`, …" },
                        "leave": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "description": "Numbers of the parts (find_repeats) to leave as they are." },
                        "expected_revision": { "type": "string" },
                    },
                    "required": ["items"],
                })
            },
        },
        Tool {
            name: "object_code",
            title: "Code of an object",
            description: "Rust code for the petri-core library that builds a Petri object (a function taking the net, the places it shares and its parameters), or the whole net without `object`.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": { "object": element() },
                })
            },
        },
        Tool {
            name: "render_model",
            title: "Look at the net",
            description: "A PNG picture of the net to look at: the Petri-object model (objects in frames, links), the Petri net (references fused into their places, no objects), the scheme of links between objects, or a template.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "view": { "type": "string", "enum": ["model", "folded", "net", "links", "template"], "default": "model", "description": "Each in its own layout: model (objects open), folded (objects as boxes), net." },
                        "template": { "type": "string" },
                        "style": { "type": "string", "enum": ["figure", "canvas"], "default": "figure" },
                        "crossings": { "type": "string", "enum": ["hops", "dots", "circles", "crosses", "plain"], "description": "Where lines cross: one hops over the other, a dot, a hollow dot, a small cross, or nothing. As in the window if left out." },
                        "link_crossings": { "type": "string", "enum": ["hops", "dots", "circles", "crosses", "plain"], "description": "The same where a link between objects is one of the lines. As `crossings` if left out." },
                        "scale": { "type": "number", "minimum": 0.25, "maximum": 2, "default": 1 },
                    },
                })
            },
        },
        Tool {
            name: "export_pictures",
            title: "Export pictures",
            description: "Writes pictures into a folder: petri-net, petri-object-model, object-links, templates/<name>, objects/<name>. Returns the files written.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "folder": { "type": "string", "description": "An absolute path; made if missing." },
                        "items": { "type": "array", "items": { "type": "string", "enum": ["net", "model", "folded", "links", "templates", "objects"] }, "default": ["net", "model", "templates"] },
                        "format": { "type": "string", "enum": ["png", "svg"], "default": "png" },
                        "scale": { "type": "number", "minimum": 1, "maximum": 4, "default": 2 },
                        "style": { "type": "string", "enum": ["figure", "canvas"], "default": "figure" },
                        "crossings": { "type": "string", "enum": ["hops", "dots", "circles", "crosses", "plain"], "description": "Where lines cross: one hops over the other, a dot, a hollow dot, a small cross, or nothing. As in the window if left out." },
                        "link_crossings": { "type": "string", "enum": ["hops", "dots", "circles", "crosses", "plain"], "description": "The same where a link between objects is one of the lines. As `crossings` if left out." },
                        "transparent": { "type": "boolean", "default": false },
                        "language": { "type": "string", "enum": ["en", "uk"], "default": "en", "description": "Of the words added to the pictures (\"an instance of\")." },
                    },
                    "required": ["folder"],
                })
            },
        },
        Tool {
            name: "run_script",
            title: "Run a script of many calls",
            description: crate::mcp_script::DESCRIPTION,
            schema: crate::mcp_script::schema,
        },
        Tool {
            name: "open_model",
            title: "Open a file",
            description: "Opens a .pnml (PetriObjModelPaint and others) or .json file in place of the net.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "An absolute path." },
                        "discard_unsaved": { "type": "boolean", "default": false, "description": "Open even if the net has unsaved changes (they are lost)." },
                    },
                    "required": ["path"],
                })
            },
        },
        Tool {
            name: "save_model",
            title: "Save",
            description: "Saves the net: to its file, or to `path` (.pnml, the default for new files, or .json).",
            schema: || {
                json!({
                    "type": "object",
                    "properties": { "path": { "type": "string", "description": "An absolute path; the current file if omitted." } },
                })
            },
        },
        Tool {
            name: "new_model",
            title: "New net",
            description: "Starts an empty document in place of the open one: a plain Petri net, or a Petri-object model (kind objects) for a net with objects and templates.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "kind": { "type": "string", "enum": ["net", "objects"], "default": "net" },
                        "discard_unsaved": { "type": "boolean", "default": false },
                    },
                })
            },
        },
    ]
}

/// The tools, as `tools/list` gives them.
pub(crate) fn list() -> Vec<Value> {
    tools()
        .into_iter()
        .map(|t| {
            json!({
                "name": t.name,
                "title": t.title,
                "description": t.description,
                "inputSchema": (t.schema)(),
            })
        })
        .collect()
}

pub(crate) fn exists(name: &str) -> bool {
    tools().iter().any(|t| t.name == name)
}

/// The revision of `net`: changes whenever anything in it does.
pub(crate) fn revision(net: &Net) -> String {
    let text = petri_io::to_json(net).unwrap_or_default();
    // FNV-1a.
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

// ---- reading ------------------------------------------------------------------------------

pub(crate) fn place_name(net: &Net, i: usize) -> String {
    net.qualified_place_name(diagram::place_id(i))
}

pub(crate) fn transition_name(net: &Net, i: usize) -> String {
    net.qualified_transition_name(diagram::transition_id(i))
}

fn object_id(o: Option<ObjectId>) -> Value {
    o.map_or(Value::Null, |o| json!(format!("o{}", o.0)))
}

/// `net` as the assistant reads it.
/// Where the name of `node` is drawn, unless the program chooses.
fn describe_label(net: &Net, node: Node, v: &mut Value) {
    let label = node.label(net);
    if label != petri_core::LabelPosition::Auto {
        v["label"] = json!(label);
    }
}

fn describe(net: &Net) -> Value {
    let places: Vec<Value> = net
        .places
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut v = json!({
                "id": format!("p{i}"),
                "name": net.place_name(diagram::place_id(i)),
                "tokens": p.initial_tokens,
                "x": p.position[0],
                "y": p.position[1],
                "object": object_id(p.object),
            });
            if net.objects.iter().any(|_| true) {
                v["qualified"] = json!(place_name(net, i));
            }
            if let Some(r) = p.reference {
                v["reference_to"] = json!(format!("p{}", r.0));
                if let Some(to) = net.link_end(diagram::place_id(i)).filter(|&to| to != r) {
                    v["line_to"] = json!(format!("p{}", to.0));
                }
                if !p.copy_references.is_empty() {
                    let own = p.copy_references.iter().map(|to| to.unwrap_or(r));
                    v["copies_to"] = json!(own.map(|to| format!("p{}", to.0)).collect::<Vec<_>>());
                }
            } else if unconnected_input(net, i) {
                v["unconnected_input"] = json!(true);
            }
            if let Some(name) = &p.tokens_symbol {
                v["bind"] = json!({ "tokens": name });
            }
            if p.shared {
                v["shared"] = json!(true);
            }
            describe_label(net, Node::Place(diagram::place_id(i)), &mut v);
            let route = p.line.route(net.view);
            if p.reference.is_some() && net.view != View::Net {
                if !route.is_empty() {
                    v["line"] = json!(route);
                }
                if let Some(color) = p.line.color {
                    v["line"]["color"] = json!(color);
                }
            }
            v
        })
        .collect();
    let transitions: Vec<Value> = net
        .transitions
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut v = json!({
                "id": format!("t{i}"),
                "name": t.name,
                "qualified": transition_name(net, i),
                "x": t.position[0],
                "y": t.position[1],
                "delay": t.delay,
                "priority": t.priority,
                "probability": t.probability,
                "channels": t.channels,
                "object": object_id(t.object),
                "orientation": t.turn(net.view),
            });
            describe_label(net, Node::Transition(diagram::transition_id(i)), &mut v);
            if !t.symbols.is_empty() {
                v["bind"] = json!(t.symbols);
            }
            v
        })
        .collect();
    let arcs: Vec<Value> = net
        .arcs
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let (p, t) = (format!("p{}", a.place.0), format!("t{}", a.transition.0));
            let (from, to) = match a.direction {
                Direction::Input => (p, t),
                Direction::Output => (t, p),
            };
            let mut v = json!({ "id": format!("a{i}"), "from": from, "to": to, "weight": a.weight, "kind": a.kind });
            if let Some(name) = &a.weight_symbol {
                v["bind"] = json!({ "weight": name });
            }
            let bends = diagram::bends(net, a);
            if !bends.is_empty() {
                v["bends"] = json!(bends.iter().map(|b| [b.x, b.y]).collect::<Vec<_>>());
            }
            if let Some(color) = a.color {
                v["color"] = json!(color);
            }
            if a.order != 0 {
                v["order"] = json!(a.order);
            }
            v
        })
        .collect();
    let frames = diagram::frames(net);
    let objects: Vec<Value> = net
        .objects
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let members: Vec<String> = diagram::members(net, ObjectId(index(i)))
                .into_iter()
                .map(node_id)
                .collect();
            let mut v = json!({
                "id": format!("o{i}"),
                "name": o.name,
                "priority": o.priority,
                "count": o.count,
                "template": o.template,
                "values": o.values,
                "folded": o.collapsed,
                "rotation": o.rotation,
                "parent": o.parent.map(|p| format!("o{}", p.0)),
                "members": members,
            });
            if !o.copies.is_empty() {
                v["copies"] = json!(o.copies);
            }
            if !o.copy_symbols.is_empty() {
                v["copies_bind"] = json!(o.copy_symbols);
            }
            if let Some(f) = (frames.iter()).find(|f| f.object.0 as usize == i && f.collapsed) {
                let (at, size) = (f.rect.min, f.rect.size());
                v["box"] = json!({ "left": at.x, "top": at.y, "width": size.x, "height": size.y });
            }
            v
        })
        .collect();
    let mut model = json!({
        "name": net.name,
        "stop_when": crate::mcp_analysis::describe_condition(&net.stop_when),
        "parameters": net.symbols,
        "places": places,
        "transitions": transitions,
        "arcs": arcs,
        "objects": objects,
    });
    if !net.crossings.is_empty() {
        model["crossings"] = describe_crossings(net);
    }
    model
}

/// The crossings in the view shown that have a style of their own.
fn describe_crossings(net: &Net) -> Value {
    let id = |line: usize, id: LineId| match id {
        LineId::Arc { .. } => format!("a{line}"),
        LineId::Link(p) => format!("p{}", p.0),
    };
    let all = crate::links::crossings_of(net, |_| true, crate::links::UsualCrossings::default());
    (all.iter())
        .filter_map(|c| {
            let style = net.crossing(c.ids, c.nth);
            let size = net.crossing_size(c.ids, c.nth);
            if style.is_none() && size.is_none() {
                return None;
            }
            let mut v = json!({
                "lines": [id(c.lines[0], c.ids[0]), id(c.lines[1], c.ids[1])],
                "at": [c.at.x, c.at.y],
            });
            if let Some(style) = style {
                v["style"] = json!(style.id());
            }
            if let Some(size) = size {
                v["size"] = json!(size);
            }
            Some(v)
        })
        .collect()
}

/// Gives crossings of two lines a style of their own, or takes it back.
fn set_crossing(net: &mut Net, lines: [Item; 2], op: &Value) -> Result<(), String> {
    let mut ids = Vec::new();
    for item in lines {
        ids.push(match item {
            Item::Arc(a) => LineId::from(&net.arcs[a]),
            Item::Place(p) if net.places[p].reference.is_some() => {
                LineId::Link(diagram::place_id(p))
            }
            _ => {
                return Err(format!(
                    "{} has no line: `lines` are two arcs, or reference places for their links",
                    item.id()
                ));
            }
        });
    }
    ids.sort_unstable();
    // Of those left out nothing changes.
    let style = match op.get("style") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(style) => Some(Some(
            (style.as_str().and_then(CrossingStyle::from_id))
                .ok_or("`style` is hops, dots, circles (hollow dots), crosses, plain, or null for the usual")?,
        )),
    };
    let size = match op.get("size") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(size) => Some(Some(
            (serde_json::from_value::<f32>(size.clone()).ok())
                .filter(|s| crate::links::MARK_SIZES.contains(s))
                .ok_or("`size` is a number from 2 to 30, or null for the usual")?,
        )),
    };
    if style.is_none() && size.is_none() {
        return Err("a `style` or a `size` is required".to_owned());
    }
    let mut found =
        crate::links::crossings_of(net, |_| true, crate::links::UsualCrossings::default());
    found.retain(|c| c.ids[..] == ids[..]);
    if let Some(at) = op.get("at") {
        let at: [f32; 2] = serde_json::from_value(at.clone())
            .map_err(|_| "`at` is a point [x, y]: the crossing nearest to it is meant")?;
        found.sort_by(|a, b| {
            let far = |c: &crate::links::Crossing| c.at.distance(at.into());
            far(a).total_cmp(&far(b))
        });
        // Bends of both at one point may count twice there.
        let nearest = found.first().map(|c| c.at);
        found.retain(|c| nearest.is_some_and(|at| c.at.distance(at) <= 1.0));
    }
    if found.is_empty() {
        return Err(format!(
            "{} and {} do not cross in the view shown",
            lines[0].id(),
            lines[1].id()
        ));
    }
    for c in found {
        if let Some(style) = style {
            net.set_crossing(c.ids, c.nth, style);
        }
        if let Some(size) = size {
            net.set_crossing_size(c.ids, c.nth, size);
        }
    }
    Ok(())
}

fn describe_template(template: &Template, net: &Net) -> Value {
    let mut v = describe(&template.net);
    v["inputs"] = json!(
        template
            .inputs
            .iter()
            .filter_map(|&r| crate::templates::own_place(template, r))
            .map(|p| format!("p{}", p.0))
            .collect::<Vec<_>>()
    );
    v["parameters"] = json!(
        template
            .parameters
            .iter()
            .map(|p| {
                let field = match p.target {
                    ParameterTarget::Delay { .. } => "delay",
                    ParameterTarget::Priority { .. } => "priority",
                    ParameterTarget::Channels { .. } => "channels",
                    ParameterTarget::Tokens { .. } => "tokens",
                    ParameterTarget::Weight { .. } => "weight",
                };
                let mut items = crate::templates::parameter_items(template, p);
                let mut d = json!({
                    "name": p.name,
                    "field": field,
                    "default": crate::templates::template_value(template, p),
                });
                // One item, or one in each object it reaches.
                if p.objects.is_empty() {
                    d["item"] = json!(items.pop());
                } else {
                    d["items"] = json!(items);
                }
                d
            })
            .collect::<Vec<_>>()
    );
    let instances: Vec<String> = crate::templates::instances(net, &template.name)
        .into_iter()
        .map(|o| format!("o{} {}", o.0, net.objects[o.0 as usize].name))
        .collect();
    v["instances"] = json!(instances);
    v
}

fn node_id(node: Node) -> String {
    match node {
        Node::Place(p) => format!("p{}", p.0),
        Node::Transition(t) => format!("t{}", t.0),
    }
}

fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

// ---- edits --------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Item {
    Place(usize),
    Transition(usize),
    Arc(usize),
    Object(usize),
}

impl Item {
    fn id(self) -> String {
        match self {
            Self::Place(i) => format!("p{i}"),
            Self::Transition(i) => format!("t{i}"),
            Self::Arc(i) => format!("a{i}"),
            Self::Object(i) => format!("o{i}"),
        }
    }

    pub(crate) fn node(self) -> Option<Node> {
        match self {
            Self::Place(i) => Some(Node::Place(diagram::place_id(i))),
            Self::Transition(i) => Some(Node::Transition(diagram::transition_id(i))),
            _ => None,
        }
    }
}

/// A batch of edits on a net: ids of the revision read are mapped to where the elements are
/// now, as removals shift them.
/// Makes an element of one kind from its index.
type MakeItem = fn(usize) -> Item;

pub(crate) struct Batch {
    /// Where each element of the revision read is now, `None` once removed.
    places: Vec<Option<usize>>,
    transitions: Vec<Option<usize>>,
    arcs: Vec<Option<usize>>,
    objects: Vec<Option<usize>>,
    /// New elements by the keys given them.
    keys: Vec<(String, Item)>,
    /// Editing a template's net.
    template: bool,
    /// The objects this batch made, where they are now (`None` once removed). Each must be a
    /// finished Petri object when the batch ends, as an object made in the window must be.
    made: Vec<Option<usize>>,
}

impl Batch {
    pub(crate) fn new(net: &Net, template: bool) -> Self {
        let all = |n: usize| (0..n).map(Some).collect();
        Self {
            places: all(net.places.len()),
            transitions: all(net.transitions.len()),
            arcs: all(net.arcs.len()),
            objects: all(net.objects.len()),
            keys: Vec::new(),
            template,
            made: Vec::new(),
        }
    }

    /// The element `name` stands for.
    pub(crate) fn item(&self, net: &Net, name: &str) -> Result<Item, String> {
        if let Some((_, item)) = self.keys.iter().find(|(k, _)| k == name) {
            return Ok(*item);
        }
        let mut chars = name.chars();
        if let (Some(kind), Ok(i)) = (chars.next(), chars.as_str().parse::<usize>()) {
            let (map, make): (&[Option<usize>], MakeItem) = match kind {
                'p' => (&self.places, Item::Place),
                't' => (&self.transitions, Item::Transition),
                'a' => (&self.arcs, Item::Arc),
                'o' => (&self.objects, Item::Object),
                _ => (&[], Item::Place),
            };
            if matches!(kind, 'p' | 't' | 'a' | 'o') {
                return match map.get(i) {
                    Some(Some(now)) => Ok(make(*now)),
                    Some(None) => Err(format!("`{name}` was removed earlier in this batch")),
                    None => Err(format!("there is no `{name}` in the revision read")),
                };
            }
        }
        // By name: plain or qualified.
        let mut found = Vec::new();
        for (i, p) in net.places.iter().enumerate() {
            if p.name == name || place_name(net, i) == name {
                found.push(Item::Place(i));
            }
        }
        for (i, t) in net.transitions.iter().enumerate() {
            if t.name == name || transition_name(net, i) == name {
                found.push(Item::Transition(i));
            }
        }
        for (i, o) in net.objects.iter().enumerate() {
            if o.name == name {
                found.push(Item::Object(i));
            }
        }
        match found.as_slice() {
            [one] => Ok(*one),
            [] => Err(format!("nothing is named `{name}`")),
            several => Err(format!(
                "`{name}` names several elements ({}): use an id",
                several
                    .iter()
                    .map(|i| i.id())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    pub(crate) fn place(&self, net: &Net, name: &str) -> Result<usize, String> {
        match self.item(net, name)? {
            Item::Place(i) => Ok(i),
            other => Err(format!("`{name}` is {}, not a place", other.id())),
        }
    }

    pub(crate) fn object(&self, net: &Net, name: &str) -> Result<usize, String> {
        match self.item(net, name)? {
            Item::Object(i) => Ok(i),
            other => Err(format!("`{name}` is {}, not a Petri object", other.id())),
        }
    }

    fn remember(&mut self, op: &Value, item: Item) -> Result<(), String> {
        if let Some(key) = op.get("key").and_then(Value::as_str) {
            if self.keys.iter().any(|(k, _)| k == key) {
                return Err(format!("key `{key}` is given twice"));
            }
            self.keys.push((key.to_owned(), item));
        }
        Ok(())
    }

    /// Shifts what is after `removed` (of its kind) down by one.
    fn removed(&mut self, removed: Item) {
        let shift = |slot: &mut Option<usize>, i: usize| match *slot {
            Some(x) if x == i => *slot = None,
            Some(x) if x > i => *slot = Some(x - 1),
            _ => {}
        };
        let (map, i) = match removed {
            Item::Place(i) => (&mut self.places, i),
            Item::Transition(i) => (&mut self.transitions, i),
            Item::Arc(i) => (&mut self.arcs, i),
            Item::Object(i) => (&mut self.objects, i),
        };
        map.iter_mut().for_each(|slot| shift(slot, i));
        if matches!(removed, Item::Object(_)) {
            self.made.iter_mut().for_each(|slot| shift(slot, i));
        }
        self.keys.retain_mut(|(_, item)| {
            let (same, x) = match item {
                Item::Place(x) => (matches!(removed, Item::Place(_)), x),
                Item::Transition(x) => (matches!(removed, Item::Transition(_)), x),
                Item::Arc(x) => (matches!(removed, Item::Arc(_)), x),
                Item::Object(x) => (matches!(removed, Item::Object(_)), x),
            };
            if !same {
                return true;
            }
            if *x == i {
                return false;
            }
            if *x > i {
                *x -= 1;
            }
            true
        });
    }

    fn remove_arc(&mut self, net: &mut Net, i: usize) {
        net.arcs.remove(i);
        self.removed(Item::Arc(i));
    }

    fn remove_arcs_where(&mut self, net: &mut Net, doomed: impl Fn(&petri_core::Arc) -> bool) {
        while let Some(i) = net.arcs.iter().rposition(&doomed) {
            self.remove_arc(net, i);
        }
    }

    fn remove(&mut self, net: &mut Net, item: Item, with_nodes: bool) -> Result<(), String> {
        match item {
            Item::Arc(i) => self.remove_arc(net, i),
            Item::Transition(i) => {
                let t = diagram::transition_id(i);
                self.remove_arcs_where(net, |a| a.transition == t);
                net.remove_transition(t).map_err(|e| e.to_string())?;
                self.removed(item);
            }
            Item::Place(i) => {
                let p = diagram::place_id(i);
                // Reference places standing for it go with it.
                if let Some(r) = net.places.iter().rposition(|q| q.reference == Some(p)) {
                    self.remove(net, Item::Place(r), false)?;
                    let i = if r < i { i - 1 } else { i };
                    return self.remove(net, Item::Place(i), false);
                }
                self.remove_arcs_where(net, |a| a.place == p);
                net.remove_place(p).map_err(|e| e.to_string())?;
                self.removed(item);
            }
            Item::Object(i) => {
                let o = ObjectId(index(i));
                if with_nodes {
                    while let Some(node) = diagram::members(net, o).pop() {
                        let item = match node {
                            Node::Place(p) => Item::Place(p.0 as usize),
                            Node::Transition(t) => Item::Transition(t.0 as usize),
                        };
                        self.remove(net, item, false)?;
                    }
                }
                net.remove_object(o).map_err(|e| e.to_string())?;
                self.removed(item);
            }
        }
        Ok(())
    }
}

/// Refuses a batch that leaves an object it made unfinished: only a finished net becomes a Petri
/// object, as in the window (it may be changed freely after, by later batches).
fn unfinished_objects(
    net: &Net,
    batch: &Batch,
    registry: &petri_core::ArcKindRegistry,
) -> Result<(), String> {
    for o in batch.made.iter().flatten() {
        let nodes = diagram::object_nodes(net, ObjectId(index(*o)));
        let problems = diagram::unfinished(net, registry, &nodes);
        if !problems.is_empty() {
            return Err(format!(
                "{} (made by add_object) is not a finished Petri object: {}. Every transition \
                 needs an input arc that consumes tokens and an output arc; every place needs an \
                 arc. Give it its nodes and arcs in the same batch. Nothing was changed.",
                net.objects[*o].name,
                problems.join("; ")
            ));
        }
    }
    Ok(())
}

fn number(op: &Value, field: &str) -> Result<Option<f64>, String> {
    match op.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .map(Some)
            .ok_or_else(|| format!("`{field}` must be a number")),
    }
}

fn integer(op: &Value, field: &str) -> Result<Option<i64>, String> {
    match op.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("`{field}` must be a whole number")),
    }
}

/// Whether a place is one for all the copies of its object.
fn shared(op: &Value) -> Result<Option<bool>, String> {
    match op.get("shared") {
        None => Ok(None),
        Some(Value::Bool(shared)) => Ok(Some(*shared)),
        Some(_) => Err("`shared` is true or false".to_owned()),
    }
}

/// The `count` of an object.
fn count(op: &Value) -> Result<Option<u32>, String> {
    let Some(n) = integer(op, "count")? else {
        return Ok(None);
    };
    (u32::try_from(n).ok().filter(|&n| n > 0))
        .map(Some)
        .ok_or_else(|| "`count` is a whole number from 1".to_owned())
}

pub(crate) fn text<'a>(op: &'a Value, field: &str) -> Option<&'a str> {
    op.get(field).and_then(Value::as_str)
}

pub(crate) fn required<'a>(op: &'a Value, field: &str) -> Result<&'a str, String> {
    text(op, field).ok_or_else(|| format!("`{field}` is required"))
}

pub(crate) fn names(op: &Value, field: &str) -> Result<Vec<String>, String> {
    match op.get(field) {
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("`{field}` must hold strings"))
            })
            .collect(),
        Some(Value::String(one)) => Ok(vec![one.clone()]),
        _ => Err(format!("`{field}` (a list of elements) is required")),
    }
}

fn parse_delay(v: &Value) -> Result<Delay, String> {
    let delay = match v {
        Value::Number(n) => Delay::Constant {
            value: n.as_f64().unwrap_or(0.0),
        },
        other => serde_json::from_value(other.clone()).map_err(|e| format!("delay: {e}"))?,
    };
    if delay.is_valid() {
        Ok(delay)
    } else {
        Err(format!(
            "delay {v} is not valid (negative, or not a number)"
        ))
    }
}

fn channels(v: &Value) -> Result<Option<u32>, String> {
    match v {
        Value::Null => Ok(None),
        v => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n > 0)
            .map(Some)
            .ok_or_else(|| {
                "`channels` must be a whole number from 1, or null for no limit".to_owned()
            }),
    }
}

fn probability(op: &Value) -> Result<Option<f64>, String> {
    match number(op, "probability")? {
        Some(p) if !(0.0..=1.0).contains(&p) => {
            Err("`probability` must be from 0 to 1 (1: an equal share)".to_owned())
        }
        p => Ok(p),
    }
}

/// The bindings `op` asks for in `bind` ({field: parameter name, or null}), each field one of
/// `fields`; the parameters must be `known`.
fn bindings(
    op: &Value,
    fields: &[&str],
    known: &[String],
) -> Result<Vec<(String, Option<String>)>, String> {
    let Some(bind) = op.get("bind") else {
        return Ok(Vec::new());
    };
    let bind = bind
        .as_object()
        .ok_or("`bind` must be an object: {field: parameter name or null}")?;
    let mut out = Vec::new();
    for (field, name) in bind {
        if !fields.contains(&field.as_str()) {
            return Err(format!(
                "`bind` has no field `{field}` here; fields: {}",
                fields.join(", ")
            ));
        }
        let name = match name {
            Value::Null => None,
            Value::String(name) if known.contains(name) => Some(name.clone()),
            Value::String(name) => {
                return Err(format!(
                    "no model parameter `{name}`: add it with set_model_parameter first"
                ));
            }
            _ => return Err(format!("`bind.{field}` must be a parameter name or null")),
        };
        out.push((field.clone(), name));
    }
    Ok(out)
}

fn bind_transition(t: &mut petri_core::Transition, binds: Vec<(String, Option<String>)>) {
    for (field, name) in binds {
        let slot = match field.as_str() {
            "delay" => &mut t.symbols.delay,
            "priority" => &mut t.symbols.priority,
            "probability" => &mut t.symbols.probability,
            _ => &mut t.symbols.channels,
        };
        *slot = name;
    }
}

const TRANSITION_BINDS: [&str; 4] = ["delay", "priority", "probability", "channels"];

fn tokens(v: &Value) -> Result<u64, String> {
    v.as_u64()
        .ok_or_else(|| "`tokens` must be a whole number from 0".to_owned())
}

fn at(op: &Value) -> Result<Pos2, String> {
    match (number(op, "x")?, number(op, "y")?) {
        #[allow(clippy::cast_possible_truncation)]
        (Some(x), Some(y)) => Ok(Pos2::new(x as f32, y as f32)),
        _ => Err("`x` and `y` are required".to_owned()),
    }
}

/// The value of a parameter aimed at `target`, from JSON.
/// Points `[[x, y], ...]` of a line.
fn points(v: &Value) -> Result<Vec<[f32; 2]>, String> {
    serde_json::from_value::<Vec<[f32; 2]>>(v.clone())
        .ok()
        .filter(|all| all.iter().flatten().all(|x| x.is_finite()))
        .ok_or_else(|| "`bends` is a list of points [[x, y], ...], empty for none".to_owned())
}

/// The `color` of an arc: `#rrggbb`, or null for the drawing's own.
fn color(v: &Value) -> Result<Option<petri_core::Rgb>, String> {
    serde_json::from_value(v.clone()).map_err(|_| "`color` is \"#rrggbb\", or null".to_owned())
}

/// The fields of `update` that only change how things are drawn in the view shown.
const LOOKS: [&str; 7] = [
    "label",
    "orientation",
    "bends",
    "color",
    "order",
    "line",
    "size",
];

/// Changes how `item` is drawn in the view shown, by the [`LOOKS`] of `op`.
fn update_look(net: &mut Net, item: Item, op: &Value) -> Result<(), String> {
    let id = item.id();
    for field in LOOKS {
        let fits = match field {
            "label" => item.node().is_some(),
            "orientation" => matches!(item, Item::Transition(_)),
            "bends" | "color" | "order" => matches!(item, Item::Arc(_)),
            "line" => matches!(item, Item::Place(p) if net.places[p].reference.is_some()),
            _ => matches!(item, Item::Object(_)),
        };
        if op.get(field).is_some() && !fits {
            return Err(format!(
                "`{field}` is not for {id}: label is of a node, orientation of a transition, \
                 bends, color and order of an arc, line of a reference place, size of an object"
            ));
        }
    }
    if let (Some(v), Some(node)) = (op.get("label"), item.node()) {
        let label = serde_json::from_value(v.clone()).map_err(|_| {
            "`label` is auto, north, north-east, east, south-east, south, south-west, west or \
             north-west"
                .to_owned()
        })?;
        node.set_label(net, label);
    }
    if let (Some(v), Item::Transition(t)) = (op.get("orientation"), item) {
        let orientation = serde_json::from_value(v.clone())
            .map_err(|_| "`orientation` is vertical or horizontal".to_owned())?;
        let (view, made) = (net.view, net.views_made());
        net.transitions[t].set_turn(view, &made, orientation);
    }
    if let (Some(v), Item::Arc(a)) = (op.get("bends"), item) {
        let arc = &net.arcs[a];
        let ends = [Node::Place(arc.place), Node::Transition(arc.transition)];
        if ends.iter().any(|n| n.folded_into(net).is_some()) {
            return Err(format!(
                "{id} is inside a folded object, where it is not drawn: bend it in the objects \
                 view (show_view)"
            ));
        }
        let bends: Vec<Pos2> = points(v)?.into_iter().map(Pos2::from).collect();
        diagram::set_bends(net, a, &bends);
    }
    if let (Some(v), Item::Arc(a)) = (op.get("color"), item) {
        net.arcs[a].color = color(v)?;
    }
    if let (Some(v), Item::Arc(a)) = (op.get("order"), item) {
        net.arcs[a].order = (v.as_i64())
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| "`order` is a whole number".to_owned())?;
    }
    if let (Some(v), Item::Place(p)) = (op.get("line"), item) {
        update_line(net, p, v)?;
    }
    if let (Some(v), Item::Object(o)) = (op.get("size"), item) {
        let object = ObjectId(index(o));
        let frame = (diagram::frames(net).into_iter()).find(|f| f.object == object && f.collapsed);
        let Some(frame) = frame else {
            return Err(format!(
                "{id} is not drawn as a box here: its size is set in the folded view (show_view)"
            ));
        };
        if v.is_null() {
            crate::links::reset_size(net, object);
        } else {
            let size = serde_json::from_value::<[f32; 2]>(v.clone())
                .ok()
                .filter(|s| s.iter().all(|x| x.is_finite() && *x > 0.0))
                .ok_or("`size` is [width, height], or null")?;
            crate::links::resize(net, object, [1, 1], frame.rect.min + Vec2::from(size));
        }
    }
    Ok(())
}

/// Changes the line of the link of reference place `p` in the view shown.
fn update_line(net: &mut Net, p: usize, v: &Value) -> Result<(), String> {
    let known = ["bends", "from", "to", "color"];
    let fields = (v.as_object())
        .filter(|m| m.keys().all(|k| known.contains(&k.as_str())))
        .ok_or("`line` is an object with any of `bends`, `from`, `to`, `color`")?;
    if net.view == View::Net {
        return Err(
            "the net view draws no links: show the objects or the folded view first (show_view)"
                .to_owned(),
        );
    }
    let reference = diagram::place_id(p);
    let ends = [Some(reference), net.link_end(reference)];
    let mut route = net.places[p].line.route(net.view).clone();
    if let Some(bends) = fields.get("bends") {
        route.bends = points(bends)?;
    }
    for (field, end) in ["from", "to"].into_iter().zip(ends) {
        let Some(v) = fields.get(field) else {
            continue;
        };
        let spot: Option<petri_core::PortSpot> = serde_json::from_value(v.clone())
            .ok()
            .filter(|s: &Option<petri_core::PortSpot>| s.is_none_or(|s| s.along.is_finite()))
            .ok_or_else(|| {
                format!("`{field}` is {{side: left, right, top or bottom, along: number}} or null")
            })?;
        let boxed = end.is_some_and(|p| Node::Place(p).folded_into(net).is_some());
        if spot.is_some() && !boxed {
            return Err(format!(
                "`{field}`: that end of the line is at a place, not at the box of a folded object"
            ));
        }
        if field == "from" {
            route.from = spot;
        } else {
            route.to = spot;
        }
    }
    let view = net.view;
    let color = match fields.get("color") {
        Some(v) => color(v)?,
        None => net.places[p].line.color,
    };
    let line = &mut net.places[p].line;
    line.color = color;
    *line.route_mut(view) = route;
    Ok(())
}

/// The value of a parameter as given. A number for a delay is its mean: the law stays that of
/// the `usual` value, as in the window.
fn parameter_value(
    target: ParameterTarget,
    v: &Value,
    usual: Option<&ParameterValue>,
) -> Result<ParameterValue, String> {
    if let (ParameterTarget::Delay { .. }, Some(mean), Some(usual)) = (target, v.as_f64(), usual) {
        return usual.with_number(mean).ok_or_else(|| {
            format!("the law of this delay cannot have a mean of {mean}: give the whole law")
        });
    }
    Ok(match target {
        ParameterTarget::Delay { .. } => ParameterValue::Delay(parse_delay(v)?),
        ParameterTarget::Priority { .. } | ParameterTarget::Weight { .. } => {
            ParameterValue::Number(v.as_i64().ok_or("a whole number is expected")?)
        }
        ParameterTarget::Tokens { .. } => ParameterValue::Tokens(tokens(v)?),
        ParameterTarget::Channels { .. } => ParameterValue::Channels(channels(v)?),
    })
}

/// Gives the copies of object `i` values of their own, as given in a list; those of the first
/// are the object's.
fn set_copies(net: &mut Net, whole: &Net, i: usize, copies: &Value) -> Result<(), String> {
    let o = ObjectId(index(i));
    let list = copies
        .as_array()
        .ok_or("`copies` is a list, an object of values for each copy")?;
    if list.is_empty() {
        net.objects[i].copies.clear();
        net.objects[i].copy_symbols.clear();
        return Ok(());
    }
    let object = &net.objects[i];
    let name = object.template.as_deref().ok_or_else(|| {
        format!("o{i} is not a template instance: its copies have no parameters to differ in")
    })?;
    if list.len() > object.count as usize {
        return Err(format!(
            "`copies` has {} entries, but o{i} has a count of {}",
            list.len(),
            object.count
        ));
    }
    let template = (whole.template(name).or_else(|| net.template(name)))
        .ok_or_else(|| format!("template `{name}` is missing"))?
        .clone();
    // A template's own net has neither the templates nor the model parameters at hand.
    let number = |symbol: &str| {
        (whole.symbol(symbol).or_else(|| net.symbol(symbol)))
            .map(|s| s.value)
            .ok_or_else(|| format!("no model parameter `{symbol}`"))
    };
    let mut given = Vec::new();
    for (k, copy) in list.iter().enumerate() {
        let values = match copy {
            Value::Null => continue,
            Value::Object(values) => values,
            _ => return Err("`copies` holds an object of values for each copy".to_owned()),
        };
        for (key, v) in values.iter().filter(|(_, v)| !v.is_null()) {
            let parameter = (template.parameters.iter())
                .find(|p| p.name == *key)
                .ok_or_else(|| format!("`{}` has no parameter `{key}`", template.name))?;
            let usual = (net.objects[i].values.get(key).cloned())
                .or_else(|| crate::templates::template_value(&template, parameter));
            let (value, symbol) = if let Some(symbol) = v.as_str() {
                let usual = usual.ok_or_else(|| format!("parameter `{key}` sets nothing"))?;
                let n = number(symbol)?;
                let value = usual.with_number(n).ok_or_else(|| {
                    format!("parameter `{key}`: the value {n} of `{symbol}` does not fit")
                })?;
                (value, Some(symbol.to_owned()))
            } else {
                let value = parameter_value(parameter.target, v, usual.as_ref())
                    .map_err(|e| format!("parameter `{key}`: {e}"))?;
                (value, None)
            };
            given.push((k, key.clone(), value, symbol));
        }
    }
    net.objects[i].copies.clear();
    net.objects[i].copy_symbols.clear();
    for (k, key, value, symbol) in given {
        crate::copies_ui::set_value(net, o, &key, k, value);
        crate::copies_ui::set_symbol(net, o, &key, k, symbol);
    }
    Ok(())
}

/// Makes reference place `reference` stand for the places `own` in the copies of its object.
fn link_copies(net: &mut Net, reference: usize, own: &[Option<usize>]) -> Result<(), String> {
    let p = diagram::place_id(reference);
    if own.is_empty() {
        net.places[reference].copy_references.clear();
        return Ok(());
    }
    let object = net
        .counted_around(net.places[reference].object)
        .ok_or_else(|| format!("p{reference} is in no object with a count above 1"))?;
    let count = net.objects[object.0 as usize].count as usize;
    if own.len() > count {
        return Err(format!(
            "`places` has {} entries, but o{} has a count of {count}",
            own.len(),
            object.0
        ));
    }
    if !crate::templates::may_unlink(net, p) {
        return Err(format!(
            "the link of p{reference} is made in its template: change the template"
        ));
    }
    let own = (own.iter())
        .map(|to| {
            let Some(to) = to.map(|to| net.resolve(diagram::place_id(to))) else {
                return Ok(None);
            };
            if (Node::Place(to).object(net)).is_some_and(|o| net.within(o, object)) {
                return Err(format!(
                    "p{} is in the object itself: its copies are linked to places outside",
                    to.0
                ));
            }
            Ok(Some(to))
        })
        .collect::<Result<Vec<_>, String>>()?;
    // The first copy is the object itself, whose link is that of the reference.
    let usual = net.resolve(p);
    let first = own.first().copied().flatten().unwrap_or(usual);
    let rest = own.iter().enumerate().skip(1);
    let rest: Vec<_> = rest.map(|(k, to)| (k, to.unwrap_or(usual))).collect();
    net.places[reference].copy_references = vec![None];
    if first != usual {
        diagram::connect_reference(net, p, first);
    }
    for (k, to) in rest {
        crate::copies_ui::set_target(net, p, k, to);
    }
    Ok(())
}

/// The index of the template an operation names.
fn template_index(net: &Net, op: &Value) -> Result<usize, String> {
    let name = required(op, "template")?;
    (net.templates.iter())
        .position(|t| t.name == name)
        .ok_or_else(|| format!("the net has no template `{name}`"))
}

/// The name an operation gives a template, if it is free.
fn new_template_name(net: &Net, op: &Value) -> Result<String, String> {
    let name = required(op, "name")?.trim();
    if name.is_empty() || net.template(name).is_some() {
        return Err(format!("the name `{name}` is empty or taken"));
    }
    Ok(name.to_owned())
}

/// Applies one operation of a batch to `net` (the document, or with `template`, a template).
fn apply(
    net: &mut Net,
    batch: &mut Batch,
    op: &Value,
    registry: &petri_core::ArcKindRegistry,
    template: Option<&mut Template>,
    whole: &Net,
) -> Result<(), String> {
    let kind = required(op, "op")?;
    // Model parameters fields may be bound to: those of the model, and those added in this batch.
    let known: Vec<String> = whole
        .symbols
        .iter()
        .chain(&net.symbols)
        .map(|s| s.name.clone())
        .collect();
    let known = known.as_slice();
    // Nodes of instances come from their templates.
    let guard = |net: &Net, item: Item| -> Result<(), String> {
        let node = match item {
            Item::Arc(i) => Some(Node::Transition(net.arcs[i].transition)),
            other => other.node(),
        };
        if let Some(node) = node
            && crate::templates::in_instance(net, node)
        {
            let object = node
                .object(net)
                .map(|o| net.objects[o.0 as usize].name.clone());
            return Err(format!(
                "{} belongs to {}, an instance of a template: edit the template instead \
                 (edit_model with `template`)",
                item.id(),
                object.unwrap_or_default()
            ));
        }
        Ok(())
    };
    let owner = |batch: &Batch, net: &Net| -> Result<Option<ObjectId>, String> {
        match text(op, "object") {
            None => Ok(None),
            Some(name) => {
                let o = batch.object(net, name)?;
                if net.objects[o].template.is_some() {
                    return Err(format!(
                        "`{name}` is a template instance: add to the template"
                    ));
                }
                Ok(Some(ObjectId(index(o))))
            }
        }
    };
    match kind {
        "add_place" => {
            let object = owner(batch, net)?;
            let node = diagram::add_place(net, at(op)?);
            let Node::Place(p) = node else { unreachable!() };
            let place = &mut net.places[p.0 as usize];
            if let Some(name) = text(op, "name") {
                name.clone_into(&mut place.name);
            }
            if let Some(v) = op.get("tokens") {
                place.initial_tokens = tokens(v)?;
            }
            for (_, name) in bindings(op, &["tokens"], known)? {
                place.tokens_symbol = name;
            }
            if let Some(shared) = shared(op)? {
                place.shared = shared;
            }
            place.object = object;
            batch.remember(op, Item::Place(p.0 as usize))?;
        }
        "add_transition" => {
            let object = owner(batch, net)?;
            let node = diagram::add_transition(net, at(op)?);
            let Node::Transition(t) = node else {
                unreachable!()
            };
            let transition = &mut net.transitions[t.0 as usize];
            if let Some(name) = text(op, "name") {
                name.clone_into(&mut transition.name);
            }
            if let Some(v) = op.get("delay") {
                transition.delay = parse_delay(v)?;
            }
            if let Some(p) = integer(op, "priority")? {
                transition.priority = p;
            }
            if let Some(v) = op.get("channels") {
                transition.channels = channels(v)?;
            }
            if let Some(p) = probability(op)? {
                transition.probability = p;
            }
            bind_transition(transition, bindings(op, &TRANSITION_BINDS, known)?);
            transition.object = object;
            batch.remember(op, Item::Transition(t.0 as usize))?;
        }
        "add_arc" => {
            let (from, to) = (
                batch.item(net, required(op, "from")?)?,
                batch.item(net, required(op, "to")?)?,
            );
            let weight = integer(op, "weight")?.unwrap_or(1);
            let (place, transition, direction) = match (from, to) {
                (Item::Place(p), Item::Transition(t)) => (p, t, Direction::Input),
                (Item::Transition(t), Item::Place(p)) => (p, t, Direction::Output),
                _ => {
                    return Err(format!(
                        "an arc joins a place and a transition, not {} and {}",
                        from.id(),
                        to.id()
                    ));
                }
            };
            guard(net, Item::Transition(transition))?;
            let (p, t) = (diagram::place_id(place), diagram::transition_id(transition));
            let pn = Node::Place(p).object(net);
            let tn = Node::Transition(t).object(net);
            if pn != tn {
                return Err(format!(
                    "{} and {} are in different objects: add a reference place to {}'s object \
                     (add_reference) and draw the arc from it",
                    from.id(),
                    to.id(),
                    Item::Transition(transition).id()
                ));
            }
            let kind = text(op, "kind").unwrap_or("standard");
            if registry.get(kind).is_none() {
                let kinds: Vec<&str> = registry.ids().collect();
                return Err(format!(
                    "unknown arc kind `{kind}`; kinds: {}",
                    kinds.join(", ")
                ));
            }
            if direction == Direction::Output && kind != "standard" {
                return Err("output arcs are standard".to_owned());
            }
            if net.arcs.iter().any(|a| {
                a.place == p && a.transition == t && a.direction == direction && a.kind == kind
            }) {
                return Err(format!(
                    "this arc ({} → {}, {kind}) is there already: update its weight",
                    from.id(),
                    to.id()
                ));
            }
            let binds = bindings(op, &["weight"], known)?;
            let color = op.get("color").map_or(Ok(None), color)?;
            match direction {
                Direction::Input => net.add_input(p, t, weight, kind),
                Direction::Output => net.add_output(t, p, weight),
            }
            if let Some(arc) = net.arcs.last_mut() {
                arc.color = color;
                for (_, name) in binds {
                    arc.weight_symbol = name;
                }
            }
            batch.remember(op, Item::Arc(net.arcs.len() - 1))?;
        }
        "update" => {
            let item = batch.item(net, required(op, "item")?)?;
            let only_object_fields = op.as_object().is_some_and(|m| {
                m.keys().all(|k| {
                    [
                        "op", "item", "name", "priority", "count", "folded", "values", "copies",
                        "rotation", "size",
                    ]
                    .contains(&k.as_str())
                })
            });
            // The view of the net draws instances its own way, and a link is drawn as the model
            // has it.
            let only_looks = op.as_object().is_some_and(|m| {
                m.keys().all(|k| match k.as_str() {
                    "op" | "item" | "line" => true,
                    "x" | "y" | "label" | "orientation" | "bends" => net.view == View::Net,
                    _ => false,
                })
            });
            if !(matches!(item, Item::Object(_)) && only_object_fields) && !only_looks {
                guard(net, item)?;
            }
            let was = item.node().map(|n| n.position(net));
            match item {
                Item::Place(i) => {
                    let place = &mut net.places[i];
                    if let Some(name) = text(op, "name") {
                        name.clone_into(&mut place.name);
                    }
                    if let Some(v) = op.get("tokens") {
                        if place.reference.is_some() {
                            return Err(format!(
                                "{} is a reference place: give tokens to the place it stands for",
                                item.id()
                            ));
                        }
                        place.initial_tokens = tokens(v)?;
                    }
                    for (_, name) in bindings(op, &["tokens"], known)? {
                        if place.reference.is_some() && name.is_some() {
                            return Err(format!(
                                "{} is a reference place: bind the tokens of the place it \
                                 stands for",
                                item.id()
                            ));
                        }
                        place.tokens_symbol = name;
                    }
                    if let Some(shared) = shared(op)? {
                        if shared && place.reference.is_some() {
                            return Err(format!(
                                "{} is a reference place: it is shared as the place it stands for",
                                item.id()
                            ));
                        }
                        place.shared = shared;
                    }
                    if let Some(x) = number(op, "x")? {
                        #[allow(clippy::cast_possible_truncation)]
                        let x = x as f32;
                        place.position[0] = x;
                    }
                    if let Some(y) = number(op, "y")? {
                        #[allow(clippy::cast_possible_truncation)]
                        let y = y as f32;
                        place.position[1] = y;
                    }
                }
                Item::Transition(i) => {
                    let transition = &mut net.transitions[i];
                    if let Some(name) = text(op, "name") {
                        name.clone_into(&mut transition.name);
                    }
                    if let Some(v) = op.get("delay") {
                        transition.delay = parse_delay(v)?;
                    }
                    if let Some(p) = integer(op, "priority")? {
                        transition.priority = p;
                    }
                    if let Some(v) = op.get("channels") {
                        transition.channels = channels(v)?;
                    }
                    if let Some(p) = probability(op)? {
                        transition.probability = p;
                    }
                    bind_transition(transition, bindings(op, &TRANSITION_BINDS, known)?);
                    if let Some(x) = number(op, "x")? {
                        #[allow(clippy::cast_possible_truncation)]
                        let x = x as f32;
                        transition.position[0] = x;
                    }
                    if let Some(y) = number(op, "y")? {
                        #[allow(clippy::cast_possible_truncation)]
                        let y = y as f32;
                        transition.position[1] = y;
                    }
                }
                Item::Arc(i) => {
                    if let Some(w) = integer(op, "weight")? {
                        net.arcs[i].weight = w;
                    }
                    for (_, name) in bindings(op, &["weight"], known)? {
                        net.arcs[i].weight_symbol = name;
                    }
                    if let Some(kind) = text(op, "kind") {
                        if registry.get(kind).is_none() {
                            return Err(format!("unknown arc kind `{kind}`"));
                        }
                        if net.arcs[i].direction == Direction::Output && kind != "standard" {
                            return Err("output arcs are standard".to_owned());
                        }
                        kind.clone_into(&mut net.arcs[i].kind);
                    }
                }
                Item::Object(i) => {
                    if let Some(name) = text(op, "name") {
                        name.clone_into(&mut net.objects[i].name);
                    }
                    if let Some(p) = integer(op, "priority")? {
                        net.objects[i].priority = p;
                    }
                    if let Some(n) = count(op)? {
                        net.objects[i].count = n;
                    }
                    if let Some(folded) = op.get("folded").and_then(Value::as_bool) {
                        net.objects[i].collapsed = folded;
                    }
                    if let Some(degrees) = op.get("rotation") {
                        let degrees = degrees
                            .as_f64()
                            .filter(|d| d.is_finite())
                            .ok_or("`rotation` is a number of degrees")?;
                        if net.objects[i].template.is_none() {
                            return Err(format!(
                                "{} is not a template instance: only instances turn",
                                item.id()
                            ));
                        }
                        #[allow(clippy::cast_possible_truncation)]
                        crate::templates::rotate(net, ObjectId(index(i)), degrees as f32);
                    }
                    match op.get("parent") {
                        None => {}
                        Some(Value::Null) => net.objects[i].parent = None,
                        Some(Value::String(name)) => {
                            let parent = ObjectId(index(batch.object(net, name)?));
                            if net.within(parent, ObjectId(index(i))) {
                                return Err(format!(
                                    "{} cannot lie inside {name}: {name} is in it",
                                    item.id()
                                ));
                            }
                            net.objects[i].parent = Some(parent);
                        }
                        Some(_) => return Err("`parent` is an object id or null".to_owned()),
                    }
                    if let Some(copies) = op.get("copies") {
                        set_copies(net, whole, i, copies)?;
                    }
                    if let Some(values) = op.get("values").and_then(Value::as_object) {
                        let name = net.objects[i].template.clone().ok_or_else(|| {
                            format!(
                                "{} is not a template instance: it has no parameters",
                                item.id()
                            )
                        })?;
                        let template = whole
                            .template(&name)
                            .or_else(|| net.template(&name))
                            .cloned()
                            .ok_or_else(|| format!("template `{name}` is missing"))?;
                        for (key, value) in values {
                            let Some(parameter) =
                                template.parameters.iter().find(|p| p.name == *key)
                            else {
                                let known: Vec<&str> = template
                                    .parameters
                                    .iter()
                                    .map(|p| p.name.as_str())
                                    .collect();
                                return Err(format!(
                                    "`{name}` has no parameter `{key}`; its parameters: {}",
                                    known.join(", ")
                                ));
                            };
                            if value.is_null() {
                                net.objects[i].values.remove(key);
                            } else {
                                let usual =
                                    (net.objects[i].values.get(key).cloned()).or_else(|| {
                                        crate::templates::template_value(&template, parameter)
                                    });
                                let v = parameter_value(parameter.target, value, usual.as_ref())
                                    .map_err(|e| format!("parameter `{key}`: {e}"))?;
                                net.objects[i].values.insert(key.clone(), v);
                            }
                        }
                    }
                }
            }
            if let (Some(was), Some(node)) = (was, item.node()) {
                let by = node.position(net) - was;
                if by != Vec2::ZERO {
                    diagram::hold_bends(net, &[node], by);
                }
            }
            update_look(net, item, op)?;
        }
        "move" => {
            #[allow(clippy::cast_possible_truncation)]
            let d = Vec2::new(
                number(op, "dx")?.unwrap_or(0.0) as f32,
                number(op, "dy")?.unwrap_or(0.0) as f32,
            );
            let mut nodes = Vec::new();
            for name in names(op, "items")? {
                match batch.item(net, &name)? {
                    Item::Object(o) => {
                        nodes.extend(diagram::members(net, ObjectId(index(o))));
                    }
                    item => {
                        // The view of the net has a layout of its own, instances included.
                        if net.view != View::Net {
                            guard(net, item)?;
                        }
                        nodes.extend(item.node());
                    }
                }
            }
            nodes.sort_by_key(|n| node_id(*n));
            nodes.dedup();
            crate::links::move_bends(net, &nodes, d);
            diagram::hold_bends(net, &nodes, d);
            for node in nodes {
                let p = node.position(net);
                node.set_position(net, p + d);
            }
        }
        "remove" => {
            let with_nodes = op
                .get("with_nodes")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            for name in names(op, "items")? {
                // Removed earlier in the batch: nothing more to do.
                let item = match batch.item(net, &name) {
                    Ok(item) => item,
                    Err(e) if e.contains("removed earlier") => continue,
                    Err(e) => return Err(e),
                };
                if !matches!(item, Item::Object(_)) {
                    guard(net, item)?;
                }
                batch.remove(net, item, with_nodes)?;
            }
        }
        "add_object" => {
            let mut nodes = Vec::new();
            let members = match op.get("members") {
                None => Vec::new(),
                Some(_) => names(op, "members")?,
            };
            for name in members {
                let item = batch.item(net, &name)?;
                guard(net, item)?;
                nodes.push(
                    item.node()
                        .ok_or_else(|| format!("{} is not a node", item.id()))?,
                );
            }
            let o = diagram::make_object(net, &nodes);
            if let Some(name) = text(op, "name") {
                name.clone_into(&mut net.objects[o.0 as usize].name);
            }
            if let Some(p) = integer(op, "priority")? {
                net.objects[o.0 as usize].priority = p;
            }
            if let Some(n) = count(op)? {
                net.objects[o.0 as usize].count = n;
            }
            if let Some(name) = text(op, "parent") {
                net.objects[o.0 as usize].parent = Some(ObjectId(index(batch.object(net, name)?)));
            }
            batch.made.push(Some(o.0 as usize));
            batch.remember(op, Item::Object(o.0 as usize))?;
        }
        "set_owner" => {
            let object = match op.get("object") {
                Some(Value::Null) | None => None,
                Some(_) => owner(batch, net)?,
            };
            for name in names(op, "items")? {
                let item = batch.item(net, &name)?;
                guard(net, item)?;
                item.node()
                    .ok_or_else(|| format!("{} is not a node", item.id()))?
                    .set_object(net, object);
            }
        }
        "crossing" => {
            let names = names(op, "lines")?;
            let [a, b] = &names[..] else {
                return Err("`lines` are the two lines that cross".to_owned());
            };
            let lines = [batch.item(net, a)?, batch.item(net, b)?];
            set_crossing(net, lines, op)?;
        }
        "add_reference" => {
            let place = batch.place(net, required(op, "place")?)?;
            let object = owner(batch, net)?;
            let r = diagram::add_reference(net, diagram::place_id(place), object);
            if let Some(name) = text(op, "name") {
                name.trim().clone_into(&mut net.places[r.0 as usize].name);
            }
            if let (Some(_), Some(_)) = (number(op, "x")?, number(op, "y")?) {
                Node::Place(r).set_position(net, at(op)?);
            }
            batch.remember(op, Item::Place(r.0 as usize))?;
        }
        what @ ("show_view" | "add_view" | "remove_view" | "take_layout") => {
            let name = required(op, "view")?;
            let view = View::named(name)
                .ok_or_else(|| format!("unknown view `{name}`: net, objects or folded"))?;
            match what {
                "add_view" => {
                    if view == View::Folded && !net.has_view(View::Objects) {
                        return Err("add the objects view first: the folded view is of its \
                                    objects"
                            .to_owned());
                    }
                    crate::views::add(net, view);
                }
                "remove_view" => {
                    if !crate::views::remove(net, view) {
                        return Err(format!(
                            "the {name} view cannot be removed: a document has at least one \
                             view, and one with objects or a folded view has the objects view"
                        ));
                    }
                }
                _ if !net.has_view(view) => return Err(missing_view(name)),
                "take_layout" => {
                    if !crate::view_layouts::take(net, view) {
                        return Err(format!(
                            "the {name} view takes its layout from the {} view of a net with \
                             Petri objects, and this net has none",
                            crate::view_layouts::source(view).name()
                        ));
                    }
                }
                _ => crate::views::show(net, view),
            }
        }
        "link" => {
            let reference = batch.place(net, required(op, "reference")?)?;
            let mut own = match op.get("places") {
                None => None,
                Some(Value::Array(places)) => Some(
                    (places.iter())
                        .map(|p| match p {
                            Value::Null => Ok(None),
                            Value::String(p) => batch.place(net, p).map(Some),
                            _ => Err("`places` holds places or nulls".to_owned()),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                ),
                Some(_) => return Err("`places` is a list, a place for each copy".to_owned()),
            };
            let first = own.iter().flatten().flatten().next().copied();
            let place = match text(op, "place") {
                Some(place) => Some(batch.place(net, place)?),
                None if net.places[reference].reference.is_none() || first.is_some() => first,
                None => None,
            };
            let Some(place) = place else {
                if let Some(own) = &mut own {
                    return link_copies(net, reference, own);
                }
                return Err("`place` is required".to_owned());
            };
            if unconnected_input(net, reference) {
                // An input of an instance becomes a reference to the place outside.
                let r = diagram::place_id(reference);
                let target = net.resolve(diagram::place_id(place));
                if Node::Place(target).object(net) == Node::Place(r).object(net) {
                    return Err(format!(
                        "p{place} is in the same object: an input connects to a place outside"
                    ));
                }
                diagram::connect_reference(net, r, diagram::place_id(place));
                return own.map_or(Ok(()), |own| link_copies(net, reference, &own));
            }
            if net.places[reference].reference.is_none() {
                return Err(format!(
                    "p{reference} is not a reference place nor an unconnected input of an \
                     instance: add a reference place with add_reference"
                ));
            }
            match diagram::link(net, diagram::place_id(reference), diagram::place_id(place)) {
                diagram::Link::BothReal | diagram::Link::BothMarked => {
                    return Err("neither place is a reference place".to_owned());
                }
                diagram::Link::Linked { .. }
                | diagram::Link::Joined { .. }
                | diagram::Link::Redrawn { .. }
                | diagram::Link::Already => {}
            }
            if let Some(own) = own {
                link_copies(net, reference, &own)?;
            }
        }
        "unlink" => {
            let p = diagram::place_id(batch.place(net, required(op, "reference")?)?);
            if net.resolve(p) == p {
                return Err(format!("p{} is not a reference place", p.0));
            }
            if !crate::templates::may_unlink(net, p) {
                return Err(format!(
                    "the link of p{} is made in its template: change the template",
                    p.0
                ));
            }
            diagram::unlink(net, p);
        }
        "duplicate_object" => {
            let o = batch.object(net, required(op, "object")?)?;
            #[allow(clippy::cast_possible_truncation)]
            let d = Vec2::new(
                number(op, "dx")?.unwrap_or(0.0) as f32,
                number(op, "dy")?.unwrap_or(200.0) as f32,
            );
            let copy = diagram::duplicate_object(net, ObjectId(index(o)), d)
                .ok_or_else(|| format!("o{o} could not be copied"))?;
            batch.remember(op, Item::Object(copy.0 as usize))?;
        }
        "set_stop_condition" if batch.template => {
            return Err("a stop condition is of the net, not of a template".to_owned());
        }
        "set_stop_condition" => {
            let v = op
                .get("condition")
                .ok_or("`condition` is required (null: none)")?;
            net.stop_when = crate::mcp_analysis::stop_condition(v, net, batch)?;
        }
        "rename_model" => {
            required(op, "name")?.clone_into(&mut net.name);
        }
        "add_template" | "rename_template" | "remove_template" if batch.template => {
            return Err(format!(
                "`{kind}` is for the model itself: leave out `template`"
            ));
        }
        "add_template" => {
            let name = new_template_name(net, op)?;
            net.templates.push(Template {
                net: Net::new(name.clone()),
                name,
                ..Template::default()
            });
        }
        "rename_template" => {
            let k = template_index(net, op)?;
            if text(op, "name").map(str::trim) != Some(net.templates[k].name.as_str()) {
                let name = new_template_name(net, op)?;
                crate::templates::rename_template(net, k, &name);
            }
        }
        "remove_template" => {
            let k = template_index(net, op)?;
            crate::templates::remove_template(net, k);
        }
        "detach" => {
            let name = required(op, "object")?;
            let o = ObjectId(index(batch.object(net, name)?));
            if crate::templates::instance_root(net, o) != Some(o) {
                return Err(format!(
                    "`{name}` is not a template instance of its own: nothing to detach"
                ));
            }
            crate::templates::unlink(net, o);
        }
        "arrange" => {
            let mut nodes = Vec::new();
            if op.get("items").is_some() {
                for name in names(op, "items")? {
                    match batch.item(net, &name)? {
                        Item::Object(o) => {
                            nodes.extend(diagram::members(net, ObjectId(index(o))));
                        }
                        Item::Arc(_) => return Err(format!("`{name}` is an arc, not a node")),
                        item => nodes.extend(item.node()),
                    }
                }
                if nodes.is_empty() {
                    return Err("`items` names no nodes".to_owned());
                }
            }
            crate::layout::arrange(net, &nodes);
        }
        "set_model_parameter" | "remove_model_parameter" if batch.template => {
            return Err(format!(
                "`{kind}` is for the model itself: leave out `template` (a template's fields \
                 may still be bound to the model's parameters)"
            ));
        }
        "set_model_parameter" => {
            let name = required(op, "name")?;
            let value = number(op, "value")?;
            if value.is_some_and(|v| !v.is_finite()) {
                return Err("`value` must be a finite number".to_owned());
            }
            if net.symbol(name).is_none() {
                net.symbols.push(petri_core::Symbol {
                    name: name.to_owned(),
                    value: value.ok_or("`value` is required for a new parameter")?,
                });
            } else if let Some(value) = value
                && let Some(s) = net.symbols.iter_mut().find(|s| s.name == name)
            {
                s.value = value;
            }
            if let Some(new) = text(op, "rename") {
                if new.trim().is_empty() || (new != name && net.symbol(new).is_some()) {
                    return Err(format!("`{new}` is empty or taken"));
                }
                net.rename_symbol(name, new);
            }
        }
        "remove_model_parameter" => {
            let name = required(op, "name")?;
            net.remove_symbol(name)
                .ok_or_else(|| format!("no model parameter `{name}`"))?;
        }
        "set_input" | "set_parameter" => {
            let Some(template) = template else {
                return Err(format!("`{kind}` is for a template's net: give `template`"));
            };
            template.net = net.clone();
            crate::templates::tidy_template(template);
            *net = template.net.clone();
            let on = op
                .get(if kind == "set_input" { "input" } else { "on" })
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if kind == "set_input" {
                let p = batch.place(net, required(op, "place")?)?;
                if net.places[p].object.is_some() {
                    return Err(format!(
                        "p{p} is in an object: inputs are the template's own places"
                    ));
                }
                let role = net.places[p].role.ok_or("the place has no role")?;
                if on && !template.inputs.contains(&role) {
                    template.inputs.push(role);
                } else if !on {
                    template.inputs.retain(|&r| r != role);
                }
            } else {
                let item = batch.item(net, required(op, "item")?)?;
                let field = required(op, "field")?;
                let role_t = |i: usize| net.transitions[i].role.ok_or("no role");
                let target = match (item, field) {
                    (Item::Transition(i), "delay") => ParameterTarget::Delay {
                        transition: role_t(i)?,
                    },
                    (Item::Transition(i), "priority") => ParameterTarget::Priority {
                        transition: role_t(i)?,
                    },
                    (Item::Transition(i), "channels") => ParameterTarget::Channels {
                        transition: role_t(i)?,
                    },
                    (Item::Place(i), "tokens") => ParameterTarget::Tokens {
                        place: net.places[i].role.ok_or("no role")?,
                    },
                    (Item::Arc(i), "weight") => {
                        let a = &net.arcs[i];
                        ParameterTarget::Weight {
                            place: net.places[a.place.0 as usize].role.ok_or("no role")?,
                            transition: role_t(a.transition.0 as usize)?,
                            direction: a.direction,
                        }
                    }
                    _ => {
                        return Err(format!(
                            "no parameter `{field}` for {}: delay, priority, channels of a \
                             transition; tokens of a place; weight of an arc",
                            item.id()
                        ));
                    }
                };
                // A node of an object in the template: the value reaches that object and every
                // other instance of its template there.
                let home = match item {
                    Item::Arc(i) => Node::Transition(net.arcs[i].transition).object(net),
                    other => other.node().and_then(|n| n.object(net)),
                };
                let objects = match home {
                    Some(o) => {
                        let kin = crate::templates::kin(net, o);
                        if kin.is_empty() {
                            return Err(format!("{} is in an object without a role", item.id()));
                        }
                        kin
                    }
                    None => Vec::new(),
                };
                crate::templates::set_parameter(template, target, &objects, on);
                if on
                    && let Some(name) = text(op, "name")
                    && let Some(k) = crate::templates::parameter_for(template, target, &objects)
                {
                    name.clone_into(&mut template.parameters[k].name);
                }
            }
            template.net = net.clone();
        }
        other => return Err(format!("unknown operation `{other}`")),
    }
    Ok(())
}

// ---- the window's side --------------------------------------------------------------------

/// Pictures to draw, from the tools' words.
fn picture_settings(args: &Value, items: &[&str]) -> crate::export::Settings {
    let mut settings = crate::export::Settings {
        textbook: text(args, "style") != Some("canvas"),
        net: items.contains(&"net"),
        model: items.contains(&"model"),
        folded: items.contains(&"folded"),
        objects: items.contains(&"objects"),
        templates: items.contains(&"templates") || items.contains(&"template"),
        scheme: items.contains(&"links"),
        png: text(args, "format") != Some("svg"),
        transparent: args
            .get("transparent")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        language: text(args, "language").and_then(i18n::Language::from_code),
        crossings: text(args, "crossings").and_then(petri_core::CrossingStyle::from_id),
        link_crossings: (text(args, "link_crossings").or_else(|| text(args, "crossings")))
            .and_then(petri_core::CrossingStyle::from_id),
        ..crate::export::Settings::default()
    };
    if let Some(scale) = args.get("scale").and_then(Value::as_f64) {
        #[allow(clippy::cast_possible_truncation)]
        let scale = scale.clamp(0.25, 4.0) as f32;
        settings.scale = scale;
    }
    settings
}

impl App {
    /// Takes in the tool calls that came; whether any wait.
    pub(crate) fn receive_calls(&mut self) -> bool {
        if let Some(server) = &self.mcp {
            self.calls.extend(server.calls.try_iter());
        }
        !self.calls.is_empty()
    }

    /// Runs the tool calls that wait, as the user's edits are.
    pub(crate) fn serve_mcp(&mut self, ctx: &egui::Context) {
        while let Some(call) = self.calls.pop_front() {
            // Assistants read English, whatever the language of the interface.
            let result = i18n::in_english(|| self.run_tool(ctx, &call.tool, &call.arguments));
            match &result {
                Ok(_) => self.info(trf!(
                    "AI assistant: {tool}.",
                    tool = call.tool.replace('_', " ")
                )),
                Err(e) => self.error(trf!(
                    "AI assistant: {tool} failed: {e}",
                    tool = call.tool,
                    e
                )),
            }
            let _ = call.reply.send(result);
        }
    }

    pub(crate) fn run_tool(
        &mut self,
        ctx: &egui::Context,
        tool: &str,
        args: &Value,
    ) -> Result<Output, String> {
        let changes = !matches!(
            tool,
            "get_model"
                | "validate_model"
                | "list_templates"
                | "simulate_model"
                | "reachability_tree"
                | "find_repeats"
                | "object_code"
                | "change_library"
                | "render_model"
                | "export_pictures"
        );
        if changes && self.mode != Mode::Edit {
            self.set_mode(Mode::Edit);
        }
        match tool {
            "get_model" => self.tool_get(args),
            "edit_model" => self.tool_edit(args),
            "apply_model" => self.tool_apply(args),
            "validate_model" => Ok(Output::Json(self.tool_validate())),
            "undo_model" => {
                let redo = args.get("redo").and_then(Value::as_bool).unwrap_or(false);
                let steps = args
                    .get("steps")
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .min(200);
                self.commit_history();
                let done = (0..steps).take_while(|_| self.step_history(redo)).count();
                Ok(Output::Json(json!({
                    "steps": done,
                    "revision": revision(&self.document()),
                })))
            }
            "list_templates" => Ok(Output::Json(self.tool_templates())),
            "insert_template" => self.tool_insert(args),
            "make_template" => self.tool_make_template(args),
            "change_library" => self.tool_library(args),
            "simulate_model" => self.tool_simulate(args),
            "reachability_tree" => self.tool_tree(args),
            "find_repeats" => self.tool_find_repeats(args),
            "make_repeats" => self.tool_make_repeats(args),
            "object_code" => self.tool_code(args),
            "run_script" => self.tool_script(ctx, args),
            "render_model" => self.tool_render(ctx, args),
            "export_pictures" => self.tool_export(ctx, args),
            "open_model" => {
                let path = PathBuf::from(required(args, "path")?);
                self.refuse_unsaved(args)?;
                let warnings = self.open_file(path)?;
                Ok(Output::Json(json!({
                    "opened": self.file().map(|p| p.display().to_string()),
                    "warnings": warnings,
                    "revision": revision(&self.document()),
                })))
            }
            "save_model" => {
                let path = match text(args, "path") {
                    Some(p) => PathBuf::from(p),
                    None => self
                        .file()
                        .map(std::path::Path::to_path_buf)
                        .ok_or("the net has no file yet: give `path`")?,
                };
                self.save_file(path.clone())?;
                let mut result = json!({ "saved": path.display().to_string() });
                if let Some(warning) = loose_warning(&self.document()) {
                    result["warning"] = json!(warning);
                }
                Ok(Output::Json(result))
            }
            "new_model" => {
                self.refuse_unsaved(args)?;
                let kind = match text(args, "kind").unwrap_or("net") {
                    "net" => crate::new_ui::Kind::Net,
                    "objects" => crate::new_ui::Kind::Objects,
                    other => return Err(format!("unknown kind `{other}`: net or objects")),
                };
                let name = text(args, "name").unwrap_or("Untitled");
                self.load_new(crate::new_ui::document(name, kind));
                Ok(Output::Json(
                    json!({ "revision": revision(&self.document()) }),
                ))
            }
            other => Err(format!("unknown tool `{other}`")),
        }
    }

    /// Where the MCP server listens, or why it is off.
    fn mcp_state(&self) -> Result<String, String> {
        self.mcp
            .as_ref()
            .map_or_else(|| Err(tr("off").to_owned()), |s| s.state.clone())
    }

    /// The MCP menu of the menu bar: whether the server runs, how to connect a client.
    pub(crate) fn mcp_menu(&mut self, ui: &mut egui::Ui) {
        match self.mcp_state() {
            Ok(address) => ui
                .label(trf!("Serving at {address}", address))
                .on_hover_text(tr(
                    "While this program is open, a connected assistant can work on the net \
                     shown here; nothing else needs to be open.",
                )),
            Err(e) => ui.colored_label(
                ui.visuals().error_fg_color,
                trf!("Off: {e}", e = crate::i18n::problem(&e)),
            ),
        };
        ui.separator();
        if ui
            .button(tr("Connect an AI assistant…"))
            .on_hover_text(tr("Let Claude or another MCP client read and edit the net"))
            .clicked()
        {
            self.mcp_help = true;
        }
        if ui
            .button(tr("Copy the Claude Code command"))
            .on_hover_text(claude_code_command())
            .clicked()
        {
            ui.ctx().copy_text(claude_code_command());
            self.info(tr(
                "Copied the command that adds this program to Claude Code.",
            ));
        }
        if ui
            .button(tr("Copy the Claude Desktop config"))
            .on_hover_text(tr(
                "For claude_desktop_config.json (Settings → Developer → Edit Config)",
            ))
            .clicked()
        {
            ui.ctx().copy_text(claude_desktop_config());
            self.info(tr("Copied the entry for claude_desktop_config.json."));
        }
    }

    /// The window telling how to connect an AI assistant.
    pub(crate) fn mcp_window(&mut self, ctx: &egui::Context) {
        if !self.mcp_help {
            return;
        }
        let state = self.mcp_state();
        let desktop = claude_desktop_config();
        let code = claude_code_command();
        let mut open = self.mcp_help;
        egui::Window::new(tr("Connect an AI assistant"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .show(ctx, |ui| {
                match &state {
                    Ok(address) => ui.label(trf!("MCP is on at {address} for as long as this program is open; this window only tells how to set up a client, and need not stay open.", address)),
                    Err(e) => {
                        ui.colored_label(ui.visuals().error_fg_color, trf!("MCP is off: {e}", e = crate::i18n::problem(&e)))
                    }
                };
                ui.label(
                    tr("Set up the client once, as below. From then on it connects by itself when \
                     you work with it, and if this program is closed it opens it. The assistant \
                     works on the net open here: it can read and edit it, make templates, \
                     simulate, save and export pictures; every change shows at once and can be \
                     undone."),
                );
                ui.add_space(8.0);
                ui.strong("Claude Desktop");
                ui.label(tr("Add to claude_desktop_config.json (Settings → Developer → Edit Config):"));
                copyable(ui, &desktop);
                ui.add_space(8.0);
                ui.strong("Claude Code");
                copyable(ui, &code);
                ui.add_space(8.0);
                ui.label(
                    tr("How it works: the client starts this program with --mcp-stdio, a bridge with \
                     no window that passes messages on to the open window. The path above is \
                     this copy of the program: if you move it or use another build, copy the \
                     setup again. Another port: set PETRI_ILLUSTRATOR_MCP_PORT."),
                );
            });
        self.mcp_help = open;
    }

    fn refuse_unsaved(&self, args: &Value) -> Result<(), String> {
        let discard = args
            .get("discard_unsaved")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if self.unsaved() && !discard {
            return Err("the net has unsaved changes: save_model first, or pass \
                        discard_unsaved: true (ask the user)"
                .to_owned());
        }
        Ok(())
    }

    pub(crate) fn check_revision(&self, args: &Value) -> Result<(), String> {
        if let Some(expected) = text(args, "expected_revision") {
            let now = revision(&self.document());
            if expected != now {
                return Err(format!(
                    "the net changed since revision {expected} (now {now}): read it again with \
                     get_model"
                ));
            }
        }
        Ok(())
    }

    /// Puts `document` in place as one undo step.
    pub(crate) fn replace_document(&mut self, document: Net) {
        self.commit_history();
        self.selection.clear();
        self.set_document(document);
        self.commit_history();
    }

    fn tool_get(&self, args: &Value) -> Result<Output, String> {
        let document = self.document();
        if text(args, "format") == Some("native") {
            let native: Value =
                serde_json::from_str(&petri_io::to_json(&document).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            return Ok(Output::Json(json!({
                "revision": revision(&document),
                "model": native,
            })));
        }
        let mut v = match text(args, "template") {
            Some(name) => describe_template(
                document
                    .template(name)
                    .ok_or_else(|| format!("the net has no template `{name}`"))?,
                &document,
            ),
            None => describe(&document),
        };
        v["revision"] = json!(revision(&document));
        v["view"] = json!(document.view.name());
        let views: Vec<&str> = (document.views_made().iter()).map(|v| v.name()).collect();
        v["views"] = json!(views);
        v["file"] = json!(self.file().map(|p| p.display().to_string()));
        v["unsaved"] = json!(self.unsaved());
        v["templates"] = json!(
            document
                .templates
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
        );
        v["library"] = json!(
            self.library
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
        );
        v["arc_kinds"] = json!(self.registry.ids().collect::<Vec<_>>());
        Ok(Output::Json(v))
    }

    fn tool_edit(&mut self, args: &Value) -> Result<Output, String> {
        self.check_revision(args)?;
        let operations = args
            .get("operations")
            .and_then(Value::as_array)
            .ok_or("`operations` (a list) is required")?;
        let mut document = self.document();
        let whole = document.clone();
        let scope = text(args, "template");
        let mut template = match scope {
            Some(name) => Some(
                document
                    .template(name)
                    .cloned()
                    .ok_or_else(|| format!("the net has no template `{name}`"))?,
            ),
            None => None,
        };
        let mut net = template
            .as_ref()
            .map_or_else(|| document.clone(), |t| t.net.clone());
        let mut batch = Batch::new(&net, template.is_some());
        for (k, op) in operations.iter().enumerate() {
            apply(
                &mut net,
                &mut batch,
                op,
                &self.registry,
                template.as_mut(),
                &whole,
            )
            .map_err(|e| {
                format!(
                    "operation {k} ({}) failed: {e}. Nothing was changed.",
                    text(op, "op").unwrap_or("?")
                )
            })?;
        }
        unfinished_objects(&net, &batch, &self.registry)?;
        match (&mut template, scope) {
            (Some(template), Some(name)) => {
                template.net = net;
                crate::templates::tidy_template(template);
                if let Some(slot) = document.templates.iter_mut().find(|t| t.name == name) {
                    *slot = template.clone();
                }
            }
            _ => document = net,
        }
        refuse_objects(&document)?;
        crate::templates::derive_all(&mut document);
        let moved = if scope.is_some() {
            crate::views::make_room(&mut document, &whole)
        } else {
            Vec::new()
        };
        let moved: Vec<String> = moved.iter().map(|o| format!("o{}", o.0)).collect();
        document.validate(&self.registry).map_err(|e| {
            format!("the result would not be a valid net: {e}. Nothing was changed.")
        })?;
        self.replace_document(document);
        let created: Map<String, Value> = batch
            .keys
            .iter()
            .map(|(k, item)| (k.clone(), json!(item.id())))
            .collect();
        let mut result = json!({
            "revision": revision(&self.document()),
            "operations": operations.len(),
            "created": created,
        });
        if !moved.is_empty() {
            result["moved"] = json!(moved);
            result["moved_note"] =
                json!("The instances grew with their template; these objects moved to make room.");
        }
        Ok(Output::Json(result))
    }

    fn tool_apply(&mut self, args: &Value) -> Result<Output, String> {
        self.check_revision(args)?;
        let model = args.get("model").ok_or("`model` is required")?;
        let text = match model {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let mut net = petri_io::from_json(&text).map_err(|e| e.to_string())?;
        crate::templates::adopt_linked_copies(&mut net);
        crate::templates::derive_all(&mut net);
        net.validate(&self.registry)
            .map_err(|e| format!("not a valid net: {e}"))?;
        refuse_objects(&net)?;
        let shown = net.view;
        crate::views::settle_views(&mut net);
        if net.has_view(shown) {
            crate::views::show(&mut net, shown);
        }
        self.replace_document(net);
        Ok(Output::Json(
            json!({ "revision": revision(&self.document()) }),
        ))
    }

    fn tool_validate(&self) -> Value {
        let net = self.document();
        let error = net.validate(&self.registry).err().map(|e| e.to_string());
        let mut warnings = Vec::new();
        let stood_for = diagram::stood_for(&net);
        for node in diagram::nodes(&net) {
            let used = net.arcs.iter().any(|a| match node {
                Node::Place(p) => net.resolve(a.place) == net.resolve(p),
                Node::Transition(t) => a.transition == t,
            }) || matches!(node, Node::Place(p) if stood_for.contains(&p));
            if !used {
                warnings.push(format!(
                    "{} ({}) has no arcs",
                    node_id(node),
                    qualified(&net, node)
                ));
            }
        }
        for (i, _) in net.transitions.iter().enumerate() {
            let t = diagram::transition_id(i);
            let fed = net.arcs.iter().any(|a| {
                a.transition == t && a.direction == Direction::Input && a.kind != "inhibitor"
            });
            let feeds = net.arcs.iter().any(|a| a.transition == t);
            if feeds && !fed {
                warnings.push(format!(
                    "t{i} ({}) takes no tokens: it can fire again and again at once unless its \
                     delay holds it",
                    transition_name(&net, i)
                ));
            }
        }
        warnings.extend(loose_warning(&net));
        for (a, b) in crate::views::overlaps(&net) {
            let name = |o: ObjectId| &net.objects[o.0 as usize].name;
            warnings.push(format!(
                "the frames of o{} ({}) and o{} ({}) lie over each other in the view of the \
                 objects: move one",
                a.0,
                name(a),
                b.0,
                name(b)
            ));
        }
        json!({
            "valid": error.is_none(),
            "error": error,
            "warnings": warnings,
            "revision": revision(&net),
        })
    }

    fn tool_templates(&self) -> Value {
        let document = self.document();
        let describe = |t: &Template, where_: &str| {
            json!({
                "name": t.name,
                "in": where_,
                "places": t.net.places.len(),
                "transitions": t.net.transitions.len(),
                "inputs": t.inputs.iter().filter_map(|&r| t.net.places.iter().find(|p| p.role == Some(r)).map(|p| p.name.clone())).collect::<Vec<_>>(),
                "parameters": t.parameters.iter().map(|p| json!({
                    "name": p.name,
                    "default": crate::templates::template_value(t, p),
                })).collect::<Vec<_>>(),
                "instances": crate::templates::instances(&document, &t.name).into_iter().map(|o| document.objects[o.0 as usize].name.clone()).collect::<Vec<_>>(),
            })
        };
        let mut list: Vec<Value> = document
            .templates
            .iter()
            .map(|t| describe(t, "net"))
            .collect();
        list.extend(
            self.library
                .iter()
                .filter(|t| document.template(&t.name).is_none())
                .map(|t| describe(t, "library")),
        );
        json!({ "templates": list })
    }

    fn tool_insert(&mut self, args: &Value) -> Result<Output, String> {
        self.check_revision(args)?;
        let name = required(args, "template")?;
        let mut document = self.document();
        if !document.has_view(View::Objects) {
            return Err(PLAIN_NET.to_owned());
        }
        if document.template(name).is_none() {
            let stored = self
                .library
                .iter()
                .find(|t| t.name == name)
                .cloned()
                .ok_or_else(|| format!("no template `{name}` in the net or the library"))?;
            // The templates it is made of come along, where the net lacks them.
            for inner in crate::templates::inner_templates(&self.library, name) {
                if document.template(&inner).is_none()
                    && let Some(t) = self.library.iter().find(|t| t.name == inner)
                {
                    document.templates.push(t.clone());
                }
            }
            document.templates.push(stored);
        }
        let index = document
            .templates
            .iter()
            .position(|t| t.name == name)
            .ok_or("the template is missing")?;
        if let Some(into) = text(args, "into") {
            return self.insert_into(document, index, into, args);
        }
        let object = crate::templates::place_instance(&mut document, index, at(args)?)
            .ok_or("the instance could not be placed")?;
        let o = object.0 as usize;
        if let Some(new_name) = text(args, "name") {
            new_name.clone_into(&mut document.objects[o].name);
        }
        if let Some(n) = count(args)? {
            document.objects[o].count = n;
        }
        if let Some(degrees) = args.get("rotation").and_then(Value::as_f64) {
            #[allow(clippy::cast_possible_truncation)]
            crate::templates::rotate(&mut document, object, degrees as f32);
        }
        if let Some(values) = args.get("values") {
            let mut batch = Batch::new(&document, false);
            let op = json!({ "op": "update", "item": format!("o{o}"), "values": values });
            let whole = document.clone();
            apply(&mut document, &mut batch, &op, &self.registry, None, &whole)?;
            crate::templates::derive_all(&mut document);
        }
        document
            .validate(&self.registry)
            .map_err(|e| e.to_string())?;
        self.replace_document(document);
        let document = self.document();
        let members: Vec<Value> = diagram::members(&document, object)
            .into_iter()
            .map(|n| json!({ "id": node_id(n), "name": qualified(&document, n) }))
            .collect();
        let inputs: Vec<String> = diagram::members(&document, object)
            .into_iter()
            .filter_map(|n| match n {
                Node::Place(p) if unconnected_input(&document, p.0 as usize) => Some(node_id(n)),
                _ => None,
            })
            .collect();
        Ok(Output::Json(json!({
            "object": format!("o{o}"),
            "name": document.objects[o].name,
            "members": members,
            "unconnected_inputs": inputs,
            "inputs_note": "connect each input to a place outside the object with edit_model link {reference: <input>, place: <place>}",
            "revision": revision(&document),
        })))
    }

    /// Places an instance of template `index` in the net of template `into`.
    fn insert_into(
        &mut self,
        mut document: Net,
        index: usize,
        into: &str,
        args: &Value,
    ) -> Result<Output, String> {
        let name = document.templates[index].name.clone();
        let outer = document
            .templates
            .iter()
            .position(|t| t.name == into)
            .ok_or_else(|| format!("the net has no template `{into}`"))?;
        if crate::templates::depends_on(&document, &name, into) {
            return Err(format!(
                "{name} cannot go into {into}: a template would lie inside itself"
            ));
        }
        let before = document.clone();
        let mut net = std::mem::take(&mut document.templates[outer].net);
        net.templates = document.templates.clone();
        let placed = crate::templates::place_instance(&mut net, index, at(args)?);
        net.templates.clear();
        let object = placed.ok_or("the instance could not be placed")?;
        if let Some(new_name) = text(args, "name") {
            new_name.clone_into(&mut net.objects[object.0 as usize].name);
        }
        if let Some(n) = count(args)? {
            net.objects[object.0 as usize].count = n;
        }
        let object_name = net.objects[object.0 as usize].name.clone();
        let template = &mut document.templates[outer];
        template.net = net;
        crate::templates::tidy_template(template);
        crate::templates::derive_all(&mut document);
        crate::views::make_room(&mut document, &before);
        document
            .validate(&self.registry)
            .map_err(|e| e.to_string())?;
        self.replace_document(document);
        Ok(Output::Json(json!({
            "template": into,
            "object": object_name,
            "note": "Instances of the template now hold it too. See it with get_model template.",
        })))
    }

    fn tool_make_template(&mut self, args: &Value) -> Result<Output, String> {
        self.check_revision(args)?;
        let mut document = self.document();
        let batch = Batch::new(&document, false);
        let o = batch.object(&document, required(args, "object")?)?;
        if document.objects[o].template.is_some() {
            return Err(format!("o{o} is an instance already"));
        }
        let nodes = crate::diagram::object_nodes(&document, ObjectId(index(o)));
        let problems = crate::diagram::unfinished(&document, &self.registry, &nodes);
        if !problems.is_empty() {
            return Err(format!(
                "o{o} is not a finished Petri object: {}. Every transition needs an input arc \
                 that consumes tokens and an output arc; every place needs an arc",
                problems.join("; ")
            ));
        }
        let (index, carried) = crate::templates::from_object(&mut document, ObjectId(index(o)))
            .ok_or("the object could not become a template")?;
        if let Some(name) = text(args, "name") {
            crate::templates::rename_template(&mut document, index, name);
        }
        crate::templates::derive_all(&mut document);
        let template = document.templates[index].clone();
        self.replace_document(document);
        if args
            .get("library")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            self.keep_in_library(&template.name);
        }
        Ok(Output::Json(json!({
            "template": template.name,
            "dropped_arcs": carried.dropped_arcs,
            "revision": revision(&self.document()),
        })))
    }

    fn tool_library(&mut self, args: &Value) -> Result<Output, String> {
        let (keep, remove) = (text(args, "keep"), text(args, "remove"));
        if keep.is_none() && remove.is_none() {
            return Err("`keep` or `remove` (the name of a template) is required".to_owned());
        }
        if let Some(name) = remove
            && !self.library.iter().any(|t| t.name == name)
        {
            return Err(format!("the library has no template `{name}`"));
        }
        if let Some(name) = keep {
            let document = self.document();
            let template = (document.template(name))
                .ok_or_else(|| format!("the net has no template `{name}`"))?;
            if let Some(problem) = crate::templates_ui::unfinished(&self.registry, template) {
                return Err(format!("`{name}` is not finished: {problem}"));
            }
            self.keep_in_library(name);
        }
        if let Some(name) = remove {
            self.library.retain(|t| t.name != name);
        }
        let names: Vec<&str> = self.library.iter().map(|t| t.name.as_str()).collect();
        Ok(Output::Json(json!({ "library": names })))
    }

    fn tool_simulate(&mut self, args: &Value) -> Result<Output, String> {
        const STEPS: u64 = 50_000_000;
        let time = number(args, "time")?.ok_or("`time` is required")?;
        if time <= 0.0 || !time.is_finite() {
            return Err("`time` must be above 0".to_owned());
        }
        let warmup = number(args, "warmup")?.unwrap_or(0.0).max(0.0);
        let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(1);
        let runs = args
            .get("runs")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 100);
        let net = self.document();
        net.validate(&self.registry)
            .map_err(|e| format!("the net cannot run: {e}"))?;
        let until = crate::mcp_analysis::until(args, &net)?;
        let mut came_true = Vec::new();
        let mut place_means: Vec<Vec<f64>> = vec![Vec::new(); net.places.len()];
        let mut place_max = vec![0_u64; net.places.len()];
        let mut busy: Vec<Vec<f64>> = vec![Vec::new(); net.transitions.len()];
        let mut ends: Vec<Vec<f64>> = vec![Vec::new(); net.transitions.len()];
        let mut interrupted: Vec<Vec<f64>> = vec![Vec::new(); net.transitions.len()];
        let mut last = None;
        let mut stats_last = petri_sim::Statistics::default();
        for run in 0..runs {
            let mut sim = petri_sim::Simulation::new(&net, &self.registry, seed + run)
                .map_err(|e| e.to_string())?;
            sim.set_warmup(warmup);
            let reached = match &until {
                None => sim.run_until_bounded(time, &self.registry, STEPS),
                Some(condition) => {
                    // One true from the start counts at once.
                    let mut was_false = true;
                    sim.run_until_true(condition, &mut was_false, time, &self.registry, STEPS)
                        .map(|sought| {
                            if sought == petri_sim::Sought::Found {
                                came_true.push(sim.time());
                            }
                            sought != petri_sim::Sought::More
                        })
                }
            }
            .map_err(|e| e.to_string())?;
            if !reached {
                return Err(format!(
                    "stopped at time {:.3} after 50 million steps: the net may fire endlessly \
                     at one moment (a transition with no delay that needs no tokens)",
                    sim.time()
                ));
            }
            let stats = sim.statistics();
            for (i, s) in stats.places.iter().enumerate() {
                place_means[i].push(s.mean);
                place_max[i] = place_max[i].max(s.max);
            }
            for (i, s) in stats.transitions.iter().enumerate() {
                busy[i].push(s.busy);
                #[allow(clippy::cast_precision_loss)]
                ends[i].push(s.ends as f64);
                #[allow(clippy::cast_precision_loss)]
                interrupted[i].push(s.interrupts as f64);
            }
            last = Some(sim.marking().as_slice().to_vec());
            stats_last = stats;
        }
        let last = last.unwrap_or_default();
        let summary = |values: &[f64]| -> Value {
            #[allow(clippy::cast_precision_loss)]
            let n = values.len() as f64;
            let mean = values.iter().sum::<f64>() / n;
            if values.len() > 1 {
                let sd =
                    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
                json!({ "mean": round(mean), "sd": round(sd) })
            } else {
                json!(round(mean))
            }
        };
        let one_copy = |total: f64, count: u32, range: petri_sim::Range| {
            json!({
                "mean": round(total / f64::from(count)),
                "least": round(range.least),
                "most": round(range.most),
            })
        };
        let places: Vec<Value> = net
            .places
            .iter()
            .enumerate()
            .filter(|(_, p)| p.reference.is_none())
            .map(|(i, _)| {
                let mut row = json!({
                    "id": format!("p{i}"),
                    "name": place_name(&net, i),
                    "mean_tokens": summary(&place_means[i]),
                    "max_tokens": place_max[i],
                    "tokens_at_end": last.get(i),
                });
                let s = stats_last.places[i];
                if let Some(c) = s.copies {
                    row["copies"] = json!(c.count);
                    row["one_copy"] = json!({
                        "mean_tokens": one_copy(s.mean, c.count, c.mean),
                        "max_tokens": c.max,
                    });
                }
                row
            })
            .collect();
        let transitions: Vec<Value> = (0..net.transitions.len())
            .map(|i| {
                let mut row = json!({
                    "id": format!("t{i}"),
                    "name": transition_name(&net, i),
                    "busy": summary(&busy[i]),
                    "firings": summary(&ends[i]),
                });
                if interrupted[i].iter().any(|&n| n > 0.0) {
                    row["interrupted"] = summary(&interrupted[i]);
                }
                let s = stats_last.transitions[i];
                if let Some(c) = s.copies {
                    row["copies"] = json!(c.count);
                    #[allow(clippy::cast_precision_loss)]
                    let ends = s.ends as f64;
                    row["one_copy"] = json!({
                        "busy": one_copy(s.busy, c.count, c.busy),
                        "firings": one_copy(ends, c.count, c.ends),
                    });
                }
                row
            })
            .collect();
        let mut result = json!({
            "time": time,
            "measured_from": warmup,
            "runs": runs,
            "seeds": format!("{seed}..{}", seed + runs - 1),
            "places": places,
            "transitions": transitions,
            "notes": "mean_tokens is time-weighted; busy is the mean number of firings in progress (for one channel, the share of time firing); firings counts firings that ended in the measured time",
        });
        if until.is_some() {
            result["until"] = json!({ "came_true_in_runs": came_true.len() });
            if !came_true.is_empty() {
                result["until"]["at"] = summary(&came_true);
            }
        }
        Ok(Output::Json(result))
    }

    fn tool_render(&mut self, ctx: &egui::Context, args: &Value) -> Result<Output, String> {
        let document = self.document();
        let view = text(args, "view").unwrap_or(if document.objects.is_empty() {
            "net"
        } else {
            "model"
        });
        let has = |view| document.has_view(view);
        let (item, only) = match view {
            "template" => {
                let name = required(args, "template")?;
                document
                    .template(name)
                    .ok_or_else(|| format!("the net has no template `{name}`"))?;
                ("templates", Some(name.to_owned()))
            }
            "net" if !has(View::Net) => return Err(missing_view("net")),
            "net" => ("net", None),
            "folded" if !has(View::Folded) => return Err(missing_view("folded")),
            "folded" if !document.objects.is_empty() => ("folded", None),
            "links" if document.objects.is_empty() => {
                return Err("the net has no Petri objects: no links to draw".to_owned());
            }
            "links" => ("links", None),
            _ if !has(View::Objects) => return Err(missing_view("objects")),
            _ => ("model", None),
        };
        let mut settings = picture_settings(args, &[item]);
        settings.png = true;
        let scale = args
            .get("scale")
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
            .clamp(0.25, 2.0);
        let pictures = self.draw_pictures(ctx, &document, &settings, only.as_deref());
        let picture = pictures
            .first()
            .ok_or("the net is empty: nothing to draw")?;
        #[allow(clippy::cast_possible_truncation)]
        let png = picture.png(Some(Color32::WHITE), scale as f32)?;
        Ok(Output::Image {
            png,
            note: format!(
                "{view} of {} ({} × {} units, at {scale}×), revision {}",
                document.name,
                picture.size.x.round(),
                picture.size.y.round(),
                revision(&document)
            ),
        })
    }

    fn tool_export(&mut self, ctx: &egui::Context, args: &Value) -> Result<Output, String> {
        let folder = PathBuf::from(required(args, "folder")?);
        if !folder.is_absolute() {
            return Err("`folder` must be an absolute path".to_owned());
        }
        let document = self.document();
        let made = |item: &str| match item {
            "net" => document.has_view(View::Net),
            "model" => document.has_view(View::Objects),
            "folded" => document.has_view(View::Folded),
            _ => true,
        };
        let items: Vec<String> = match args.get("items") {
            Some(_) => names(args, "items")?,
            None => (["net", "model", "templates"].into_iter())
                .filter(|item| made(item))
                .map(str::to_owned)
                .collect(),
        };
        if let Some(item) = items.iter().find(|item| !made(item)) {
            return Err(missing_view(if item == "model" { "objects" } else { item }));
        }
        let items: Vec<&str> = items.iter().map(String::as_str).collect();
        let settings = picture_settings(args, &items);
        let pictures = self.draw_pictures(ctx, &document, &settings, None);
        if pictures.is_empty() {
            return Err("nothing to export: the net is empty or has no such items".to_owned());
        }
        let targets = crate::export::layout(&folder, pictures, settings.extension());
        crate::export::write(&targets, &settings, |_, _| {})?;
        let files: Vec<String> = targets
            .iter()
            .map(|(p, _)| p.display().to_string())
            .collect();
        Ok(Output::Json(json!({ "files": files })))
    }
}

/// `--export <model> <folder>`: the pictures of a saved net (the net, and the Petri-object
/// model when it has objects) drawn as SVG files into `folder`, without a window. Returns the
/// files written.
pub(crate) fn export_files(model: &str, folder: &str) -> Result<Vec<String>, String> {
    let folder = std::path::absolute(folder).map_err(|e| format!("{folder}: {e}"))?;
    let mut app = App::default();
    let warnings = app.open_file(PathBuf::from(model))?;
    for warning in warnings {
        eprintln!("{model}: {warning}");
    }
    let ctx = egui::Context::default();
    let mut result = None;
    // The views the document has.
    let items: Vec<&str> = (app.document().views_made().into_iter())
        .map(|v| match v {
            View::Net => "net",
            View::Objects => "model",
            View::Folded => "folded",
        })
        .collect();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let args = json!({ "folder": folder, "format": "svg", "items": items });
        result = Some(app.run_tool(ui.ctx(), "export_pictures", &args));
    });
    output.textures_delta.clear();
    match result.ok_or("nothing was drawn")?? {
        Output::Json(v) => Ok(v["files"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()),
        Output::Image { .. } => Err("unexpected picture".to_owned()),
    }
}

/// What is in no Petri object, in a document that is a Petri-object model.
fn loose_warning(net: &Net) -> Option<String> {
    let nodes = crate::save_ui::loose(net);
    let names: Vec<String> = (nodes.iter())
        .map(|&n| format!("{} ({})", node_id(n), n.name(net)))
        .collect();
    (!names.is_empty()).then(|| {
        format!(
            "in no Petri object: {}. In a Petri-object model every place and transition belongs \
             to one",
            names.join(", ")
        )
    })
}

/// Why objects and templates are refused in a document that is only a Petri net.
const PLAIN_NET: &str = "this document is a plain Petri net: it can have no Petri objects, \
    references or templates until the objects view is added (edit_model add_view objects; ask the \
    user first)";

fn refuse_objects(document: &Net) -> Result<(), String> {
    if crate::views::objects_unasked(document) {
        return Err(format!("{PLAIN_NET}. Nothing was changed."));
    }
    Ok(())
}

fn missing_view(name: &str) -> String {
    format!(
        "the document has no {name} view: the user chooses its views; edit_model add_view {name} \
         adds it (ask the user first)"
    )
}

/// Text to copy, with a button that copies it.
/// This program's path, as a client starts it.
fn executable() -> String {
    std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "petri-illustrator".to_owned())
}

/// The command that adds this program to Claude Code.
fn claude_code_command() -> String {
    format!(
        "claude mcp add petri-illustrator -- \"{}\" --mcp-stdio",
        executable()
    )
}

/// The entry for Claude Desktop's `claude_desktop_config.json`.
fn claude_desktop_config() -> String {
    serde_json::to_string_pretty(&json!({
        "mcpServers": { "petri-illustrator": { "command": executable(), "args": ["--mcp-stdio"] } }
    }))
    .unwrap_or_default()
}

fn copyable(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        let mut shown = text.to_owned();
        ui.add(
            egui::TextEdit::multiline(&mut shown)
                .code_editor()
                .desired_rows(1)
                .desired_width(420.0),
        );
        if ui.button(tr("Copy")).clicked() {
            ui.ctx().copy_text(text.to_owned());
        }
    });
}

/// Whether place `i` is an input of a template instance that is not connected yet (a place of
/// the instance's own until linked to a place outside).
fn unconnected_input(net: &Net, i: usize) -> bool {
    let place = &net.places[i];
    place.reference.is_none()
        && place.object.is_some_and(|o| {
            crate::templates::template_of(net, o)
                .is_some_and(|t| place.role.is_some_and(|r| t.inputs.contains(&r)))
        })
}

fn qualified(net: &Net, node: Node) -> String {
    match node {
        Node::Place(p) => net.qualified_place_name(p),
        Node::Transition(t) => net.qualified_transition_name(t),
    }
}

fn round(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn in_frame<R>(f: impl FnOnce(&egui::Context) -> R) -> R {
        let ctx = egui::Context::default();
        let mut f = Some(f);
        let mut out = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(f) = f.take() {
                out = Some(f(ui.ctx()));
            }
        });
        output.textures_delta.clear();
        out.unwrap()
    }

    pub(crate) fn call(app: &mut App, tool: &str, args: Value) -> Result<Value, String> {
        in_frame(|ctx| app.run_tool(ctx, tool, &args)).map(|o| match o {
            Output::Json(v) => v,
            Output::Image { note, .. } => json!({ "image": note }),
        })
    }

    fn rev(app: &App) -> String {
        revision(&app.document())
    }

    /// A generator and a queue in objects of their own, built by tools.
    fn built() -> App {
        let mut app = App::default();
        let r = rev(&app);
        call(&mut app, "edit_model", json!({
            "expected_revision": r,
            "operations": [
                { "op": "rename_model", "name": "Shop" },
                { "op": "add_place", "key": "$ready", "name": "Ready", "tokens": 1, "x": 0, "y": 0 },
                { "op": "add_transition", "key": "$emit", "name": "Emit", "x": 100, "y": 0, "delay": { "law": "exponential", "mean": 2.0 } },
                { "op": "add_arc", "from": "$ready", "to": "$emit" },
                { "op": "add_arc", "from": "$emit", "to": "$ready" },
                { "op": "add_object", "key": "$gen", "name": "Generator", "members": ["$ready", "$emit"] },
                { "op": "add_place", "key": "$queue", "name": "Queue", "x": 400, "y": 0 },
                { "op": "add_transition", "key": "$serve", "name": "Serve", "x": 500, "y": 0, "delay": 1.5 },
                { "op": "add_place", "key": "$done", "name": "Done", "x": 600, "y": 0 },
                { "op": "add_arc", "from": "$queue", "to": "$serve" },
                { "op": "add_arc", "from": "$serve", "to": "$done" },
                { "op": "add_object", "key": "$q", "name": "Server", "members": ["$queue", "$serve", "$done"] },
                { "op": "add_reference", "key": "$out", "place": "$queue", "object": "$gen", "x": 200, "y": 0 },
                { "op": "add_arc", "from": "$emit", "to": "$out" },
            ],
        }))
        .unwrap();
        app
    }

    #[test]
    fn a_link_can_be_taken_apart() {
        let mut app = built();
        let model = app.document();
        let r = (0..model.places.len())
            .find(|&i| model.places[i].reference.is_some())
            .unwrap();
        let p = diagram::place_id(r);
        let queue = model.resolve(p);

        // In the window: Delete with the line selected.
        app.net.places[r].layouts.set(View::Net, Some([0.0, 0.0]));
        app.net.places[queue.0 as usize]
            .layouts
            .set(View::Net, Some([0.0, 0.0]));
        app.selection = vec![crate::diagram::Selection::Link(p)];
        app.delete_selection();
        assert_eq!(app.net.places.len(), model.places.len());
        let place = &app.net.places[r];
        assert_eq!((place.reference, place.name.as_str()), (None, "Queue"));
        // It does not hide its former place in the view of the net.
        assert_eq!(place.layouts.get(View::Net), Some([0.0, 100.0]));
        app.net.validate(&app.registry).unwrap();

        // By an assistant, and a second one whose line goes to the first: they stay together.
        let mut app = built();
        let second = diagram::add_reference(&mut app.net, queue, None);
        assert_eq!(app.net.draw_link(second, p), Some(second));
        let args = json!({ "operations": [{ "op": "unlink", "reference": format!("p{r}") }] });
        call(&mut app, "edit_model", args.clone()).unwrap();
        let net = app.document();
        assert_eq!(net.places[r].reference, None);
        assert_eq!(net.places[second.0 as usize].reference, Some(p));
        assert_eq!(net.link_end(second), Some(p));
        assert!(
            call(&mut app, "edit_model", args)
                .unwrap_err()
                .contains("not a reference")
        );

        // An input of an instance is left unconnected; the instance stays as its template.
        let mut app = built();
        call(&mut app, "make_template", json!({ "object": "o0" })).unwrap();
        app.selection = vec![crate::diagram::Selection::Link(p)];
        app.delete_selection();
        let mut net = app.document();
        assert!(unconnected_input(&net, r));
        crate::templates::derive_all(&mut net);
        assert!(unconnected_input(&net, r));
        assert_eq!(net.places.len(), model.places.len());
    }

    /// Four ports as one: each with its delay and its output.
    #[test]
    fn copies_may_have_values_and_places_of_their_own() {
        let (net, port, out) = crate::copies_ui::tests::ports();
        let mut app = App::default();
        app.net = net;
        let edit =
            |app: &mut App, op: Value| call(app, "edit_model", json!({ "operations": [op] }));
        let (port, out) = (format!("o{}", port.0), format!("p{}", out.0));
        let slow = json!({ "op": "set_model_parameter", "name": "slow", "value": 9 });
        edit(&mut app, slow).unwrap();
        let law = json!({ "law": "exponential", "mean": 4 });
        let copies = json!([{ "t": 1 }, { "t": "slow" }, { "t": 3 }, { "t": law }]);
        edit(
            &mut app,
            json!({ "op": "update", "item": port, "copies": copies }),
        )
        .unwrap();
        let places = json!(["p1", "p2", "p3", "p0"]);
        edit(
            &mut app,
            json!({ "op": "link", "reference": out, "places": places }),
        )
        .unwrap();
        let bad = json!({ "op": "update", "item": port, "copies": [{ "speed": 2 }] });
        assert!(edit(&mut app, bad).unwrap_err().contains("no parameter"));
        let many =
            json!({ "op": "link", "reference": out, "places": ["p0", "p0", "p0", "p0", "p0"] });
        assert!(edit(&mut app, many).unwrap_err().contains("count of 4"));

        let model = call(&mut app, "get_model", json!({})).unwrap();
        let place = &model["places"][out[1..].parse::<usize>().unwrap()];
        assert_eq!(place["copies_to"], places);
        // Each output is used by some copy.
        let warnings = app.tool_validate()["warnings"].to_string();
        assert!(!warnings.contains("has no arcs"), "{warnings}");
        assert_eq!(diagram::shared_places(&app.document()).len(), 4);
        let object = &model["objects"][0];
        assert_eq!(object["copies"][1]["t"]["delay"]["value"], 9.0, "{object}");
        assert_eq!(object["copies_bind"][1]["t"], "slow");
        assert_eq!(object["copies"].as_array().unwrap().len(), 4);

        // The place in the port, one for all of them: set in the template.
        let common = json!({ "op": "update", "item": "p0", "shared": true });
        let args = json!({ "template": "Port", "operations": [common] });
        call(&mut app, "edit_model", args).unwrap();
        let model = call(&mut app, "get_model", json!({})).unwrap();
        let shared: Vec<_> = (model["places"].as_array().unwrap().iter())
            .filter(|p| p["shared"] == true)
            .collect();
        assert_eq!(shared.len(), 1, "{model}");
        assert_eq!(shared[0]["object"], "o0");

        let place = json!({ "op": "link", "reference": out, "places": [] });
        edit(&mut app, place).unwrap();
        edit(
            &mut app,
            json!({ "op": "update", "item": port, "copies": [] }),
        )
        .unwrap();
        assert!(!app.document().copies_differ(ObjectId(0)));
    }

    /// 200 generators as one object: drawn so, kept by a copy and a file, and run all.
    #[test]
    fn an_object_may_stand_for_many_equal_ones() {
        let mut app = built();
        let update = |app: &mut App, count: Value| {
            let args = json!({ "operations": [{ "op": "update", "item": "o0", "count": count }] });
            call(app, "edit_model", args)
        };
        assert!(update(&mut app, json!(0)).unwrap_err().contains("from 1"));
        update(&mut app, json!(200)).unwrap();
        let model = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(model["objects"][0]["count"], 200);
        assert_eq!(model["objects"][1]["count"], 1);

        let run = call(&mut app, "simulate_model", json!({ "time": 100 })).unwrap();
        let emit = &run["transitions"][0];
        assert_eq!(
            (&emit["copies"], &emit["busy"]),
            (&json!(200), &json!(200.0))
        );
        // Each emits every 2 on average: 50 times in 100, 10 000 in all.
        let all = emit["firings"].as_f64().unwrap();
        assert!((all / 10_000.0 - 1.0).abs() < 0.05, "{all}");
        let one = &emit["one_copy"]["firings"];
        assert!(one["least"].as_f64() < one["mean"].as_f64());
        let queue = (run["places"].as_array().unwrap().iter())
            .find(|p| p["name"] == "Server.Queue")
            .unwrap();
        assert!(queue["copies"].is_null(), "one queue for all: {queue}");

        let mut net = app.document();
        let copy = diagram::duplicate_object(&mut net, ObjectId(0), Vec2::ZERO).unwrap();
        assert_eq!(net.objects[copy.0 as usize].count, 200);
        assert_eq!(net.objects[0].label(), "Generator ×200");

        // As an object inside a template's: its instances have as many.
        let hall = diagram::group(&mut net, &[ObjectId(0)], &[]);
        let (_, carried) = crate::templates::from_object(&mut net, hall).unwrap();
        assert_eq!(carried.dropped_arcs, 0);
        crate::templates::place_instance(&mut net, 0, egui::Pos2::new(0.0, 900.0)).unwrap();
        crate::templates::derive_all(&mut net);
        let many = net.objects.iter().filter(|o| o.count == 200).count();
        assert_eq!(
            many, 3,
            "the one, its duplicate and the one in the new instance"
        );
    }

    #[test]
    fn a_reference_can_be_called_otherwise_than_its_place() {
        let mut app = built();
        let model = call(&mut app, "get_model", json!({})).unwrap();
        let out = model["places"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["reference_to"].is_string())
            .unwrap()
            .clone();
        // Without a name of its own it is called as its place.
        assert_eq!(out["name"], "Queue");
        let id = out["id"].as_str().unwrap().to_owned();
        let r = rev(&app);
        call(
            &mut app,
            "edit_model",
            json!({
                "expected_revision": r,
                "operations": [
                    { "op": "update", "item": id, "name": "Income" },
                    { "op": "update", "item": "Queue", "name": "Position 1" },
                ],
            }),
        )
        .unwrap();
        let net = app.document();
        let i = id.trim_start_matches('p').parse::<usize>().unwrap();
        let reference = diagram::place_id(i);
        assert_eq!(net.place_name(reference), "Income");
        assert_eq!(net.place_name(net.resolve(reference)), "Position 1");
        // Statistics name the shared place once, by the place it stands for.
        assert_eq!(net.qualified_place_name(reference), "Server.Position 1");
    }

    #[test]
    fn a_template_input_keeps_the_name_of_its_reference() {
        let mut app = built();
        let r = rev(&app);
        let model = call(&mut app, "get_model", json!({})).unwrap();
        let out = model["places"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["reference_to"].is_string())
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let generator = model["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["name"] == "Generator")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        call(
            &mut app,
            "edit_model",
            json!({
                "expected_revision": r,
                "operations": [{ "op": "update", "item": out, "name": "Out" }],
            }),
        )
        .unwrap();
        call(
            &mut app,
            "make_template",
            json!({ "object": generator, "name": "Source" }),
        )
        .unwrap();
        let template = call(&mut app, "get_model", json!({ "template": "Source" })).unwrap();
        let names: Vec<&str> = template["places"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p["name"].as_str())
            .collect();
        assert!(names.contains(&"Out"), "{names:?}");
        // The instance still calls it Out, and it still stands for Queue.
        let net = app.document();
        let i = out.trim_start_matches('p').parse::<usize>().unwrap();
        assert_eq!(net.place_name(diagram::place_id(i)), "Out");
        assert_eq!(net.place_name(net.resolve(diagram::place_id(i))), "Queue");
    }

    #[test]
    fn a_batch_builds_objects_linked_by_a_reference() {
        let app = built();
        let net = app.document();
        assert_eq!(net.name, "Shop");
        assert_eq!(net.places.len(), 4);
        assert_eq!(net.objects.len(), 2);
        let out = net
            .places
            .iter()
            .position(|p| p.reference.is_some())
            .unwrap();
        assert_eq!(net.place_name(diagram::place_id(out)), "Queue");
        assert!(net.validate(&app.registry).is_ok());
    }

    #[test]
    fn model_parameters_and_probabilities_are_set_bound_and_followed() {
        let mut app = built();
        let r = rev(&app);
        call(&mut app, "edit_model", json!({
            "expected_revision": r,
            "operations": [
                { "op": "set_model_parameter", "name": "mu", "value": 4.0 },
                { "op": "set_model_parameter", "name": "N", "value": 3 },
                { "op": "update", "item": "t1", "probability": 0.4, "bind": { "delay": "mu", "channels": "N" } },
                { "op": "update", "item": "p0", "bind": { "tokens": "N" } },
            ],
        }))
        .unwrap();
        let net = app.document();
        assert_eq!(
            net.transitions[1].delay,
            petri_core::Delay::Constant { value: 4.0 }
        );
        assert_eq!(net.transitions[1].channels, Some(3));
        assert!((net.transitions[1].probability - 0.4).abs() < 1e-12);
        assert_eq!(net.places[0].initial_tokens, 3);

        // A new value reaches every bound field; a rename keeps the bindings.
        let r = rev(&app);
        call(&mut app, "edit_model", json!({
            "expected_revision": r,
            "operations": [{ "op": "set_model_parameter", "name": "N", "value": 5, "rename": "machines" }],
        }))
        .unwrap();
        let model = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(model["parameters"][1]["name"], "machines");
        assert_eq!(model["places"][0]["tokens"], 5);
        assert_eq!(model["places"][0]["bind"]["tokens"], "machines");
        assert_eq!(model["transitions"][1]["channels"], 5);
        assert_eq!(model["transitions"][1]["bind"]["delay"], "mu");

        // Refused: an unknown parameter, a value that does not fit, a probability above 1.
        for op in [
            json!({ "op": "update", "item": "t0", "bind": { "priority": "nope" } }),
            json!({ "op": "set_model_parameter", "name": "machines", "value": 2.5 }),
            json!({ "op": "update", "item": "t0", "probability": 1.5 }),
        ] {
            let r = rev(&app);
            let err = call(
                &mut app,
                "edit_model",
                json!({ "expected_revision": r, "operations": [op] }),
            )
            .unwrap_err();
            assert!(err.contains("Nothing was changed"), "{err}");
        }

        // Removing a parameter frees its fields, which keep the value.
        let r = rev(&app);
        call(
            &mut app,
            "edit_model",
            json!({
                "expected_revision": r,
                "operations": [{ "op": "remove_model_parameter", "name": "machines" }],
            }),
        )
        .unwrap();
        let net = app.document();
        assert!(net.places[0].tokens_symbol.is_none());
        assert_eq!(net.places[0].initial_tokens, 5);
    }

    #[test]
    fn objects_nest_and_not_inside_themselves() {
        let mut app = built();
        let r = rev(&app);
        call(
            &mut app,
            "edit_model",
            json!({
                "expected_revision": r,
                "operations": [
                    { "op": "add_object", "name": "Bank", "key": "$bank" },
                    { "op": "update", "item": "o0", "parent": "$bank" },
                    // An object is finished in the batch that makes it.
                    { "op": "add_object", "key": "$hall", "name": "Hall", "parent": "$bank" },
                    { "op": "add_place", "key": "$in", "name": "In", "object": "$hall", "x": 0, "y": 500 },
                    { "op": "add_transition", "key": "$go", "name": "Go", "object": "$hall", "x": 100, "y": 500 },
                    { "op": "add_place", "key": "$out", "name": "Out", "object": "$hall", "x": 200, "y": 500 },
                    { "op": "add_arc", "from": "$in", "to": "$go" },
                    { "op": "add_arc", "from": "$go", "to": "$out" },
                ],
            }),
        )
        .unwrap();
        let net = app.document();
        let bank = ObjectId(index(net.objects.len() - 2));
        assert_eq!(net.objects[0].parent, Some(bank));
        assert_eq!(net.objects[net.objects.len() - 1].parent, Some(bank));
        let model = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(model["objects"][0]["parent"], json!(format!("o{}", bank.0)));
        let r = rev(&app);
        let err = call(
            &mut app,
            "edit_model",
            json!({
                "expected_revision": r,
                "operations": [{ "op": "update", "item": format!("o{}", bank.0), "parent": "o0" }],
            }),
        )
        .unwrap_err();
        assert!(err.contains("cannot lie inside"), "{err}");
    }

    #[test]
    fn arrange_lays_out_the_net_along_the_flow() {
        let mut app = built();
        let r = rev(&app);
        // Heap the server's nodes on one point, then arrange.
        call(
            &mut app,
            "edit_model",
            json!({
                "expected_revision": r,
                "operations": [
                    { "op": "move", "items": ["p2"], "dx": -600, "dy": 300 },
                    { "op": "arrange" },
                ],
            }),
        )
        .unwrap();
        let net = app.document();
        let x = |i: usize| net.places[i].position[0];
        // Queue, Serve, Done left to right; the generator before the server.
        assert!(x(1) < net.transitions[1].position[0]);
        assert!(net.transitions[1].position[0] < x(2));
        assert!(net.transitions[0].position[0] < x(1));
        for p in &net.places {
            assert_eq!(p.position[0] % 20.0, 0.0);
            assert_eq!(p.position[1] % 20.0, 0.0);
        }
        // An arc is not a node.
        let r = rev(&app);
        let err = call(
            &mut app,
            "edit_model",
            json!({
                "expected_revision": r,
                "operations": [{ "op": "arrange", "items": ["a0"] }],
            }),
        )
        .unwrap_err();
        assert!(err.contains("an arc"), "{err}");
    }

    #[test]
    fn get_model_gives_ids_and_the_revision() {
        let mut app = built();
        let model = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(model["revision"], json!(rev(&app)));
        assert_eq!(model["places"][0]["id"], "p0");
        assert_eq!(model["objects"][1]["name"], "Server");
        assert_eq!(model["transitions"][0]["delay"]["law"], "exponential");
        let native = call(&mut app, "get_model", json!({ "format": "native" })).unwrap();
        assert_eq!(native["model"]["format"], "petri-illustrator");
    }

    #[test]
    fn a_stale_or_failing_batch_changes_nothing() {
        let mut app = built();
        let before = app.document();
        let stale = call(
            &mut app,
            "edit_model",
            json!({
                "expected_revision": "0000000000000000",
                "operations": [{ "op": "rename_model", "name": "X" }],
            }),
        );
        assert!(stale.unwrap_err().contains("changed since"));
        let failing = call(
            &mut app,
            "edit_model",
            json!({
                "operations": [
                    { "op": "rename_model", "name": "X" },
                    { "op": "add_arc", "from": "Ready", "to": "Queue" },
                ],
            }),
        );
        let e = failing.unwrap_err();
        assert!(e.contains("operation 1 (add_arc)"), "{e}");
        assert!(
            e.contains("several") || e.contains("place and a transition"),
            "{e}"
        );
        assert_eq!(app.document(), before);
    }

    #[test]
    fn arcs_across_objects_are_refused_with_the_way_to_do_it() {
        let mut app = built();
        let e = call(
            &mut app,
            "edit_model",
            json!({
                "operations": [{ "op": "add_arc", "from": "Ready", "to": "Serve" }],
            }),
        )
        .unwrap_err();
        assert!(e.contains("add_reference"), "{e}");
    }

    #[test]
    fn removals_keep_later_ids_meaning_what_was_read() {
        let mut app = built();
        // p0 Ready, p1 Queue (with its reference), t1 Serve, p2 Done.
        let model = call(&mut app, "get_model", json!({})).unwrap();
        let done = model["places"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "Done")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        call(
            &mut app,
            "edit_model",
            json!({
                "operations": [
                    { "op": "remove", "items": ["p0"] },
                    { "op": "update", "item": done, "tokens": 3 },
                ],
            }),
        )
        .unwrap();
        let net = app.document();
        let done = net.places.iter().find(|p| p.name == "Done").unwrap();
        assert_eq!(done.initial_tokens, 3);
        assert!(net.places.iter().all(|p| p.name != "Ready"));
    }

    #[test]
    fn an_edit_is_one_undo_step() {
        let mut app = built();
        let before = app.document();
        call(
            &mut app,
            "edit_model",
            json!({
                "operations": [
                    { "op": "update", "item": "Ready", "tokens": 5 },
                    { "op": "move", "items": ["Server"], "dx": 100, "dy": 0 },
                ],
            }),
        )
        .unwrap();
        assert_ne!(app.document(), before);
        let undone = call(&mut app, "undo_model", json!({})).unwrap();
        assert_eq!(undone["steps"], 1);
        assert_eq!(app.document(), before);
    }

    #[test]
    fn add_object_refuses_an_unfinished_object_and_changes_nothing() {
        let mut app = built();
        let before = app.document();
        let half = json!([
            { "op": "add_place", "key": "$a", "name": "A", "x": 0, "y": 300 },
            { "op": "add_transition", "key": "$t", "name": "T", "x": 100, "y": 300 },
            { "op": "add_arc", "from": "$a", "to": "$t", "kind": "information" },
            { "op": "add_object", "name": "Half", "members": ["$a", "$t"] },
        ]);
        let err = call(&mut app, "edit_model", json!({ "operations": half })).unwrap_err();
        assert!(
            err.contains("Half (made by add_object) is not a finished"),
            "{err}"
        );
        assert!(err.contains("T takes no tokens"), "{err}");
        assert!(err.contains("T puts no tokens out"), "{err}");
        assert_eq!(app.document(), before);
        let err = call(
            &mut app,
            "edit_model",
            json!({ "operations": [{ "op": "add_object", "name": "Empty" }] }),
        )
        .unwrap_err();
        assert!(err.contains("no places or transitions"), "{err}");
        // An object made and removed in one batch is not checked.
        call(
            &mut app,
            "edit_model",
            json!({ "operations": [
                { "op": "add_object", "key": "$o", "name": "Gone" },
                { "op": "remove", "items": ["$o"] },
            ] }),
        )
        .unwrap();
        assert_eq!(app.document().objects, before.objects);
    }

    #[test]
    fn an_unfinished_object_makes_no_template() {
        let mut app = built();
        // Finished when made, then unfinished by a later batch.
        let made = call(
            &mut app,
            "edit_model",
            json!({
                "operations": [
                    { "op": "add_place", "key": "$a", "name": "A", "x": 0, "y": 300 },
                    { "op": "add_transition", "key": "$t", "name": "T", "x": 100, "y": 300 },
                    { "op": "add_place", "key": "$b", "name": "B", "x": 200, "y": 300 },
                    { "op": "add_arc", "key": "$in", "from": "$a", "to": "$t" },
                    { "op": "add_arc", "key": "$out", "from": "$t", "to": "$b" },
                    { "op": "add_object", "name": "Half", "members": ["$a", "$t", "$b"] },
                ],
            }),
        )
        .unwrap();
        let (a, t, arcs) = (
            made["created"]["$a"].clone(),
            made["created"]["$t"].clone(),
            [
                made["created"]["$in"].clone(),
                made["created"]["$out"].clone(),
            ],
        );
        call(
            &mut app,
            "edit_model",
            json!({
                "operations": [
                    { "op": "remove", "items": arcs },
                    { "op": "add_arc", "from": a, "to": t, "kind": "information" },
                ],
            }),
        )
        .unwrap();
        let refused = call(&mut app, "make_template", json!({ "object": "Half" })).unwrap_err();
        assert!(refused.contains("T takes no tokens"), "{refused}");
        assert!(refused.contains("T puts no tokens out"), "{refused}");
        assert!(app.document().template("Half").is_none());
    }

    #[test]
    fn a_template_of_instances_is_made_and_placed() {
        let mut app = built();
        call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
        call(
            &mut app,
            "insert_template",
            json!({ "template": "Server", "x": 500, "y": 300 }),
        )
        .unwrap();
        call(
            &mut app,
            "edit_model",
            json!({
                "operations": [
                    { "op": "add_object", "key": "$hall", "name": "Hall" },
                    { "op": "update", "item": "o1", "parent": "$hall" },
                    { "op": "update", "item": "o2", "parent": "$hall" },
                ],
            }),
        )
        .unwrap();
        let made = call(
            &mut app,
            "make_template",
            json!({ "object": "Hall", "library": true }),
        )
        .unwrap();
        assert_eq!(made["template"], "Hall");
        call(
            &mut app,
            "insert_template",
            json!({ "template": "Hall", "x": 0, "y": 800 }),
        )
        .unwrap();
        let net = app.document();
        net.validate(&petri_core::ArcKindRegistry::with_builtins())
            .unwrap();
        let count = |t: &str| {
            net.objects
                .iter()
                .filter(|o| o.template.as_deref() == Some(t))
                .count()
        };
        assert_eq!(count("Hall"), 2);
        assert_eq!(count("Server"), 4);
        // The library keeps the hall with what it is made of.
        assert!(app.library.iter().any(|t| t.name == "Server"));
        assert!(app.library.iter().any(|t| t.name == "Hall"));
        let model = call(&mut app, "get_model", json!({})).unwrap();
        let parents = model["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["template"] == "Server" && !o["parent"].is_null())
            .count();
        assert_eq!(parents, 4);
    }

    #[test]
    fn a_composite_template_is_built_and_parameterized_over_mcp() {
        let mut app = built();
        call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
        call(
            &mut app,
            "edit_model",
            json!({
                "operations": [
                    { "op": "add_object", "key": "$hall", "name": "Hall" },
                    { "op": "update", "item": "o1", "parent": "$hall" },
                ],
            }),
        )
        .unwrap();
        call(&mut app, "make_template", json!({ "object": "Hall" })).unwrap();
        // A second server goes into the hall's template, and every hall gets it.
        call(
            &mut app,
            "insert_template",
            json!({ "template": "Server", "into": "Hall", "x": 0, "y": 300 }),
        )
        .unwrap();
        let err = call(
            &mut app,
            "insert_template",
            json!({ "template": "Hall", "into": "Server", "x": 0, "y": 0 }),
        )
        .unwrap_err();
        assert!(err.contains("inside itself"), "{err}");
        // An object of the template's own, with a place in it.
        call(
            &mut app,
            "edit_model",
            json!({
                "template": "Hall",
                "operations": [
                    { "op": "add_object", "key": "$desk", "name": "Desk" },
                    { "op": "add_place", "key": "$forms", "name": "Forms", "object": "$desk", "x": 0, "y": 600 },
                    { "op": "add_transition", "key": "$fill", "name": "Fill", "object": "$desk", "x": 100, "y": 600 },
                    { "op": "add_place", "key": "$filled", "name": "Filled", "object": "$desk", "x": 200, "y": 600 },
                    { "op": "add_arc", "from": "$forms", "to": "$fill" },
                    { "op": "add_arc", "from": "$fill", "to": "$filled" },
                ],
            }),
        )
        .unwrap();
        let model = call(&mut app, "get_model", json!({ "template": "Hall" })).unwrap();
        let serves: Vec<String> = model["transitions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["name"] == "Serve")
            .map(|t| t["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(serves.len(), 2);
        // The nodes of a server inside the template come from the server's template.
        let err = call(
            &mut app,
            "edit_model",
            json!({
                "template": "Hall",
                "operations": [{ "op": "update", "item": serves[0], "name": "Other" }],
            }),
        )
        .unwrap_err();
        assert!(err.contains("edit the template instead"), "{err}");
        call(&mut app, "edit_model", json!({
            "template": "Hall",
            "operations": [{ "op": "set_parameter", "item": serves[0], "field": "delay", "on": true, "name": "service" }],
        }))
        .unwrap();
        let hall = app.document().template("Hall").unwrap().clone();
        assert_eq!(hall.parameters.len(), 1);
        assert_eq!(hall.parameters[0].objects.len(), 2);
        let model = call(&mut app, "get_model", json!({ "template": "Hall" })).unwrap();
        let mut items: Vec<String> =
            serde_json::from_value(model["parameters"][0]["items"].clone()).unwrap();
        items.sort();
        let mut expected = serves.clone();
        expected.sort();
        assert_eq!(items, expected);
        assert!(hall.net.objects.iter().any(|o| o.name == "Desk"));
        call(&mut app, "edit_model", json!({
            "operations": [{ "op": "update", "item": "Hall", "values": { "service": { "law": "constant", "value": 8.0 } } }],
        }))
        .unwrap();
        let net = app.document();
        let serves: Vec<_> = net
            .transitions
            .iter()
            .filter(|t| t.name == "Serve")
            .collect();
        assert_eq!(serves.len(), 2);
        assert!(
            serves
                .iter()
                .all(|t| t.delay == petri_core::Delay::Constant { value: 8.0 })
        );
    }

    #[test]
    fn templates_are_made_placed_and_parameterized() {
        let mut app = built();
        let made = call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
        assert_eq!(made["template"], "Server");
        call(&mut app, "edit_model", json!({
            "template": "Server",
            "operations": [{ "op": "set_parameter", "item": "Serve", "field": "delay", "on": true, "name": "service" }],
        }))
        .unwrap();
        let placed = call(
            &mut app,
            "insert_template",
            json!({
                "template": "Server", "x": 500, "y": 300,
                "values": { "service": { "law": "constant", "value": 7.0 } },
            }),
        )
        .unwrap();
        let net = app.document();
        let o = placed["object"].as_str().unwrap()[1..]
            .parse::<usize>()
            .unwrap();
        let serve = diagram::members(&net, ObjectId(index(o)))
            .into_iter()
            .find_map(|n| match n {
                Node::Transition(t) => Some(t),
                Node::Place(_) => None,
            })
            .unwrap();
        assert_eq!(
            net.transitions[serve.0 as usize].delay,
            Delay::Constant { value: 7.0 }
        );
        // Editing the instance's nodes is refused, with the way to do it.
        let e = call(
            &mut app,
            "edit_model",
            json!({
                "operations": [{ "op": "update", "item": format!("t{}", serve.0), "priority": 3 }],
            }),
        )
        .unwrap_err();
        assert!(e.contains("edit the template"), "{e}");
        let list = call(&mut app, "list_templates", json!({})).unwrap();
        assert_eq!(list["templates"][0]["parameters"][0]["name"], "service");
    }

    /// Without a frame, as eframe runs a minimized window: a waiting call asks for one, and an
    /// unsaved net is not closed without the question.
    #[test]
    fn a_minimized_window_answers_and_asks_before_closing() {
        use egui::ViewportCommand as Command;
        let commands = |app: &mut App, minimized: bool, close: bool| {
            let mut input = egui::RawInput::default();
            let info = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            info.minimized = Some(minimized);
            info.occluded = Some(false);
            if close {
                info.events.push(egui::ViewportEvent::Close);
            }
            let output = egui::Context::default().run_logic(&input, |ctx| app.before_frame(ctx));
            (output
                .viewport_commands
                .get(&egui::ViewportId::ROOT)
                .cloned())
            .unwrap_or_default()
        };
        let mut app = App::default();
        assert!(commands(&mut app, true, false).is_empty());
        assert!(commands(&mut app, true, true).is_empty(), "nothing to save");

        let (reply, _result) = std::sync::mpsc::channel();
        app.calls.push_back(crate::mcp::Call {
            tool: "get_model".to_owned(),
            arguments: json!({}),
            reply,
        });
        assert!(commands(&mut app, false, false).is_empty(), "a frame comes");
        assert_eq!(
            commands(&mut app, true, false),
            [Command::RequestPaintWhileHidden]
        );
        app.calls.clear();

        diagram::add_place(&mut app.net, egui::Pos2::ZERO);
        assert_eq!(
            commands(&mut app, true, true),
            [
                Command::CancelClose,
                Command::Minimized(false),
                Command::Focus
            ]
        );
        assert_eq!(commands(&mut app, false, true), [Command::CancelClose]);
    }

    #[test]
    fn arcs_are_coloured() {
        let mut app = App::default();
        let edit = |app: &mut App, ops: Value| {
            let args = json!({ "expected_revision": rev(app), "operations": ops });
            call(app, "edit_model", args)
        };
        edit(
            &mut app,
            json!([
                { "op": "add_place", "key": "p", "x": 0, "y": 0 },
                { "op": "add_transition", "key": "t", "x": 100, "y": 0 },
                { "op": "add_arc", "from": "p", "to": "t", "color": "#10A0ff" },
                { "op": "add_arc", "key": "$back", "from": "t", "to": "p" },
                { "op": "update", "item": "$back", "color": "#888", "order": 2 },
            ]),
        )
        .unwrap();
        let net = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(net["arcs"][0]["color"], "#10a0ff");
        assert_eq!(net["arcs"][1]["color"], "#888888");
        assert_eq!(net["arcs"][1]["order"], 2);
        assert_eq!(net["arcs"][0].get("order"), None);
        edit(
            &mut app,
            json!([{ "op": "update", "item": "a0", "color": null }]),
        )
        .unwrap();
        let net = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(net["arcs"][0].get("color"), None);
        for (item, color, why) in [("a0", "red", "#rrggbb"), ("p0", "#888", "not for p0")] {
            let ops = json!([{ "op": "update", "item": item, "color": color }]);
            assert!(edit(&mut app, ops).unwrap_err().contains(why));
        }
    }

    #[test]
    fn a_crossing_gets_a_style_of_its_own() {
        let mut app = App::default();
        let edit = |app: &mut App, ops: Value| {
            let args = json!({ "expected_revision": rev(app), "operations": ops });
            call(app, "edit_model", args)
        };
        let node =
            |op: &str, key: &str, x: i32, y: i32| json!({ "op": op, "key": key, "x": x, "y": y });
        let ops = json!([
            node("add_place", "p", 0, 0),
            node("add_place", "q", 0, 200),
            node("add_transition", "t", 300, 200),
            node("add_transition", "u", 300, 0),
            { "op": "add_arc", "key": "a", "from": "p", "to": "t" },
            { "op": "add_arc", "key": "b", "from": "q", "to": "u" },
            { "op": "add_arc", "from": "t", "to": "q" },
            { "op": "crossing", "lines": ["a", "b"], "style": "crosses", "size": 12 },
        ]);
        edit(&mut app, ops).unwrap();
        let net = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(net["crossings"][0]["style"], "crosses");
        assert_eq!(net["crossings"][0]["size"], 12.0);
        assert_eq!(net["crossings"][0]["at"][1], 100.0);
        for (lines, style, why) in [
            (json!(["a1", "a0"]), "star", "hollow dots"),
            (json!(["a0", "a2"]), "plain", "do not cross"),
            (json!(["a0", "t0"]), "plain", "no line"),
        ] {
            let ops = json!([{ "op": "crossing", "lines": lines, "style": style }]);
            let error = edit(&mut app, ops).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
        let ops = json!([{ "op": "crossing", "lines": ["a1", "a0"], "at": [150, 90], "style": null, "size": null }]);
        edit(&mut app, ops).unwrap();
        let net = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(net.get("crossings"), None);
    }

    /// The scheme of links is drawn in every view; without objects the error says why.
    #[test]
    fn how_things_are_drawn_is_set_view_by_view() {
        let mut app = built();
        let edit = |app: &mut App, ops: Value| {
            let args = json!({ "expected_revision": rev(app), "operations": ops });
            call(app, "edit_model", args)
        };
        edit(
            &mut app,
            json!([
                { "op": "update", "item": "t1", "orientation": "horizontal", "label": "east" },
                { "op": "update", "item": "a2", "bends": [[440, 60], [470, 60]] },
                { "op": "update", "item": "p3", "line": { "bends": [[300, 80]], "color": "#10a0ff" } },
                { "op": "add_view", "view": "net" },
            ]),
        )
        .unwrap();
        // The view of the net starts alike, then goes its own way.
        let net = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(net["transitions"][1]["orientation"], "horizontal");
        assert_eq!(
            net["arcs"][2]["bends"],
            json!([[440.0, 60.0], [470.0, 60.0]])
        );
        edit(
            &mut app,
            json!([
                { "op": "update", "item": "t1", "orientation": "vertical", "label": "south" },
                { "op": "update", "item": "a2", "bends": [] },
            ]),
        )
        .unwrap();
        assert!(
            edit(
                &mut app,
                json!([{ "op": "update", "item": "p3", "line": { "bends": [] } }])
            )
            .unwrap_err()
            .contains("no links")
        );
        edit(&mut app, json!([{ "op": "show_view", "view": "objects" }])).unwrap();
        let net = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(net["transitions"][1]["orientation"], "horizontal");
        assert_eq!(net["transitions"][1]["label"], "east");
        assert_eq!(
            net["arcs"][2]["bends"],
            json!([[440.0, 60.0], [470.0, 60.0]])
        );
        assert_eq!(net["places"][3]["line"]["bends"], json!([[300.0, 80.0]]));
        assert_eq!(net["places"][3]["line"]["color"], "#10a0ff");

        // The transition moves alone: the bends stay where they were put.
        edit(
            &mut app,
            json!([{ "op": "move", "items": ["t1"], "dx": 20, "dy": 40 }]),
        )
        .unwrap();
        let net = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(
            net["arcs"][2]["bends"],
            json!([[440.0, 60.0], [470.0, 60.0]])
        );

        for (op, why) in [
            (
                json!({ "op": "update", "item": "p0", "orientation": "vertical" }),
                "not for p0",
            ),
            (
                json!({ "op": "update", "item": "t0", "label": "up" }),
                "north-east",
            ),
            (
                json!({ "op": "update", "item": "p0", "line": {} }),
                "not for p0",
            ),
            (
                json!({ "op": "update", "item": "o0", "size": [200, 100] }),
                "folded view",
            ),
            (
                json!({ "op": "update", "item": "a2", "bends": [[1]] }),
                "list of points",
            ),
            (
                json!({ "op": "update", "item": "p3", "line": { "from": { "side": "top", "along": 0 } } }),
                "at a place",
            ),
        ] {
            let e = edit(&mut app, json!([op])).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
    }

    #[test]
    fn boxes_and_the_ends_of_their_lines_are_set_in_the_folded_view() {
        let mut app = built();
        let edit = |app: &mut App, ops: Value| {
            let args = json!({ "expected_revision": rev(app), "operations": ops });
            call(app, "edit_model", args)
        };
        let shown = |app: &mut App| call(app, "get_model", json!({})).unwrap();
        edit(&mut app, json!([{ "op": "add_view", "view": "folded" }])).unwrap();
        let before = shown(&mut app)["objects"][0]["box"].clone();
        let from = json!({ "side": "bottom", "along": 20.0 });
        edit(
            &mut app,
            json!([
                { "op": "update", "item": "o0", "size": [300, 160] },
                { "op": "update", "item": "p3", "line": { "from": from, "bends": [[200, 300]] } },
            ]),
        )
        .unwrap();
        let net = shown(&mut app);
        let after = &net["objects"][0]["box"];
        assert_eq!(after["left"], before["left"]);
        assert_eq!(after["top"], before["top"]);
        assert_eq!(
            (&after["width"], &after["height"]),
            (&json!(300.0), &json!(160.0))
        );
        assert_eq!(
            net["places"][3]["line"],
            json!({ "from": from, "bends": [[200.0, 300.0]] })
        );
        // Fields left out stay.
        edit(
            &mut app,
            json!([
                { "op": "update", "item": "p3", "line": { "bends": [] } },
                { "op": "update", "item": "o0", "size": null },
            ]),
        )
        .unwrap();
        let net = shown(&mut app);
        assert!(net["places"][3]["line"]["from"].is_object());
        assert_eq!(net["objects"][0]["box"], before);
        let hidden = json!([{ "op": "update", "item": "a0", "bends": [[1, 1]] }]);
        assert!(edit(&mut app, hidden).unwrap_err().contains("folded"));
    }

    #[test]
    fn links_are_drawn_whatever_view_is_shown() {
        let mut app = built();
        for view in View::ALL {
            crate::views::show(&mut app.net, view);
            let drawn = call(&mut app, "render_model", json!({ "view": "links" }));
            assert!(drawn.is_ok(), "{view:?}: {drawn:?}");
        }
        let empty = call(
            &mut App::default(),
            "render_model",
            json!({ "view": "links" }),
        );
        assert!(empty.unwrap_err().contains("no Petri objects"));
    }

    /// Editing a template so that its instances grow does not leave them over each other.
    #[test]
    fn instances_that_grow_make_room() {
        let mut app = built();
        call(
            &mut app,
            "make_template",
            json!({ "object": "o1", "name": "Q" }),
        )
        .unwrap();
        let frame = {
            let open = crate::views::in_view(&app.document(), View::Objects);
            crate::diagram::frames(&open)[1].rect
        };
        let below = json!({
            "template": "Q", "x": frame.center().x, "y": frame.max.y + frame.height() / 2.0 + 60.0
        });
        call(&mut app, "insert_template", below).unwrap();
        assert!(crate::views::overlaps(&app.document()).is_empty());
        let read = call(&mut app, "get_model", json!({ "template": "Q" })).unwrap();
        let t = read["transitions"][0]["id"].as_str().unwrap().to_owned();
        let grown = call(
            &mut app,
            "edit_model",
            json!({ "template": "Q", "operations": [
                { "op": "add_place", "key": "$far", "name": "Far", "x": frame.center().x, "y": frame.max.y + 200.0 },
                { "op": "add_arc", "from": t, "to": "$far" }
            ] }),
        )
        .unwrap();
        assert!(grown["moved"].is_array(), "{grown}");
        assert!(crate::views::overlaps(&app.document()).is_empty());
    }

    #[test]
    fn an_input_made_in_the_template_is_linked_in_the_instance() {
        let mut app = built();
        call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
        call(
            &mut app,
            "edit_model",
            json!({
                "template": "Server",
                "operations": [{ "op": "set_input", "place": "Done", "input": true }],
            }),
        )
        .unwrap();
        let model = call(&mut app, "get_model", json!({})).unwrap();
        let done = model["places"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "Done")
            .unwrap();
        assert_eq!(done["unconnected_input"], true);
        let done = done["id"].as_str().unwrap().to_owned();
        call(
            &mut app,
            "edit_model",
            json!({
                "operations": [{ "op": "link", "reference": done, "place": "Ready" }],
            }),
        )
        .unwrap();
        let net = app.document();
        let done = diagram::place_id(net.places.iter().position(|p| p.name == "Done").unwrap());
        // Called as in the template, and standing for Ready.
        assert_eq!(net.place_name(done), "Done");
        assert_eq!(net.place_name(net.resolve(done)), "Ready");
    }

    #[test]
    fn a_simulation_reports_places_and_transitions() {
        let mut app = built();
        let stats = call(
            &mut app,
            "simulate_model",
            json!({ "time": 200, "runs": 3 }),
        )
        .unwrap();
        let emit = stats["transitions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "Generator.Emit")
            .unwrap();
        // About 100 clients in 200 time units, one every 2.
        let firings = emit["firings"]["mean"].as_f64().unwrap();
        assert!((60.0..140.0).contains(&firings), "{firings}");
        assert!(
            stats["places"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["name"] != "Generator.Queue")
        );
    }

    #[test]
    fn validation_warns_of_nodes_without_arcs() {
        let mut app = built();
        call(
            &mut app,
            "edit_model",
            json!({
                "operations": [{ "op": "add_place", "name": "Lonely", "x": 0, "y": 200 }],
            }),
        )
        .unwrap();
        let report = call(&mut app, "validate_model", json!({})).unwrap();
        assert_eq!(report["valid"], true);
        assert!(report["warnings"].to_string().contains("Lonely"));
    }

    #[test]
    fn render_gives_a_picture_and_export_writes_files() {
        let mut app = built();
        let picture = in_frame(|ctx| app.run_tool(ctx, "render_model", &json!({}))).unwrap();
        let Output::Image { png, note } = picture else {
            panic!("not an image")
        };
        assert!(png.starts_with(b"\x89PNG"));
        assert!(note.starts_with("model of Shop"));
        // The document has only the view of the objects: the others are not drawn until added.
        for view in ["net", "folded"] {
            let refused = call(&mut app, "render_model", json!({ "view": view })).unwrap_err();
            assert!(refused.contains("add_view"), "{refused}");
        }
        let folder = std::env::temp_dir().join(format!("petri-mcp-{}", std::process::id()));
        let all = json!({ "folder": folder.display().to_string(), "items": ["net", "model"] });
        assert!(call(&mut app, "export_pictures", all).is_err());
        let add = json!({ "operations": [{ "op": "add_view", "view": "net" }] });
        call(&mut app, "edit_model", add).unwrap();
        let written = call(
            &mut app,
            "export_pictures",
            json!({
                "folder": folder.display().to_string(),
                "items": ["net", "model", "links"],
                "format": "svg",
            }),
        )
        .unwrap();
        assert_eq!(written["files"].as_array().unwrap().len(), 3);
        assert!(folder.join("petri-net.svg").exists());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_script_makes_many_calls_as_one_undo_step() {
        let mut app = built();
        let before = app.document();
        let places = before.places.len();
        let answer = call(
            &mut app,
            "run_script",
            json!({ "script": r#"
                for i in 1..=4 {
                    edit([#{ op: "add_place", name: `Spare ${i}`, x: i * 100, y: 400 }]);
                }
                let m = get_model();
                print(`places: ${m.places.len()}`);
                m.places.len()
            "# }),
        )
        .unwrap();
        assert_eq!(answer["result"], json!(places + 4));
        assert_eq!(
            answer["printed"],
            json!([format!("places: {}", places + 4)])
        );
        assert_eq!(answer["calls"], 5);
        assert_eq!(app.document().places.len(), places + 4);
        let undone = call(&mut app, "undo_model", json!({})).unwrap();
        assert_eq!(undone["steps"], 1);
        assert_eq!(app.document(), before);
    }

    #[test]
    fn a_failing_script_changes_nothing_and_says_where() {
        let mut app = built();
        let before = app.document();
        let err = call(
            &mut app,
            "run_script",
            json!({ "script": "edit([#{ op: \"add_place\", name: \"X\", x: 0, y: 500 }]);\nprint(\"one\");\nedit([#{ op: \"remove\", items: [\"p99\"] }]);" }),
        )
        .unwrap_err();
        assert!(err.contains("edit_model"), "{err}");
        assert!(err.contains("line 3"), "{err}");
        assert!(err.contains("Nothing was changed"), "{err}");
        assert!(err.contains("It printed: one"), "{err}");
        assert_eq!(err.matches("Nothing was changed").count(), 1, "{err}");
        assert_eq!(app.document(), before);
        // The step before the script is still the last one.
        let undone = call(&mut app, "undo_model", json!({})).unwrap();
        assert_eq!(undone["steps"], 1);
        assert_ne!(app.document(), before);
        // A script that does not parse changes nothing either.
        let err = call(&mut app, "run_script", json!({ "script": "let = ;" })).unwrap_err();
        assert!(err.contains("Nothing was changed"), "{err}");
    }

    #[test]
    fn a_script_may_not_touch_files_or_run_for_ever() {
        let mut app = built();
        let before = app.document();
        for tool in [
            "save_model",
            "open_model",
            "render_model",
            "undo_model",
            "run_script",
        ] {
            let err = call(
                &mut app,
                "run_script",
                json!({ "script": format!("tool(\"{tool}\", #{{}})") }),
            )
            .unwrap_err();
            assert!(
                err.contains("cannot be called from a script"),
                "{tool}: {err}"
            );
        }
        let err = call(&mut app, "run_script", json!({ "script": "loop {}" })).unwrap_err();
        assert!(err.to_lowercase().contains("operations"), "{err}");
        assert_eq!(app.document(), before);
    }

    #[test]
    fn a_script_returns_only_what_it_picks_from_a_simulation() {
        let mut app = built();
        let answer = call(
            &mut app,
            "run_script",
            json!({ "script": r#"
                let s = simulate_model(#{ time: 200.0, seed: 1 });
                s.places.filter(|p| p.name.ends_with("Queue")).map(|p| p.max_tokens)
            "# }),
        )
        .unwrap();
        // Only the queue's largest length comes back, not the whole statistics.
        let picked = answer["result"].as_array().unwrap();
        assert_eq!(picked.len(), 1, "{answer}");
        assert!(picked[0].is_number(), "{answer}");
        assert!(exists("run_script"));
    }

    #[test]
    fn the_example_of_the_script_tool_runs() {
        let mut app = App::default();
        let example = crate::mcp_script::DESCRIPTION
            .split_once("Example: ")
            .unwrap()
            .1;
        let answer = call(&mut app, "run_script", json!({ "script": example })).unwrap();
        assert!(answer["result"].is_array(), "{answer}");
        assert_eq!(app.document().transitions.len(), 3);
    }

    #[test]
    fn a_plain_net_has_no_objects_until_their_view_is_added() {
        let mut app = App::default();
        call(&mut app, "new_model", json!({ "name": "Plain" })).unwrap();
        let object = json!([
            { "op": "add_object", "key": "$o", "name": "O" },
            { "op": "add_place", "key": "$p", "name": "P", "x": 0, "y": 0, "object": "$o" },
            { "op": "add_transition", "key": "$t", "name": "T", "x": 100, "y": 0, "object": "$o" },
            { "op": "add_arc", "from": "$p", "to": "$t" },
            { "op": "add_arc", "from": "$t", "to": "$p" },
        ]);
        let refused = call(&mut app, "edit_model", json!({ "operations": object })).unwrap_err();
        assert!(refused.contains("plain Petri net"), "{refused}");
        assert!(app.document().places.is_empty());

        let view = |op: &str, view: &str| json!({ "operations": [{ "op": op, "view": view }] });
        // The boxes are of objects: their view first.
        assert!(call(&mut app, "edit_model", view("add_view", "folded")).is_err());
        assert!(call(&mut app, "edit_model", view("show_view", "objects")).is_err());
        call(&mut app, "edit_model", view("add_view", "objects")).unwrap();
        call(&mut app, "edit_model", json!({ "operations": object })).unwrap();
        let read = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(read["views"], json!(["net", "objects"]));
        assert_eq!(read["view"], json!("objects"));
        assert!(call(&mut app, "edit_model", view("remove_view", "objects")).is_err());
        call(&mut app, "edit_model", view("remove_view", "net")).unwrap();

        call(
            &mut app,
            "new_model",
            json!({ "kind": "objects", "discard_unsaved": true }),
        )
        .unwrap();
        let read = call(&mut app, "get_model", json!({})).unwrap();
        assert_eq!(read["views"], json!(["objects"]));
    }

    #[test]
    fn export_files_draws_a_saved_net_without_a_window() {
        let folder = std::env::temp_dir().join(format!("petri-export-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let model = folder.join("model.pnml");
        let mut app = App::default();
        call(&mut app, "new_model", json!({})).unwrap();
        call(
            &mut app,
            "edit_model",
            json!({ "operations": [
            { "op": "add_place", "key": "$p", "name": "P", "tokens": 1, "x": 0, "y": 0 },
            { "op": "add_transition", "key": "$t", "name": "T", "x": 120, "y": 0 },
            { "op": "add_arc", "from": "$p", "to": "$t" }
        ] }),
        )
        .unwrap();
        call(&mut app, "save_model", json!({ "path": model })).unwrap();
        let files = export_files(model.to_str().unwrap(), folder.to_str().unwrap()).unwrap();
        assert_eq!(files.len(), 1, "{files:?}");
        let svg = std::fs::read_to_string(&files[0]).unwrap();
        assert!(
            files[0].ends_with("petri-net.svg") && svg.starts_with("<svg"),
            "{files:?}"
        );
        assert!(export_files("no-such-file.pnml", folder.to_str().unwrap()).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn templates_are_added_renamed_removed_and_instances_detached() {
        let mut app = built();
        call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
        call(
            &mut app,
            "insert_template",
            json!({ "template": "Server", "name": "Second", "x": 400, "y": 300 }),
        )
        .unwrap();
        let edit =
            |app: &mut App, op: Value| call(app, "edit_model", json!({ "operations": [op] }));
        let err = edit(&mut app, json!({ "op": "add_template", "name": "Server" })).unwrap_err();
        assert!(err.contains("taken"), "{err}");
        edit(&mut app, json!({ "op": "add_template", "name": "Empty" })).unwrap();
        assert!(app.document().template("Empty").is_some());
        edit(
            &mut app,
            json!({ "op": "rename_template", "template": "Server", "name": "Desk" }),
        )
        .unwrap();
        let of_desk = |app: &App| {
            let net = app.document();
            (net.objects.iter())
                .filter(|o| o.template.as_deref() == Some("Desk"))
                .count()
        };
        assert_eq!(of_desk(&app), 2);
        edit(&mut app, json!({ "op": "detach", "object": "Second" })).unwrap();
        assert_eq!(of_desk(&app), 1);
        let err = edit(&mut app, json!({ "op": "detach", "object": "Second" })).unwrap_err();
        assert!(err.contains("not a template instance"), "{err}");
        let nodes = app.document().transitions.len();
        edit(
            &mut app,
            json!({ "op": "remove_template", "template": "Desk" }),
        )
        .unwrap();
        assert!(app.document().template("Desk").is_none());
        assert_eq!(
            (of_desk(&app), app.document().transitions.len()),
            (0, nodes)
        );
    }

    #[test]
    fn the_library_keeps_and_loses_a_template() {
        let mut app = built();
        app.library.clear();
        call(&mut app, "make_template", json!({ "object": "Server" })).unwrap();
        assert!(call(&mut app, "change_library", json!({})).is_err());
        assert!(call(&mut app, "change_library", json!({ "keep": "Nothing" })).is_err());
        let kept = call(&mut app, "change_library", json!({ "keep": "Server" })).unwrap();
        assert_eq!(kept["library"], json!(["Server"]));
        // A script that fails leaves the library as it was too.
        call(
            &mut app,
            "run_script",
            json!({ "script": r#"make_template(#{ object: "Generator", library: true }); throw "no""# }),
        )
        .unwrap_err();
        assert_eq!(app.library.len(), 1);
        let left = call(&mut app, "change_library", json!({ "remove": "Server" })).unwrap();
        assert_eq!(left["library"], json!([]));
        assert!(call(&mut app, "change_library", json!({ "remove": "Server" })).is_err());
    }

    #[test]
    fn a_number_for_a_delay_keeps_its_law() {
        use petri_core::{Delay, ParameterValue};
        let mut app = built();
        call(&mut app, "make_template", json!({ "object": "Generator" })).unwrap();
        call(&mut app, "edit_model", json!({
            "template": "Generator",
            "operations": [{ "op": "set_parameter", "item": "Emit", "field": "delay", "on": true, "name": "t" }],
        }))
        .unwrap();
        call(&mut app, "edit_model", json!({
            "operations": [{ "op": "update", "item": "Generator", "count": 2, "values": { "t": 5 }, "copies": [{}, { "t": 7 }] }],
        }))
        .unwrap();
        let net = app.document();
        let o = net.objects.iter().find(|o| o.name == "Generator").unwrap();
        let exponential = |mean| ParameterValue::Delay(Delay::Exponential { mean });
        assert_eq!(o.values["t"], exponential(5.0));
        assert_eq!(o.copies[1]["t"], exponential(7.0));
    }

    #[test]
    fn a_script_error_about_a_reserved_word_says_what_to_do() {
        let mut app = built();
        let err = call(
            &mut app,
            "run_script",
            json!({ "script": "simulate_model(#{ time: 10, until: 1 })" }),
        )
        .unwrap_err();
        assert!(err.contains("goes in quotes"), "{err}");
    }
}

//! The tools as the client lists them: names, descriptions and the schemas of arguments.

use crate::i18n::Language;
use serde_json::{Value, json};

pub(super) struct Tool {
    pub(super) name: &'static str,
    title: &'static str,
    description: &'static str,
    schema: fn() -> Value,
}

pub(super) fn element() -> Value {
    json!({ "type": "string", "description": "An id (p3, t0, a5, o1), a key given earlier in this batch ($q), or a unique name (Queue, Cashier 1.Queue)." })
}

fn link_mark_size() -> Value {
    json!({ "type": "number", "minimum": 2, "maximum": 30, "description": "The same where a link between objects is one of the lines. As `crossing_size` if left out." })
}

fn all_crossings() -> Value {
    json!({ "type": "boolean", "default": false, "description": "Draw every crossing as chosen here (or as in the window), those with a style of their own in the net too; the net keeps theirs." })
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "get_model",
            title: "Read the net",
            description: "The net open in the window: places, transitions, arcs, Petri objects, templates (in the net and in the library), with ids and the revision to edit against. `lines_cross`: how many crossings of lines the view shown has, where they are and which lines cross there (never try pairs of arcs), and `usual`, how the window draws those without a style of their own. With `template`, that template's own net, its inputs and parameters. With format `native`, the whole document in the app's JSON format (for apply_model).",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "template": { "type": "string", "description": "Name of a template of the net to read instead of the net." },
                        "format": { "type": "string", "enum": ["summary", "native"], "default": "summary" },
                        "all_crossings": { "type": "boolean", "default": false, "description": "List every crossing of lines in `lines_cross`, not the first 60 only." },
                    },
                })
            },
        },
        Tool {
            name: "edit_model",
            title: "Edit the net",
            description: "Applies a batch of operations at once, as one undo step; if any fails, nothing changes. Operations (field `op`):\n\
- add_place {key?, name?, tokens?, coloured?, numbers?, shared?, x, y, label?, color?, fill?, object?}\n\
- add_transition {key?, name?, x, y, label?, orientation?, color?, fill?, delay?, per_unit?, priority?, by_colour?, probability?, channels?, object?}\n\
- add_arc {key?, from, to, weight?, any_colour?, coloured?, number?, kind?, bends?, ends?, color?, order?}: place → transition is an input arc (kind standard or information; the special kinds inhibitor, hold, dynamic-priority, all only after asking the user, see the instructions); transition → place an output arc (kind standard, or all). Label, orientation, bends, ends, color and order as in update.\n\
- update {item, name?, tokens?, coloured?, any_colour?, by_colour?, numbers?, per_unit?, number?, shared?, x?, y?, label?, orientation?, bends?, ends?, color?, fill?, order?, line?, size?, delay?, priority?, probability?, channels? (null: no limit), weight?, kind?, folded?, parent?, count?, values?, copies?, rotation?, bind?}: shared (true or false) of a place in an object with a count: one place for all its copies (a common buffer or counter) and not one in each; for an instance, set it in the template. count: how many of an object there are (see the instructions). copies: for an instance with a count, a list with an entry per copy, {parameter name: value} of the values it has of its own ({} or no entry: those of values); a number for a delay is its mean, the law staying; a value may be the name of a model parameter, which it then follows (t1, t2...); the first copy is the object itself, so its entry goes to values; the list replaces the old one ([]: all alike). parent puts an object inside another (an object id, or null for the top level); nesting groups objects and does not change the firing rules (each object keeps its own priority). values of an instance's parameters, by parameter name (null: the template's own; a number for a delay is its mean, the law staying). rotation turns an instance's layout around its centre, in degrees clockwise (any angle; a turned instance's nodes are rounded to the 20-unit grid, transitions to the nearest orientation); to change the shape of every instance, move the nodes in its template. bind {field: model parameter name, or null to free it} binds fields to model parameters: tokens of a place; delay (its mean), priority, probability, channels of a transition; weight of an arc; count of an object. add_place, add_transition, add_arc and add_object take bind too. How it is drawn, in the view shown: label, where a node's name is (auto, north, north-east, east, south-east, south, south-west, west, north-west; the net view has its own, objects and folded share one); orientation of a transition's bar (vertical or horizontal; each view its own); ends of an arc, {from?, to?}: where its line meets the edges of its source and its target, each [dx, dy] from the middle of the node (a place has radius 18, a standing transition is 12 wide and 40 high) or null (chosen by the program), to keep arcs at one node from crossing; bends of an arc, [[x, y], ...], the points its line goes through from its source to its target, at multiples of 10 as the window sets them, so that parts of a line are level and upright and the user can go on by hand; give the first and the last the x or y of the node they are next to ([]: straight; the net view has its own); color of an arc or of the outline of a place or a transition, and fill, of what is inside a place or a transition, \"#rrggbb\" (null: the default ink, places empty; for a reference place, that of its place), the same in every view and in the pictures (all of an instance take theirs from its template); order of an arc, a whole number (0 at first): where lines cross, the arc of the higher order is drawn over the other; line of a reference place, the link's line in the objects or folded view: {bends?: points from the reference on, from?, to?: where it leaves the box of the reference and reaches the other one, {side: left, right, top or bottom, along: distance from the middle of the side, down or right} or null (chosen by the program), color?: \"#rrggbb\" or null (the usual blue), the same in every view}, fields left out staying (get_model gives the ports of every box as they are now, chosen by the program too: side, along and the ends of the lines there, and `lines_cross`, the lines that cross in the view shown; move ports, change their order along a side or bend lines until none crosses needlessly); size of an object's box in the folded view, [width, height], its top left corner staying (no smaller than its names and ports need; null: chosen by the program). In the net view these may be set for nodes and arcs of instances too; elsewhere set them in the template.\n\
- set_token_colour {name, color?, rename?}: adds a colour of tokens (color \"#rrggbb\", of its dots) or changes it; remove_token_colour {name}: takes it out with its tokens. Then coloured of a place is its tokens of each colour, {red: 3} (0: none), besides the plain ones of tokens; any_colour (true or false) of an arc makes its weight one of tokens of any colour; coloured of an arc, {red: 2, blue: 1}, is a weight of each colour besides the plain tokens of weight, which may then be 0 (add_arc takes 0 if only coloured is given); by_colour of a transition, {red: {delay?, priority?}} (null: as the transition has), is for one that takes tokens of any colour. See COLOURED TOKENS in the instructions.\n\
- Tokens with a number: numbers of a place, {first: arrival | smallest | largest, initial: [5, 12]} (null: none), gives each of its tokens a number and says which is taken first; per_unit of a transition, {factor, of?: place} (null: none), adds factor × the number of the token taken to its delay (bind field per_unit: the factor); number of an output arc to such a place says what number the tokens put have: null that of the token taken, {of: place} of the one from that input place, {law: {law: ...}} a new one. See NUMBERED TOKENS in the instructions.\n\
- set_token_times {times: [{from, to, name?, carries?}]}: how long tokens take from place `from` to place `to` (one place: until they come back), measured in every run; the list replaces the old one ([]: none). A token starts to count as it comes into `from`; a transition passes the earliest start of the tokens it takes on to those it puts. carries {place: true or false} is for places on the way: whether their tokens carry the start on; a place that holds tokens at the start is taken for a resource (a free machine), which does not (get_model token_times shows them).\n\
- set_model_parameter {name, value?, rename?}: adds a model parameter or changes its value or name (bindings follow a rename); remove_model_parameter {name}: its fields keep the value.\n\
- move {items, dx, dy}: nodes or whole objects.\n\
- Copies in the net view: there an object with a count is drawn copy by copy (with over 300 nodes in all, only the first two copies and the last), and get_model gives `drawn` of each of its nodes and arcs, a list of the copies with ids of their own: t2#3 is the third copy of t2, a5#1 the first of a5, o0#2 the whole second copy of o0. In the net view these ids go into update (only name, x, y, label, orientation, bends, ends, color, fill, order: how that copy is drawn), move, arrange and crossing; the id without a number is all the copies (x, y and bends need one). A copy is called by its node's name and number until it gets a name.\n\
- show_view {view}: net, objects or folded, one of those the document has (get_model `views`). A model with objects may have three drawings, each with its own layout: the Petri net (no frames; a reference place lies under its place and is not drawn), the objects with their contents, and the objects folded into boxes (each object keeps its shape from the objects view, moved as a whole). Positions (x, y, move) are those of the view shown (get_model `view`); lay each view out in turn for pictures of all of them.\n\
- add_view {view}: adds a view the document does not have, starting from the layout shown, and shows it. The user chooses the views of a document: add one only when they asked for it. A document with only the net view is a plain Petri net: it can have no objects, references or templates until the objects view is added. remove_view {view}: takes a view out with its layout. take_layout {view}: lays a view out anew from another one and shows it: folded from objects (boxes in the same arrangement, in line, close), objects from folded (each object opens where its box is, spread so that frames stay apart), net from objects (each object keeps its shape, without the room between). Lines bent by hand there are straightened; the other views stay. A good start for a view, then look and move what needs it.\n\
- crossing {lines?, at?, style?, size?}: how crossings are drawn in the view shown, apart from the others. Without lines: all there are now, in one operation. lines: one arc (or reference place, for its link) for all that cross it, or two for the crossings of the two; at [x, y]: only the crossing nearest to it; style: hops, dots, circles (hollow dots), crosses, plain (nothing), or null for that of the others, which is chosen in the menu View (tool change_view); size: of the mark, across (2 to 30, at first 8), or null for that of the others.\n\
- remove {items, with_nodes?}: an object's nodes stay (ungrouped) unless with_nodes.\n\
- add_object {key?, name?, members?, priority?, parent?, count?}: without parent it lies in the innermost object around all its members. By the end of the batch it must be a finished Petri object, as one made in the window: nodes, every transition with an input arc that consumes tokens and an output arc, every place with an arc (add its nodes with `object` and their arcs in the same batch); it may be changed freely in later batches. set_owner {items, object (null: none)}\n\
- add_reference {key?, place, object, name?, x?, y?, next_copy?}: a reference place in `object` standing for `place`; `name`: what it is called there (without it, as `place`).\n\
- link {reference, place?, places?, next_copy?}: makes a reference place stand for another place. places: for one in an object with a count, the place each copy uses, in order (null: the same as place); without place the first of them is it, a place alone keeps those of the copies, and [] makes all copies use one. Between two places that are one place already, draws the line of the link from one to the other (get_model: line_to). next_copy: true: place is of the same object, one with a count, and the reference stands for it in the next copy, the last copy's for that of the first: a ring of stations or legs of a route is one object ×N. For a chain with an end, give the last entry of places a place outside.\n\
- unlink {reference}: takes a link apart: the reference place becomes a place of its own, without tokens (an input of an instance: not connected).\n\
- duplicate_object {object, key?, dx?, dy?}\n\
- merge_objects {objects}: makes instances of one template one object ×N, the first of them, with as many copies: the values and outside places they differ in become those of its copies (copies, places), and in the net view each copy keeps its drawing. Those that follow each other (a place of each is a reference to a place of the next one, of the last to the first or outside) become a ring or a chain of copies in that order, as link with next_copy makes. The net works as before. Refused, with the reason, if one object ×N cannot work as they do (a place inside one is used from outside, say).\n\
- rename_model {name}\n\
- set_stop_condition {condition (as until of simulate_model; null: none)}: the condition kept with the net, to which the user can wind a run.\n\
- arrange {items?}: lays out the nodes (all of the net without items; objects count with all their members) left to right along the flow, on the grid; Petri objects as whole blocks, instances keeping their template's shape; in the folded view the boxes, in columns and in line, what is inside them staying as it is. Moves nothing else.\n\
- add_template {name}: an empty template, to be drawn by edit_model with `template`; it needs instances only once it is a finished object. rename_template {template, name}. remove_template {template}: its instances stay, as plain objects. detach {object}: makes one instance a plain object, which no longer follows its template.\n\
- with `template`, also: set_input {place, input}, set_parameter {item, field (delay, priority, probability, channels, tokens, weight), on, name?} (an item in an object of the template: the value reaches every instance of that object's template there).",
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
            description: "Keeps a template of the net in the library, for other nets (one of the same name there is replaced), or removes one from it (nets that use it keep their copy); imports the templates of a library file into it, or exports it whole to a file. The library is the user's, for all nets, and undo does not bring it back: change it only when they ask.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "keep": { "type": "string", "description": "Name of a template of the net." },
                        "remove": { "type": "string", "description": "Name of a template of the library." },
                        "import": { "type": "string", "description": "Absolute path of a library file (JSON) whose templates to add." },
                        "clashes": { "type": "string", "enum": ["replace", "keep-both", "skip"], "description": "For import: what to do with templates named as others in the library. Ask the user." },
                        "export": { "type": "string", "description": "Absolute path of the library file (JSON) to write." },
                    },
                })
            },
        },
        Tool {
            name: "simulate_model",
            title: "Simulate",
            description: "Runs the timed simulation from the initial marking up to `time` (statistics measured after `warmup`) and returns, per place (`places`: id, name), the mean and largest number of tokens and the marking at the end (mean_tokens, max_tokens, tokens_at_end); per transition (`transitions`), how busy it was (`busy`: mean firings in progress), how many `firings` ended and how many were `interrupted` (by a hold arc; only if any were). With runs > 1 these are {mean, sd}. Of an object with a count these are of all its copies together; `one_copy` gives the mean, least and most over the copies (of the last run). In a net with coloured tokens `by_colour` gives the same for each colour (and the plain ones), and `colours_at_end` what the tokens at the end are. If the net measures times of tokens (set_token_times), `token_times` gives for each their number, mean, sd, least and most over all runs, and the `laws` of distribution fitted to them (exponential, uniform, normal, erlang; gamma, lognormal and weibull, which no delay may have), the best first (`probability` of the chi-squared test: from 0.05 on the law `fits`; `distance`: the largest difference of the distribution functions). With `until`, a run stops when that condition comes true (`time` is then the latest end); `until` of the answer says in how many runs it did, and when, and the statistics are up to that moment. With runs > 1, the means and standard deviations over runs with seeds seed, seed+1, …",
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
            name: "run_series",
            title: "Series of runs",
            description: "Compares values of a model parameter (get_model `parameters` of the document; nodes, arcs and counts of objects ×N are bound to it): runs the net `runs` times with each value, on several processors, and returns for each value the places (mean_tokens, max_tokens, empty: the share of time with no tokens), transitions (busy, firings, interrupted) and token_times (mean, sd, least, most), of what is in an object ×N also `one_copy` (one copy on average; the rest is of all the copies together), in a net with coloured tokens also `by_colour`, each as {mean, error, sd}: mean ± error covers the true mean with a probability of 95 %. The seeds are the same for every value. The net itself is not changed. Up to 3 `parameters` go through every combination of their values. With `find` it looks for the values with which a quantity is the least or the greatest: after the grid it runs around the best points again, with steps half as long (`rounds` times; parameters that count something keep whole values) and more runs; `found` tells the best values, how many points near them the runs do not tell from it (`not_told_from_it`), and whether it is `at_the_end_of_the_values`, where the true one may lie beyond them. Without a parameter it runs the net as it is, for its errors. For questions such as how the queue grows with the load, or how many servers are enough. Differences smaller than the errors say nothing: give more runs or a longer time.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "parameter": { "type": "string" },
                        "values": { "type": "array", "items": { "type": "number" }, "description": "Or `from`, `to` and `step`; at most 100 values." },
                        "from": { "type": "number" },
                        "to": { "type": "number" },
                        "step": { "type": "number" },
                        "parameters": {
                            "type": "array",
                            "maxItems": 3,
                            "description": "Several, in place of `parameter`; at most 100 combinations of their values.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": { "type": "string" },
                                    "values": { "type": "array", "items": { "type": "number" } },
                                    "from": { "type": "number" },
                                    "to": { "type": "number" },
                                    "step": { "type": "number" },
                                },
                                "required": ["name"],
                            },
                        },
                        "find": {
                            "type": "object",
                            "properties": {
                                "extreme": { "type": "string", "enum": ["least", "greatest"] },
                                "quantity": { "type": "string", "enum": ["mean_tokens", "max_tokens", "empty", "busy", "firings", "interrupted", "time", "time_sd", "time_least", "time_most"], "description": "The first three of a place, then of a transition, the times of a token time of the net." },
                                "of": { "type": "string", "description": "The id or name of the place or transition, or the name of the token time (none if there is only one)." },
                                "colour": { "type": "string" },
                                "one_copy": { "type": "boolean", "default": false, "description": "Of something in an object ×N: of one copy on average, not of all together." },
                                "rounds": { "type": "integer", "minimum": 0, "maximum": 100, "default": 2 },
                                "runs": { "type": "integer", "minimum": 2, "maximum": 100000, "default": 40, "description": "Of each point near the best ones." },
                            },
                            "required": ["extreme", "quantity"],
                        },
                        "time": { "type": "number", "exclusiveMinimum": 0 },
                        "warmup": { "type": "number", "minimum": 0, "default": 0 },
                        "seed": { "type": "integer", "minimum": 0, "default": 1 },
                        "runs": { "type": "integer", "minimum": 1, "maximum": 100000, "default": 10 },
                        "items": { "type": "array", "items": element(), "description": "Only these places and transitions; all by default." },
                    },
                    "required": ["time"],
                })
            },
        },
        Tool {
            name: "reachability_tree",
            title: "Reachability tree",
            description: "Which markings the net can come to, and by which transitions, level by level from the initial one: for questions a run cannot answer (is there a deadlock, is a place bounded, can a transition ever fire, is a marking reachable). Time, channels and probabilities do not count. Returns whether the tree is `whole` within `most` nodes, the `dead` nodes (nothing can fire), per place its `most_tokens` (ω: any number), per transition whether it `fires`, and the nodes: marking (places with tokens only; with coloured tokens, how many of each colour), the parent and the transition that led there, `same_as` an earlier node (not followed again), `dead`, or `more` (goes on, not shown).",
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
            name: "change_view",
            title: "How the window draws",
            description: "What the user chooses in the menu View, for all nets and kept between sessions: how crossings of lines are drawn (those without a style of their own), and what is shown. Changes the fields given and returns all of them; without fields, only returns them. These are the user's own settings, and undo does not bring them back: change them only when they ask. For one picture give render_model or export_pictures their own `crossings`; for one net use the operation `crossing` of edit_model.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "crossings": { "type": "string", "enum": ["hops", "dots", "circles", "crosses", "plain"], "description": "Where arcs cross." },
                        "crossing_size": { "type": "number", "minimum": 2, "maximum": 30 },
                        "link_crossings": { "type": "string", "enum": ["hops", "dots", "circles", "crosses", "plain"], "description": "Where a link between objects is one of the lines." },
                        "link_crossing_size": { "type": "number", "minimum": 2, "maximum": 30 },
                        "parameter_names": { "type": "boolean", "description": "Fields bound to a model parameter shown by its name, not its value." },
                        "zero_parameters": { "type": "boolean", "description": "Zero and default values of transitions shown too." },
                        "links": { "type": "boolean", "description": "Links between Petri objects always shown." },
                    },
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
                        "crossing_size": { "type": "number", "minimum": 2, "maximum": 30, "description": "Of the marks where lines cross, across. As in the window if left out." },
                        "link_crossing_size": link_mark_size(),
                        "all_crossings": all_crossings(),
                        "colour_names": { "type": "boolean", "default": false, "description": "The names of the colours of tokens beside their dots, for a black and white print." },
                        "parameter_names": { "type": "boolean", "description": "Fields bound to a model parameter written by its name (n), not its value (25). As in the window if left out." },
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
                        "crossing_size": { "type": "number", "minimum": 2, "maximum": 30, "description": "Of the marks where lines cross, across. As in the window if left out." },
                        "link_crossing_size": link_mark_size(),
                        "all_crossings": all_crossings(),
                        "colour_names": { "type": "boolean", "default": false, "description": "The names of the colours of tokens beside their dots, for a black and white print." },
                        "parameter_names": { "type": "boolean", "description": "Fields bound to a model parameter written by its name (n), not its value (25). As in the window if left out." },
                        "transparent": { "type": "boolean", "default": false },
                        "language": { "type": "string", "enum": Language::ALL.map(Language::code), "default": "en", "description": "Of the words added to the pictures (\"an instance of\")." },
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

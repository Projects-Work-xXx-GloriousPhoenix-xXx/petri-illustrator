//! What a connected assistant is told about the program.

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
only, all but the last; other output arcs are standard):
- inhibitor: the transition may fire only while the place holds fewer than `weight` tokens; \
takes nothing. For \"only when empty / below a limit\".
- hold: like information, and a firing in progress is interrupted (its tokens are not put out) \
when the place drops below `weight`. For work that stops when a condition ends (a breakdown, \
a shift ending, a timeout).
- dynamic-priority: never blocks, takes nothing, adds weight × tokens to the transition's \
priority (weight may be negative). For choosing by queue length or load, e.g. the shortest \
queue.
- all: may fire only while the place holds at least `weight` tokens, and takes every one of them. \
An output arc of kind all, of a transition with such an input arc, puts as many tokens as were taken \
by them, times its weight. For ordering as many as were sold, emptying a store, moving a whole \
batch.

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
Copies that follow each other in a ring (legs of a route: the end of one is the start of the \
next, of the last the start of the first) are one object too: link {reference: its end, place: \
its start, next_copy: true}; instances already drawn one after another become one with \
merge_objects. \
Objects that differ in anything else are objects of their own.

Templates are patterns of objects. An instance (object with a template) is kept equal to its \
template: change the template (edit_model with template: <name>), not the instance's nodes. \
Template parameters (delay, priority, probability, channels, tokens, arc weight) take values \
per instance (update an object's values). A template's inputs are places its instances get from outside, as \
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

COLOURED TOKENS: a model may tell kinds of tokens apart (types of parts, classes of clients) by \
named colours, instead of a copy of the net for each kind. set_token_colour adds a colour; \
places hold tokens of each (`coloured`) and plain ones (`tokens`). An arc is of plain tokens, of \
single colours (`coloured`), or of any (`any_colour`): then a firing takes tokens of one colour, \
the same through all such arcs of the transition (each token in the place as likely as another, \
the more preferred colour first), and its output arcs with `any_colour` put tokens of that \
colour. A resource that is not told apart (a free machine) stays plain. Such a transition may \
have a delay and a priority of its own for a colour (`by_colour`); its channels are for all \
colours together. A test arc (information, hold, inhibitor, dynamic-priority) of any colour \
counts all tokens of the place. The `color` of a node or an arc is only how it is drawn and has \
nothing to do with tokens. PetriObjModelPaint has no coloured tokens: use them when the task \
tells kinds apart and the user did not ask for a model for that program.

NUMBERED TOKENS: the tokens of a place may have a number each (`numbers`): the length of a \
message, the urgency of an order. The place says which is taken first (as they came, the smallest \
or the largest number); a transition may take longer for a larger number (`per_unit`); an output \
arc to such a place says where the number of the tokens it puts is from (`number`). If several \
tokens are taken from the place, the first of them counts. Whether a transition may fire does not \
depend on numbers, and the token game and the reachability tree do not know them. For a few \
classes use colours; numbers are for values from a law. PetriObjModelPaint has none of it.

Probability (of a transition, 0 to 1, default 1): among enabled transitions of the same \
priority, one is chosen at random with these probabilities, as in PetriObjModelPaint (1 is an \
equal share; others are taken in proportion). For a branch: a place followed by transitions \
with probabilities 0.3 and 0.7.

Model parameters are named numbers (an arrival rate, a number of machines): \
set_model_parameter adds one, and `bind` ties a field to it, so one change of the value changes \
the model everywhere. Bound fields: tokens of a place, the delay's mean, priority, probability \
and channels of a transition, the weight of an arc, the count of an object ×N (to compare 3 \
cash desks with 8). get_model lists them under `parameters` \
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
- No needless crossings: get_model lists `lines_cross` of the view shown. In the folded view \
move the ports first (update a reference place, line: {from, to}): the side facing the other \
box, in the order of the boxes they lead to; then the boxes; then bend the lines.\n\
{\"op\":\"arrange\"} lays the net out by its arcs (give `items` to arrange only part of it), \
but not always symmetrically: look at it with render_model and straighten it by these rules. \
Check your work with validate_model, simulate_model (statistics of a timed run) and \
render_model (a picture you can look at).\n\n\
For many steps at once (a loop of edits, an edit then a simulation, reading only a few \
numbers back), use run_script: one Rhai script that calls the tools, one call and one undo \
step, all or nothing.

To compare values of a model parameter (loads, numbers of servers) with their errors, use \
run_series.

For \"how long until\" questions simulate_model takes `until`, a condition to stop at (with \
runs, the mean time to it). For what can happen at all, whatever the times (a deadlock, an \
unbounded place, a reachable marking), use reachability_tree. A plain net drawn whole becomes \
a Petri-object model by its repeats: find_repeats, then make_repeats; do it when the user asks \
for objects, not unasked. object_code gives the Rust code of an object.";

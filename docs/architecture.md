# Architecture

Petri Illustrator is a Cargo workspace. The model, the simulation and the file formats know
nothing about the GUI, so they can be tested on their own and reused from the command line.

```text
crates/
  petri-core/         model: places, transitions, arcs, markings, firing rules,
                      arc kinds (ArcKind trait + ArcKindRegistry)
  petri-sim/          simulation: token game now; event-driven stochastic engine next
  petri-io/           files: native JSON format now; PNML import/export next
  petri-illustrator/  desktop app (egui/eframe): canvas editor, simulation runs, charts
```

Dependencies only point down: `petri-illustrator` → `petri-sim`, `petri-io` → `petri-core`.

## Extensions of the formalism

The meaning of an input arc is not hard-coded. Each arc stores the id of an *arc kind*; the kind is
looked up in an `ArcKindRegistry` and answers:

| Question | Method | Standard | Inhibitor | Information, hold | Dynamic priority |
|---|---|---|---|---|---|
| Does the arc allow firing? | `enables(w, M(p))` | `M(p) ≥ w` | `M(p) < w` | `M(p) ≥ w` | always |
| How many tokens does firing take? | `consumes(w, M(p))` | `w` | 0 | 0 | 0 |
| What does it add to the priority? | `priority_bonus(w, M(p))` | 0 | 0 | 0 | `w · M(p)` |

Conflicts between enabled transitions are resolved by dynamic priority (the sum of bonuses), then
by static priority, then at random.

The built-in kinds use the same mechanism as new ones. Behaviour that depends on time — such as the
*holding arc*, which interrupts a transition in progress when its place loses its token (the kind is
registered already; for now it acts as an information arc) — will add
hooks that the simulation engine calls; those hooks belong to the arc kind, not to the engine.

## Simulation (planned)

Event-driven and stochastic, in the style of Petri-object modelling:

- transitions with delay distributions (constant, exponential, uniform, normal, …), static
  priority, firing probability for random conflict resolution, and several channels (a transition
  can be firing several times at once);
- Petri objects: nets linked through shared places, with object priorities;
- a seeded random number generator, so a run with the same seed is reproducible;
- statistics: mean marking of places, mean number of firings in progress, firing counts, and a
  trace of events.

## Files

- **Native:** JSON with a format tag and version (`petri-illustrator`, version 1). Holds everything,
  including layout and extension arcs.
- **PNML (planned):** import and export of place/transition nets; extension arcs and timing go into
  `toolspecific` elements so other tools can still open the net.

## Testing the engine

- Unit tests for each arc kind and for firing.
- Deterministic nets (constant delays, no conflicts) are checked exactly.
- Stochastic nets are checked statistically: means over many seeded runs within a tolerance,
  against analytic results (e.g. queueing models) and against results of earlier implementations
  in C# and Java.

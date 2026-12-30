//! `run_script`: many tool calls in one, as a [Rhai](https://rhai.rs) script.
//!
//! The script runs on a thread of its own; each tool it calls is sent back to the window and run
//! there, as a call from the client would be, and the script waits for the answer. So the
//! script never touches the net itself, and the window stays the one place that changes it.
//! The whole script is one step of *Undo*; if it fails, the net is put back as it was.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use eframe::egui;
use rhai::{Dynamic, Engine, EvalAltResult, Map};
use serde_json::{Value, json};

use crate::app::App;
use crate::mcp::Output;

/// The tools a script may call: none that touch files or give a picture.
pub(crate) const TOOLS: [&str; 13] = [
    "get_model",
    "edit_model",
    "apply_model",
    "validate_model",
    "list_templates",
    "insert_template",
    "make_template",
    "simulate_model",
    "run_series",
    "reachability_tree",
    "find_repeats",
    "make_repeats",
    "object_code",
];

/// How long a script may run, all its calls included.
const TIME: Duration = Duration::from_secs(60);
/// How many steps of its own (not counting the tools') a script may take.
const OPERATIONS: u64 = 20_000_000;
/// How many tools a script may call.
const CALLS: usize = 10_000;
/// How much it may print, in characters.
const PRINTED: usize = 64 * 1024;

/// What the script's thread asks of the window.
enum Request {
    /// Run `tool` with `args`; the answer goes to `reply`.
    Call {
        tool: String,
        args: Value,
        reply: mpsc::Sender<Result<Value, String>>,
    },
    /// The script ended: its value and what it printed, or why it failed.
    Done(Result<Value, String>),
}

/// The tool's description for `tools/list`.
pub(crate) const DESCRIPTION: &str = "Runs a Rhai script (rhai.rs; a small language like \
JavaScript or Rust: let, if, for, while, functions, arrays [..] and maps #{..}) that calls the \
other tools, so that many steps take one call. The functions take and give the same JSON as \
the tools, as Rhai maps and arrays:\n\
- get_model(), get_model(#{..}); edit(operations) (edit_model with only `operations`), \
edit_model(#{..}); apply_model(#{..}); validate_model(); list_templates(); \
insert_template(#{..}); make_template(#{..}); simulate_model(#{time: ..}).\n\
- tool(name, #{..}) for any of them by name, and for run_series, reachability_tree, \
find_repeats, make_repeats, object_code.\n\
- print(..) adds a line to the answer.\n\
A field that an answer does not have (a plain arc's color) is (): test it with \"color\" in \
arc.\n\
A key that is a word of Rhai (until, default, ...) goes in quotes: #{\"until\": 1}.\n\
The answer is the script's value (its last expression, or `return`) and what it printed: \
return only what you need, e.g. one statistic, not the whole model. The whole script is one \
step of Undo, and it is all or nothing: if a call or the script fails, the net is put back as \
it was and the error says where. Not in scripts: files (open, save, new, export), pictures \
(render) and undo. A script may run 60 s and call tools 10 000 times.\n\
Example: let m = edit([#{op: \"add_place\", key: \"$q\", name: \"Queue\", tokens: 5, x: 0, \
y: 200}]); let q = m.created[\"$q\"]; for i in 1..=3 { edit([#{op: \"add_transition\", key: \
\"$s\", name: `Serve ${i}`, x: 100, y: i * 100, delay: #{law: \"exponential\", mean: 2.0}}, \
#{op: \"add_arc\", from: q, to: \"$s\"}]) } simulate_model(#{time: 100}).places\
.filter(|p| p.name.ends_with(\"Queue\")).map(|p| p.mean_tokens)";

pub(crate) fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "script": { "type": "string", "description": "The Rhai script." },
        },
        "required": ["script"],
    })
}

impl App {
    /// Runs `args.script`; see the module's description.
    pub(crate) fn tool_script(
        &mut self,
        ctx: &egui::Context,
        args: &Value,
    ) -> Result<Output, String> {
        let script = args
            .get("script")
            .and_then(Value::as_str)
            .ok_or("`script` (the text of a Rhai script) is required")?
            .to_owned();
        let before = self.document();
        let library = self.library.clone();
        let mark = self.history_mark();
        let stop = Arc::new(AtomicBool::new(false));
        let (requests, incoming) = mpsc::channel();
        let printed = Printed::default();
        let thread = {
            let (stop, printed) = (Arc::clone(&stop), Arc::clone(&printed));
            std::thread::spawn(move || run(&script, &requests, &stop, &printed))
        };
        let started = Instant::now();
        let mut calls = 0;
        let done = loop {
            let left = TIME.saturating_sub(started.elapsed());
            // In short waits, to see whether anyone still wants the result.
            let wait = left.clamp(Duration::from_millis(1), Duration::from_millis(100));
            match incoming.recv_timeout(wait) {
                Ok(Request::Call { tool, args, reply }) => {
                    calls += 1;
                    let answer = if calls > CALLS {
                        Err(format!("a script may call tools at most {CALLS} times"))
                    } else if !TOOLS.contains(&tool.as_str()) {
                        Err(format!(
                            "`{tool}` cannot be called from a script; these can: {}",
                            TOOLS.join(", ")
                        ))
                    } else {
                        self.run_tool(ctx, &tool, &args).map(|output| match output {
                            Output::Json(v) => v,
                            Output::Image { note, .. } => json!({ "note": note }),
                        })
                    };
                    let _ = reply.send(answer);
                }
                Ok(Request::Done(result)) => break Some(result),
                Err(mpsc::RecvTimeoutError::Timeout)
                    if started.elapsed() < TIME && !self.given_up.load(Ordering::Relaxed) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    stop.store(true, Ordering::Relaxed);
                    break None;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    break Some(Err("the script stopped".to_owned()));
                }
            }
        };
        let result = done.unwrap_or_else(|| {
            Err(format!(
                "the script ran longer than {} s and was stopped",
                TIME.as_secs()
            ))
        });
        // A stopped script ends at its next step; its calls get no answer.
        drop(incoming);
        let _ = thread.join();
        // Kept outside the thread, so that a script stopped by the time says how far it came.
        let printed = std::mem::take(&mut *lock(&printed)).lines;
        match result {
            Ok(value) => {
                self.squash_history(mark, &before);
                Ok(Output::Json(json!({
                    "result": value,
                    "printed": printed,
                    "calls": calls,
                    "revision": crate::mcp_tools::revision(&self.document()),
                })))
            }
            Err(e) => {
                self.roll_back(mark, before);
                self.library = library;
                let printed = if printed.is_empty() {
                    String::new()
                } else {
                    format!(" It printed: {}", printed.join(" | "))
                };
                Err(format!("{e}. Nothing was changed.{printed}"))
            }
        }
    }
}

/// What a script printed, up to [`PRINTED`] bytes.
#[derive(Debug, Default)]
struct Lines {
    lines: Vec<String>,
    used: usize,
    full: bool,
}

impl Lines {
    fn add(&mut self, line: &str) {
        if self.full {
            return;
        }
        if self.used + line.len() > PRINTED {
            self.full = true;
            (self.lines).push(format!(
                "(more was printed than {} KiB: cut)",
                PRINTED / 1024
            ));
            return;
        }
        self.used += line.len();
        self.lines.push(line.to_owned());
    }
}

type Printed = Arc<std::sync::Mutex<Lines>>;

fn lock(printed: &Printed) -> std::sync::MutexGuard<'_, Lines> {
    printed
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Runs `script` on this thread, asking the window for each tool by `requests`.
fn run(script: &str, requests: &mpsc::Sender<Request>, stop: &Arc<AtomicBool>, printed: &Printed) {
    let mut engine = Engine::new();
    engine.set_max_operations(OPERATIONS);
    engine.set_max_expr_depths(64, 64);
    engine.set_max_call_levels(64);
    engine.set_max_string_size(1 << 20);
    engine.set_max_array_size(100_000);
    engine.set_max_map_size(100_000);
    {
        let stop = Arc::clone(stop);
        engine.on_progress(move |_| {
            stop.load(Ordering::Relaxed)
                .then(|| Dynamic::from("the script was stopped"))
        });
    }
    {
        let printed = Arc::clone(printed);
        engine.on_print(move |line| lock(&printed).add(line));
    }
    register(&mut engine, requests);
    let result = engine
        .eval::<Dynamic>(script)
        .map_err(|e| {
            let e = e.to_string();
            // What a key such as `until` without quotes gives: the second when no key before
            // it has a value to be computed.
            if e.contains("name of a property") || e.contains("to end this object map literal") {
                format!("{e} (a key that is a word of Rhai goes in quotes: #{{\"until\": 1}})")
            } else {
                e
            }
        })
        .and_then(|value| {
            if value.is_unit() {
                Ok(Value::Null)
            } else {
                rhai::serde::from_dynamic::<Value>(&value).map_err(|e| e.to_string())
            }
        });
    let _ = requests.send(Request::Done(result));
}

type Answer = Result<Dynamic, Box<EvalAltResult>>;

/// Asks the window to run `tool` with `args` and waits for its answer.
fn ask(requests: &mpsc::Sender<Request>, tool: &str, args: Value) -> Answer {
    let (reply, answer) = mpsc::channel();
    requests
        .send(Request::Call {
            tool: tool.to_owned(),
            args,
            reply,
        })
        .map_err(|_| "the window is gone".to_owned())?;
    let value = answer
        .recv()
        .map_err(|_| "the script was stopped".to_owned())?
        // The script says once, at its end, that nothing was changed.
        .map_err(|e| {
            let e = e.trim_end_matches(" Nothing was changed.");
            let e = e.trim_end_matches('.');
            format!("{tool}: {e}")
        })?;
    rhai::serde::to_dynamic(value)
}

/// The arguments of a call, from a Rhai map.
fn json_of(map: &Map) -> Result<Value, Box<EvalAltResult>> {
    rhai::serde::from_dynamic(&Dynamic::from_map(map.clone()))
}

/// The tools as functions of the script.
fn register(engine: &mut Engine, requests: &mpsc::Sender<Request>) {
    for tool in TOOLS {
        let r = requests.clone();
        engine.register_fn(tool, move |args: Map| ask(&r, tool, json_of(&args)?));
        let r = requests.clone();
        engine.register_fn(tool, move || ask(&r, tool, json!({})));
    }
    let r = requests.clone();
    engine.register_fn("tool", move |tool: &str, args: Map| {
        ask(&r, tool, json_of(&args)?)
    });
    let r = requests.clone();
    engine.register_fn("tool", move |tool: &str| ask(&r, tool, json!({})));
    let r = requests.clone();
    engine.register_fn("edit", move |operations: rhai::Array| {
        let operations: Value = rhai::serde::from_dynamic(&Dynamic::from_array(operations))?;
        ask(&r, "edit_model", json!({ "operations": operations }))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_printed_is_cut_and_says_so() {
        let mut lines = Lines::default();
        for _ in 0..PRINTED {
            lines.add("ten bytes.");
        }
        assert_eq!(lines.lines.len(), PRINTED / 10 + 1);
        assert!(lines.lines.last().unwrap().contains("cut"));
    }
}

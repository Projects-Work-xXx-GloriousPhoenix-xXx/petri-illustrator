//! Tools run away from the window's thread, so that the window goes on being drawn and used
//! however long they take.
//!
//! A tool gets a copy of the document in an [`App`] of its own, which no window shows, and works
//! there as it would in the window. What it changed is then put into the window's document as one
//! undo step. If the user has changed the net meanwhile, the tool runs again on the net as it is
//! now: nothing the user did is lost, and the tool never works on what is no more.

use super::changes;
use crate::app::{App, Mode};
use crate::canvas::Drag;
use crate::i18n::{self, Language, fonts, trf};
use crate::mcp::{Call, Output};
use crate::numbers::{self, Notation};
use eframe::egui;
use petri_core::{CrossingStyle, Net, Template};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// The tools that run in the window's frame all the same: those that open, save, or step through
/// the history of the window's own document, or change what the window keeps between sessions.
const IN_WINDOW: [&str; 6] = [
    "open_model",
    "save_model",
    "new_model",
    "undo_model",
    "change_library",
    "change_view",
];

/// How often a tool is run again because the net changed under it, before it is run in the
/// window, where nothing can.
const ATTEMPTS: u32 = 3;

/// A tool that takes longer than this is told of in the status bar.
const LONG: Duration = Duration::from_millis(400);

/// A tool at work.
#[derive(Debug)]
pub(crate) struct Away {
    call: Call,
    /// The document it works on, and how many the window had loaded by then.
    before: Net,
    loaded: u64,
    attempt: u32,
    since: Instant,
    results: mpsc::Receiver<Done>,
    done: Option<Done>,
    given_up: Arc<AtomicBool>,
}

/// What a tool came to.
#[derive(Debug)]
struct Done {
    result: Result<Output, String>,
    /// The document and the library, if it changed them.
    document: Option<Net>,
    library: Option<Vec<Template>>,
}

impl Away {
    /// Whether the tool has ended.
    pub(super) fn is_done(&mut self) -> bool {
        if self.done.is_none() {
            self.done = match self.results.try_recv() {
                Ok(done) => Some(done),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Done {
                    result: Err("the tool broke off; nothing was changed".to_owned()),
                    document: None,
                    library: None,
                }),
            };
        }
        self.done.is_some()
    }

    /// Its name, once it takes long; else in what time it will have.
    pub(crate) fn takes_long(&self) -> Result<String, Duration> {
        let left = LONG.saturating_sub(self.since.elapsed());
        if left.is_zero() {
            Ok(self.call.tool.replace('_', " "))
        } else {
            Err(left)
        }
    }

    /// Nobody waits for it any more: it ends as soon as it can, and what it did is dropped.
    pub(super) fn give_up(self, why: &str) {
        self.given_up.store(true, Ordering::Relaxed);
        let _ = self.call.reply.send(Err(why.to_owned()));
    }
}

/// What a tool needs of the window.
struct Copy {
    document: Net,
    saved: Net,
    file: Option<PathBuf>,
    library: Vec<Template>,
    show_zero_parameters: bool,
    parameter_names: bool,
    crossings: [CrossingStyle; 2],
    crossing_sizes: [f32; 2],
    notation: Notation,
    pixels_per_point: f32,
    given_up: Arc<AtomicBool>,
}

impl Copy {
    fn run(self, tool: &str, args: &Value) -> Done {
        numbers::set_notation(self.notation);
        let mut app = App::default();
        app.library.clone_from(&self.library);
        app.show_zero_parameters = self.show_zero_parameters;
        app.parameter_names = self.parameter_names;
        [app.crossings, app.link_crossings] = self.crossings;
        [app.crossing_size, app.link_crossing_size] = self.crossing_sizes;
        app.given_up = self.given_up;
        app.stand_in(self.document, self.saved, self.file);
        let before = app.document();
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(self.pixels_per_point);
        let language = args.get("language").and_then(Value::as_str);
        fonts::share(&ctx, language.and_then(Language::from_code));
        let mut result = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if result.is_none() {
                // Assistants read English, whatever the language of the interface.
                result = Some(i18n::in_english(|| app.run_tool(ui.ctx(), tool, args)));
            }
        });
        output.textures_delta.clear();
        let document = app.document();
        Done {
            result: result.unwrap_or_else(|| Err("the tool did not run".to_owned())),
            document: (document != before).then_some(document),
            library: (app.library != self.library).then_some(app.library),
        }
    }
}

impl App {
    /// Runs `call` away from the window, or in it if it is about the window itself.
    pub(super) fn start_call(&mut self, ctx: &egui::Context, call: Call) {
        if let Some(old) = self.away.take() {
            // The server hands over one call at a time: the client has stopped waiting for it.
            old.give_up("the tool took too long");
        }
        if IN_WINDOW.contains(&call.tool.as_str()) {
            self.run_here(ctx, &call);
        } else {
            self.send_away(ctx, call, 1);
        }
    }

    fn run_here(&mut self, ctx: &egui::Context, call: &Call) {
        let result = i18n::in_english(|| self.run_tool(ctx, &call.tool, &call.arguments));
        self.answer(call, result);
    }

    fn send_away(&mut self, ctx: &egui::Context, call: Call, attempt: u32) {
        if changes(&call.tool) && self.mode != Mode::Edit {
            self.set_mode(Mode::Edit);
        }
        let given_up = Arc::new(AtomicBool::new(false));
        let before = self.document();
        let copy = Copy {
            document: before.clone(),
            saved: self.saved_document().clone(),
            file: self.file().map(std::path::Path::to_path_buf),
            library: self.library.clone(),
            show_zero_parameters: self.show_zero_parameters,
            parameter_names: self.parameter_names,
            crossings: [self.crossings, self.link_crossings],
            crossing_sizes: [self.crossing_size, self.link_crossing_size],
            notation: numbers::notation(),
            pixels_per_point: ctx.pixels_per_point(),
            given_up: Arc::clone(&given_up),
        };
        let (sender, results) = mpsc::channel();
        let (tool, args) = (call.tool.clone(), call.arguments.clone());
        let window = ctx.clone();
        let started = std::thread::Builder::new()
            .name("mcp tool".into())
            .spawn(move || {
                // The window is woken however the tool ends.
                let _wake = Wake(window);
                let sender = sender;
                let _ = sender.send(copy.run(&tool, &args));
            });
        if started.is_err() {
            self.run_here(ctx, &call);
            return;
        }
        self.away = Some(Away {
            call,
            before,
            loaded: self.loaded(),
            attempt,
            since: Instant::now(),
            results,
            done: None,
            given_up,
        });
    }

    /// Takes in what the tool at work did, once it has ended.
    pub(super) fn end_away(&mut self, ctx: &egui::Context) {
        if !self.away.as_mut().is_some_and(Away::is_done) {
            return;
        }
        if (self.drag.as_ref()).is_some_and(|drag| !matches!(drag, Drag::Pan)) {
            // Not under the user's hand; moving over the canvas is no matter.
            ctx.request_repaint();
            return;
        }
        let Some(away) = self.away.take() else {
            return;
        };
        let Some(done) = away.done else {
            return;
        };
        let changed = done.document.is_some() || done.library.is_some();
        if changed {
            if away.loaded != self.loaded() {
                let error = "another net was opened while the tool worked. Nothing was changed.";
                self.answer(&away.call, Err(error.to_owned()));
                return;
            }
            if self.mode != Mode::Edit {
                self.set_mode(Mode::Edit);
            }
            if self.document() != away.before {
                if away.attempt < ATTEMPTS {
                    self.send_away(ctx, away.call, away.attempt + 1);
                } else {
                    self.run_here(ctx, &away.call);
                }
                return;
            }
            if let Some(document) = done.document {
                self.replace_document(document);
            }
            if let Some(library) = done.library {
                self.library = library;
            }
        }
        self.answer(&away.call, done.result);
    }

    /// Tells the user what the assistant did, and the assistant what came of it.
    fn answer(&mut self, call: &Call, result: Result<Output, String>) {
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

/// Wakes the window when dropped.
struct Wake(egui::Context);

impl Drop for Wake {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

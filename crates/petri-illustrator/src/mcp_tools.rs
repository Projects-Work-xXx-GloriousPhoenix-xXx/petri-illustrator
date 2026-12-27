//! The tools the MCP server offers, and how the window runs them.
//!
//! Elements are named by ids of the revision they were read in: `p3` (place), `t0`
//! (transition), `a5` (arc), `o1` (object). A batch of edits may also name elements by unique
//! name (`Queue`, or `Cashier 1.Queue`), and new elements by keys it gives them (`$q`).

mod batch;
mod catalog;
pub(crate) mod colours;
mod connect;
mod copies;
mod drawn_copies;
mod edit;
mod fields;
mod instructions;
mod looks;
mod operations;
mod pictures;
mod reading;
mod simulation;
mod templates;

#[cfg(test)]
pub(crate) mod tests;

use crate::app::{App, Mode};
use crate::i18n::trf;
use crate::mcp::Output;
use crate::{diagram, i18n};
use eframe::egui;
use petri_core::Net;
use reading::node_id;
use serde_json::{Value, json};
use std::path::PathBuf;

pub(crate) use batch::Batch;
pub(crate) use catalog::{exists, list};
pub(crate) use fields::{names, required, text};
pub(crate) use instructions::INSTRUCTIONS;
pub(crate) use pictures::export_files;

/// The revision of `net`: changes whenever anything in it does.
pub(crate) fn revision(net: &Net) -> String {
    let text = petri_io::to_json(net).unwrap_or_default();
    // FNV-1a.
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

pub(crate) fn place_name(net: &Net, i: usize) -> String {
    net.qualified_place_name(diagram::place_id(i))
}

pub(crate) fn transition_name(net: &Net, i: usize) -> String {
    net.qualified_transition_name(diagram::transition_id(i))
}

fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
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
            "change_library" => self.tool_library(ctx, args),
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

fn round(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

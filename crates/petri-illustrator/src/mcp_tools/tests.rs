//! Tests of [`super`].

mod away;
mod drawn;
mod edits;
mod links;
mod looks;
mod ring;
mod scripts;
mod series;
mod templates;

use super::pictures::export_files;
use super::revision;
use crate::app::App;
use crate::diagram;
use crate::mcp::Output;
use eframe::egui;
use serde_json::{Value, json};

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

pub(crate) fn rev(app: &App) -> String {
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

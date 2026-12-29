//! Pictures of the net for the tools, and for `--export`.

use super::fields::{names, required, text};
use super::revision;
use crate::app::App;
use crate::i18n;
use crate::mcp::Output;
use eframe::egui;
use eframe::egui::Color32;
use petri_core::View;
use serde_json::{Value, json};
use std::path::PathBuf;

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
        colour_names: (args.get("colour_names").and_then(Value::as_bool)).unwrap_or(false),
        all_crossings: (args.get("all_crossings").and_then(Value::as_bool)).unwrap_or(false),
        parameter_names: args.get("parameter_names").and_then(Value::as_bool),
        ..crate::export::Settings::default()
    };
    if let Some(scale) = args.get("scale").and_then(Value::as_f64) {
        #[allow(clippy::cast_possible_truncation)]
        let scale = scale.clamp(0.25, 4.0) as f32;
        settings.scale = scale;
    }
    let size = |field: &str| {
        let sizes = crate::links::MARK_SIZES;
        #[allow(clippy::cast_possible_truncation)]
        let size = args.get(field)?.as_f64()? as f32;
        Some(size.clamp(*sizes.start(), *sizes.end()))
    };
    let of_arcs = size("crossing_size");
    settings.mark_sizes = [of_arcs, size("link_crossing_size").or(of_arcs)];
    settings
}

impl App {
    pub(super) fn tool_render(
        &mut self,
        ctx: &egui::Context,
        args: &Value,
    ) -> Result<Output, String> {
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

    pub(super) fn tool_export(
        &mut self,
        ctx: &egui::Context,
        args: &Value,
    ) -> Result<Output, String> {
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
        if let Some(language) = settings.language {
            i18n::fonts::ready(ctx, language)?;
        }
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

pub(super) fn missing_view(name: &str) -> String {
    format!(
        "the document has no {name} view: the user chooses its views; edit_model add_view {name} \
         adds it (ask the user first)"
    )
}

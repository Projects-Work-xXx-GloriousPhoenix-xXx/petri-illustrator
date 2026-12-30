//! Desktop editor and simulator for Petri nets.

// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod app_icon;
mod arc_wheel;
mod canvas;
mod chart;
mod code;
mod colors_ui;
mod copies_ui;
mod crossings_ui;
mod diagram;
mod export;
mod geometry;
mod help_ui;
mod history;
mod i18n;
mod icons;
mod labels;
mod languages_ui;
mod layout;
mod library;
mod links;
mod mcp;
mod mcp_analysis;
mod mcp_script;
mod mcp_tools;
mod net_copies;
mod new_ui;
mod numbers;
mod positions_ui;
mod properties_ui;
mod recovery;
mod repeats;
mod repeats_ui;
mod save_ui;
mod series_ui;
mod simulate;
mod speed;
mod spreadsheet;
mod stop_ui;
mod symbols_ui;
mod templates;
mod templates_ui;
mod theme;
mod token_colours;
mod token_numbers;
mod token_times_ui;
mod tools_ui;
mod tree_ui;
mod update;
mod view_layouts;
mod views;
mod web;

use eframe::egui;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--export") {
        // Pictures of a saved net, drawn without a window (for the library of solutions).
        match (args.get(i + 1), args.get(i + 2)) {
            (Some(model), Some(folder)) => match mcp_tools::export_files(model, folder) {
                Ok(files) => files.iter().for_each(|f| println!("{f}")),
                Err(e) => {
                    eprintln!("petri-illustrator --export: {e}");
                    std::process::exit(1);
                }
            },
            _ => {
                eprintln!("usage: petri-illustrator --export <model.pnml> <folder>");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if std::env::args().any(|a| a == "--mcp-stdio") {
        // A bridge for AI assistants that talk over standard input and output; no window.
        if let Err(e) = mcp::bridge() {
            eprintln!("petri-illustrator --mcp-stdio: {e}");
        }
        return Ok(());
    }
    update::tidy();
    // Opened for an AI assistant (by the bridge): minimized on the taskbar, not taking the
    // focus from what the user is doing.
    let background = std::env::args().any(|a| a == mcp::BACKGROUND_FLAG);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Petri Illustrator")
            .with_icon(app_icon::window())
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([720.0, 480.0])
            .with_maximized(!background)
            .with_active(!background),
        // Always start maximized instead of restoring the last window size.
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Petri Illustrator",
        options,
        Box::new(|cc| {
            // The theme chosen last time, light on the first run.
            let theme = cc
                .storage
                .and_then(|s| eframe::get_value(s, app::THEME_KEY))
                .unwrap_or(egui::ThemePreference::Light);
            cc.egui_ctx
                .style_mut_of(egui::Theme::Light, theme::strengthen_light);
            cc.egui_ctx.all_styles_mut(theme::outline_buttons);
            cc.egui_ctx.set_theme(theme);
            let recent = cc
                .storage
                .and_then(|s| eframe::get_value(s, app::RECENT_KEY))
                .unwrap_or_default();
            let language = |key| {
                (cc.storage)
                    .and_then(|s| eframe::get_value::<String>(s, key))
                    .and_then(|code| i18n::Language::from_code(&code))
            };
            i18n::fonts::speak(
                &cc.egui_ctx,
                language(app::LANGUAGE_KEY).unwrap_or_default(),
            );
            let notation = (cc.storage)
                .and_then(|s| eframe::get_value::<String>(s, app::NOTATION_KEY))
                .and_then(|id| numbers::Notation::from_id(&id));
            numbers::set_notation(notation.unwrap_or_default());
            let colours = (cc.storage)
                .and_then(|s| eframe::get_value::<String>(s, app::MAP_COLOURS_KEY))
                .and_then(|id| chart::Colouring::from_id(&id));
            colours.unwrap_or_default().choose();
            let mut app = app::App::new(theme, recent);
            app.export.language = language(app::EXPORT_LANGUAGE_KEY);
            let flag = |key| {
                cc.storage
                    .and_then(|s| eframe::get_value::<bool>(s, key))
                    .unwrap_or(false)
            };
            app.show_zero_parameters = flag(app::SHOW_ZERO_KEY);
            app.parameter_names = flag(app::PARAMETER_NAMES_KEY);
            app.show_links = flag(app::SHOW_LINKS_KEY);
            let crossings = |key| {
                (cc.storage)
                    .and_then(|s| eframe::get_value::<String>(s, key))
                    .and_then(|id| petri_core::CrossingStyle::from_id(&id))
            };
            app.crossings = crossings(app::CROSSINGS_KEY).unwrap_or_default();
            app.export.crossings = crossings(app::EXPORT_CROSSINGS_KEY);
            let size = |key| cc.storage.and_then(|s| eframe::get_value::<f32>(s, key));
            app.crossing_size = size(app::CROSSING_SIZE_KEY).unwrap_or(links::MARK_SIZE);
            // Until chosen apart, links are as arcs.
            app.link_crossings = crossings(app::LINK_CROSSINGS_KEY).unwrap_or(app.crossings);
            app.link_crossing_size = size(app::LINK_CROSSING_SIZE_KEY).unwrap_or(app.crossing_size);
            app.export.link_crossings =
                crossings(app::EXPORT_LINK_CROSSINGS_KEY).or(app.export.crossings);
            app.export.mark_sizes = (cc.storage)
                .and_then(|s| eframe::get_value(s, app::EXPORT_MARK_SIZES_KEY))
                .unwrap_or_default();
            app.sim.exact_moves = cc
                .storage
                .and_then(|s| eframe::get_value::<bool>(s, app::EXACT_MOVES_KEY))
                .unwrap_or(true);
            app.library = cc
                .storage
                .and_then(|s| eframe::get_value::<String>(s, app::LIBRARY_KEY))
                .and_then(|json| serde_json::from_str(&json).ok())
                .unwrap_or_default();
            app.updates.at_start = (cc.storage)
                .and_then(|s| eframe::get_value::<bool>(s, app::UPDATES_KEY))
                .unwrap_or(true);
            if app.updates.at_start {
                app.updates.look(&cc.egui_ctx, false);
            }
            app.mcp_settings = mcp::settings::Settings::now();
            app.start_mcp(&cc.egui_ctx);
            app.start_minimized = background;
            app.start(!background);
            app.start_recovery(!background);
            Ok(Box::new(app))
        }),
    )?;
    update::start_next();
    Ok(())
}

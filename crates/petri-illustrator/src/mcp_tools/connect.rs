//! The MCP menu and how to connect a client.

use crate::app::App;
use crate::i18n::{tr, trf};
use eframe::egui;
use serde_json::json;

impl App {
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

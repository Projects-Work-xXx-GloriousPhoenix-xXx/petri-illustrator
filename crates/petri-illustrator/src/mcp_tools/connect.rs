//! The MCP menu and how to connect a client.

use crate::app::App;
use crate::i18n::{tr, trf};
use crate::mcp::settings::{DEFAULT_PORT, PORT_VARIABLE, PORTS, Settings, given_port};
use crate::mcp::{OFF, RELEASE, Server};
use eframe::egui;
use serde_json::json;
use std::time::Duration;

impl App {
    /// Starts the MCP server as the window opens, unless the user has it off.
    pub(crate) fn start_mcp(&mut self, ctx: &egui::Context) {
        if !self.mcp_settings.on {
            return;
        }
        let server = Server::start(ctx, self.mcp_settings.port, Duration::ZERO);
        if let Err(e) = &server.state {
            self.error(trf!(
                "AI assistants cannot connect: {e}",
                e = crate::i18n::problem(&e)
            ));
        }
        self.mcp = Some(server);
    }

    /// Serves MCP as `wanted` from now on, and at the next start. With a port that is taken, a
    /// server at work goes on where it is.
    pub(crate) fn set_mcp(&mut self, ctx: &egui::Context, wanted: Settings) {
        if wanted.on {
            let server = Server::start(ctx, wanted.port, RELEASE);
            match &server.state {
                Ok(address) => self.info(trf!("AI assistants are served at {address}.", address)),
                Err(e) => {
                    self.error(trf!(
                        "AI assistants cannot connect: {e}",
                        e = crate::i18n::problem(&e)
                    ));
                    if self.mcp.as_ref().is_some_and(|s| s.state.is_ok()) {
                        return;
                    }
                }
            }
            self.stop_mcp();
            self.mcp = Some(server);
        } else {
            self.stop_mcp();
            self.info(tr("AI assistants can no longer connect."));
        }
        self.mcp_settings = wanted;
        if let Err(e) = wanted.keep() {
            self.error(trf!("The MCP settings were not saved: {e}", e));
        }
    }

    fn stop_mcp(&mut self) {
        let Some(server) = self.mcp.take() else {
            return;
        };
        if let Some(away) = self.away.take() {
            away.give_up(OFF);
        }
        for call in self.calls.drain(..) {
            let _ = call.reply.send(Err(OFF.to_owned()));
        }
        server.stop();
    }

    /// The switch and the port of the MCP menu.
    fn mcp_choices(&mut self, ui: &mut egui::Ui) {
        let mut wanted = self.mcp_settings;
        ui.checkbox(&mut wanted.on, tr("Serve AI assistants"))
            .on_hover_text(tr(
                "Off: no assistant can reach the net, and none opens this program. Remembered \
                 for the next start",
            ));
        let given = given_port().is_some();
        ui.horizontal(|ui| {
            ui.label(tr("Port"));
            // With an outline, as outside a menu: a number alone does not look like a field.
            ui.reset_style();
            // Typed, not dragged: every value on the way would be a port to open.
            let port = egui::DragValue::new(&mut wanted.port)
                .range(PORTS)
                .speed(0.0)
                .custom_parser(|text| crate::numbers::parse_or(f64::from(DEFAULT_PORT), text))
                .update_while_editing(false);
            ui.add_enabled(!given, port)
                .on_hover_text(trf!(
                    "Click and type a number from {a} to {b}. Clients set up as below follow by \
                     themselves; those given the address need the new one",
                    a = PORTS.start(),
                    b = PORTS.end()
                ))
                .on_disabled_hover_text(trf!(
                    "Set by {variable} for this start",
                    variable = PORT_VARIABLE
                ));
        });
        if wanted != self.mcp_settings {
            let ctx = ui.ctx().clone();
            self.set_mcp(&ctx, wanted);
        }
    }

    /// The MCP menu of the menu bar: whether the server runs, how to connect a client.
    pub(crate) fn mcp_menu(&mut self, ui: &mut egui::Ui) {
        match self.mcp.as_ref().map(|s| &s.state) {
            None => ui.weak(tr("MCP is off")),
            Some(Ok(address)) => ui
                .label(trf!("Serving at {address}", address))
                .on_hover_text(tr(
                    "While this program is open, a connected assistant can work on the net \
                     shown here; nothing else needs to be open.",
                )),
            Some(Err(e)) => ui.colored_label(
                ui.visuals().error_fg_color,
                trf!("Off: {e}", e = crate::i18n::problem(&e)),
            ),
        };
        self.mcp_choices(ui);
        ui.separator();
        if ui
            .button(tr("Connect an AI assistant"))
            .on_hover_text(tr("Let Claude or another MCP client read and edit the net"))
            .clicked()
        {
            self.mcp_help = true;
            ui.close();
        }
        if ui
            .button(tr("Copy the Claude Code command"))
            .on_hover_text(claude_code_command())
            .clicked()
        {
            ui.ctx().copy_text(claude_code_command());
            ui.close();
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
            ui.close();
            self.info(tr("Copied the entry for claude_desktop_config.json."));
        }
    }

    /// The window telling how to connect an AI assistant.
    pub(crate) fn mcp_window(&mut self, ctx: &egui::Context) {
        if !self.mcp_help {
            return;
        }
        let state = self.mcp.as_ref().map(|s| s.state.clone());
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
                    None => ui.strong(tr("MCP is off: turn it on in the MCP menu.")),
                    Some(Ok(address)) => ui.label(trf!("MCP is on at {address} for as long as this program is open; this window only tells how to set up a client, and need not stay open.", address)),
                    Some(Err(e)) => {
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
                     setup again. If you change the port in the MCP menu, the bridge follows."),
                );
            });
        self.mcp_help = open;
    }
}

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

/// Text to copy, with a button that copies it.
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

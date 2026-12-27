//! Whether the window serves MCP and on which port, kept in a small file of its own: the bridge
//! (`--mcp-stdio`), a program apart, reads it for each message, so it follows a change at once.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The port until the user chooses one. (PetriObjModelPaint uses 8765.)
pub(crate) const DEFAULT_PORT: u16 = 8766;

/// The ports to choose from: those below are kept for services of the system.
pub(crate) const PORTS: std::ops::RangeInclusive<u16> = 1024..=u16::MAX;

/// A port for this one start, over the chosen one: for trying the program out beside the one in
/// use. MCP is then on, and what is changed in the window is not kept.
pub(crate) const PORT_VARIABLE: &str = "PETRI_ILLUSTRATOR_MCP_PORT";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub(crate) on: bool,
    pub(crate) port: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on: true,
            port: DEFAULT_PORT,
        }
    }
}

impl Settings {
    /// The settings in use now: of the environment, else the kept ones.
    pub(crate) fn now() -> Self {
        if let Some(port) = given_port() {
            return Self { on: true, port };
        }
        file().map_or_else(Self::default, |file| Self::read(&file))
    }

    /// The settings in `file`; the usual ones if there are none, or none that make sense.
    pub(super) fn read(file: &Path) -> Self {
        std::fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|s| PORTS.contains(&s.port))
            .unwrap_or_default()
    }

    pub(super) fn write(self, file: &Path) -> std::io::Result<()> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(file, serde_json::to_string(&self)?)
    }

    /// Keeps the settings for the next start and for the bridge.
    pub(crate) fn keep(self) -> std::io::Result<()> {
        match file() {
            Some(file) if given_port().is_none() => self.write(&file),
            _ => Ok(()),
        }
    }
}

/// The port the environment sets, if it does.
pub(crate) fn given_port() -> Option<u16> {
    std::env::var(PORT_VARIABLE).ok()?.parse().ok()
}

fn file() -> Option<PathBuf> {
    // Tests leave the settings of the program in use alone.
    if cfg!(test) {
        return None;
    }
    eframe::storage_dir("Petri Illustrator").map(|d| d.join("mcp.json"))
}

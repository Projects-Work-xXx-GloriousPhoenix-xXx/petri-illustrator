//! Templates offered online: read from the public table of the site (`supabase/library.sql`).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use petri_core::{ArcKindRegistry, Template};
use serde::Deserialize;

use super::file;

/// The site's database and the key every visitor of it has (as in `library/config.js`): they may
/// only read.
const ADDRESS: &str = "https://tzmrwcevnoiwccxzsgkr.supabase.co";
const KEY: &str = "sb_publishable_GIjIGtGO1LCDUDb2pKLCUg_jpOyiawo";
/// Another address to read from, for trying the program out.
const ADDRESS_VARIABLE: &str = "PETRI_ILLUSTRATOR_TEMPLATES";

const PATIENCE: Duration = Duration::from_secs(20);
const LARGEST: u64 = 64 * 1024 * 1024;

/// A template offered online, with those it is made of.
pub(super) struct Offer {
    pub(super) name: String,
    pub(super) description: String,
    /// The template itself last; or why it cannot be read.
    pub(super) templates: Result<Vec<Template>, String>,
    /// Its picture, once drawn, and whether for a dark window; `None` in it: nothing to show.
    pub(super) picture: Option<(bool, Option<egui::TextureHandle>)>,
}

impl std::fmt::Debug for Offer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Offer")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The offers once they are read, or why they could not be.
type Answer = Result<Vec<Offer>, String>;

#[derive(Debug)]
pub(super) struct Online {
    /// Put there by the thread that reads.
    arriving: Arc<Mutex<Option<Answer>>>,
    pub(super) answer: Option<Answer>,
    pub(super) search: String,
}

impl Online {
    /// Starts reading the offers, apart from the window.
    pub(super) fn read(ctx: &egui::Context) -> Self {
        let arriving = Arc::new(Mutex::new(None));
        let (place, ctx) = (arriving.clone(), ctx.clone());
        std::thread::spawn(move || {
            let address = std::env::var(ADDRESS_VARIABLE).unwrap_or_else(|_| ADDRESS.to_owned());
            let answer =
                fetch(&address).and_then(|text| offers(&text, &ArcKindRegistry::with_builtins()));
            if let Ok(mut place) = place.lock() {
                *place = Some(answer);
            }
            ctx.request_repaint();
        });
        Self {
            arriving,
            answer: None,
            search: String::new(),
        }
    }

    pub(super) fn receive(&mut self) {
        if self.answer.is_none()
            && let Ok(mut arrived) = self.arriving.lock()
        {
            self.answer = arrived.take();
        }
    }
}

fn fetch(address: &str) -> Result<String, String> {
    use ureq::tls::{RootCerts, TlsConfig};
    // The certificates the system trusts: also those of a company's or an antivirus's own.
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(PATIENCE))
        .tls_config(tls)
        .build()
        .into();
    let mut answer = agent
        .get(format!(
            "{address}/rest/v1/library_templates?select=name,description,file&order=name"
        ))
        .header("apikey", KEY)
        .call()
        .map_err(|e| e.to_string())?;
    (answer.body_mut().with_config().limit(LARGEST))
        .read_to_string()
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct Row {
    name: String,
    description: String,
    file: serde_json::Value,
}

pub(super) fn offers(text: &str, registry: &ArcKindRegistry) -> Answer {
    let rows: Vec<Row> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let offer = |row: Row| Offer {
        templates: file::read(&row.file.to_string(), registry).and_then(
            |templates| match templates.last() {
                Some(t) if t.name == row.name => Ok(templates),
                _ => Err("not a file of a template library".to_owned()),
            },
        ),
        name: row.name,
        description: row.description,
        picture: None,
    };
    Ok(rows.into_iter().map(offer).collect())
}

//! New versions of the program: asks GitHub which release is the latest, and on the user's word
//! puts it in the place of the running program.

mod archive;
#[cfg(test)]
mod tests;
mod window;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use eframe::egui;
use serde::Deserialize;

use crate::web::agent;

const LATEST: &str = "https://api.github.com/repos/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest";
/// Where a person finds the releases.
const PAGE: &str =
    "https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest";
/// Another address to ask, for trying the program out.
const ADDRESS_VARIABLE: &str = "PETRI_ILLUSTRATOR_UPDATES";
const PATIENCE: Duration = Duration::from_secs(20);
const DOWNLOAD_PATIENCE: Duration = Duration::from_secs(20 * 60);
const LARGEST: u64 = 256 * 1024 * 1024;

/// The archive of a release for this system and the program in it; `None` where the program cannot
/// put a new one in its own place (on macOS it is a signed folder).
const PACKAGE: Option<(&str, &str)> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some((
        "petri-illustrator-windows-x64.zip",
        "petri-illustrator-windows-x64/petri-illustrator.exe",
    ))
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some((
        "petri-illustrator-linux-x64.tar.gz",
        "petri-illustrator-linux-x64/petri-illustrator",
    ))
} else {
    None
};

/// The program to start once this one has closed.
static NEXT: OnceLock<PathBuf> = OnceLock::new();

/// A release as GitHub tells of it.
#[derive(Debug, Clone, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// `sha256:…` of the file.
    digest: Option<String>,
}

impl Release {
    fn version(&self) -> &str {
        self.tag_name.trim_start_matches('v')
    }

    /// Its archive for this system, if the program can take it in.
    fn package(&self) -> Option<&Asset> {
        let (name, _) = PACKAGE?;
        (self.assets.iter()).find(|a| a.name == name && a.digest.is_some())
    }
}

/// The numbers of a version such as `1.4.0`; `None` for one still being tried out.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse().ok();
    let all = [next()?, next()?, next()?];
    parts.next().is_none().then_some(all)
}

fn newer(version: &str, than: &str) -> bool {
    numbers(version)
        .zip(numbers(than))
        .is_some_and(|(a, b)| a > b)
}

#[derive(Debug, Default)]
enum Step {
    #[default]
    None,
    /// Asking which release is the latest.
    Asking,
    /// The user asked, and this is the latest.
    Latest,
    /// The user asked, and there was no answer.
    Silent(String),
    Found,
    /// So many bytes are here.
    Loading(Arc<AtomicU64>),
    /// The new program is in the place of this one.
    Ready(PathBuf),
    Failed(String),
}

enum News {
    Answer(Result<Release, String>),
    Installed(Result<PathBuf, String>),
}

/// What is known of a newer version.
#[derive(Default)]
pub(crate) struct Updates {
    /// Whether to look for one when the program starts.
    pub(crate) at_start: bool,
    release: Option<Release>,
    step: Step,
    open: bool,
    /// Put there by the thread at work.
    arriving: Arc<Mutex<Option<News>>>,
    /// Closing in order to start the new version.
    restarting: bool,
}

impl std::fmt::Debug for Updates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Updates")
            .field("step", &self.step)
            .finish_non_exhaustive()
    }
}

impl Updates {
    /// Asks for the latest release, apart from the window; `asked` by the user, who then gets an
    /// answer in any case.
    pub(crate) fn look(&mut self, ctx: &egui::Context, asked: bool) {
        self.open |= asked;
        if !matches!(self.step, Step::None | Step::Latest | Step::Silent(_)) {
            return;
        }
        self.step = Step::Asking;
        self.start(ctx, || {
            let address = std::env::var(ADDRESS_VARIABLE).unwrap_or_else(|_| LATEST.to_owned());
            News::Answer(latest(&address))
        });
    }

    fn start(&self, ctx: &egui::Context, work: impl FnOnce() -> News + Send + 'static) {
        let (place, ctx) = (self.arriving.clone(), ctx.clone());
        std::thread::spawn(move || {
            let news = work();
            if let Ok(mut place) = place.lock() {
                *place = Some(news);
            }
            ctx.request_repaint();
        });
    }

    fn receive(&mut self) {
        let news = self.arriving.lock().ok().and_then(|mut news| news.take());
        match news {
            None => {}
            Some(News::Answer(Ok(release))) => {
                if newer(release.version(), env!("CARGO_PKG_VERSION")) {
                    self.release = Some(release);
                    self.step = Step::Found;
                } else {
                    self.step = Step::Latest;
                }
            }
            Some(News::Answer(Err(e))) => self.step = Step::Silent(e),
            Some(News::Installed(Ok(program))) => self.step = Step::Ready(program),
            Some(News::Installed(Err(e))) => self.step = Step::Failed(e),
        }
    }

    /// Downloads the new version and puts it in the place of this one.
    fn install(&mut self, ctx: &egui::Context) {
        let Some(asset) = self.release.as_ref().and_then(Release::package).cloned() else {
            return;
        };
        let here = Arc::new(AtomicU64::new(0));
        self.step = Step::Loading(here.clone());
        self.start(ctx, move || {
            News::Installed(
                download(&asset, &here)
                    .and_then(|archive| unpack(&archive))
                    .and_then(|program| {
                        let own = std::env::current_exe().map_err(|e| e.to_string())?;
                        put_in_place(&program, &own).map_err(|e| e.to_string())?;
                        Ok(own)
                    }),
            )
        });
    }

    /// Once the window closes for it, says what to start after this program.
    pub(crate) fn closing(&self) {
        if let (true, Step::Ready(program)) = (self.restarting, &self.step) {
            let _ = NEXT.set(program.clone());
        }
    }
}

fn latest(address: &str) -> Result<Release, String> {
    let mut answer = agent(PATIENCE)
        .get(address)
        .header("accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    let text = (answer.body_mut().read_to_string()).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// The bytes of `asset`, which are those its release was made with; `here` counts them.
fn download(asset: &Asset, here: &AtomicU64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut answer = agent(DOWNLOAD_PATIENCE)
        .get(&asset.browser_download_url)
        .call()
        .map_err(|e| e.to_string())?;
    let mut reader = answer.body_mut().with_config().limit(LARGEST).reader();
    let mut all = Vec::new();
    let mut part = vec![0; 64 * 1024];
    loop {
        let read = reader.read(&mut part).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        all.extend_from_slice(&part[..read]);
        here.store(all.len() as u64, Ordering::Relaxed);
    }
    if is_whole(&all, asset.digest.as_deref()) {
        Ok(all)
    } else {
        Err("the downloaded file is not the one released (its checksum differs)".to_owned())
    }
}

fn is_whole(bytes: &[u8], digest: Option<&str>) -> bool {
    let sum = ring::digest::digest(&ring::digest::SHA256, bytes);
    let sum: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    digest.and_then(|d| d.strip_prefix("sha256:")) == Some(sum.as_str())
}

/// The program in the archive of a release for this system.
fn unpack(archive: &[u8]) -> Result<Vec<u8>, String> {
    let program = PACKAGE.and_then(|(name, path)| {
        if name.ends_with(".zip") {
            archive::from_zip(archive, path)
        } else {
            archive::from_tar_gz(archive, path)
        }
    });
    program.ok_or_else(|| "the program is not in the downloaded archive".to_owned())
}

/// `own` with `end` after its whole name.
fn beside(own: &Path, end: &str) -> PathBuf {
    let mut name = own.file_name().unwrap_or_default().to_owned();
    name.push(end);
    own.with_file_name(name)
}

/// What the program replaced is called: one still running cannot be removed.
fn old_names(own: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    (0..10).map(move |n| beside(own, &format!(".old{n}")))
}

/// Writes `program` in the place of the one at `own`, which may be running: that is renamed.
fn put_in_place(program: &[u8], own: &Path) -> std::io::Result<()> {
    let new = beside(own, ".new");
    let done = exchange(program, &new, own);
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

fn exchange(program: &[u8], new: &Path, own: &Path) -> std::io::Result<()> {
    std::fs::write(new, program)?;
    std::fs::set_permissions(new, std::fs::metadata(own)?.permissions())?;
    remove_old(own);
    let old = (old_names(own).find(|p| !p.exists()))
        .ok_or_else(|| std::io::Error::other("too many old versions are still running"))?;
    std::fs::rename(own, &old)?;
    if let Err(e) = std::fs::rename(new, own) {
        // Back to how it was.
        std::fs::rename(&old, own)?;
        return Err(e);
    }
    Ok(())
}

/// Removes the versions replaced that run no more.
fn remove_old(own: &Path) {
    for old in old_names(own).filter(|p| p.exists()) {
        let _ = std::fs::remove_file(old);
    }
}

/// Removes what an update left beside the program: the version that started this one is still
/// closing.
pub(crate) fn tidy() {
    let Ok(own) = std::env::current_exe() else {
        return;
    };
    std::thread::spawn(move || {
        for _ in 0..10 {
            remove_old(&own);
            if old_names(&own).all(|p| !p.exists()) {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Starts the new version, if the window was closed for it.
pub(crate) fn start_next() {
    if let Some(program) = NEXT.get()
        && let Err(e) = std::process::Command::new(program).spawn()
    {
        eprintln!("{}: {e}", program.display());
    }
}

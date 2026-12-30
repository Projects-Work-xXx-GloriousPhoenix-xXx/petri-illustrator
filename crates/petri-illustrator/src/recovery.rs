//! Unsaved work kept outside its file, for when the program ends without asking about it: a
//! crash, the computer switched off, the process ended.
//!
//! Each running program writes its unsaved net to a file of its own in the recovery folder and
//! holds a lock beside it, which the system lets go of however the program ends. A net whose lock
//! is free has no program any more: the next one started offers it.

pub(crate) mod window;
pub(crate) mod writing;

#[cfg(test)]
mod tests;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use petri_core::Net;

use crate::app::App;

/// How long after a change the net is written.
const DELAY: Duration = Duration::from_secs(3);

/// Where the nets are kept instead of the program's own folder: for trying the program out beside
/// the one in use.
const FOLDER_VARIABLE: &str = "PETRI_ILLUSTRATOR_RECOVERY";

/// What is written: the net, as in a native file, and the file it belongs to.
#[derive(serde::Serialize, serde::Deserialize)]
struct Written {
    file: Option<PathBuf>,
    net: String,
}

/// A net that a program ended without saving.
#[derive(Debug)]
pub(crate) struct Found {
    at: PathBuf,
    /// Held so that no other program offers it too.
    _lock: File,
    pub(crate) net: Net,
    /// Its file, unless that was changed since.
    pub(crate) file: Option<PathBuf>,
    pub(crate) when: SystemTime,
}

/// The place of this program in the recovery folder.
#[derive(Debug)]
struct Own {
    at: PathBuf,
    _lock: File,
}

#[derive(Debug, Default)]
pub(crate) struct Recovery {
    own: Option<Own>,
    /// The net and its file as last written.
    written: Option<(Net, Option<PathBuf>)>,
    /// When the change seen last is to be written.
    due: Option<std::time::Instant>,
    /// What to offer.
    pub(crate) found: Vec<Found>,
}

fn lock_of(at: &Path) -> PathBuf {
    at.with_extension("lock")
}

/// The lock beside `at`, if no other program holds it.
fn lock(at: &Path) -> Option<File> {
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_of(at))
        .ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// The nets in `folder` whose programs are gone, newest first.
fn abandoned(folder: &Path) -> Vec<Found> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<Found> = files
        .map(|f| f.path())
        .filter(|at| at.extension().is_some_and(|e| e == "json"))
        .filter_map(|at| {
            let lock = lock(&at)?;
            let when = std::fs::metadata(&at).and_then(|m| m.modified()).ok()?;
            let written: Written =
                serde_json::from_str(&std::fs::read_to_string(&at).ok()?).ok()?;
            let net = petri_io::from_json(&written.net).ok()?;
            // Saved since by another program: what is kept here must not replace that by a mere
            // Ctrl+S.
            let newer = |file: &PathBuf| {
                std::fs::metadata(file)
                    .and_then(|m| m.modified())
                    .is_ok_and(|changed| changed > when)
            };
            Some(Found {
                at,
                _lock: lock,
                net,
                file: written.file.filter(|f| !newer(f)),
                when,
            })
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.when));
    found
}

/// Deletes the net kept at `at`. Its lock file goes too where the system lets a file in use go,
/// else with the next [`tidy`].
fn delete(at: &Path) {
    let _ = std::fs::remove_file(at);
    let _ = std::fs::remove_file(lock_of(at));
}

/// Deletes the locks of programs that left no net.
fn tidy(folder: &Path) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let at = file.path();
        if at.extension().is_some_and(|e| e == "lock")
            && !at.with_extension("json").exists()
            && lock(&at).is_some()
        {
            let _ = std::fs::remove_file(&at);
        }
    }
}

impl Recovery {
    /// Starts keeping nets in `folder`; with `offer`, also looks for those left there.
    fn start(folder: &Path, offer: bool) -> Self {
        if std::fs::create_dir_all(folder).is_err() {
            return Self::default();
        }
        tidy(folder);
        let started = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        // Of several in one process, as in the tests, each has a name of its own even when they
        // start at the same moment.
        static STARTED: AtomicU32 = AtomicU32::new(0);
        let nth = STARTED.fetch_add(1, Ordering::Relaxed);
        let at = folder.join(format!("{started}-{}-{nth}.json", std::process::id()));
        Self {
            found: if offer { abandoned(folder) } else { Vec::new() },
            own: lock(&at).map(|lock| Own { at, _lock: lock }),
            ..Self::default()
        }
    }

    /// Deletes what this program has written: the net is saved, or not wanted.
    fn forget(&mut self) {
        self.due = None;
        if self.written.take().is_some()
            && let Some(own) = &self.own
        {
            let _ = std::fs::remove_file(&own.at);
        }
    }

    /// Writes `net` of `file` unless it is as last written; whether it is kept now.
    fn write(&mut self, net: Net, file: Option<PathBuf>) -> bool {
        self.due = None;
        let Some(own) = &self.own else {
            return false;
        };
        let now = (net, file);
        if self.written.as_ref() == Some(&now) {
            return true;
        }
        let kept = petri_io::to_json(&now.0)
            .ok()
            .and_then(|net| {
                let file = now.1.clone();
                serde_json::to_string(&Written { file, net }).ok()
            })
            .is_some_and(|text| writing::write(&own.at, &text).is_ok());
        // Not tried again before the next change, also if it could not be written.
        self.written = Some(now);
        kept
    }
}

impl App {
    /// Keeps unsaved work from now on; with `offer`, offers what earlier programs left.
    pub(crate) fn start_recovery(&mut self, offer: bool) {
        let folder = std::env::var_os(FOLDER_VARIABLE)
            .map(PathBuf::from)
            .or_else(|| eframe::storage_dir("Petri Illustrator").map(|d| d.join("recovery")));
        if let Some(folder) = folder {
            self.recovery = Recovery::start(&folder, offer);
            self.keep_runs_in(folder.join("runs"));
        }
    }

    /// Writes unsaved work a moment after it changed; forgets it once saved. The time to the next
    /// look, if one is needed.
    pub(crate) fn keep_unsaved(&mut self) -> Option<Duration> {
        self.recovery.own.as_ref()?;
        if !self.unsaved() {
            self.recovery.forget();
            return None;
        }
        let document = self.document();
        let file = self.file().map(Path::to_path_buf);
        if (self.recovery.written.as_ref()).is_some_and(|(net, of)| *net == document && *of == file)
        {
            self.recovery.due = None;
            return None;
        }
        let now = std::time::Instant::now();
        let due = *self.recovery.due.get_or_insert(now + DELAY);
        if now < due {
            return Some(due - now);
        }
        self.recovery.write(document, file);
        None
    }

    /// The program ends as it should: what is unsaved then is not wanted.
    pub(crate) fn end_recovery(&mut self) {
        self.recovery.forget();
        if let Some(own) = self.recovery.own.take() {
            let at = own.at.clone();
            drop(own);
            delete(&at);
        }
    }

    /// Opens the net number `i` of those found, unsaved; the others are offered next time.
    pub(crate) fn restore(&mut self, i: usize) {
        if i >= self.recovery.found.len() {
            return;
        }
        let found = self.recovery.found.swap_remove(i);
        self.recovery.found.clear();
        self.load_unsaved(found.net, found.file);
        // It is written as this program's before the old one goes.
        let document = self.document();
        let file = self.file().map(Path::to_path_buf);
        if self.recovery.write(document, file) {
            delete(&found.at);
        }
    }

    /// Deletes the net number `i` of those found.
    pub(crate) fn discard(&mut self, i: usize) {
        if i < self.recovery.found.len() {
            delete(&self.recovery.found.remove(i).at);
        }
    }
}

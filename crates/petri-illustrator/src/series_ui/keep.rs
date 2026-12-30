//! Results of a series that outlive the program: the last ones of each net are kept in the
//! program's folder and come back with the net; any can be saved to a file and opened from it.

use super::results::Results;
use super::{SeriesWindow, file, search};
use crate::app::{App, Mode, Pending};
use crate::i18n::{tr, trf};
use crate::recovery::{window::ago, writing};
use crate::tools_ui::quiet_button;
use eframe::egui;
use petri_core::Net;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;

const EXTENSION: &str = "runs";
/// The most the kept results of all nets take; of more, the oldest go.
const MOST_BYTES: u64 = 1 << 30;

/// Where results are kept, and the work on that.
#[derive(Debug, Default)]
pub(crate) struct Keeping {
    folder: Option<PathBuf>,
    writing: Option<JoinHandle<Result<(), String>>>,
}

/// Results being read.
#[derive(Debug)]
pub(super) struct Reading {
    /// From a file the user chose, and not those kept of the net.
    chosen: bool,
    outcome: mpsc::Receiver<Result<Results, String>>,
}

impl Reading {
    fn start(path: PathBuf, chosen: bool) -> Self {
        let (give, outcome) = mpsc::channel();
        std::thread::spawn(move || {
            let read = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|all| file::read(&all));
            let _ = give.send(read);
        });
        Self { chosen, outcome }
    }
}

/// The file in `folder` for the results of the net in the file `net`.
fn place_of(folder: &Path, net: &Path) -> PathBuf {
    let whole = net.canonicalize().unwrap_or_else(|_| net.to_path_buf());
    // The same in every version of the program (FNV-1a).
    let number = (whole.to_string_lossy().bytes()).fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    folder.join(format!("{number:016x}.{EXTENSION}"))
}

/// Deletes the oldest results over `most` bytes, but not those in `newest`.
fn tidy(folder: &Path, newest: &Path, most: u64) {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<_> = (files.map(|f| f.path()))
        .filter(|at| at.extension().is_some_and(|e| e == EXTENSION))
        .filter_map(|at| {
            let about = std::fs::metadata(&at).ok()?;
            Some((at == newest, about.modified().ok()?, about.len(), at))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse((f.0, f.1)));
    let mut size = 0;
    for (is_newest, _, bytes, at) in files {
        size += bytes;
        if size > most && !is_newest {
            let _ = std::fs::remove_file(at);
        }
    }
}

/// Whether the nodes and colours of the nets are the same, so that what is told of one can be told
/// of the other.
fn same_nodes(a: &Net, b: &Net) -> bool {
    let names = |net: &Net| {
        let places = net.places.iter().map(|p| (p.name.clone(), p.reference));
        let colours = net.colours.iter().map(|c| c.name.clone());
        (places.collect::<Vec<_>>(), colours.collect::<Vec<_>>())
    };
    let transitions =
        |net: &Net| -> Vec<String> { net.transitions.iter().map(|t| t.name.clone()).collect() };
    names(a) == names(b) && transitions(a) == transitions(b)
}

/// What of `net` a run depends on, with the parameters `names` at `at`.
fn model(app: &App, net: &Net, names: &[String], at: &[f64]) -> Option<Net> {
    let nets = search::nets(net, names, &[at.to_vec()], &app.registry);
    let mut net = nets.ok()?.pop()?;
    let plain = Net::default();
    let node = crate::diagram::place_id(0);
    let mut looks = Net::default();
    looks.add_place("", 0);
    looks.add_transition("", 0);
    let transition = looks.transitions.remove(0);
    let place = looks[node].clone();
    for p in &mut net.places {
        (p.position, p.line) = (place.position, place.line.clone());
        (p.layouts, p.label) = (place.layouts.clone(), place.label);
        p.color = place.color;
        p.name.clear();
    }
    for t in &mut net.transitions {
        (t.position, t.orientation) = (transition.position, transition.orientation);
        (t.layouts, t.label) = (transition.layouts.clone(), transition.label);
        (t.color, t.role) = (transition.color, None);
        t.name.clear();
    }
    for a in &mut net.arcs {
        (a.bends, a.color, a.order) = (Default::default(), None, 0);
    }
    for o in &mut net.objects {
        (o.collapsed, o.rotation, o.folded_offset) = (false, 0.0, None);
        (o.template, o.role) = (None, None);
        o.name.clear();
    }
    net.name.clear();
    net.templates.clear();
    net.symbols.clear();
    net.token_times.clear();
    net.views.clear();
    net.crossings.clear();
    net.view = plain.view;
    Some(net)
}

impl SeriesWindow {
    /// The results as they were, with all that was asked for.
    fn show(&mut self, results: Arc<Results>) {
        if let Some(setup) = &results.setup {
            self.axes.clone_from(&setup.axes);
            self.columns.clone_from(&setup.columns);
            (self.runs, self.wanted) = (setup.runs, setup.wanted);
        }
        (self.slice, self.view, self.shown) = (None, None, 0);
        self.problem = None;
        self.results = Some(results);
    }

    /// Whose results these are; whether to open the net of the others there are.
    pub(super) fn about_results(&self, ui: &mut egui::Ui, changed: bool) -> bool {
        if let Some(setup) = self.results.as_ref().and_then(|r| r.setup.as_ref()) {
            ui.weak(trf!(
                "These runs are of {when}: warm-up {warmup}, until {end}, seed {seed}.",
                when = ago(setup.when),
                warmup = setup.warmup,
                end = setup.end,
                seed = setup.seed
            ));
            if changed {
                let text = tr("The net has changed since these runs.");
                ui.colored_label(ui.visuals().warn_fg_color, text);
            }
        }
        if self.other.is_none() {
            return false;
        }
        ui.horizontal_wrapped(|ui| {
            let text = tr("There are results of a net with other places or transitions.");
            ui.colored_label(ui.visuals().warn_fg_color, text);
            quiet_button(ui, true, tr("Open that net")).clicked()
        })
        .inner
    }
}

impl App {
    /// Keeps results in `folder` from now on.
    pub(crate) fn keep_runs_in(&mut self, folder: PathBuf) {
        self.keeping.folder = Some(folder);
    }

    /// Writes the results of the net to the program's folder, if its file is known and they are
    /// not there yet.
    pub(crate) fn keep_runs(&mut self) {
        let (Some(folder), Some(net)) = (self.keeping.folder.clone(), self.file()) else {
            return;
        };
        let at = place_of(&folder, net);
        let Some(results) = self.series.results.clone() else {
            return;
        };
        if !self.series.to_keep || self.series.kept_at.as_ref() == Some(&at) {
            return;
        }
        self.series.kept_at = Some(at.clone());
        let before = self.keeping.writing.take();
        self.keeping.writing = Some(std::thread::spawn(move || {
            if let Some(before) = before {
                let _ = before.join();
            }
            let all = file::write(&results).ok_or("")?;
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            writing::write(&at, all).map_err(|e| e.to_string())?;
            tidy(&folder, &at, MOST_BYTES);
            Ok(())
        }));
    }

    /// Waits until the results are written: the program ends.
    pub(crate) fn finish_keeping(&mut self) {
        if let Some(writing) = self.keeping.writing.take() {
            let _ = writing.join();
        }
    }

    /// Begins to read what is kept of the net just opened.
    pub(crate) fn look_for_runs(&mut self) {
        let (Some(folder), Some(net)) = (&self.keeping.folder, self.file()) else {
            return;
        };
        let at = place_of(folder, net);
        // Those of this net may be being written now.
        if self.keeping.writing.is_some() {
            self.finish_keeping();
        }
        if at.exists() {
            self.series.kept_at = Some(at.clone());
            self.series.reading = Some(Reading::start(at, false));
        }
    }

    /// Takes the results that were read, and tells what went wrong.
    pub(super) fn receive_kept(&mut self) {
        if (self.keeping.writing.as_ref()).is_some_and(JoinHandle::is_finished)
            && let Some(Ok(Err(e))) = self.keeping.writing.take().map(JoinHandle::join)
        {
            self.error(trf!("Could not keep the results of the runs: {e}", e));
        }
        let Some(reading) = &self.series.reading else {
            return;
        };
        let read = match reading.outcome.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => None,
            Ok(read) => Some(read),
        };
        let chosen = reading.chosen;
        self.series.reading = None;
        match read {
            // The user has begun others meanwhile.
            Some(Ok(_))
                if !chosen && (self.series.results.is_some() || self.series.job.is_some()) => {}
            Some(Ok(results)) => {
                let results = Arc::new(results);
                if self.tab.is_none() && same_nodes(&results.net, &self.document()) {
                    self.show_runs(results);
                    // Those chosen have a file of their own.
                    self.series.to_keep = !chosen;
                } else {
                    self.series.other = Some(results);
                }
            }
            Some(Err(e)) if chosen => self.series.problem = Some(e),
            _ => {}
        }
    }

    /// Shows `results` of the open net.
    fn show_runs(&mut self, results: Arc<Results>) {
        // The columns are of the ways of tokens measured then, by their numbers.
        let mut times = results.net.token_times.clone();
        for time in &self.net.token_times {
            if !times.contains(time) {
                times.push(time.clone());
            }
        }
        self.net.token_times = times;
        if let Some(setup) = &results.setup {
            (self.sim.end, self.sim.warmup) = (setup.end, setup.warmup);
            self.sim.seed = setup.seed;
        }
        self.series.show(results);
        self.points_are_others();
    }

    /// Opens the net of the results that are not of this one, with them.
    pub(crate) fn open_net_of_runs(&mut self) {
        let Some(results) = self.series.other.take() else {
            return;
        };
        self.load_new(results.net.clone());
        self.set_mode(Mode::Simulate);
        self.show_runs(results);
        (self.series.open, self.series.to_keep) = (true, true);
    }

    /// Whether the net is not the one the results shown are of, but for its looks.
    pub(super) fn changed_since_runs(&mut self) -> bool {
        let Some(results) = self.series.results.clone() else {
            return false;
        };
        let document = self.document();
        // Asked every frame.
        if let Some((of, known, changed)) = &self.series.compared
            && Arc::ptr_eq(of, &results)
            && *known == document
        {
            return *changed;
        }
        let names = &results.parameters;
        let at = &results.points[0].at;
        let changed = model(self, &document, names, at) != model(self, &results.net, names, at);
        self.series.compared = Some((results, document, changed));
        changed
    }

    /// Asks for a file and writes the results there; `None` if the user changed their mind.
    pub(super) fn save_runs(&self) -> Option<Result<PathBuf, String>> {
        let results = self.series.results.as_ref()?;
        let path = rfd::FileDialog::new()
            .add_filter(tr("Results of a series of runs"), &[EXTENSION])
            .set_file_name(crate::export::file_name(&[&results.net.name], EXTENSION))
            .save_file()?;
        let all = file::write(results)?;
        let written = writing::write(&path, all).map_err(|e| e.to_string());
        Some(written.map(|()| path))
    }

    /// Asks for a file of results and begins to read it.
    pub(super) fn open_runs(&mut self) {
        let path = rfd::FileDialog::new()
            .add_filter(tr("Results of a series of runs"), &[EXTENSION])
            .pick_file();
        if let Some(path) = path {
            self.read_runs(path);
        }
    }

    pub(super) fn read_runs(&mut self, path: PathBuf) {
        self.series.reading = Some(Reading::start(path, true));
    }

    /// Asks what to do with unsaved changes, if there are any, and opens the net of the results.
    pub(super) fn ask_for_net_of_runs(&mut self, ctx: &egui::Context) {
        self.request(ctx, Pending::NetOfRuns);
    }
}

#[cfg(test)]
mod tests;

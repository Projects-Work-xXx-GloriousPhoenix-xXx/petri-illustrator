//! The results of a series as a file: packed, first a line of JSON with the net and what was run,
//! then the numbers as they are in memory.

use super::Quantity;
use super::results::{Results, Setup};
use super::search::{Found, Goal, Point};
use crate::i18n::tr;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use petri_core::ArcKindRegistry;
use petri_sim::{Collected, Estimate};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::io::{Read as _, Write};

const FORMAT: &str = "petri-illustrator-runs";
const VERSION: u32 = 1;

/// The most a file holds when it is unpacked, against one made to fill the memory.
const MOST_BYTES: u64 = 4 << 30;
/// The most times of tokens written altogether, and in one list; those of the best point are
/// written all.
const MOST_VALUES: usize = 8_000_000;
const MOST_IN_A_LIST: usize = 10_000;

#[derive(Deserialize)]
struct Tag {
    format: String,
    version: u32,
}

#[derive(Serialize, Deserialize)]
struct Head<'a> {
    format: String,
    version: u32,
    /// As in a native file.
    net: String,
    setup: Setup,
    parameters: Vec<String>,
    goal: Option<Goal>,
    found: Option<Found>,
    points: Cow<'a, [Point]>,
    quantities: Vec<Quantity>,
}

/// The file of `results`; nothing if they are not those of a window.
pub(super) fn write(results: &Results) -> Option<Vec<u8>> {
    let known = results.known();
    let head = Head {
        format: FORMAT.to_owned(),
        version: VERSION,
        net: petri_io::to_json(&results.net).ok()?,
        setup: results.setup.clone()?,
        parameters: results.parameters.clone(),
        goal: results.goal,
        found: results.found,
        points: Cow::Borrowed(&results.points),
        quantities: known.iter().map(|(quantity, _)| *quantity).collect(),
    };
    let mut to = Writer(GzEncoder::new(Vec::new(), Compression::fast()));
    to.0.write_all(&serde_json::to_vec(&head).ok()?).ok()?;
    to.0.write_all(b"\n").ok()?;
    for (_, of) in &known {
        for e in of.iter() {
            to.count(e.runs)?;
            to.numbers(&[e.mean, e.deviation, e.error])?;
        }
    }
    let lists: usize = (results.points.iter())
        .flat_map(|p| p.collected.iter().map(Vec::len))
        .sum();
    let most = (MOST_VALUES / lists.max(1)).clamp(1, MOST_IN_A_LIST);
    for (i, point) in results.points.iter().enumerate() {
        let best = results.found.map_or(i == 0, |f| f.best == i);
        to.count(point.collected.len())?;
        for ways in &point.collected {
            to.count(ways.len())?;
            for times in ways {
                let mut times = times.clone();
                if !best {
                    times.thin(most);
                }
                to.0.write_all(&times.count().to_le_bytes()).ok()?;
                to.numbers(&times.parts())?;
                to.count(times.values().len())?;
                to.numbers(times.values())?;
            }
        }
    }
    to.0.finish().ok()
}

/// Reads such a file, or tells what is wrong with it.
pub(super) fn read(file: &[u8]) -> Result<Results, String> {
    let mut all = Vec::new();
    let other = || tr("This is not a file of results of a series").to_owned();
    (GzDecoder::new(file).take(MOST_BYTES))
        .read_to_end(&mut all)
        .map_err(|_| other())?;
    let end = (all.iter().position(|b| *b == b'\n')).ok_or_else(other)?;
    let tag: Tag = serde_json::from_slice(&all[..end]).map_err(|_| other())?;
    if tag.format != FORMAT {
        return Err(other());
    }
    if tag.version > VERSION {
        return Err(tr("The results are of a newer version of the program").to_owned());
    }
    contents(&all[..end], &all[end + 1..])
        .ok_or_else(|| tr("The file of the results is damaged").to_owned())
}

fn contents(head: &[u8], numbers: &[u8]) -> Option<Results> {
    let head: Head = serde_json::from_slice(head).ok()?;
    let net = petri_io::from_json(&head.net).ok()?;
    net.validate(&ArcKindRegistry::with_builtins()).ok()?;
    let mut points = head.points.into_owned();
    // Nothing is out of its place, so that what shows them need not look.
    let places = net.places.len();
    let n = head.parameters.len();
    let sound = (net.token_times.iter())
        .flat_map(|t| [t.from, t.to])
        .all(|p| (p.0 as usize) < places)
        && !points.is_empty()
        && (points.iter())
            .all(|p| p.at.len() == n && p.areas.iter().chain([&p.steps]).all(|s| s.len() == n))
        && head.found.is_none_or(|f| f.best < points.len())
        && (head.quantities.iter())
            .chain(head.goal.as_ref().map(|g| &g.quantity))
            .chain(&head.setup.columns)
            .all(|q| q.exists(&net));
    if !sound {
        return None;
    }
    let mut from = Reader(numbers);
    let mut known = Vec::new();
    for quantity in head.quantities {
        let of: Option<Vec<Estimate>> = (points.iter())
            .map(|_| {
                let runs = from.count()?;
                let [mean, deviation, error] = from.numbers()?;
                Some(Estimate {
                    runs,
                    mean,
                    deviation,
                    error,
                })
            })
            .collect();
        known.push((quantity, of?));
    }
    for point in &mut points {
        for _ in 0..from.length()? {
            let mut ways = Vec::new();
            for _ in 0..from.length()? {
                let count = from.whole()?;
                let parts = from.numbers()?;
                let values: Option<Vec<f64>> = (0..from.length()?)
                    .map(|_| from.numbers::<1>().map(|[v]| v).filter(|v| v.is_finite()))
                    .collect();
                ways.push(Collected::from_parts(count, parts, values?));
            }
            point.collected.push(ways);
        }
    }
    let mut results = Results::new(net, head.parameters, points, head.goal, head.found);
    results.setup = Some(head.setup);
    Some(results.with_known(known))
}

struct Writer(GzEncoder<Vec<u8>>);

impl Writer {
    fn count(&mut self, n: usize) -> Option<()> {
        self.0.write_all(&(n as u64).to_le_bytes()).ok()
    }

    fn numbers(&mut self, all: &[f64]) -> Option<()> {
        all.iter()
            .try_for_each(|v| self.0.write_all(&v.to_le_bytes()).ok())
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn whole(&mut self) -> Option<u64> {
        let (first, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(u64::from_le_bytes(*first))
    }

    fn count(&mut self) -> Option<usize> {
        usize::try_from(self.whole()?).ok()
    }

    /// How many things follow: no more than there is room for.
    fn length(&mut self) -> Option<usize> {
        self.count().filter(|n| *n <= self.0.len())
    }

    fn numbers<const N: usize>(&mut self) -> Option<[f64; N]> {
        let mut all = [0.0; N];
        for value in &mut all {
            *value = f64::from_bits(self.whole()?);
        }
        Some(all)
    }
}

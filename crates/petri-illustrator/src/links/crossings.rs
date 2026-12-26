//! Where lines cross, and how the crossing is drawn.

use super::{Line, drawing};
use crate::diagram::ArcPath;
use crate::i18n::tr;
use crate::{diagram, geometry};
use eframe::egui::{Pos2, Vec2};
use petri_core::{CrossingStyle, LineId, Net};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;

/// How high a line rises over a line it crosses.
pub(super) const HOP: f32 = 6.0;

/// No hop this near the ends of a line, room for its arrowhead.
const HOP_END: f32 = 16.0;

/// Above this many pieces of lines the hops are left out: they could not be told apart.
const MOST_PIECES: usize = 4000;

/// A line with arcs over the lines it crosses.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Hopped {
    pub(crate) points: Vec<Pos2>,
    /// Which of its points make each arc.
    pub(crate) arcs: Vec<Range<usize>>,
}

pub(crate) fn crossing_name(style: CrossingStyle) -> &'static str {
    match style {
        CrossingStyle::Hops => tr("Hop over"),
        CrossingStyle::Dots => tr("Dot"),
        CrossingStyle::Circles => tr("Hollow dot"),
        CrossingStyle::Crosses => tr("Cross"),
        CrossingStyle::Plain => tr("Plain"),
    }
}

pub(crate) fn crossing_hint(style: CrossingStyle) -> &'static str {
    match style {
        CrossingStyle::Hops => tr("One line goes over the other in a small arc"),
        CrossingStyle::Dots => tr("A dot where the lines cross"),
        CrossingStyle::Circles => tr("A hollow dot where the lines cross"),
        CrossingStyle::Crosses => tr("A small cross where the lines cross"),
        CrossingStyle::Plain => tr("The lines just cross"),
    }
}

/// A line that may cross others.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Track<'a> {
    pub(crate) id: LineId,
    pub(crate) points: &'a [Pos2],
    /// The line of the higher one is the upper.
    pub(crate) order: i32,
}

/// The size of the marks of crossings, across: as long as none is chosen, and the least and the
/// greatest to choose.
pub(crate) const MARK_SIZE: f32 = 8.0;

pub(crate) const MARK_SIZES: std::ops::RangeInclusive<f32> = 2.0..=30.0;

/// Points this near to each other are one to the eye.
pub(crate) const SAME_POINT: f32 = 1.0;

/// The style and the size of the crossings that have none of their own: of arcs, and of those
/// where a link is one of the lines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct UsualCrossings {
    pub(crate) arcs: (CrossingStyle, f32),
    pub(crate) links: (CrossingStyle, f32),
}

impl Default for UsualCrossings {
    fn default() -> Self {
        let look = (CrossingStyle::default(), MARK_SIZE);
        Self {
            arcs: look,
            links: look,
        }
    }
}

impl UsualCrossings {
    fn of(self, ids: [LineId; 2]) -> (CrossingStyle, f32) {
        if ids.iter().any(|id| matches!(id, LineId::Link(_))) {
            self.links
        } else {
            self.arcs
        }
    }
}

/// Where two lines cross.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Crossing {
    pub(crate) at: Pos2,
    /// The indices of the lines, the one with the lesser id first.
    pub(crate) lines: [usize; 2],
    /// Which piece of each line it is on.
    pieces: [usize; 2],
    pub(crate) ids: [LineId; 2],
    /// Which it is of all the crossings of the two, along the first of them.
    pub(crate) nth: u32,
    /// Halfway between the directions of the two lines.
    pub(crate) axis: Vec2,
    pub(crate) style: CrossingStyle,
    /// How large its mark is, across.
    pub(crate) size: f32,
}

impl Crossing {
    /// The index of the line whose colour a mark here has: the upper one, or of two in the same
    /// layer the earlier.
    pub(crate) fn marked(&self, tracks: &[Track<'_>]) -> usize {
        let [a, b] = self.lines;
        match tracks[a].order.cmp(&tracks[b].order) {
            Ordering::Less => b,
            Ordering::Greater => a,
            Ordering::Equal => a.min(b),
        }
    }
}

/// The lines of the arcs of `net` and of those of its links that are `shown`.
pub(crate) fn tracks<'a>(net: &Net, paths: &'a [ArcPath], shown: &[&'a Line]) -> Vec<Track<'a>> {
    (net.arcs.iter().zip(paths))
        .map(|(arc, path)| Track {
            id: arc.into(),
            points: &path.points,
            order: arc.order,
        })
        .chain(shown.iter().map(|l| Track {
            id: LineId::Link(l.reference),
            points: &l.points,
            order: 0,
        }))
        .collect()
}

/// The crossings of `tracks`, the lines of `net`: each with the style and the size chosen for it,
/// or with the `usual` ones.
pub(crate) fn styled_crossings(
    net: &Net,
    tracks: &[Track<'_>],
    usual: UsualCrossings,
) -> Vec<Crossing> {
    let mut found = crossings(tracks, usual.arcs.0);
    for c in &mut found {
        let (style, size) = usual_crossing(net, c.ids, c.nth, usual);
        c.style = net.crossing(c.ids, c.nth).unwrap_or(style);
        c.size = (net.crossing_size(c.ids, c.nth).unwrap_or(size))
            .clamp(*MARK_SIZES.start(), *MARK_SIZES.end());
    }
    found
}

/// The style and the size a crossing has if nothing is chosen for it: those its template gives
/// it, or else the `usual` ones.
pub(crate) fn usual_crossing(
    net: &Net,
    ids: [LineId; 2],
    nth: u32,
    usual: UsualCrossings,
) -> (CrossingStyle, f32) {
    let look = crate::templates::crossing_look(net, ids, nth);
    let (style, size) = usual.of(ids);
    (
        look.and_then(|l| l.style).unwrap_or(style),
        look.and_then(|l| l.size).unwrap_or(size),
    )
}

/// The crossings of the lines of `net` in the view shown, with those of the links that are
/// `shown`.
pub(crate) fn crossings_of(
    net: &Net,
    shown: impl Fn(&Line) -> bool,
    usual: UsualCrossings,
) -> Vec<Crossing> {
    let paths = diagram::arc_paths(net);
    let links = drawing(net, &diagram::frames(net));
    let shown: Vec<&Line> = links.lines.iter().filter(|l| shown(l)).collect();
    styled_crossings(net, &tracks(net, &paths, &shown), usual)
}

/// The ways `points` go from `at`, which is on piece `index` of the line: back and forth, along
/// the next piece where the line bends there. `None` at an end of the line.
fn ways(points: &[Pos2], index: usize, at: Pos2) -> Option<[Vec2; 2]> {
    let near = |p: Pos2| p.distance(at) <= SAME_POINT;
    let back = points[..=index].iter().rev().find(|&&p| !near(p))?;
    let forth = points[index + 1..].iter().find(|&&p| !near(p))?;
    Some([(*back - at).normalized(), (*forth - at).normalized()])
}

/// Whether two lines that go these ways from a point pass through each other there. They do not
/// where they only touch, nor where one joins the other to go along with it.
fn pass_through(a: [Vec2; 2], b: [Vec2; 2]) -> bool {
    let along = |v: Vec2, w: Vec2| v.dot(w) > 0.9999;
    if a.iter().any(|&v| b.iter().any(|&w| along(v, w))) {
        return false;
    }
    // Of the two ways of `b` one is within the turn from the one way of `a` to the other.
    let turn = |v: Vec2| (v.angle() - a[0].angle()).rem_euclid(std::f32::consts::TAU);
    let within = |v: Vec2| turn(v) < turn(a[1]);
    within(b[0]) != within(b[1])
}

/// All the crossings of `tracks`, each drawn as `style` says.
pub(crate) fn crossings(tracks: &[Track<'_>], style: CrossingStyle) -> Vec<Crossing> {
    struct Piece {
        line: usize,
        /// Its index in the line.
        index: usize,
        a: Pos2,
        b: Pos2,
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for (line, track) in tracks.iter().enumerate() {
        for (index, w) in track.points.windows(2).enumerate() {
            pieces.push(Piece {
                line,
                index,
                a: w[0],
                b: w[1],
            });
        }
    }
    if pieces.len() > MOST_PIECES {
        return Vec::new();
    }
    // By their left ends: only pieces overlapping from left to right are compared.
    pieces.sort_by(|p, q| p.a.x.min(p.b.x).total_cmp(&q.a.x.min(q.b.x)));
    let mut found: Vec<(Crossing, f32)> = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let right = p.a.x.max(p.b.x);
        for q in &pieces[i + 1..] {
            if q.a.x.min(q.b.x) > right {
                break;
            }
            if p.line == q.line {
                continue;
            }
            let Some(at) = geometry::crossing(p.a, p.b, q.a, q.b) else {
                continue;
            };
            let ways = |s: &Piece| ways(tracks[s.line].points, s.index, at);
            if !matches!((ways(p), ways(q)), (Some(p), Some(q)) if pass_through(p, q)) {
                continue;
            }
            let key = |s: &Piece| (tracks[s.line].id, s.line);
            let (p, q) = if key(p) <= key(q) { (p, q) } else { (q, p) };
            let before = &tracks[p.line].points[..=p.index];
            let along: f32 = (before.windows(2)).map(|w| w[0].distance(w[1])).sum();
            let crossing = Crossing {
                at,
                lines: [p.line, q.line],
                pieces: [p.index, q.index],
                ids: [tracks[p.line].id, tracks[q.line].id],
                nth: 0,
                axis: ((p.b - p.a).normalized() + (q.b - q.a).normalized()).normalized(),
                style,
                size: MARK_SIZE,
            };
            found.push((crossing, along + at.distance(p.a)));
        }
    }
    found.sort_by(|(a, x), (b, y)| {
        (a.ids.cmp(&b.ids))
            .then(x.total_cmp(y))
            .then(a.lines.cmp(&b.lines))
    });
    let mut found: Vec<Crossing> = found.into_iter().map(|(c, _)| c).collect();
    // At a bend both of its pieces may cross the other line.
    found.dedup_by(|b, a| a.lines == b.lines && a.at.distance(b.at) <= SAME_POINT);
    for i in 1..found.len() {
        if found[i].ids == found[i - 1].ids {
            found[i].nth = found[i - 1].nth + 1;
        }
    }
    found
}

/// `tracks` with small arcs over those of their crossings that are drawn so. The line of the
/// higher layer rises over the other; in one layer the flatter does, or the later one where they
/// are alike.
pub(crate) fn hopping(tracks: &[Track<'_>], crossings: &[Crossing]) -> Vec<Hopped> {
    let mut hops: HashMap<(usize, usize), Vec<f32>> = HashMap::new();
    for crossing in crossings {
        if crossing.style != CrossingStyle::Hops {
            continue;
        }
        let ends = |k: usize| {
            let (line, index) = (crossing.lines[k], crossing.pieces[k]);
            let points = tracks[line].points;
            (line, index, points[index], points[index + 1])
        };
        let steep = |k: usize| {
            let (_, _, a, b) = ends(k);
            ((b.y - a.y) / (b - a).length()).abs()
        };
        let layer = |k: usize| tracks[crossing.lines[k]].order;
        let first_rises = if layer(0) != layer(1) {
            layer(0) > layer(1)
        } else if (steep(0) - steep(1)).abs() < 0.05 {
            crossing.lines[0] > crossing.lines[1]
        } else {
            steep(0) < steep(1)
        };
        // The other one, where the first has no room for it.
        for k in if first_rises { [0, 1] } else { [1, 0] } {
            let (line, index, a, b) = ends(k);
            let last = index + 2 == tracks[line].points.len();
            let before = if index == 0 { HOP_END } else { HOP };
            let after = if last { HOP_END } else { HOP };
            let at = crossing.at;
            if at.distance(a) >= before && at.distance(b) >= after {
                (hops.entry((line, index)).or_default()).push(at.distance(a));
                break;
            }
        }
    }
    tracks
        .iter()
        .enumerate()
        .map(|(line, track)| {
            let mut out = Hopped::default();
            for (index, &p) in track.points.iter().enumerate() {
                out.points.push(p);
                let (Some(&next), Some(at)) =
                    (track.points.get(index + 1), hops.get_mut(&(line, index)))
                else {
                    continue;
                };
                hop_over(&mut out, p, next, at);
            }
            out
        })
        .collect()
}

/// Adds to `out` the arcs of the piece `a`–`b` over the points at distances `at` from `a`. Arcs
/// that would touch become one.
fn hop_over(out: &mut Hopped, a: Pos2, b: Pos2, at: &mut [f32]) {
    const STEPS: u8 = 12;
    at.sort_by(f32::total_cmp);
    let dir = (b - a).normalized();
    // Up, or to the right for a standing line.
    let mut up = dir.rot90();
    if up.y > 0.01 || (up.y.abs() <= 0.01 && up.x < 0.0) {
        up = -up;
    }
    let mut spans: Vec<(f32, f32)> = Vec::new();
    for &d in at.iter() {
        match spans.last_mut() {
            Some(last) if d - HOP < last.1 + 1.0 => last.1 = d + HOP,
            _ => spans.push((d - HOP, d + HOP)),
        }
    }
    for (from, to) in spans {
        let first = out.points.len();
        let (middle, half) = (f32::midpoint(from, to), (to - from) / 2.0);
        for k in 0..=STEPS {
            let angle = std::f32::consts::PI * f32::from(k) / f32::from(STEPS);
            out.points
                .push(a + dir * (middle - half * angle.cos()) + up * (HOP * angle.sin()));
        }
        out.arcs.push(first..out.points.len());
    }
}

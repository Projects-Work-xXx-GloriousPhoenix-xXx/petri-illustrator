// The charts of a series of runs as SVG: a map over two parameters, a line over one, a histogram.
"use strict";

// As in the program. The blue one is for the theme: the least is near the background.
const PALETTES = {
  blue: { name: "Синя", dark: ["#14304f", "#2a78c8", "#c4e0ff"], light: ["#dcebfb", "#428fde", "#0a3568"] },
  temperature: { name: "Температура", dark: ["#313695", "#4575b4", "#91bfdb", "#ffffbf", "#fdae61", "#d73027", "#a50026"] },
  viridis: { name: "Viridis", dark: ["#440154", "#3b528b", "#21918c", "#5ec962", "#fde725"] },
  fire: { name: "Вогонь", dark: ["#160b39", "#57106e", "#bc3754", "#f98e09", "#fcffa4"] },
  grey: { name: "Сіра", dark: ["#303030", "#f0f0f0"], light: ["#f0f0f0", "#202020"] },
};
// The colour at this part of the way from the least to the greatest, and the ink that is read on it.
function paletteColour(id, part) {
  const palette = PALETTES[id] || PALETTES.blue;
  const stops = ((!darkTheme() && palette.light) || palette.dark).map((c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16)));
  const x = Math.min(Math.max(part, 0), 1) * (stops.length - 1);
  const i = Math.min(Math.floor(x), stops.length - 2);
  const [r, g, b] = stops[i].map((v, k) => Math.round(v + (stops[i + 1][k] - v) * (x - i)));
  return { fill: `rgb(${r} ${g} ${b})`, ink: 0.299 * r + 0.587 * g + 0.114 * b > 140 ? "#111" : "#fff" };
}

const chartOf = (width, height, name, inside) =>
  `<svg class="chart" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-label="${escapeHtml(name)}">${inside}</svg>`;
const textAt = (kind, x, y, anchor, text) => `<text class="${kind}" x="${x}" y="${y}" text-anchor="${anchor}">${escapeHtml(text)}</text>`;
// The name of the upright axis goes along it.
const uprightName = (y, text) => `<text class="axis" transform="translate(13 ${y}) rotate(-90)" text-anchor="middle">${escapeHtml(text)}</text>`;

// Round numbers from `least` to `most`, about `about` of them.
function roundNumbers(least, most, about) {
  const raw = (most - least) / Math.max(about, 1) || 1;
  const size = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 5, 10].map((k) => k * size).find((s) => s >= raw * 0.999);
  const all = [];
  for (let k = Math.ceil(least / step - 1e-9); k * step <= most + 1e-9 * step; k += 1) all.push(Number((k * step).toPrecision(12)));
  return all;
}

// The points of one map: with a third parameter there is one for each of its values.
const sliceOf = (p) => p.at.slice(2).join(" ");

// The steps of the grid, then those of each look nearer to the best point: half as long every time.
const looksOf = (runs) => {
  const size = (steps) => steps.reduce((all, v) => all * (v || 1), 1);
  return [...new Map(runs.points.flatMap((p) => p.areas).map((steps) => [steps.join(" "), steps])).values()].sort((a, b) => size(b) - size(a));
};
// What is seen at a look: all at the first, then the points of that look which lie together around
// the best one, as [least, most] along each of the two parameters.
function pieceOf(runs, look) {
  if (!look) return null;
  const steps = looksOf(runs)[look];
  const best = runs.points[runs.found.best];
  const far = (a, b) => Math.max(...[0, 1].slice(0, a.length).map((k) => Math.abs(a[k] - b[k]) / (steps[k] || 1)));
  const rest = runs.points.filter((p) => sliceOf(p) === sliceOf(best) && p.areas.some((own) => sameSteps(own, steps))).map((p) => p.at);
  const first = rest.reduce((a, b) => (far(b, best.at) < far(a, best.at) ? b : a));
  const piece = [first];
  for (const at of piece) for (const next of rest) if (!piece.includes(next) && far(at, next) < 1.01) piece.push(next);
  return best.at.slice(0, 2).map((_, k) => {
    const own = piece.map((at) => at[k]);
    return [Math.min(...own) - (steps[k] || 1) / 2, Math.max(...own) + (steps[k] || 1) / 2];
  });
}
const sameSteps = (a, b) => a.every((step, k) => step === b[k]);
// Whether a piece run with these steps is seen at a look with those: finer ones would only cover it.
const seenAt = (steps, look) => steps.every((step, k) => step >= look[k]);
// Values `step` apart are told from one another.
function valueText(v, step) {
  let digits = step > 0 ? Math.min(Math.max(1 - Math.floor(Math.log10(step)), 0), 10) : 4;
  // One more where that makes them exact: 1.125 and not 1.13.
  if (step > 0 && Math.abs(Number(step.toFixed(digits)) - step) > step * 1e-6 && Math.abs(Number(step.toFixed(digits + 1)) - step) < step * 1e-6) digits += 1;
  return v.toLocaleString("uk", { maximumFractionDigits: digits, useGrouping: Math.abs(v) >= 1e4 });
}

let emptyParts = 0;
function mapChart(runs, q, { palette, log, picked, slice, look, name }, width, tall) {
  const half = (step) => (step > 0 ? step / 2 : 0.5);
  const looks = looksOf(runs);
  // One run again nearer still stands for all the piece it did in the grid.
  const all = runs.points.flatMap((p, i) => (q.known[i].runs && sliceOf(p) === slice
    ? p.areas.filter((steps) => sameSteps(steps, looks[look])).map((steps) => ({ i, at: p.at, half: steps.map(half), of: q.known[i] })) : []))
    .sort((a, b) => b.half[0] * b.half[1] - a.half[0] * a.half[1]);
  if (!all.length) return "";
  const whole = [0, 1].map((k) => [Math.min(...all.map((c) => c.at[k] - c.half[k])), Math.max(...all.map((c) => c.at[k] + c.half[k]))]);
  const near = pieceOf(runs, look);
  const box = near ? near.map(([a, b], k) => [Math.max(a, whole[k][0]), Math.min(b, whole[k][1])]) : whole;
  const cells = all.filter((c) => box.every(([a, b], k) => c.at[k] + c.half[k] * 0.999 > a && c.at[k] - c.half[k] * 0.999 < b));

  // The values near the best point are long: the name of the axis stands clear of them.
  const [L, T, R, B] = [Math.max(66, 28 + 6.8 * Math.max(...cells.map((c) => valueText(c.at[1], looks[look][1]).length))), 30, 4, 42];
  const height = tall || Math.round(Math.min(Math.max(width * 0.62, 270), 480));
  const X = (v) => L + ((v - box[0][0]) / (box[0][1] - box[0][0])) * (width - L - R);
  const Y = (v) => T + ((box[1][1] - v) / (box[1][1] - box[1][0])) * (height - T - B);
  const means = cells.map((c) => c.of.mean);
  const [least, most] = [Math.min(...means), Math.max(...means)];
  const f = log && least > 0 ? Math.log : (v) => v;
  const part = (v) => (most > least ? (f(v) - f(least)) / (f(most) - f(least)) : 0.5);
  const longest = Math.max(...means.map((v) => shortNumber(v).length));
  // The smallest piece a point is in: that of the best one may have been run only nearer.
  const holder = (p) => cells.findLast((c) => [0, 1].every((k) => Math.abs(p.at[k] - c.at[k]) <= c.half[k] * 1.001));
  const found = runs.found && runs.points[runs.found.best];
  const best = found && sliceOf(found) === slice ? holder(found) : null;
  const chosen = cells.findLast((c) => c.i === picked);
  // Where the look had no points of its own there is nothing to tell.
  const empty = `empty-${(emptyParts += 1)}`;
  let out = near ? `<defs><pattern id="${empty}" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><line class="grid" y2="8"/></pattern></defs>
    <rect x="${L}" y="${T}" width="${width - L - R}" height="${height - T - B}" fill="url(#${empty})"><title>На цьому рівні тут не рахували</title></rect>` : "";
  let over = "";
  for (const c of cells) {
    const [x, y] = [Math.max(X(c.at[0] - c.half[0]), L), Math.max(Y(c.at[1] + c.half[1]), T)];
    const w = Math.min(X(c.at[0] + c.half[0]), width - R) - x;
    const h = Math.min(Y(c.at[1] - c.half[1]), height - B) - y;
    const place = `x="${x + 0.75}" y="${y + 0.75}" width="${Math.max(w - 1.5, 0.5)}" height="${Math.max(h - 1.5, 0.5)}" rx="${Math.min(w, h) > 14 ? 2 : 0}"`;
    const { fill, ink } = paletteColour(palette, part(c.of.mean));
    out += `<g class="mark" data-point="${c.i}"><rect ${place} fill="${fill}"/>${w > longest * 7 + 6 && h > 16
      ? `<text x="${x + w / 2}" y="${y + h / 2 + 4}" text-anchor="middle" fill="${ink}">${shortNumber(c.of.mean)}</text>` : ""}</g>`;
    if (c === best) over += `<rect class="best" ${place}/>`;
    if (c === chosen) over += `<rect class="picked" ${place}/>`;
  }
  // Where the next look goes: round the whole pieces its points are in.
  if (best && look + 1 < looks.length) {
    const points = pieceOf(runs, look + 1).map(([a, b], k) => [a + (looks[look + 1][k] || 1) / 2, b - (looks[look + 1][k] || 1) / 2]);
    const inside = cells.filter((c) => points.every(([a, b], k) => c.at[k] - c.half[k] * 0.999 < b && c.at[k] + c.half[k] * 0.999 > a));
    if (inside.length) {
      const [x, right] = [Math.min(...inside.map((c) => X(c.at[0] - c.half[0]))), Math.max(...inside.map((c) => X(c.at[0] + c.half[0])))];
      const [y, under] = [Math.min(...inside.map((c) => Y(c.at[1] + c.half[1]))), Math.max(...inside.map((c) => Y(c.at[1] - c.half[1])))];
      for (const kind of ["next around", "next"]) over += `<rect class="${kind}" x="${x}" y="${y}" width="${right - x}" height="${under - y}" rx="3"/>`;
    }
  }
  // The values of the grid stand under it; of a part of it, round numbers.
  const values = (k, room) => {
    const own = [...new Set(cells.map((c) => c.at[k]))].filter((v) => v >= box[k][0] && v <= box[k][1]).sort((a, b) => a - b);
    return own.length <= room ? own : roundNumbers(...box[k], room);
  };
  for (const v of values(0, (width - L) / 48)) out += textAt("tick", X(v), height - B + 16, "middle", valueText(v, looks[look][0]));
  for (const v of values(1, (height - T) / 24)) out += textAt("tick", L - 7, Y(v) + 4, "end", valueText(v, looks[look][1]));
  out += textAt("axis", (L + width - R) / 2, height - 6, "middle", runs.parameters[0]);
  out += uprightName((T + height - B) / 2, runs.parameters[1]);
  // What the colours mean.
  const wide = Math.min(170, width * 0.35);
  const texts = [least, most].map(shortNumber);
  const from = width - R - wide - texts[1].length * 7 - 6;
  for (let k = 0; k < 32; k += 1) out += `<rect x="${from + (k * wide) / 32}" y="6" width="${wide / 32 + 0.5}" height="10" fill="${paletteColour(palette, k / 31).fill}"/>`;
  out += textAt("tick", from - 6, 15, "end", texts[0]) + textAt("tick", from + wide + 6, 15, "start", texts[1]);
  return chartOf(width, height, name || quantityTitle(q), out + over);
}

function lineChart(runs, q, { picked, look, name, marks }, width, tall) {
  const looks = looksOf(runs);
  // On a line nothing covers anything, so there is room for some of the points around.
  const [from, to] = pieceOf(runs, look)?.[0].map((v, k) => v + (k ? 3 : -3) * looks[look][0]) || [-Infinity, Infinity];
  const all = runs.points.map((p, i) => ({ i, x: p.at[0] ?? 0, of: q.known[i] }))
    .filter((c) => c.of.runs && c.x >= from && c.x <= to && runs.points[c.i].areas.some((steps) => seenAt(steps, looks[look])));
  if (!all.length) return "";
  // The least and the greatest of the points shown are told at the right, beyond the frame.
  const means = all.map((c) => c.of.mean);
  const [fewest, most] = [Math.min(...means), Math.max(...means)];
  const ends = marks.includes("ends") && all.length > 1 ? [["макс.", most], ["мін.", fewest]] : [];
  // How sure the best of these points is: one within the band may well be as good.
  const best = marks.includes("sure") && runs.found && runs.goal && keyOf(runs.goal.quantity) === keyOf(q)
    ? all[means.indexOf(runs.goal.greatest ? most : fewest)] : null;
  // An error takes room only where it is drawn.
  const errorOf = (c) => (marks.includes("error") || c === best ? c.of.error : 0);
  const wide = width > 520;
  const [L, T, R, B] = [66, 12, ends.length ? (wide ? 84 : 48) : 10, 42];
  const height = tall || Math.round(Math.min(Math.max(width * 0.55, 250), 420));
  const [x0, x1] = [Math.min(...all.map((c) => c.x)), Math.max(...all.map((c) => c.x))];
  const pad = (x1 - x0 || 1) * 0.05;
  // From nought where the values come near it; else round them, with the same room above and below.
  const least = Math.min(...all.map((c) => c.of.mean - errorOf(c)));
  const high = Math.max(...all.map((c) => c.of.mean + errorOf(c)));
  const fromNought = least < high * 0.35 && all.every((c) => c.of.mean >= 0);
  const room = (high - (fromNought ? 0 : least)) * 0.07 || Math.abs(high) * 0.07 || 1;
  const [low, top] = [fromNought ? 0 : least - room, high + room];
  const X = (v) => L + ((v - x0 + pad) / (x1 - x0 + 2 * pad)) * (width - L - R);
  const Y = (v) => T + (1 - (v - low) / (top - low)) * (height - T - B);
  let out = "";
  const levels = roundNumbers(low, top, 6);
  if (best) {
    const [over, under] = [Y(best.of.mean + best.of.error), Y(Math.max(best.of.mean - best.of.error, low))];
    out += `<rect class="sure" x="${L}" y="${over}" width="${width - L - R}" height="${under - over}"/>`;
  }
  out += `<rect class="frame" x="${L}" y="${T}" width="${width - L - R}" height="${height - T - B}"/>`;
  for (const v of levels) out += `<line class="grid" x1="${L}" x2="${width - R}" y1="${Y(v)}" y2="${Y(v)}"/>${textAt("tick", L - 7, Y(v) + 4, "end", valueText(v, levels[1] - levels[0]))}`;
  const places = (width - L) / 48;
  // Long values are left out where they would run into the one before.
  let free = -Infinity;
  for (const v of all.length <= places ? all.map((c) => c.x) : roundNumbers(x0, x1, places)) {
    const text = valueText(v, looks[look][0]);
    const half = text.length * 3.4;
    if (X(v) - half < free) continue;
    free = X(v) + half + 6;
    out += textAt("tick", X(v), height - B + 16, "middle", text);
  }
  if (runs.parameters.length) out += textAt("axis", (L + width - R) / 2, height - 6, "middle", runs.parameters[0]);
  out += uprightName((T + height - B) / 2, name || KINDS[q.kind][0]);
  // Where the two are nearly the same their texts stand apart.
  const apart = ends.length ? Math.max(14 - (Y(ends[1][1]) - Y(ends[0][1])), 0) / 2 : 0;
  ends.forEach(([name, v], k) => {
    out += `<line class="end" x1="${L}" x2="${width - R}" y1="${Y(v)}" y2="${Y(v)}"/>${
      textAt("end-text", width - R + 6, Y(v) + 4 + (k ? apart : -apart), "start", `${wide ? `${name} ` : ""}${shortNumber(v)}`)}`;
  });
  out += `<polyline class="line" points="${all.map((c) => `${X(c.x)},${Y(c.of.mean)}`).join(" ")}"/>`;
  const reach = Math.max(...all.slice(1).map((c, k) => X(c.x) - X(all[k].x)), 12);
  for (const { i, x, of } of all) {
    out += `<g class="mark" data-point="${i}"><rect x="${X(x) - reach / 2}" y="${T}" width="${reach}" height="${height - T - B}" fill="transparent"/>
      ${marks.includes("error") ? `<line class="error-bar" x1="${X(x)}" x2="${X(x)}" y1="${Y(of.mean + of.error)}" y2="${Y(Math.max(of.mean - of.error, low))}"/>` : ""}
      <circle class="dot${i === picked ? " on" : ""}" cx="${X(x)}" cy="${Y(of.mean)}" r="${i === picked ? 6.5 : 4.5}"/></g>`;
  }
  return chartOf(width, height, name || quantityTitle(q), out);
}

function histogram(times, width, tall) {
  const [L, T, R, B] = [46, 12, 8, 40];
  const height = tall || Math.round(Math.min(Math.max(width * 0.6, 210), 320));
  // The longest hundredth would press all the others together.
  const sorted = Float64Array.from(times.values).sort();
  const most = sorted[Math.floor(sorted.length * 0.99)] || 1;
  const n = Math.min(Math.max(Math.round(Math.sqrt(sorted.length)), 5), 28);
  const shares = Array(n).fill(0);
  for (const v of sorted) if (v <= most) shares[Math.min(Math.floor((v / most) * n), n - 1)] += 1 / sorted.length;
  const top = Math.max(...shares) * 1.05;
  const X = (v) => L + (v / most) * (width - L - R);
  const Y = (v) => T + (1 - v / top) * (height - T - B);
  let out = "";
  for (const v of roundNumbers(0, top, 4)) out += `<line class="grid" x1="${L}" x2="${width - R}" y1="${Y(v)}" y2="${Y(v)}"/>${textAt("tick", L - 7, Y(v) + 4, "end", `${shortNumber(v * 100)} %`)}`;
  for (const v of roundNumbers(0, most, width / 70)) out += textAt("tick", X(v), height - B + 16, "middle", shortNumber(v));
  shares.forEach((share, k) => {
    const [a, b] = [(k * most) / n, ((k + 1) * most) / n];
    out += `<g class="mark" data-text="${shortNumber(a)} – ${shortNumber(b)}: ${shortNumber(share * 100)} % маркерів"><rect x="${X(a)}" y="${T}" width="${X(b) - X(a)}" height="${height - T - B}" fill="transparent"/>
      <rect class="bar" x="${X(a) + 1}" y="${Y(share)}" width="${Math.max(X(b) - X(a) - 2, 1)}" height="${Y(0) - Y(share)}"/></g>`;
  });
  const right = X(times.mean) > width * 0.6;
  out += `<line class="mean" x1="${X(times.mean)}" x2="${X(times.mean)}" y1="${T}" y2="${height - B}"/>` +
    textAt("tick", X(times.mean) + (right ? -6 : 6), T + 9, right ? "end" : "start", `середній ${shortNumber(times.mean)}`);
  return chartOf(width, height, "Розподіл часу маркерів", out + textAt("axis", (L + width - R) / 2, height - 5, "middle", "час маркера"));
}

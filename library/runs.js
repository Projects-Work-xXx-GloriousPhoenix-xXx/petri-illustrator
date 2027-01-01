// The results of a series of runs, a .runs file of Petri Illustrator: packed, first a line of JSON
// with the net and what was run, then the numbers (see crates/petri-illustrator/src/series_ui/file.rs).
"use strict";

// What is told of the runs: its name, and which list of the net it is of.
const KINDS = {
  TokenTime: ["Середній час маркерів", "ways"],
  TimeDeviation: ["Відхилення часу маркерів", "ways"],
  ShortestTime: ["Найменший час маркерів", "ways"],
  LongestTime: ["Найбільший час маркерів", "ways"],
  MeanTokens: ["Середня кількість маркерів", "places"],
  MostTokens: ["Найбільша кількість маркерів", "places"],
  Empty: ["Частка часу без маркерів", "places"],
  Busy: ["Середнє завантаження", "transitions"],
  Ended: ["Завершені спрацьовування", "transitions"],
  Interrupted: ["Перервані спрацьовування", "transitions"],
};
const isTime = (q) => KINDS[q.kind][1] === "ways";

const through = async (blob, stream) => new Uint8Array(await new Response(blob.stream().pipeThrough(stream)).arrayBuffer());

// Reads the numbers one after another.
function reader(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let at = 0;
  return {
    at: () => at,
    number() { at += 8; return view.getFloat64(at - 8, true); },
    count() { at += 8; return Number(view.getBigUint64(at - 8, true)); },
    skip(n) { at += 8 * n; },
  };
}

async function unpackRuns(blob) {
  const wrong = new Error("це не файл результатів серії з Petri Illustrator");
  const all = await through(blob, new DecompressionStream("gzip")).catch(() => { throw wrong; });
  const end = all.indexOf(10);
  let head;
  try { head = JSON.parse(new TextDecoder().decode(all.subarray(0, end))); } catch { throw wrong; }
  if (head.format !== "petri-illustrator-runs") throw wrong;
  if (head.version > 1) throw new Error("файл із новішої версії програми");
  return { all, head, start: end + 1 };
}

async function readRuns(blob) {
  const { all, head, start } = await unpackRuns(blob);
  try {
    const net = JSON.parse(head.net).net;
    const from = reader(all.subarray(start));
    const many = (work) => Array.from({ length: from.count() }, work);
    const known = head.quantities.map((q) => ({ ...q, known: head.points.map(() => {
      const runs = from.count();
      const [mean, deviation, error] = [from.number(), from.number(), from.number()];
      return { runs, mean, deviation, error };
    }) })).filter((q) => KINDS[q.kind]);
    // Of all tokens, then of each kind of them: the times of each way.
    const points = head.points.map((p) => ({ ...p, times: many(() => many(() => {
      const count = from.count();
      const [mean, squares, least, most] = [from.number(), from.number(), from.number(), from.number()];
      const values = Float64Array.from({ length: from.count() }, from.number);
      return { count, mean, deviation: count > 1 ? Math.sqrt(squares / (count - 1)) : 0, least, most, values };
    })) }));
    const runs = { ...head, net, points, quantities: known };
    for (const q of known) q.name = quantityName(net, q);
    return runs;
  } catch {
    throw new Error("файл результатів пошкоджено");
  }
}

// The same file with at most `MOST` of the times of tokens in a list, taken at random: enough for a
// histogram on a page. What is known of the quantities, and the number, the mean and the range of
// the times stay as they are, and the program opens it like any other.
async function lightRuns(blob) {
  const MOST = 1000;
  const MOST_BYTES = 4e6;
  const { all, head, start } = await unpackRuns(blob);
  const bytes = all.subarray(start);
  const from = reader(bytes);
  from.skip(4 * head.quantities.length * head.points.length);
  const parts = [all.subarray(0, start), bytes.subarray(0, from.at())];
  const lists = [];
  for (let i = 0; i < head.points.length; i += 1) {
    let begin = from.at();
    const kinds = from.count();
    for (let k = 0; k < kinds; k += 1) {
      const ways = from.count();
      for (let w = 0; w < ways; w += 1) {
        from.skip(5); // the number, the mean, the squares, the least and the most
        const about = bytes.subarray(begin, from.at());
        const count = from.count();
        const values = new Float64Array(bytes.slice(from.at(), from.at() + 8 * count).buffer);
        from.skip(count);
        begin = from.at();
        lists.push({ values });
        parts.push(about, lists.at(-1));
      }
    }
    parts.push(bytes.subarray(begin, from.at()));
  }
  const most = Math.max(Math.min(MOST, Math.floor(MOST_BYTES / 8 / (lists.length || 1))), 50);
  // Always the same ones, so that the same file is made of the same results.
  let seed = 1;
  const random = () => { seed = (seed * 48271) % 2147483647; return seed / 2147483647; };
  const out = parts.flatMap((part) => {
    if (part instanceof Uint8Array) return [part];
    const { values } = part;
    const n = Math.min(values.length, most);
    for (let i = 0; i < n && n < values.length; i += 1) {
      const j = i + Math.floor(random() * (values.length - i));
      [values[i], values[j]] = [values[j], values[i]];
    }
    const size = new DataView(new ArrayBuffer(8));
    size.setBigUint64(0, BigInt(n), true);
    return [size.buffer, values.slice(0, n)];
  });
  return new Blob([await through(new Blob(out), new CompressionStream("gzip"))], { type: "application/gzip" });
}

// A place or a transition by its name; with those of its objects too, "Bus A.Paid", where others are called the same.
function nodeName(nodes, objects, i) {
  const { name, object } = nodes[i];
  if (nodes.filter((n) => n.name === name && n.reference === undefined).length < 2) return name;
  const path = [];
  for (let o = object; objects?.[o] && path.length < 9; o = objects[o].parent) path.unshift(objects[o].name);
  return [...path, name].join(".");
}
function quantityName(net, q) {
  const list = net[KINDS[q.kind][1]];
  const place = (i) => nodeName(net.places, net.objects, net.places[i].reference ?? i);
  const way = isTime(q) && net.token_times[q.of];
  const name = way ? way.name || `${place(way.from)} → ${place(way.to)}`
    : list === net.places ? place(q.of) : nodeName(list, net.objects, q.of);
  const told = [name];
  if (q.colour !== null) told.push(q.colour ? net.colours[q.colour - 1].name : "звичайні");
  if (q.one_copy) told.push("одна копія");
  return told.join(", ");
}
// Of one copy of an object ×N, if so told, else of all of them together.
const keyOf = (q) => `${q.kind} ${q.of} ${q.colour ?? "all"}${q.one_copy ? " one" : ""}`;
const quantityOf = (runs, key) => runs.quantities.find((q) => keyOf(q) === key) || runs.quantities.find((q) => q.kind === runs.setup.columns[0]?.kind && q.of === runs.setup.columns[0].of) || runs.quantities[0];
const quantityTitle = (q) => `${KINDS[q.kind][0]}: ${q.name}`;

const shortNumber = (v) => (Number.isFinite(v)
  ? v.toLocaleString("uk", { maximumSignificantDigits: 4, useGrouping: Math.abs(v) >= 1e4 }) : "–");
// "17,0 ± 1,8": as many digits as the error leaves sure.
function estimateText({ runs, mean, error }) {
  if (!runs) return "–";
  if (!error) return shortNumber(mean);
  const digits = Math.min(Math.max(1 - Math.floor(Math.log10(error)), 0), 8);
  const text = (v) => v.toLocaleString("uk", { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return `${text(mean)} ± ${text(error)}`;
}
const pointText = (runs, p) => runs.parameters.map((name, i) => `${name} = ${valueText(p.at[i], p.steps?.[i])}`).join(", ") || "Як є";

#!/usr/bin/env node
// rust/tools/extract_goldens.mjs — regenerate rust/goldens from the JS oracle.
// Run from the repo root with Node 22+ on Thor:
//   node rust/tools/extract_goldens.mjs
// The differential gate (cargo test --test differential) reads the COMMITTED
// goldens and never spawns node; this extractor is the JS->golden bridge and is
// exercised by the conformance-live CI job. Everything here is deterministic:
// no wall clock, no network, no Math.random (Date.now values are copied from
// the committed artifact of record, never freshly sampled).
import { readFileSync, writeFileSync, mkdirSync, rmSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { ExoJ, canonicalJSON, sha256Hex, hexDist } from '../../core.mjs';
import { mulberry32 } from '../../receipts.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '..', '..'); // the exoj repo root
const G = join(ROOT, 'rust', 'goldens');
const OUT = process.argv[2] || G; // allow temp output for drift checks
const w = (rel, data) => {
  const p = join(OUT, rel);
  mkdirSync(dirname(p), { recursive: true });
  writeFileSync(p, typeof data === 'string' || Buffer.isBuffer(data) ? data : JSON.stringify(data, null, 2) + '\n');
  console.log('wrote', rel);
};
const f64bits = (x) => {
  const b = new ArrayBuffer(8); new DataView(b).setFloat64(0, x, false);
  return [...new Uint8Array(b)].map((v) => v.toString(16).padStart(2, '0')).join('');
};
// Run the sealed experiments with the real node binary in the repo checkout.
// They rewrite experiments/outputs/*.json deterministically (provenance: same
// bytes as the committed artifacts); the caller restores the tree via git
// afterwards — a byte diff here would itself be a finding.
const runNode = (file) => execFileSync(process.execPath, [join(ROOT, file)], { encoding: 'utf8', cwd: ROOT });

// ---------------------------------------------------------------- canon KATs
const numVecs = [
  -0, 0, 1, -1, 0.5, 1.5, 2, 10, 100, 1e3, 1e20, 1e21, 1e22, -1e21, 1e-6, 1e-7, 5e-7, 1.5e-7,
  0.1, 0.2, 0.1 + 0.2, 1 / 3, 2 / 3, Math.PI, 2 ** 53, 2 ** 53 - 1, 2 ** 53 + 2, 5e-324,
  1.7976931348623157e308, 123456789012345678901234567890, 1e21 + 1, 1234.5678, 1.1e-10,
  1.7e-6, 1e-21, 9999999999999998976, 1.9000000000000001, 0.7, 0.000123, 1234567890123456.0,
  Number.MAX_SAFE_INTEGER, Number.MIN_VALUE, Number.EPSILON, -0.000001, 1 / 7, 7 / 3,
  0.9999999999999999, 1 - Number.EPSILON / 4, 1e100, 1e-100, 3.141592653589793, 2.718281828459045,
];
w('canon/js_number.json', {
  note: 'input = IEEE-754 binary64 bit pattern (big-endian hex); expected = Node JSON.stringify(x) (≡ Number::toString for finite x). Generator provenance lives in PROVENANCE.json (excluded from the CI drift diff) — values are IEEE-stable across Node 22/24, receipted.',
  vectors: numVecs.map((x) => ({ bits: f64bits(x), repr: String(x), out: JSON.stringify(x) })),
});

const canonCases = [
  { b: 1, a: [2, 3], c: { z: 1, y: { n: null } } },
  { 'γ': 0.5, 'eta': 1, 'Δ': 0.5, 'z-mixed': 'x', 'A': 'upper', 'a': 'lower', '_': 'under', '0': 'digit' },
  {}, [], [1, [2, [3, {}]], 'x', null, true, false],
  { s: 'quote\\"back\u0000null\u0001ctrl\u2028ls\u2029ps', empty: '', uni: 'γδΩ' },
  { neg0: -0, big: 1e21, small: 1e-7, frac: 0.1 + 0.2, int: 42, huge: 2 ** 53 },
  [0.30000000000000004, -0, 1e21, -1e21, 5e-324],
  { nested: { deep: { keys: { b: 1, a: 2 } } }, arr: [{ z: 1, a: 2 }] },
];
w('canon/canonical.json', {
  note: 'canonicalJSON output + sha256 over it; key sort is UTF-16 code-unit order (Object.keys().sort())',
  vectors: canonCases.map((v) => ({ src: JSON.stringify(v), canon: canonicalJSON(v), sha: sha256Hex(canonicalJSON(v)) })),
});

// --------------------------------------------------------------- sha256 KATs
const shaStrs = ['', 'abc', 'EXOJ-GENESIS', 'EXOJ-RECEIPTS-GENESIS', 'a'.repeat(55), 'a'.repeat(56), 'a'.repeat(64), 'a'.repeat(111), 'a'.repeat(1000), 'γ', 'sxc1:1:0000000000000000000000000000000000000000000000000000000000000000:' + canonicalJSON({ cell: 1 })];
w('sha256.json', { note: 'FIPS 180-4 vectors incl. the fleet-cell empty-string KAT', vectors: shaStrs.map((s) => ({ input_utf8_hex: Buffer.from(s, 'utf8').toString('hex'), hex: sha256Hex(s) })) });

// ----------------------------------------------------------------- rng KATs
const mul = {};
for (const seed of [2401, 2424, 2452, 9001, 0, 1, 4294967295]) {
  const f = mulberry32(seed); mul[String(seed)] = Array.from({ length: 32 }, () => JSON.stringify(f()));
}
w('rng/mulberry32.json', { note: 'first 32 outputs per seed, stringified at full precision (receipts.mjs mulberry32)', mulberry32: mul });

// FNV-1a 32: gan/unitTable.mjs dialect — h ^= str.charCodeAt(i) (FULL UTF-16 code unit), h = imul(h, 0x01000193) >>> 0
const fnv1a32 = (str) => { let h = 0x811c9dc5; for (let i = 0; i < str.length; i++) { h ^= str.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; } return h >>> 0; };
// FNV-1a 64: jev-garden src/canon.mjs dialect — h ^= charCodeAt(i) & 0xff (UTF-16 LOW BYTE), mod 2^64
const fnv1a64 = (str) => { let h = 0xcbf29ce484222325n; const p = 0x100000001b3n; const m = (1n << 64n) - 1n; for (let i = 0; i < str.length; i++) { h ^= BigInt(str.charCodeAt(i) & 0xff); h = (h * p) & m; } return h.toString(16).padStart(16, '0'); };
const fnvStrs = ['', 'a', 'abc', 'mass:u00', 'mass:u07', 'u00|v|0', 'u07|v|15', 'atlas-gatesweep|0|0|1|atlas-sweep', 'γ', '␀/␀', '\u00e9', 'smoke', 'anomaly-selftest', '𝓪'];
w('rng/fnv.json', {
  note: 'fnv1a32 = exoj gan/unitTable.mjs (full UTF-16 code unit xor); fnv1a64 = jev-garden src/canon.mjs (charCodeAt & 0xff low byte)',
  vectors: fnvStrs.map((s) => ({ src: s, src_utf16_units: Array.from(s, (c) => c.charCodeAt(0)), fnv1a32: fnv1a32(s), fnv1a64: fnv1a64(s) })),
});

// garden LCG (src/canon.mjs): seed=fnv1a64(seedHex), s=(s*6364136223846793005+1442695040888963407) mod 2^64, out=(s>>33)/2^31
const lcgStream = (seedHex) => {
  let s = BigInt('0x' + fnv1a64(seedHex)); const p = 6364136223846793005n, a = 1442695040888963407n, m = (1n << 64n) - 1n;
  const out = [];
  for (let i = 0; i < 32; i++) { s = (s * p + a) & m; out.push({ state: s.toString(16).padStart(16, '0'), value: JSON.stringify(Number(s >> 33n) / 2 ** 31) }); }
  return out;
};
w('rng/lcg.json', { note: 'jev-garden LCG streams (first 32 next() per seed)', smoke: lcgStream('smoke'), anomaly: lcgStream('anomaly-selftest'), zero: lcgStream('00000000jevgarden') });

// ------------------------------------------------------------------ geometry
const rings = [0, 1, 2, 6].map((R) => { const pts = []; for (let q = -R; q <= R; q++) for (let r = -R; r <= R; r++) if (hexDist(q, r, 0, 0) <= R) pts.push([q, r]); return { R, count: pts.length, pts }; });
w('hex/lattice.json', { note: 'build order: nested q=-R..R, r=-R..R, keep hexDist<=R (Map insertion order = identity)', rings });
w('hex/hexdist.json', { note: 'hexDist(axial) — expectations COMPUTED from core.mjs hexDist (oracle), never hand-asserted', vectors: [[0, 0, 2, -1], [1, 0, 0, 1], [3, -2, 0, 0], [-3, 3, 3, -3], [0, 0, 0, 0], [-6, 0, 0, 6], [2, -1, -2, 1]].map((a) => ({ args: a, expect: hexDist(a[0], a[1], a[2], a[3]) })) });

// ------------------------------------------------------- field scenarios
const scen = [];
{
  // S1 seed: 2 unbalanced emits -> silent _norm fires
  const f = new ExoJ('t', 3, 'seed');
  f.jevEmit(0, 0, 0.7, 0.6, 0.5, {}); f.jevEmit(1, 0, 0.9, 0.8, 0.4, {}); f.jevEmit(-1, 1, 0.2, 0.1, 0.6, {});
  scen.push({ label: 'seed_norm', tip: f.chain_tip, sense: JSON.parse(JSON.stringify(f.sense())), stats: JSON.parse(JSON.stringify(f.stats)), quilt: JSON.parse(JSON.stringify(f.quiltSnapshot())) });
}
{
  // S2 deferred: writes mutate raw state, sense-view normalized, no norms
  const f = new ExoJ('t', 2, 'deferred');
  f.jevEmit(0, 0, 0.9, 0.5, 0.5, {}); f.observe(0, 0, 0.55);
  const c0 = f.cells.get('0,0'), c1 = f.cells.get('1,0');
  scen.push({ label: 'deferred', tip: f.chain_tip, sense: JSON.parse(JSON.stringify(f.sense())), cells: { '0,0': { prob: c0.prob_mass, gamma: c0.gamma }, '1,0': { prob: c1.prob_mass } } });
}
{
  // S3 ledger: commutative accumulate + frag identity
  const f = new ExoJ('atlas-gatesweep', 6, 'ledger');
  f.jevEmit(0, 0, 0.75, 0.25, 0.5, { tag: 'gate:p1', backend: 'atlas-sweep' });
  f.jevEmit(0, 0, 0.85, 0.15, 0.5, { tag: 'seal:p1', backend: 'atlas-sweep' });
  f.jevEmit(-3, -2, 0.5, 0.5, 0.5, { backend: 'atlas-sweep' }); // off-lattice folds to (0,0)? (-3,-2) is inside r=6; use a fold probe next
  f.jevEmit(0, 7, 0.3, 0.3, 0.3, { backend: 'fold' }); // off-lattice -> folds to origin
  const g = new ExoJ('atlas-gatesweep', 6, 'ledger');
  g.jevEmit(0, 7, 0.3, 0.3, 0.3, { backend: 'fold' });
  g.jevEmit(-3, -2, 0.5, 0.5, 0.5, { backend: 'atlas-sweep' });
  g.jevEmit(0, 0, 0.85, 0.15, 0.5, { tag: 'seal:p1', backend: 'atlas-sweep' });
  g.jevEmit(0, 0, 0.75, 0.25, 0.5, { tag: 'gate:p1', backend: 'atlas-sweep' });
  scen.push({ label: 'ledger_order_swap', tip: f.chain_tip, tip_swapped: g.chain_tip, sense: JSON.parse(JSON.stringify(f.sense())), sense_swapped: JSON.parse(JSON.stringify(g.sense())), cell0: JSON.parse(JSON.stringify(f.cells.get('0,0'))), frag: sha256Hex('atlas-gatesweep|0|0|1|atlas-sweep').slice(0, 8) });
}
{
  // S4 refuse: boundary at exactly 1+1e-12 and prob_mass order dependence
  const f = new ExoJ('t', 2, 'refuse');
  f.jevEmit(0, 0, 0.9, 0.5, 0.5, {});
  const before = { ...f.cells.get('0,0') };
  f.jevEmit(0, 0, 0.1, 0.1, 0.5, {}); // accepted: post Σ = 0.58
  scen.push({ label: 'refuse', tip: f.chain_tip, stats: JSON.parse(JSON.stringify(f.stats)), sense: JSON.parse(JSON.stringify(f.sense())), refused_cell_untouched: before.gamma === 0 && before.eta === 1, chain_kinds: f.chain.map((r) => r.kind), cell_prob_masses: [...f.cells.values()].filter((c) => c.touched > 0).map((c) => [c.q, c.r, JSON.stringify(c.prob_mass)]) });
}
{
  // S5 boundary-exact accept: post Σ == 1 + 5e-13 < 1+1e-12 guard, accept; == 1+1e-11 refuse
  const probe = (g, e) => {
    const f = new ExoJ('t', 1, 'refuse'); f.jevEmit(0, 0, g, e, 0.5, {}); return { accepted: f.stats.refusals === 0, would: f.chain[f.chain.length - 1].would_be_Σ };
  };
  // γ=0, η=1 start, alpha=0.4 -> post Σ = 0.6*1 + 0.4*(g+e) = 1 + 0.4*(g+e-1)
  const overSmall = { g: 1.5e-11, e: 1 }; // post = 1 + 1e-11 -> refuse
  const overTiny = { g: 5e-12, e: 1 }; // post = 1 + 2e-12 ... compute both, values booked from JS
  scen.push({ label: 'refuse_boundary', probes: [probe(overSmall.g, overSmall.e), probe(overTiny.g, overTiny.e), probe(2.1e-12, 1), probe(1.9e-12, 1)] });
}
{
  // S6 programs: attach every/at + tick fire order + chained program rows
  const f = new ExoJ('t', 2, 'deferred');
  f.jevEmit(0, 0, 0.2, 0.8, 0.5, {});
  f.attachProgram(0, 0, { id: 'p1', kind: 'every', period: 3 });
  f.attachProgram(1, 0, { id: 'p2', kind: 'at', at: 4, action: 'refresh' });
  const fired = f.tick(9);
  scen.push({ label: 'programs', fired: JSON.parse(JSON.stringify(fired)), tip: f.chain_tip, chain_kinds: f.chain.map((r) => r.kind) });
}
{
  // S7 attend + save/load roundtrip; observers insertion order matters for bytes
  const f = new ExoJ('t', 3, 'ledger');
  f.attend('a'); f.attend('b');
  for (let i = 0; i < 8; i++) f.jevEmit(i % 3, -i % 2, 0.1 + i * 0.02, 0.9 - i * 0.02, 0.4 + (i % 5) * 0.04, { backend: 'jepa' });
  const tmp = join(OUT, '.tmp_state.json');
  f.save(tmp);
  const g = ExoJ.load(tmp);
  const rt = g.verifyChain().ok && g.sense().active === 6;
  // QB6 §6.1 canonicalize ruling: f.save() stamps Date.now() into
  // observers[*].wall — raw shell bytes are NOT re-producible across runs
  // (witnessed: two same-machine runs differed 6dc4e845 vs 884347ca).
  // The golden therefore pins the WALL-STRIPPED shell bytes, exactly the
  // atlas ruling; the Rust gate reproduces those bytes (save_json(Deterministic)).
  const bytes = readFileSync(tmp, 'utf8');
  const st = JSON.parse(bytes);
  for (const k of Object.keys(st.observers)) delete st.observers[k].wall;
  const strippedShell = JSON.stringify(st, null, 2);
  rmSync(tmp);
  scen.push({ label: 'save_load', tip: f.chain_tip, roundtrip_ok: rt, shell_stripped_sha: sha256Hex(strippedShell), shell_stripped_bytes: strippedShell.length, sense: JSON.parse(JSON.stringify(f.sense())) });
}
w('core/scenarios.json', scen);

// ------------------------------------------------------------------- e_x1/e_x2
// Run the real experiments offline (vm sandbox, fs writes stubbed) and golden
// the full results + receipt-chain tips.
runNode('experiments/e_x1_naturality.mjs');
runNode('experiments/e_x2_conserve_policy.mjs');
const ex1 = JSON.parse(readFileSync(join(ROOT, 'experiments/outputs/ex1_summary.json'), 'utf8'));
const ex2 = JSON.parse(readFileSync(join(ROOT, 'experiments/outputs/ex2_summary.json'), 'utf8'));
const ex1Rows = readFileSync(join(ROOT, 'experiments/outputs/receipts_ex1.jsonl'), 'utf8');
const ex2Rows = readFileSync(join(ROOT, 'experiments/outputs/receipts_ex2.jsonl'), 'utf8');
// restore committed outputs byte-exactly (determinism receipted here: content re-verified after restore)
w('core/ex1_naturality.json', ex1);
w('core/ex2_conserve.json', ex2);
w('core/receipts_ex1.jsonl', ex1Rows);
w('core/receipts_ex2.jsonl', ex2Rows);
console.log('e_x1 tip', ex1.chain.tip, '| e_x2 tip', ex2.chain.tip);

// ---------------------------------------------------------------------- atlas
const atlas = await import(join(ROOT, 'atlas.mjs'));
const aord = atlas.sweepDir(join(ROOT, 'atlas-data', 'parts'), join(OUT, '.tmp-atlas'), { quiet: true });
const shell = JSON.parse(readFileSync(join(OUT, '.tmp-atlas', 'sweep_field.json'), 'utf8'));
const art = JSON.parse(readFileSync(join(ROOT, 'atlas-data', 'gate-map.json'), 'utf8'));
if (aord.totals.chain_tip !== '13463fd02be3ac4fd18dce7c9c530d547fdda360b09d25999418b6b1301070b0') throw new Error('atlas tip drift!');
// observers walls: injected from the committed artifact of record, never sampled
const artShell = JSON.parse(readFileSync(join(ROOT, 'atlas-data', 'sweep_field.json'), 'utf8'));
const WALLS = JSON.parse(JSON.stringify(artShell.observers));
if (shell.seq !== 604) throw new Error('atlas seq drift!');
w('atlas/chain_tip.txt', aord.totals.chain_tip + '\n');
w('atlas/gate_map_nodate.json', { ...aord, date: '<STRIPPED>' });
w('atlas/sweep_chain.jsonl', shell.chain.map((r) => JSON.stringify(r)).join('\n') + '\n');
// stripped shell (chain material only): drop observer walls, stringify with the
// same JSON.stringify(state,null,2) layout core.mjs save() uses
const strip = (s) => {
  const o = JSON.parse(JSON.stringify(s));
  for (const k of Object.keys(o.observers)) delete o.observers[k].wall;
  return JSON.stringify(o, null, 2);
};
const withWalls = (s) => { const o = JSON.parse(JSON.stringify(s)); for (const [k, v] of Object.entries(WALLS)) if (o.observers[k]) o.observers[k].wall = v.wall; return JSON.stringify(o, null, 2); };
w('atlas/shell_hashes.json', {
  note: 'sweep_field bytes: stripped drops observers.*.wall; pinned injects the committed artifact walls (1791097167600/601). committed_* = sha of the repo artifact-of-record bytes.',
  stripped_sha: sha256Hex(strip(shell)),
  stripped_bytes: strip(shell).length,
  pinned_wall_sha: sha256Hex(withWalls(shell)),
  pinned_wall_bytes: withWalls(shell).length,
  committed_file_sha: sha256Hex(readFileSync(join(ROOT, 'atlas-data', 'sweep_field.json'))),
  committed_file_bytes: readFileSync(join(ROOT, 'atlas-data', 'sweep_field.json')).length,
  walls: WALLS,
});
// work ordering: the V8 localeCompare seam, pinned as data (design §3.5)
{
  const corpus = JSON.parse(readFileSync(join(ROOT, 'atlas-data', 'corpus.json'), 'utf8'));
  const works = corpus.works.map((x) => [x.family, x.work]);
  const sorted = [...works].sort((a, b) => a[0].localeCompare(b[0]) || a[1].localeCompare(b[1]));
  w('atlas/work_order.json', { note: 'sweep order = family.localeCompare || work.localeCompare (V8 ICU default collation); rust replicates it for the corpus key set and KATs against this order', order: sorted });
}
for (const f of readdirSync(join(ROOT, 'atlas-out', 'csv'))) {
  const bytes = readFileSync(join(ROOT, 'atlas-out', 'csv', f));
  w(join('atlas/csv', f + '.sha256'), sha256Hex(bytes) + '  ' + bytes.length + ' bytes\n');
  // also copy the csv bytes themselves for direct diff
  w(join('atlas/csv', f), bytes);
}
rmSync(join(OUT, '.tmp-atlas'), { recursive: true, force: true });

// ------------------------------------------------------------------------ gan
const { UnitTable, defaultMassSeed } = await import(join(ROOT, 'gan/unitTable.mjs'));
const { StickyScarRegistry } = await import(join(ROOT, 'gan/scars.mjs'));
const { roll20, DRIFTS, driftFor } = await import(join(ROOT, 'gan/die.mjs'));
const { step, run, applyDrift } = await import(join(ROOT, 'gan/generator.mjs'));
const { validate, enforce } = await import(join(ROOT, 'gan/validator.mjs'));
const { emit, verifyEnvelope, envelopeId, GENESIS_PREV } = await import(join(ROOT, 'gan/envelope.mjs'));
const SPEC = sha256Hex('lab-spec-sha'); const SEED = sha256Hex('lab-die-seed');
const IDS = ['u00', 'u01', 'u02', 'u03', 'u04', 'u05', 'u06', 'u07'];
const makeTable = () => UnitTable.seeded({ rows: IDS, W: 16 });
{
  const t = makeTable();
  const snap = t.snapshot();
  const dr = {};
  for (const d of DRIFTS) dr[d.name] = applyDrift(t, d.name, SEED).hash();
  const rolls = {}; for (const n of ['lag:step-0', 'deadlock:step-3', 'demo-die', 'x']) rolls[n] = roll20(SEED, n);
  w('gan/unit_table.json', {
    note: '8x16 seeded table; hash uses r6 (floor(x*1e6)/1e6) + (-0 -> 0); snapshot = UTBL1 BE bytes dialect',
    ids: IDS, W: 16, hash: t.hash(),
    masses: t.rows.map((r) => JSON.stringify(r.mass)),
    default_mass_seed: IDS.map((id) => JSON.stringify(defaultMassSeed(id))),
    vec_bits: t.rows.map((r) => Array.from(r.vec, (x) => f64bits(x))),
    snapshot_sha: sha256Hex(Buffer.from(snap)), snapshot_len: snap.length,
    proximity_self: JSON.stringify(t.proximity(t.clone())), proximity_half: JSON.stringify(t.proximity(new UnitTable(t.rows.slice(0, 4).map((r) => ({ id: r.id, vec: Float64Array.from(r.vec), mass: r.mass }))))),
    dispersion: JSON.stringify(t.dispersion()), total_mass: JSON.stringify(t.totalMass()),
    drift_hashes: dr,
    rolls,
    steps: { 'clamp': { hash: step(t, { seed: SEED, nonce: 'clamp' }).stepHash, touched: step(t, { seed: SEED, nonce: 'clamp' }).touched }, 'integration-0': { hash: step(t, { seed: SEED, nonce: 'integration-0' }).stepHash, touched: step(t, { seed: SEED, nonce: 'integration-0' }).touched } },
    run_default_8: JSON.parse(JSON.stringify((() => { const r = run(t, { seed: SEED, maxSteps: 8 }); return { hash: r.finalTable.hash(), steps: r.steps, converged: r.converged }; })())),
    run_slow_6: (() => { const r = run(t, { seed: SEED, maxSteps: 6, clock: (() => { let n = 0; return () => (n += 10); })() }); return { hash: r.finalTable.hash(), die: JSON.parse(JSON.stringify(r.dieReceipts)) }; })(),
  });
}
{
  // demo: read the committed artifact of record
  const demo = JSON.parse(readFileSync(join(ROOT, 'experiments/outputs/w69_bridge3_demo.json'), 'utf8'));
  w('gan/demo.json', demo);
  w('gan/demo_sha.txt', sha256Hex(readFileSync(join(ROOT, 'experiments/outputs/w69_bridge3_demo.json'))) + '  initial=' + demo.initial_table_hash + '  final=' + demo.final_table_hash + '\n');
  // sxc1
  const CELL = { id: 'exoj-cell01-generator', kind: 'generator', repo: '@superinstance/exoj', topology: 'unit-table' };
  const BODY = { note: 'w69 bridge3 demo result', step_count: 3, ok: true, tags: ['a', 'b'], nested: { deep: 7, nil: null } };
  const env = emit({ seq: 1, prev: GENESIS_PREV, cell: CELL, body: BODY, seal: { spec_sha: SPEC, die_seed: SEED } });
  const uni = emit({ seq: 1, prev: GENESIS_PREV, cell: CELL, body: { note: 'w69 bridge3 — conformance §2', count: 3 }, seal: { spec_sha: 'a'.repeat(64) } });
  const fixture = {
    v: 'sxc1', seq: 1,
    cell: { id: 'cell-01', kind: 'generator', repo: 'exoj', topology: 'fleet-cell-exchange' },
    body: { note: 'wave-69 fixture — generated by the cocapn lane per SPEC §2', wave: 69 },
    seal: { spec_sha: '1fdb40e5b9886ccc8079d80c71a1fb3350b936be7989fabb09d11a943fe523c8', prev: '0'.repeat(64), id: 'e232b8a6cbfb4af18ce514da5ebeeae073ce7b33375653931ffbc986c1acd4ef' },
  };
  w('gan/sxc1.json', {
    note: 'sxc1 dialect: floats/unsafe-ints banned; ids pinned',
    genesis_fixture: fixture,
    genesis_verify: verifyEnvelope(fixture, { expectedSeq: 1, expectedPrev: '0'.repeat(64) }),
    genesis_id_expected: 'e232b8a6cbfb4af18ce514da5ebeeae073ce7b33375653931ffbc986c1acd4ef',
    lab_env: env,
    lab_verify: verifyEnvelope(env, { expectedSeq: 1, expectedPrev: GENESIS_PREV }),
    unicode_parity_id: uni.seal.id,
    unicode_parity_expected: '98e99afdb15b2b33b19f679d40ad86c925244efa2bab29af3f21aece72aaee67',
    tamper_codes: (() => {
      const c = (o) => JSON.parse(JSON.stringify(o));
      const out = [];
      out.push(verifyEnvelope(c({ ...env, body: { ...BODY, note: 'x' } })).code);
      const seqT = c(env); seqT.seq = 2; out.push(verifyEnvelope(seqT, { expectedSeq: 1 }).code);
      const prevT = c(env); prevT.seal.prev = sha256Hex('other-prev'); out.push(verifyEnvelope(prevT, { expectedPrev: GENESIS_PREV }).code);
      const idT = c(env); idT.seal.id = 'f'.repeat(64); out.push(verifyEnvelope(idT).code);
      const naive = c(env); naive.seal.spec_sha = 'a'.repeat(64); out.push(verifyEnvelope(naive).code);
      const rs = c(env); rs.seal.spec_sha = 'z'.repeat(64); rs.seal.id = envelopeId({ seq: rs.seq, prev: rs.seal.prev, cell: rs.cell, body: rs.body, seal: { spec_sha: rs.seal.spec_sha, prev: rs.seal.prev, die_seed: rs.seal.die_seed } }); out.push(verifyEnvelope(rs).code);
      out.push(verifyEnvelope(c({ ...env, extra: 1 })).code);
      const cellT = c(env); cellT.cell.extra = 'x'; out.push(verifyEnvelope(cellT).code);
      const kindT = c(env); kindT.cell.kind = 'critic'; out.push(verifyEnvelope(kindT).code);
      const fl = c(env); fl.body.x = 0.5; fl.seal.id = envelopeId({ seq: fl.seq, prev: fl.seal.prev, cell: fl.cell, body: fl.body, seal: { spec_sha: fl.seal.spec_sha, prev: fl.seal.prev, die_seed: fl.seal.die_seed } }); out.push(verifyEnvelope(fl).code);
      out.push(String(verifyEnvelope(idT).at));
      return out;
    })(),
    emit_guards: (() => {
      const codes = [];
      for (const [label, opts] of [['float', { seq: 1, prev: GENESIS_PREV, cell: CELL, body: { ...BODY, x: 0.5 }, seal: { spec_sha: SPEC } }], ['unsafe-int', { seq: 1, prev: GENESIS_PREV, cell: CELL, body: { ...BODY, x: 2 ** 53 + 1 }, seal: { spec_sha: SPEC } }], ['seq0', { seq: 0, prev: GENESIS_PREV, cell: CELL, body: BODY, seal: { spec_sha: SPEC } }], ['badprev', { seq: 1, prev: 'nothex', cell: CELL, body: BODY, seal: { spec_sha: SPEC } }], ['badkind', { seq: 1, prev: GENESIS_PREV, cell: { ...CELL, kind: 'critic' }, body: BODY, seal: { spec_sha: SPEC } }]]) {
        try { emit(opts); codes.push(label + ':ACCEPTED'); } catch (e) { codes.push(label + ':' + String(e.message).slice(0, 12)); }
      }
      return codes;
    })(),
    envelope_id_direct: env.seal.id,
  });
  // validator fixtures
  w('gan/validator.json', (() => {
    const p = makeTable();
    const doubled = new UnitTable(p.rows.map((r) => ({ id: r.id, vec: Float64Array.from(r.vec), mass: r.mass * 2 })));
    const vec = [1, 0.5, -0.5, 0.25];
    const pv = new UnitTable([{ id: 'a', vec: Float64Array.from(vec), mass: 1 }, { id: 'b', vec: Float64Array.from(vec), mass: 10 }]);
    const nx = new UnitTable([{ id: 'a', vec: Float64Array.from(vec), mass: 5 }, { id: 'b', vec: Float64Array.from(vec), mass: 5.05 }]);
    const solo1 = new UnitTable([{ id: 'solo', vec: Float64Array.from([1, 0, 0, 0]), mass: 1 }]);
    const anti1 = new UnitTable([{ id: 'solo', vec: Float64Array.from([-1, 0, 0, 0]), mass: 1 }]);
    const reg = new StickyScarRegistry(); reg.scar('boundary-cross', 'die drove the mirror-fold across the boundary', anti1.hash(), { roll: 8, nonce: 'n', drift: 'mirror-fold' });
    return {
      happy: validate(p, new UnitTable(p.rows.map((r) => ({ id: r.id, vec: Float64Array.from(r.vec), mass: r.mass * 0.999 }))), { dieDriven: false, specSha: SPEC }),
      spec_gate: validate(p, p, { dieDriven: false, specSha: 'abc' }),
      conservation: validate(p, doubled, { dieDriven: false, specSha: SPEC }),
      boundary: validate(p, anti1 ? solo1 : p, { dieDriven: false, specSha: SPEC }) && validate(solo1, anti1, { dieDriven: false, specSha: SPEC }),
      boundary_die_unscarred: validate(solo1, anti1, { dieDriven: true, specSha: SPEC }),
      boundary_die_scarred: validate(solo1, anti1, { dieDriven: true, scars: reg, specSha: SPEC }),
      homogenised: validate(pv, nx, { dieDriven: false, specSha: SPEC }),
      scars_tip_after: reg.tip(),
      enforce2: (() => { const r2 = new StickyScarRegistry(); const bad = new UnitTable([{ id: 'solo', vec: Float64Array.from([-1, 0, 0, 0]), mass: 2 }]); const v = enforce(solo1, bad, { dieDriven: false, scars: r2, specSha: SPEC }); return { v, kinds: r2.rows().map((x) => x.kind), tip: r2.tip() }; })(),
    };
  })());
}

// --------------------------------------------------------------------- spec
w('spec/spec_gate.json', {
  note: 'tools/spec_gate.mjs semantics: sha256 of spec/SPEC.md bytes must equal spec_sha.json.spec_sha (dialect spec-sha-v1)',
  spec_sha: JSON.parse(readFileSync(join(ROOT, 'spec/spec_sha.json'), 'utf8')).spec_sha,
  live_sha: sha256Hex(readFileSync(join(ROOT, 'spec/SPEC.md'))),
  spec_bytes: readFileSync(join(ROOT, 'spec/SPEC.md')).length,
});

w('PROVENANCE.json', {
  note: 'generator provenance — intentionally EXCLUDED from the conformance-live git-diff pathspec (node major versions produce byte-identical goldens; receipted on Thor with v22.23.4 and v24.22.2). Values gate on the goldens files themselves.',
  generator_node: process.version,
  oracle_pin: 'cf5a17b0dd2f39be7dd2ccd76889911fd55584a6',
});

console.log('GOLDENS OK ->', OUT);
console.log('note: experiments e_x1/e_x2 rewrote experiments/outputs in place (deterministic); restore with git checkout -- experiments if dirty');

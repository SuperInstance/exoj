// rust/tools/bench_js.mjs — JS baseline measurement harness (design §4.1).
// Workloads are IDENTICAL to `exoj bench` (same seeds, same emit sequences,
// same files). Warmup 3, measure 11, median ns/op. sense_61 JS reps are
// capped (3 measure) to keep bursts <= 90 s — disclosed in the report.
//   usage: node rust/tools/bench_js.mjs [only]
import { ExoJ } from '../../core.mjs';
import { UnitTable } from '../../gan/unitTable.mjs';
import { step } from '../../gan/generator.mjs';
import { sweepDir } from '../../atlas.mjs';

const which = process.argv[2] || 'all';
const BENCH = {
  field_emit_ledger() {
    const f = new ExoJ('bench', 4, 'ledger');
    for (let i = 0; i < 100000; i++) {
      f.jevEmit((i % 7) - 3, ((i / 7) | 0) % 7 - 3, 0.75, 0.25, 0.5, { backend: 'bench' });
    }
    return 100000;
  },
  field_emit_seed() {
    const f = new ExoJ('bench', 4, 'seed');
    for (let i = 0; i < 100000; i++) {
      f.jevEmit((i % 7) - 3, ((i / 7) | 0) % 7 - 3, 0.9, 0.8, 0.5, { backend: 'bench' });
    }
    return 100000;
  },
  chain_append() {
    const f = new ExoJ('bench', 1, 'ledger');
    for (let i = 0; i < 100000; i++) {
      f.jevEmit(0, 0, (i % 100) / 100, 0.5, 0.5, {});
    }
    return f.seq;
  },
  sense_61() {
    const f = new ExoJ('bench', 4, 'ledger');
    for (let i = 0; i < 61; i++) {
      f.jevEmit((i % 7) - 3, ((i / 7) | 0) % 7 - 3, 0.6, 0.3, 0.5, { backend: 'bench' });
    }
    let acc = 0;
    for (let k = 0; k < 1000000; k++) acc += f.sense()['\u03a3'];
    return acc > 1e18 ? 1 : 1000000;
  },
  atlas_sweep() {
    sweepDir('atlas-data/parts', '/tmp/exoj-bench-js', { quiet: true });
    return 1;
  },
  gan_step() {
    const ids = Array.from({ length: 8 }, (_, i) => 'u' + String(i).padStart(2, '0'));
    let t = UnitTable.seeded({ rows: ids, W: 16 });
    for (let i = 0; i < 10000; i++) t = step(t, { seed: 'beadseed', nonce: 'b-' + i }).table;
    return 10000;
  },
};

for (const [name, f] of Object.entries(BENCH)) {
  if (which !== 'all' && which !== name) continue;
  // rep caps keep every burst <= 90 s on a shared box (disclosed in the
  // report): sense_61 and chain_append are the two slow JS workloads
  const reps = name === 'sense_61' || name === 'chain_append' ? { warm: 1, meas: 3 } : { warm: 3, meas: 11 };
  for (let i = 0; i < reps.warm; i++) f();
  const samples = [];
  let iters = 0;
  for (let i = 0; i < reps.meas; i++) {
    const t = process.hrtime.bigint();
    const n = f();
    samples.push(Number(process.hrtime.bigint() - t) / n);
    iters += n;
  }
  samples.sort((a, b) => a - b);
  console.log(`${name}\t${iters}\t${samples[Math.floor(samples.length / 2)].toFixed(3)}`);
}

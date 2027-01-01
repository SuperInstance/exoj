import { createHash } from 'node:crypto';
const data = Buffer.alloc(256, 0x78);
for (let w = 0; w < 3; w++) for (let i = 0; i < 100000; i++) createHash('sha256').update(data).digest('hex');
const samples = [];
for (let m = 0; m < 5; m++) {
  const t = process.hrtime.bigint();
  for (let i = 0; i < 1000000; i++) createHash('sha256').update(data).digest('hex');
  samples.push(Number(process.hrtime.bigint() - t) / 1e6);
}
samples.sort((a, b) => a - b);
console.log(`node_sha256_256B_ns_per_op\t${samples[2].toFixed(1)}\t(median of 5 x 1e6, includes hex digest)`);

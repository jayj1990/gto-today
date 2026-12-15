// 솔버 결과(.bin)의 RFI 노드를 기존 차트(RYE / 9max rfi)와 비교한다.
// usage: node scripts/compare.mjs <bin> <rye|rfi100|rfi60|rfi40> [prefix]
import { execFileSync } from 'node:child_process';
import { readFileSync, existsSync } from 'node:fs';
const [bin, kind, prefix = 'open40'] = process.argv.slice(2);
const DATA = new URL('../../apps/web/public/data/', import.meta.url).pathname;
const W = (h) => (h.length === 2 ? 6 : h[2] === 's' ? 4 : 12);
const seats = ['UTG', 'UTG1', 'MP', 'LJ', 'HJ', 'CO', 'BTN', 'SB'];
const ryeName = {
  UTG: 'utg',
  UTG1: 'utg1',
  MP: 'utg2',
  LJ: 'mp',
  HJ: 'hj',
  CO: 'co',
  BTN: 'btn',
  SB: 'sb',
};
let path = '';
for (const s of seats) {
  const node = JSON.parse(
    execFileSync('./target/release/preflop-solver', ['json', bin, path], {
      maxBuffer: 1e8,
    }).toString(),
  );
  const file =
    kind === 'rye'
      ? `${DATA}rye/${prefix}-${ryeName[s]}.json`
      : `${DATA}preflop/9max_${kind.slice(3)}bb_rfi_${s}.json`;
  path += (path ? ',' : '') + 'f';
  if (!existsSync(file)) continue;
  const raw = JSON.parse(readFileSync(file, 'utf8'));
  const ref = raw.cells ?? raw;
  let mine = 0,
    theirs = 0,
    diff = 0;
  const worst = [];
  for (const h in node.hands) {
    const p = node.hands[h];
    const vp = node.actions.reduce((a, k, i) => a + (k === 'f' ? 0 : p[i]), 0); // 참가(림프 포함)
    const r = ref[h] ?? {};
    const rv = 1 - (r.fold ?? 0) - (Object.keys(r).length === 0 ? 1 : 0);
    mine += W(h) * vp;
    theirs += W(h) * rv;
    diff += W(h) * Math.abs(vp - rv);
    if (Math.abs(vp - rv) > 0.5)
      worst.push(`${h}(${(vp * 100).toFixed(0)}v${(rv * 100).toFixed(0)})`);
  }
  console.log(
    `${s.padEnd(5)} solver ${(mine / 13.26).toFixed(1)}%  ref ${(theirs / 13.26).toFixed(1)}%  |diff| ${(diff / 13.26).toFixed(1)}%p  ${process.env.WORST ? worst.join(' ') : ''}`,
  );
}

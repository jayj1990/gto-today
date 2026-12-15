// 탐색 화면 데이터(apps/web/public/data/pftree/<id>/*)를 Vercel Blob 으로 올린다.
//   node scripts/upload-blob.mjs <version> [id ...]     예: node scripts/upload-blob.mjs v1 mtt40 mtt20
// 경로는 pftree/<version>/<id>/<file>. 파일은 1년 캐시로 올리므로 다시 풀었으면 version 을 올리고
// apps/web/src/components/preflop-tree.tsx 의 PFTREE_BASE 도 같이 바꾼다(같은 경로 덮어쓰기는 CDN 에 옛 것이 남는다).
// 토큰은 환경변수 BLOB_READ_WRITE_TOKEN, 없으면 레포 루트 .env.local 에서 읽는다.
import { put } from '@vercel/blob';
import { readFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const dataDir = join(root, 'apps/web/public/data/pftree');
let token = process.env.BLOB_READ_WRITE_TOKEN;
if (!token) {
  const m = readFileSync(join(root, '.env.local'), 'utf8').match(
    /^BLOB_READ_WRITE_TOKEN="?([^"\n]+)"?$/m,
  );
  token = m?.[1];
}
if (!token) throw new Error('BLOB_READ_WRITE_TOKEN 없음');

const [version, ...rest] = process.argv.slice(2);
if (!version) throw new Error('usage: upload-blob.mjs <version> [id ...]');
const ids = rest.length ? rest : readdirSync(dataDir).filter((d) => !d.startsWith('.'));

const jobs = [];
for (const id of ids) for (const f of readdirSync(join(dataDir, id))) jobs.push([id, f]);
console.log(`${jobs.length} files → pftree/${version}/ (${ids.join(', ')})`);

let done = 0,
  bytes = 0,
  base = '';
async function one([id, f]) {
  const body = readFileSync(join(dataDir, id, f));
  for (let attempt = 1; ; attempt++) {
    try {
      const r = await put(`pftree/${version}/${id}/${f}`, body, {
        access: 'public',
        token,
        addRandomSuffix: false,
        allowOverwrite: true,
        contentType: f.endsWith('.json') ? 'application/json' : 'application/octet-stream',
        cacheControlMaxAge: 31536000,
      });
      base ||= r.url.slice(0, r.url.indexOf(`/${id}/`));
      break;
    } catch (e) {
      if (attempt >= 5) throw e;
      await new Promise((r) => setTimeout(r, 1000 * attempt));
    }
  }
  bytes += body.length;
  if (++done % 200 === 0) console.log(`  ${done}/${jobs.length} ${(bytes / 1e6).toFixed(0)}MB`);
}
let i = 0;
await Promise.all(
  Array.from({ length: 12 }, async () => {
    while (i < jobs.length) await one(jobs[i++]);
  }),
);
console.log(`done ${done} files ${(bytes / 1e6).toFixed(1)}MB\nbase ${base}`);

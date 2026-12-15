'use client';

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

/**
 * 프리플랍 트리 탐색기. preflop-solver 가 내보낸 청크(/data/pftree/<id>/c{k}.bin)를
 * 필요한 만큼만 받아 온다. 레코드 형식은 preflop-solver/src/main.rs 의 export() 주석 참고.
 */
type Meta = {
  id: string;
  stack: number;
  ante: number;
  rake: number;
  nodes: number;
  chunk: number;
  positions: string[];
};
type Act = { kind: number; amount: number; child: number };
type TNode = { player: number; visits: number; acts: Act[]; probs: Uint8Array };
type Step = { node: TNode; pick: number };

const FOLD = 0;
const CALL = 1;
const RAISE = 2;
const TERMINAL = 0xffffffff;
const RANKS = 'AKQJT98765432';
const LOW_VISITS = 3000;

const CONFIGS: { id: string; label: string }[] = [
  { id: 'mtt40', label: '토너 40bb' },
  { id: 'mtt20', label: '토너 20bb' },
  { id: 'mtt60', label: '토너 60bb' },
  { id: 'mtt10', label: '토너 10bb' },
  { id: 'mtt100', label: '토너 100bb' },
  { id: 'cash100', label: '캐시 100bb' },
  { id: 'cash300', label: '캐시 300bb' },
];

function parseNode(buf: ArrayBuffer, j: number): TNode {
  const dv = new DataView(buf);
  const count = dv.getUint32(0, true);
  let o = 4 + 4 * count + dv.getUint32(4 + 4 * j, true);
  const player = dv.getUint8(o);
  const n = dv.getUint8(o + 1);
  const visits = dv.getUint32(o + 2, true);
  o += 6;
  const acts: Act[] = [];
  for (let a = 0; a < n; a++) {
    acts.push({
      kind: dv.getUint8(o),
      amount: dv.getFloat32(o + 1, true),
      child: dv.getUint32(o + 5, true),
    });
    o += 9;
  }
  return { player, visits, acts, probs: new Uint8Array(buf, o, 169 * n) };
}

function actColor(acts: Act[], i: number): string {
  const a = acts[i];
  if (!a) return 'var(--color-fold)';
  if (a.kind === FOLD) return 'var(--color-fold)';
  if (a.kind === CALL) return 'var(--color-call)';
  if (a.kind === RAISE) {
    const firstRaise = acts.findIndex((x) => x.kind === RAISE);
    return i === firstRaise ? 'var(--color-raise)' : 'var(--color-warning)';
  }
  return 'var(--color-raise-deep)';
}

function combos(c: number): number {
  const x = Math.floor(c / 13);
  const y = c % 13;
  return x === y ? 6 : x > y ? 4 : 12;
}

/**
 * 데이터 위치. 870MB 라 git 에 두지 않고 Vercel Blob(gto-today-pftree)에서 읽는다.
 * 다시 풀어 올릴 때는 preflop-solver/scripts/upload-blob.mjs 의 version 과 여기 v 숫자를 같이 올린다.
 * 로컬에서 방금 내보낸 public/data/pftree 를 보려면 NEXT_PUBLIC_PFTREE_BASE=/data/pftree.
 */
const PFTREE_BASE =
  process.env.NEXT_PUBLIC_PFTREE_BASE ??
  'https://soilsriymyvfglys.public.blob.vercel-storage.com/pftree/v1';

export function PreflopTree() {
  const [cfg, setCfg] = useState('mtt40');
  const [meta, setMeta] = useState<Meta | null>(null);
  const [missing, setMissing] = useState(false);
  const [steps, setSteps] = useState<Step[]>([]);
  const [cur, setCur] = useState<TNode | null>(null);
  const [ended, setEnded] = useState(false);
  const [sel, setSel] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [hover, setHover] = useState<number | null>(null);
  const curSeat = useRef<HTMLDivElement | null>(null);
  const chunks = useRef(new Map<string, Promise<ArrayBuffer>>());
  // 이동할 때마다 올린다. 청크를 받는 사이 설정 변경·되돌리기가 끼어들면 늦게 온 응답을 버린다.
  const nav = useRef(0);

  const loadNode = useCallback(async (id: string, m: Meta, idx: number): Promise<TNode> => {
    const k = Math.floor(idx / m.chunk);
    const key = `${id}/${k}`;
    let p = chunks.current.get(key);
    if (!p) {
      p = fetch(`${PFTREE_BASE}/${id}/c${k}.bin`).then((r) =>
        r.ok ? r.arrayBuffer() : Promise.reject(new Error(`chunk ${r.status}`)),
      );
      chunks.current.set(key, p);
      // 실패한 요청은 캐시에서 빼서 다시 누르면 재시도되게 한다.
      p.catch(() => chunks.current.delete(key));
    }
    return parseNode(await p, idx % m.chunk);
  }, []);

  useEffect(() => {
    let alive = true;
    nav.current++;
    setBusy(false);
    setMeta(null);
    setCur(null);
    setSteps([]);
    setEnded(false);
    setSel(null);
    setMissing(false);
    fetch(`${PFTREE_BASE}/${cfg}/meta.json`)
      .then((r) => (r.ok ? (r.json() as Promise<Meta>) : Promise.reject(new Error('missing'))))
      .then(async (m) => {
        const root = await loadNode(cfg, m, 0);
        if (alive) {
          setMeta(m);
          setCur(root);
        }
      })
      .catch(() => alive && setMissing(true));
    return () => {
      alive = false;
    };
  }, [cfg, loadNode]);

  const pick = async (i: number) => {
    if (!meta || !cur || busy) return;
    const act = cur.acts[i];
    if (!act) return;
    const next = [...steps, { node: cur, pick: i }];
    setSel(null);
    if (act.child === TERMINAL) {
      setSteps(next);
      setEnded(true);
      return;
    }
    const id = ++nav.current;
    setBusy(true);
    try {
      const node = await loadNode(cfg, meta, act.child);
      if (id !== nav.current) return;
      setSteps(next);
      setCur(node);
    } catch {
      // 네트워크 실패: 지금 화면을 그대로 두고 다시 누르게 한다.
    } finally {
      if (id === nav.current) setBusy(false);
    }
  };

  const rewind = (n: number) => {
    const target = steps[n];
    if (!target) return;
    nav.current++;
    setBusy(false);
    setCur(target.node);
    setSteps(steps.slice(0, n));
    setEnded(false);
    setSel(null);
  };

  const raised = steps.some((s) => (s.node.acts[s.pick]?.kind ?? 0) >= RAISE);
  const label = (node: TNode, a: Act, raisedBefore: boolean): string => {
    if (a.kind === FOLD) return '폴드';
    if (a.kind === CALL) {
      if (raisedBefore) return '콜';
      return meta?.positions[node.player] === 'BB' ? '체크' : '림프';
    }
    if (a.kind === RAISE) return `레이즈 ${Number(a.amount.toFixed(1))}bb`;
    return '올인';
  };

  // 아직 행동하지 않은 자리를 누르면 그 앞사람들을 모두 폴드시키고 그 자리로 간다.
  const foldTo = async (seat: number) => {
    if (!meta || !cur || ended || busy) return;
    const id = ++nav.current;
    setBusy(true);
    try {
      let node = cur;
      const next = [...steps];
      for (let guard = 0; guard < 9 && node.player !== seat; guard++) {
        const fi = node.acts.findIndex((x) => x.kind === FOLD);
        const act = node.acts[fi];
        if (!act || act.child === TERMINAL) break;
        next.push({ node, pick: fi });
        node = await loadNode(cfg, meta, act.child);
        if (id !== nav.current) return;
      }
      setSel(null);
      setSteps(next);
      setCur(node);
    } catch {
      // 네트워크 실패: 지금 화면을 그대로 두고 다시 누르게 한다.
    } finally {
      if (id === nav.current) setBusy(false);
    }
  };

  // 지금 행동할 사람이 앞서 고른 액션으로 좁혀진 레인지(클래스별 가중치 0-1).
  const reach = useMemo(() => {
    const w = new Float32Array(169).fill(1);
    if (!cur) return w;
    for (const s of steps) {
      if (s.node.player !== cur.player) continue;
      const n = s.node.acts.length;
      for (let c = 0; c < 169; c++)
        w[c] = (w[c] ?? 0) * ((s.node.probs[c * n + s.pick] ?? 0) / 255);
    }
    return w;
  }, [cur, steps]);

  const freq = useMemo(() => {
    if (!cur) return [];
    const n = cur.acts.length;
    const f = new Array<number>(n).fill(0);
    let tot = 0;
    for (let c = 0; c < 169; c++) {
      const w = (reach[c] ?? 0) * combos(c);
      tot += w;
      for (let a = 0; a < n; a++) f[a] = (f[a] ?? 0) + (w * (cur.probs[c * n + a] ?? 0)) / 255;
    }
    return f.map((x) => (tot > 0 ? (x / tot) * 100 : 0));
  }, [cur, reach]);

  const pos = (p: number) => meta?.positions[p] ?? '';

  useEffect(() => {
    curSeat.current?.scrollIntoView({ block: 'nearest', inline: 'center', behavior: 'smooth' });
  }, [cur]);

  // 지난 결정 카드에서 다른 액션을 고르면 그 시점으로 되돌아가 그 액션으로 진행한다.
  const repick = async (n: number, i: number) => {
    const target = steps[n];
    if (!meta || !target || busy) return;
    const act = target.node.acts[i];
    if (!act) return;
    const id = ++nav.current;
    setBusy(true);
    try {
      const next = [...steps.slice(0, n), { node: target.node, pick: i }];
      setSel(null);
      if (act.child === TERMINAL) {
        setSteps(next);
        setCur(target.node);
        setEnded(true);
        return;
      }
      const node = await loadNode(cfg, meta, act.child);
      if (id !== nav.current) return;
      setSteps(next);
      setCur(node);
      setEnded(false);
    } catch {
      // 네트워크 실패: 지금 화면을 그대로 두고 다시 누르게 한다.
    } finally {
      if (id === nav.current) setBusy(false);
    }
  };

  const handName = (c: number) => {
    const i = 12 - Math.floor(c / 13);
    const j = 12 - (c % 13);
    return `${RANKS[Math.min(i, j)]}${RANKS[Math.max(i, j)]}${i === j ? '' : i < j ? 's' : 'o'}`;
  };

  // 액션별 콤보 수(앞선 액션으로 좁혀진 레인지 기준).
  const comboCount = useMemo(() => {
    if (!cur) return { per: [] as number[], total: 0 };
    const n = cur.acts.length;
    const per = new Array<number>(n).fill(0);
    let total = 0;
    for (let c = 0; c < 169; c++) {
      const w = (reach[c] ?? 0) * combos(c);
      total += w;
      for (let a2 = 0; a2 < n; a2++)
        per[a2] = (per[a2] ?? 0) + (w * (cur.probs[c * n + a2] ?? 0)) / 255;
    }
    return { per, total };
  }, [cur, reach]);

  const raisedAt = (n: number) =>
    steps.slice(0, n).some((t) => (t.node.acts[t.pick]?.kind ?? 0) >= RAISE);
  const acted = new Set(steps.map((s) => s.node.player));
  const waiting =
    meta && cur && !ended
      ? meta.positions.map((_, p) => p).filter((p) => p > cur.player && !acted.has(p))
      : [];
  const shown = sel ?? null;

  return (
    <section className="flex flex-col gap-3">
      <div className="flex gap-1.5 overflow-x-auto pb-1">
        {CONFIGS.map((c) => (
          <button
            key={c.id}
            type="button"
            onClick={() => setCfg(c.id)}
            className="min-h-[44px] shrink-0 rounded-[var(--radius-chip)] border px-3 text-[12px] font-semibold"
            style={{
              borderColor: cfg === c.id ? 'var(--color-accent)' : 'var(--color-border)',
              color: cfg === c.id ? 'var(--color-accent)' : 'var(--color-fg-muted)',
            }}
          >
            {c.label}
          </button>
        ))}
      </div>

      {missing && <p className="text-fg-muted text-[13px]">이 설정은 아직 계산 중이에요.</p>}

      {meta && cur && (
        <>
          {/* 액션 시퀀스: 자리마다 카드 한 장. 지난 자리는 고른 액션이 켜져 있고 다른 액션을 눌러 갈아탈 수 있다. */}
          <div className="flex items-stretch gap-1.5 overflow-x-auto pb-1">
            <button
              type="button"
              onClick={() => rewind(0)}
              disabled={steps.length === 0}
              className="min-h-[44px] shrink-0 rounded-[var(--radius-chip)] border px-2.5 text-[12px] disabled:opacity-40"
              style={{ borderColor: 'var(--color-border)' }}
            >
              처음
            </button>
            {steps.map((s, n) => (
              <div
                key={n}
                className="flex w-[92px] shrink-0 flex-col gap-1 rounded-[var(--radius-card)] p-1.5"
                style={{ background: 'var(--color-surface)' }}
              >
                <span className="text-fg-muted px-1 text-[11px] font-bold">
                  {pos(s.node.player)}
                </span>
                {s.node.acts.map((a, i) => {
                  const on = i === s.pick;
                  return (
                    <button
                      key={i}
                      type="button"
                      disabled={busy}
                      onClick={() => (on ? rewind(n) : repick(n, i))}
                      className={`${on ? 'flex min-h-[44px] sm:min-h-[28px]' : 'hidden min-h-[28px] sm:flex'} items-center rounded-[4px] px-1.5 text-left text-[11px] font-semibold leading-tight`}
                      style={{
                        background: on ? actColor(s.node.acts, i) : 'transparent',
                        color: on ? 'var(--color-on-primary)' : 'var(--color-fg-muted)',
                        borderLeft: on ? 'none' : `3px solid ${actColor(s.node.acts, i)}`,
                      }}
                      title={on ? '이 자리의 선택으로 되돌아가기' : '이 액션으로 바꾸기'}
                    >
                      {label(s.node, a, raisedAt(n))}
                    </button>
                  );
                })}
              </div>
            ))}
            {!ended && (
              <div
                ref={curSeat}
                className="flex w-[92px] shrink-0 flex-col gap-1 rounded-[var(--radius-card)] p-1.5"
                style={{
                  background: 'var(--color-surface-raised)',
                  outline: '2px solid var(--color-accent)',
                  outlineOffset: '-2px',
                }}
              >
                <span className="px-1 text-[11px] font-bold">{pos(cur.player)}</span>
                <span className="text-fg-muted flex min-h-[44px] items-center px-1 text-[11px] sm:hidden">
                  차례
                </span>
                {cur.acts.map((a, i) => (
                  <button
                    key={i}
                    type="button"
                    disabled={busy}
                    onClick={() => pick(i)}
                    className="hidden min-h-[28px] items-center rounded-[4px] px-1.5 text-left text-[11px] font-semibold leading-tight sm:flex"
                    style={{ borderLeft: `3px solid ${actColor(cur.acts, i)}` }}
                  >
                    {label(cur, a, raised)}
                  </button>
                ))}
              </div>
            )}
            {waiting.map((p) => (
              <button
                key={p}
                type="button"
                disabled={busy}
                onClick={() => foldTo(p)}
                className="text-fg-muted flex min-h-[44px] w-[64px] shrink-0 flex-col items-start rounded-[var(--radius-card)] border border-dashed p-2 text-[11px] font-bold"
                style={{ borderColor: 'var(--color-border)' }}
                title="앞사람 모두 폴드하고 이 자리로"
              >
                {pos(p)}
              </button>
            ))}
          </div>

          {ended ? (
            <p className="text-fg-muted text-[13px]">
              프리플랍이 끝났어요. 위 카드를 눌러 되돌아가 다른 액션을 골라 보세요.
            </p>
          ) : (
            <div className="grid gap-3 lg:grid-cols-[minmax(0,1fr)_300px]">
              <div
                className="grid gap-[2px]"
                style={{ gridTemplateColumns: 'repeat(13, minmax(0, 1fr))' }}
              >
                {Array.from({ length: 169 }, (_, k) => {
                  const i = Math.floor(k / 13);
                  const j = k % 13;
                  const c = (12 - i) * 13 + (12 - j);
                  const n = cur.acts.length;
                  // 공격적인 액션부터 왼쪽에 쌓는다.
                  let acc = 0;
                  const stops: string[] = [];
                  for (let a = n - 1; a >= 0; a--) {
                    const pr = ((cur.probs[c * n + a] ?? 0) / 255) * 100;
                    if (pr <= 0) continue;
                    stops.push(`${actColor(cur.acts, a)} ${acc}% ${acc + pr}%`);
                    acc += pr;
                  }
                  const w = reach[c] ?? 0;
                  return (
                    <button
                      key={k}
                      type="button"
                      onClick={() => setSel(sel === c ? null : c)}
                      onMouseEnter={() => setHover(c)}
                      onMouseLeave={() => setHover(null)}
                      className="relative aspect-square overflow-hidden rounded-[3px] text-[9px] font-semibold leading-none sm:text-[11px]"
                      style={{
                        background: 'var(--color-surface)',
                        color: 'var(--color-on-primary)',
                        outline: sel === c ? '2px solid var(--color-accent)' : 'none',
                      }}
                      aria-label={handName(c)}
                    >
                      {/* 색 막대의 높이가 레인지에 남은 비율이다. */}
                      <span
                        className="absolute inset-x-0 bottom-0"
                        style={{
                          height: `${w * 100}%`,
                          background: `linear-gradient(to right, ${stops.join(', ')})`,
                        }}
                      />
                      <span
                        className="absolute left-[3px] top-[3px]"
                        style={{ textShadow: '0 0 2px var(--color-bg)' }}
                      >
                        {handName(c)}
                      </span>
                    </button>
                  );
                })}
              </div>

              <div className="flex flex-col gap-2">
                <div className="flex items-baseline justify-between">
                  <h2 className="font-display text-[16px] font-bold">{pos(cur.player)} 전략</h2>
                  <span className="text-fg-muted text-[11px] tabular-nums">
                    {comboCount.total.toFixed(0)} 콤보
                  </span>
                </div>
                {cur.visits < LOW_VISITS && (
                  <span className="text-[11px]" style={{ color: 'var(--color-warning)' }}>
                    드문 상황이라 수치가 거칠어요
                  </span>
                )}
                <div className="grid grid-cols-2 gap-2 lg:grid-cols-1">
                  {cur.acts.map((a, i) => (
                    <button
                      key={i}
                      type="button"
                      disabled={busy}
                      onClick={() => pick(i)}
                      className="flex min-h-[56px] flex-col justify-center rounded-[var(--radius-button)] px-3 text-left"
                      style={{
                        background: actColor(cur.acts, i),
                        color: 'var(--color-on-primary)',
                      }}
                    >
                      <span className="text-[13px] font-bold">{label(cur, a, raised)}</span>
                      <span className="text-[12px] tabular-nums opacity-90">
                        {(freq[i] ?? 0).toFixed(1)}% · {(comboCount.per[i] ?? 0).toFixed(0)} 콤보
                      </span>
                    </button>
                  ))}
                </div>

                {(() => {
                  const h = hover ?? shown;
                  if (h === null)
                    return (
                      <p className="text-fg-muted text-[12px]">
                        칸을 누르면 그 핸드의 액션 비율이 나와요.
                      </p>
                    );
                  return (
                    <div
                      className="rounded-[var(--radius-card)] p-3 text-[13px]"
                      style={{ background: 'var(--color-surface)' }}
                    >
                      <strong className="font-display">{handName(h)}</strong>
                      <span className="text-fg-muted ml-2 text-[12px]">
                        레인지에 남은 비율 {((reach[h] ?? 0) * 100).toFixed(0)}%
                      </span>
                      <ul className="mt-2 flex flex-col gap-1">
                        {cur.acts.map((a, i) => {
                          const pr = ((cur.probs[h * cur.acts.length + i] ?? 0) / 255) * 100;
                          return (
                            <li key={i} className="flex items-center gap-2">
                              <span className="w-24 shrink-0">{label(cur, a, raised)}</span>
                              <span
                                className="h-2 flex-1 overflow-hidden rounded-full"
                                style={{ background: 'var(--color-border)' }}
                              >
                                <span
                                  className="block h-full"
                                  style={{ width: `${pr}%`, background: actColor(cur.acts, i) }}
                                />
                              </span>
                              <span className="w-12 text-right tabular-nums">{pr.toFixed(0)}%</span>
                            </li>
                          );
                        })}
                      </ul>
                    </div>
                  );
                })()}
              </div>
            </div>
          )}

          <p className="text-fg-muted text-[11px] leading-[1.5]">
            스택 {meta.stack}bb · 9맥스 ·{' '}
            {meta.ante > 0 ? `BB 앤티 ${meta.ante}bb, 칩EV` : `레이크 ${meta.rake * 100}%`}. 칸의 색
            막대 높이는 앞선 액션 뒤에 그 핸드가 레인지에 남은 비율이에요.
          </p>
        </>
      )}
    </section>
  );
}

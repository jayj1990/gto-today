//! gto.today 9-max 프리플랍 솔버.
//!
//! External-sampling MCCFR. 올인 팟은 샘플링한 보드에서 실제 쇼다운으로 평가하고(정확),
//! 플랍을 보는 팟은 쇼다운 결과에 실현율(포지션·주도권·핸드 플레이어빌리티·SPR)을 곱해
//! 근사한다. 그래서 스택이 깊을수록 근사 오차가 커진다.
use std::io::Write;
use std::time::Instant;

const N: usize = 9;
const POS: [&str; N] = ["UTG", "UTG1", "MP", "LJ", "HJ", "CO", "BTN", "SB", "BB"];
const SB: usize = 7;
const BB: usize = 8;
const NC: usize = 169;
const MAXA: usize = 6;

// ───────────────────────── cards ─────────────────────────
fn straight_high(mask: u32) -> Option<u32> {
    for hi in (4..=12).rev() {
        if (mask >> (hi - 4)) & 0x1f == 0x1f {
            return Some(hi);
        }
    }
    if mask & 0x100f == 0x100f {
        return Some(3);
    }
    None
}
fn top_bits(mut mask: u32, n: u32) -> u32 {
    let mut out = 0;
    for _ in 0..n {
        if mask == 0 {
            out <<= 4;
            continue;
        }
        let hi = 31 - mask.leading_zeros();
        out = (out << 4) | hi;
        mask &= !(1 << hi);
    }
    out
}
/// 7장 핸드 강도. 클수록 강하다.
fn eval7(cards: &[u8; 7]) -> u32 {
    let mut cnt = [0u8; 13];
    let mut suit = [0u32; 4];
    let mut scnt = [0u8; 4];
    let mut mask = 0u32;
    for &c in cards {
        let r = (c >> 2) as usize;
        let s = (c & 3) as usize;
        cnt[r] += 1;
        suit[s] |= 1 << r;
        scnt[s] += 1;
        mask |= 1 << r;
    }
    for s in 0..4 {
        if scnt[s] >= 5 {
            if let Some(h) = straight_high(suit[s]) {
                return (8 << 20) | h;
            }
            return (5 << 20) | top_bits(suit[s], 5);
        }
    }
    let (mut quad, mut trips, mut pairs) = (0u32, 0u32, 0u32);
    for r in 0..13 {
        match cnt[r] {
            4 => quad |= 1 << r,
            3 => trips |= 1 << r,
            2 => pairs |= 1 << r,
            _ => {}
        }
    }
    if quad != 0 {
        let q = 31 - quad.leading_zeros();
        return (7 << 20) | (q << 4) | top_bits(mask & !(1 << q), 1);
    }
    if trips != 0 {
        let t = 31 - trips.leading_zeros();
        let rest = (trips & !(1 << t)) | pairs;
        if rest != 0 {
            let p = 31 - rest.leading_zeros();
            return (6 << 20) | (t << 4) | p;
        }
    }
    if let Some(h) = straight_high(mask) {
        return (4 << 20) | h;
    }
    if trips != 0 {
        let t = 31 - trips.leading_zeros();
        return (3 << 20) | (t << 8) | top_bits(mask & !(1 << t), 2);
    }
    if pairs.count_ones() >= 2 {
        let p1 = 31 - pairs.leading_zeros();
        let rest = pairs & !(1 << p1);
        let p2 = 31 - rest.leading_zeros();
        return (2 << 20) | (p1 << 8) | (p2 << 4) | top_bits(mask & !(1 << p1) & !(1 << p2), 1);
    }
    if pairs != 0 {
        let p = 31 - pairs.leading_zeros();
        return (1 << 20) | (p << 12) | top_bits(mask & !(1 << p), 3);
    }
    top_bits(mask, 5)
}
/// 169 클래스 인덱스: 페어 r*13+r, 수티드 hi*13+lo, 오프수트 lo*13+hi.
fn class_of(a: u8, b: u8) -> usize {
    let (ra, rb) = ((a >> 2) as usize, (b >> 2) as usize);
    let (hi, lo) = if ra >= rb { (ra, rb) } else { (rb, ra) };
    if hi == lo {
        hi * 13 + hi
    } else if (a & 3) == (b & 3) {
        hi * 13 + lo
    } else {
        lo * 13 + hi
    }
}
fn class_name(c: usize) -> String {
    const R: &[u8] = b"23456789TJQKA";
    let (x, y) = (c / 13, c % 13);
    if x == y {
        format!("{}{}", R[x] as char, R[x] as char)
    } else if x > y {
        format!("{}{}s", R[x] as char, R[y] as char)
    } else {
        format!("{}{}o", R[y] as char, R[x] as char)
    }
}
fn class_combos(c: usize) -> f64 {
    let (x, y) = (c / 13, c % 13);
    if x == y { 6.0 } else if x > y { 4.0 } else { 12.0 }
}

struct Rng(u64);
impl Rng {
    #[inline]
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    #[inline]
    fn f32(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

// ───────────────────────── game ─────────────────────────
#[derive(Clone)]
struct Cfg {
    name: String,
    stack: f32,
    ante: f32,       // 데드머니(BB 앤티)
    rake: f32,       // 플랍을 본 팟에만
    rake_cap: f32,
    open: Vec<f32>,  // 오픈 raise-to (bb), 림퍼 1명당 +1
    open_sb: Vec<f32>,
    three_ip: Vec<f32>, // 직전 벳 배수
    three_oop: Vec<f32>,
    four: Vec<f32>,
    five: Vec<f32>,
    jam_pot_mult: f32, // 스택 <= mult*팟 이면 올인 액션 허용
    commit: f32,       // raise-to >= commit*stack 이면 올인으로 합침
    max_vpip: u32,     // 자발적으로 참가할 수 있는 최대 인원
    pushfold: bool,
    limp: bool,
}
impl Cfg {
    fn preset(name: &str) -> Cfg {
        let cash = name.starts_with("cash");
        let stack: f32 = name.trim_start_matches(|c: char| !c.is_ascii_digit()).trim_end_matches("pf").parse().unwrap();
        let mut c = Cfg {
            name: name.to_string(),
            stack,
            ante: if cash { 0.0 } else { 1.0 },
            rake: if cash { 0.05 } else { 0.0 },
            rake_cap: 3.0,
            open: if cash { vec![2.5] } else if stack <= 25.0 { vec![2.0] } else { vec![2.2] },
            open_sb: if cash { vec![3.0] } else if stack <= 25.0 { vec![2.5] } else { vec![3.0] },
            three_ip: vec![3.0],
            three_oop: vec![4.0],
            four: vec![2.3],
            five: vec![2.2],
            jam_pot_mult: 10.0,
            commit: 0.4,
            max_vpip: 3,
            pushfold: name.ends_with("pf"),
            limp: std::env::var("LIMP").map(|v| v != "0").unwrap_or(true),
        };
        if stack >= 200.0 {
            c.open = vec![2.5, 3.5];
        }
        c
    }
}

#[derive(Clone, Copy)]
struct St {
    inv: [f32; N],
    folded: u16,
    acted: u16,
    vpip: u16,
    bet: f32,
    last_raise: f32,
    n_raises: u8,
    aggressor: u8, // 255 = 없음
    limped: u16, // 레이즈 전에 콜로 들어온 좌석(BB 제외)
}
const A_FOLD: u8 = 0;
const A_CALL: u8 = 1;
const A_RAISE: u8 = 2;
const A_ALLIN: u8 = 3;
type Act = (u8, f32);

fn initial() -> St {
    let mut inv = [0.0; N];
    inv[SB] = 0.5;
    inv[BB] = 1.0;
    St { inv, folded: 0, acted: 0, vpip: 0, bet: 1.0, last_raise: 1.0, n_raises: 0, aggressor: 255, limped: 0 }
}
/// 다음에 행동할 플레이어. 없으면(터미널) None.
fn next_player(cfg: &Cfg, st: &St, after: usize) -> Option<usize> {
    if (N as u32) - (st.folded.count_ones()) <= 1 {
        return None;
    }
    for k in 1..=N {
        let p = (after + k) % N;
        let bit = 1u16 << p;
        if st.folded & bit != 0 || st.inv[p] >= cfg.stack {
            continue;
        }
        if st.acted & bit == 0 || st.inv[p] < st.bet {
            return Some(p);
        }
    }
    None
}
/// 포스트플랍 행동 순서(작을수록 먼저 = 불리).
fn postflop_order(p: usize) -> usize {
    (p + 2) % N
}
fn gen_actions(cfg: &Cfg, st: &St, p: usize, out: &mut Vec<Act>) {
    out.clear();
    let bit = 1u16 << p;
    let to_call = st.bet - st.inv[p];
    let pot: f32 = st.inv.iter().sum::<f32>() + cfg.ante;
    let live_vpip = (st.vpip & !st.folded & !bit).count_ones();
    if to_call > 0.0 {
        out.push((A_FOLD, 0.0));
    }
    let facing_allin = st.bet >= cfg.stack;
    // 콜/체크
    let mut can_call = true;
    if to_call > 0.0 {
        if st.vpip & bit == 0 && live_vpip >= cfg.max_vpip {
            can_call = false;
        }
        if cfg.pushfold && !facing_allin {
            can_call = false;
        }
        if !cfg.limp && st.n_raises == 0 && p != SB {
            can_call = false;
        }
    }
    if can_call {
        out.push((A_CALL, st.bet));
    }
    if facing_allin || st.n_raises >= 5 {
        return;
    }
    if cfg.pushfold {
        out.push((A_ALLIN, cfg.stack));
        return;
    }
    let mut allin = false;
    let sizes: Vec<f32> = match st.n_raises {
        0 => {
            let limpers = live_vpip as f32;
            let base = if p == SB { &cfg.open_sb } else { &cfg.open };
            base.iter().map(|s| s + limpers + if p == BB { 1.0 } else { 0.0 }).collect()
        }
        _ => {
            let agg = st.aggressor as usize;
            let oop = postflop_order(p) < postflop_order(agg);
            let mults = match st.n_raises {
                1 => if oop { &cfg.three_oop } else { &cfg.three_ip },
                2 => &cfg.four,
                _ => &cfg.five,
            };
            // 콜드콜러 1명당 직전 벳만큼 추가
            let callers = (0..N)
                .filter(|&q| q != agg && q != p && st.folded & (1 << q) == 0 && st.inv[q] >= st.bet)
                .count() as f32;
            mults.iter().map(|m| st.bet * m + callers * st.bet).collect()
        }
    };
    // 깊은 스택이 아니면 5벳은 올인으로만
    let five_allin_only = st.n_raises >= 3 && cfg.stack < 200.0;
    for to in sizes {
        let to = (to * 10.0).round() / 10.0;
        if to < st.bet + st.last_raise {
            continue;
        }
        if five_allin_only || to >= cfg.commit * cfg.stack {
            allin = true;
        } else if !out.iter().any(|a| a.0 == A_RAISE && (a.1 - to).abs() < 0.05) {
            out.push((A_RAISE, to));
        }
    }
    if cfg.stack <= cfg.jam_pot_mult * pot || st.n_raises >= 4 {
        allin = true;
    }
    if allin {
        out.push((A_ALLIN, cfg.stack));
    }
}
fn apply(cfg: &Cfg, st: &St, p: usize, a: Act) -> St {
    let mut s = *st;
    let bit = 1u16 << p;
    match a.0 {
        A_FOLD => {
            s.folded |= bit;
            s.acted |= bit;
        }
        A_CALL => {
            if s.bet > s.inv[p] {
                s.vpip |= bit;
                if s.n_raises == 0 {
                    s.limped |= bit;
                }
            }
            s.inv[p] = s.bet;
            s.acted |= bit;
        }
        _ => {
            let to = if a.0 == A_ALLIN { cfg.stack } else { a.1 };
            s.last_raise = (to - s.bet).max(s.last_raise);
            s.bet = to;
            s.inv[p] = to;
            s.n_raises += 1;
            s.aggressor = p as u8;
            s.acted = bit;
            s.vpip |= bit;
        }
    }
    s
}

// ───────────────────────── realization model ─────────────────────────
#[derive(Clone)]
struct Model {
    k_spr: f32,
    a_pos: f32,
    a_init: f32,
    a_play: f32,
    multi: f32,
    a_limp: f32,
    a_limp_sb: f32,
    a_oopr: f32, // 포지션 없는 레이저의 주도권 손실
    play: [f32; NC],
    deep_pair: [f32; NC],
}
impl Model {
    fn new() -> Model {
        let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let mut play = [0.0f32; NC];
        let mut deep_pair = [0.0f32; NC];
        let (s_suit, s_off) = (env("S_SUIT", 0.25), env("S_OFF", -0.45));
        let (w_conn, w_hi, w_lo) = (env("W_CONN", 1.4), env("W_HI", 0.0), env("W_LO", 0.3));
        for c in 0..NC {
            let (x, y) = (c / 13, c % 13);
            let (hi, lo) = (x.max(y) as f32, x.min(y) as f32);
            let v = if x == y {
                deep_pair[c] = if hi <= 8.0 { 1.0 } else { 0.0 };
                0.20 + hi / 12.0 * 0.40
            } else {
                let suited = x > y;
                let mut gap = hi - lo - 1.0;
                if hi == 12.0 && lo <= 3.0 {
                    gap = gap.min(lo + 0.0); // A5-A2 휠 연결성
                }
                let conn = (1.0 - gap / 4.0).max(0.0) * 0.50 * (0.8 + lo / 60.0);
                let kicker = 1.0 - lo / 12.0;
                // 수티드 여부는 고정 가산점만 주고, 하이카드·키커 강도는 수티드·오프수트에 똑같이 적용한다.
                let _ = kicker;
                (if suited { s_suit } else { s_off }) + w_conn * conn + w_hi * (hi / 12.0 - 0.5) + w_lo * (lo / 12.0 - 0.5)
            };
            play[c] = v.clamp(-1.0, 1.0);
        }
        Model {
            k_spr: env("K_SPR", 3.0),
            a_pos: env("A_POS", 0.2),
            a_init: env("A_INIT", 0.1),
            a_play: env("A_PLAY", 0.9),
            multi: env("A_MULTI", 0.15),
            a_limp: env("A_LIMP", 0.8),
            a_limp_sb: env("A_LIMP_SB", 0.4),
            a_oopr: env("A_OOPR", 0.3),
            play,
            deep_pair,
        }
    }
}

struct Deal {
    class: [u16; N],
    rank: [u32; N],
}
fn deal(rng: &mut Rng) -> Deal {
    let mut deck = [0u8; 52];
    for i in 0..52 {
        deck[i] = i as u8;
    }
    for i in 0..23 {
        let j = i + (rng.next() % (52 - i as u64)) as usize;
        deck.swap(i, j);
    }
    let mut d = Deal { class: [0; N], rank: [0; N] };
    let b = &deck[18..23];
    for p in 0..N {
        let (a, c) = (deck[2 * p], deck[2 * p + 1]);
        d.class[p] = class_of(a, c) as u16;
        d.rank[p] = eval7(&[a, c, b[0], b[1], b[2], b[3], b[4]]);
    }
    d
}
/// 터미널에서 플레이어 `me` 의 순손익(bb).
fn payoff(cfg: &Cfg, m: &Model, st: &St, d: &Deal, me: usize) -> f32 {
    let mebit = 1u16 << me;
    if st.folded & mebit != 0 {
        return -st.inv[me];
    }
    let pot: f32 = st.inv.iter().sum::<f32>() + cfg.ante;
    let live = !st.folded & 0x1ff;
    let nlive = live.count_ones();
    if nlive == 1 {
        return pot - st.inv[me];
    }
    let mut best = 0u32;
    let mut nbest = 0u32;
    for p in 0..N {
        if live & (1 << p) != 0 {
            if d.rank[p] > best {
                best = d.rank[p];
                nbest = 1;
            } else if d.rank[p] == best {
                nbest += 1;
            }
        }
    }
    if d.rank[me] != best {
        return -st.inv[me];
    }
    let net = pot - (pot * cfg.rake).min(cfg.rake_cap);
    let allin = st.bet >= cfg.stack;
    let mut r = 1.0f32;
    if !allin {
        let spr = (cfg.stack - st.bet) / pot;
        let g = spr / (spr + m.k_spr);
        let g2 = spr / (spr + 15.0);
        // 싱글 레이즈 팟에서만 적용한다(3벳 팟까지 깎으면 블라인드 3벳이 줄어 BTN 오픈이 넓어진다).
        let oopr = if st.n_raises == 1 { m.a_oopr } else { 0.0 };
        let mw = 1.0 + m.multi * (nlive as f32 - 2.0);
        let mut sum = 0.0f32;
        let mut mine = 0.0f32;
        let my_ord = postflop_order(me);
        let mut before = 0u32;
        for p in 0..N {
            if live & (1 << p) == 0 {
                continue;
            }
            if postflop_order(p) < my_ord {
                before += 1;
            }
        }
        for p in 0..N {
            if live & (1 << p) == 0 {
                continue;
            }
            let mut j = 0u32;
            if p == me {
                j = before;
            } else {
                let o = postflop_order(p);
                for q in 0..N {
                    if live & (1 << q) != 0 && postflop_order(q) < o {
                        j += 1;
                    }
                }
            }
            let pos = j as f32 / (nlive as f32 - 1.0) * 2.0 - 1.0;
            let init = if st.aggressor as usize == p { 1.0 } else { 0.0 };
            let c = d.class[p] as usize;
            // 오픈 림프는 주도권이 없고 레인지가 캡되어 실현율이 떨어진다(다시 레이즈하면 해제).
            let lp = if st.limped & (1 << p) != 0 && init == 0.0 { if p == SB { m.a_limp_sb } else { m.a_limp } } else { 0.0 };
            let x = g * (m.a_pos * pos + m.a_init * init + m.a_play * mw * m.play[c] - lp - oopr * init * (1.0 - pos) * 0.5) + g2 * 0.25 * m.deep_pair[c];
            sum += x;
            if p == me {
                mine = x;
            }
        }
        r = (1.0 + mine - sum / nlive as f32).max(0.3);
    }
    net * r / nbest as f32 - st.inv[me]
}

// ───────────────────────── tree ─────────────────────────
#[derive(Clone)]
struct Node {
    player: u8,
    n: u8,
    acts: [Act; MAXA],
    child: [u32; MAXA], // u32::MAX = 터미널
    off: usize,
    parent: u32,
    pact: u8,
}
struct Tree {
    nodes: Vec<Node>,
    slots: usize,
}
fn build(cfg: &Cfg, limit: usize) -> Tree {
    let mut t = Tree { nodes: Vec::new(), slots: 0 };
    let st = initial();
    let mut buf = Vec::new();
    // 반복 DFS
    let mut stack: Vec<(St, usize, u32, u8)> = vec![(st, 0, u32::MAX, 0)];
    while let Some((st, p, parent, pact)) = stack.pop() {
        gen_actions(cfg, &st, p, &mut buf);
        assert!(buf.len() <= MAXA && !buf.is_empty());
        let idx = t.nodes.len() as u32;
        let mut node = Node { player: p as u8, n: buf.len() as u8, acts: [(0, 0.0); MAXA], child: [u32::MAX; MAXA], off: t.slots, parent, pact };
        t.slots += NC * buf.len();
        for (i, a) in buf.iter().enumerate() {
            node.acts[i] = *a;
        }
        if parent != u32::MAX {
            t.nodes[parent as usize].child[pact as usize] = idx;
        }
        t.nodes.push(node);
        if t.nodes.len() > limit {
            eprintln!("tree too large (> {limit} nodes)");
            std::process::exit(2);
        }
        for (i, a) in buf.iter().enumerate() {
            let s2 = apply(cfg, &st, p, *a);
            if let Some(q) = next_player(cfg, &s2, p) {
                stack.push((s2, q, idx, i as u8));
            }
        }
    }
    t
}

// ───────────────────────── MCCFR ─────────────────────────
struct Shared {
    regret: *mut f32,
    strat: *mut f32,
    visits: *mut u32,
}
unsafe impl Sync for Shared {}
unsafe impl Send for Shared {}

struct Ctx<'a> {
    cfg: &'a Cfg,
    model: &'a Model,
    tree: &'a Tree,
    sh: &'a Shared,
    w: f32,
}
impl<'a> Ctx<'a> {
    fn traverse(&self, ni: u32, st: &St, trav: usize, d: &Deal, rng: &mut Rng) -> f32 {
        let node = &self.tree.nodes[ni as usize];
        let p = node.player as usize;
        let n = node.n as usize;
        let off = node.off + d.class[p] as usize * n;
        let mut sigma = [0.0f32; MAXA];
        let mut sum = 0.0;
        unsafe {
            for a in 0..n {
                let r = (*self.sh.regret.add(off + a)).max(0.0);
                sigma[a] = r;
                sum += r;
            }
        }
        if sum > 0.0 {
            for a in 0..n {
                sigma[a] /= sum;
            }
        } else {
            for a in 0..n {
                sigma[a] = 1.0 / n as f32;
            }
        }
        if p == trav {
            let mut v = [0.0f32; MAXA];
            let mut ev = 0.0;
            for a in 0..n {
                v[a] = self.child(node, a, st, p, trav, d, rng);
                ev += sigma[a] * v[a];
            }
            unsafe {
                for a in 0..n {
                    *self.sh.regret.add(off + a) += v[a] - ev;
                }
                *self.sh.visits.add(ni as usize) += 1;
            }
            ev
        } else {
            unsafe {
                for a in 0..n {
                    *self.sh.strat.add(off + a) += sigma[a] * self.w;
                }
            }
            let x = rng.f32();
            let mut acc = 0.0;
            let mut pick = n - 1;
            for a in 0..n {
                acc += sigma[a];
                if x < acc {
                    pick = a;
                    break;
                }
            }
            self.child(node, pick, st, p, trav, d, rng)
        }
    }
    #[inline]
    fn child(&self, node: &Node, a: usize, st: &St, p: usize, trav: usize, d: &Deal, rng: &mut Rng) -> f32 {
        let s2 = apply(self.cfg, st, p, node.acts[a]);
        let c = node.child[a];
        if c == u32::MAX {
            payoff(self.cfg, self.model, &s2, d, trav)
        } else {
            self.traverse(c, &s2, trav, d, rng)
        }
    }
}

fn avg(strat: &[f32], node: &Node, class: usize) -> [f32; MAXA] {
    let n = node.n as usize;
    let o = node.off + class * n;
    let s: f32 = strat[o..o + n].iter().sum();
    let mut out = [0.0; MAXA];
    for a in 0..n {
        out[a] = if s > 0.0 { strat[o + a] / s } else { 1.0 / n as f32 };
    }
    out
}
fn act_label(a: Act) -> String {
    match a.0 {
        A_FOLD => "f".into(),
        A_CALL => "c".into(),
        A_RAISE => format!("r{}", a.1),
        _ => "a".into(),
    }
}
/// 콤보 가중 액션 빈도(%).
fn freq(strat: &[f32], node: &Node) -> Vec<(String, f64)> {
    let n = node.n as usize;
    let mut f = vec![0.0f64; n];
    for c in 0..NC {
        let s = avg(strat, node, c);
        for a in 0..n {
            f[a] += class_combos(c) * s[a] as f64;
        }
    }
    (0..n).map(|a| (act_label(node.acts[a]), f[a] / 1326.0 * 100.0)).collect()
}
/// 모두 폴드해 온 첫 진입 노드(RFI)들을 포지션 순으로.
fn rfi_nodes(tree: &Tree) -> Vec<u32> {
    let mut v = vec![0u32];
    let mut cur = 0u32;
    loop {
        let node = &tree.nodes[cur as usize];
        if node.acts[0].0 != A_FOLD {
            break;
        }
        let c = node.child[0];
        if c == u32::MAX {
            break;
        }
        v.push(c);
        cur = c;
    }
    v
}
fn summary(tree: &Tree, strat: &[f32]) -> String {
    let mut s = String::new();
    for ni in rfi_nodes(tree) {
        let node = &tree.nodes[ni as usize];
        if node.player as usize == BB {
            continue;
        }
        let f = freq(strat, node);
        s += &format!("{}[", POS[node.player as usize]);
        for (l, x) in f.iter().skip(1) {
            s += &format!("{l}:{x:.1} ");
        }
        s += "] ";
    }
    s
}
fn path_of(tree: &Tree, mut ni: u32) -> String {
    let mut parts = Vec::new();
    while tree.nodes[ni as usize].parent != u32::MAX {
        let n = &tree.nodes[ni as usize];
        let par = &tree.nodes[n.parent as usize];
        parts.push(act_label(par.acts[n.pact as usize]));
        ni = n.parent;
    }
    parts.reverse();
    parts.join(",")
}
fn find(tree: &Tree, path: &str) -> u32 {
    let mut cur = 0u32;
    for tok in path.split(',').filter(|t| !t.is_empty()) {
        let node = &tree.nodes[cur as usize];
        let i = (0..node.n as usize).find(|&i| act_label(node.acts[i]) == tok).unwrap_or_else(|| {
            let opts: Vec<String> = (0..node.n as usize).map(|i| act_label(node.acts[i])).collect();
            eprintln!("no action '{tok}' at [{}] ({} to act); options: {:?}", path_of(tree, cur), POS[node.player as usize], opts);
            std::process::exit(1)
        });
        cur = node.child[i];
        if cur == u32::MAX {
            eprintln!("path ends at terminal after '{tok}'");
            std::process::exit(1);
        }
    }
    cur
}
fn node_json(tree: &Tree, strat: &[f32], visits: &[u32], ni: u32) -> String {
    let node = &tree.nodes[ni as usize];
    let n = node.n as usize;
    let mut s = format!(
        "{{\"path\":\"{}\",\"player\":\"{}\",\"visits\":{},\"actions\":[{}],\"hands\":{{",
        path_of(tree, ni),
        POS[node.player as usize],
        visits[ni as usize],
        (0..n).map(|a| format!("\"{}\"", act_label(node.acts[a]))).collect::<Vec<_>>().join(",")
    );
    for c in 0..NC {
        let p = avg(strat, node, c);
        if c > 0 {
            s.push(',');
        }
        s += &format!("\"{}\":[{}]", class_name(c), (0..n).map(|a| format!("{:.3}", p[a])).collect::<Vec<_>>().join(","));
    }
    s += "}}";
    s
}
fn save(path: &str, tree: &Tree, strat: &[f32], visits: &[u32]) {
    // 형식: "GTOPF1" | u32 노드수 | 노드별 [parent u32, pact u8, player u8, n u8, (kind u8, amount f32)*n, visits u32, u8 확률 n*169]
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    f.write_all(b"GTOPF1").unwrap();
    f.write_all(&(tree.nodes.len() as u32).to_le_bytes()).unwrap();
    for (i, node) in tree.nodes.iter().enumerate() {
        let n = node.n as usize;
        f.write_all(&node.parent.to_le_bytes()).unwrap();
        f.write_all(&[node.pact, node.player, node.n]).unwrap();
        for a in 0..n {
            f.write_all(&[node.acts[a].0]).unwrap();
            f.write_all(&node.acts[a].1.to_le_bytes()).unwrap();
        }
        f.write_all(&visits[i].to_le_bytes()).unwrap();
        let mut buf = Vec::with_capacity(NC * n);
        for c in 0..NC {
            let p = avg(strat, node, c);
            for a in 0..n {
                buf.push((p[a] * 255.0).round() as u8);
            }
        }
        f.write_all(&buf).unwrap();
    }
}
fn load(path: &str) -> (Tree, Vec<f32>, Vec<u32>) {
    let b = std::fs::read(path).unwrap();
    assert_eq!(&b[..6], b"GTOPF1");
    let nn = u32::from_le_bytes(b[6..10].try_into().unwrap()) as usize;
    let mut t = Tree { nodes: Vec::with_capacity(nn), slots: 0 };
    let mut strat = Vec::new();
    let mut visits = Vec::with_capacity(nn);
    let mut o = 10;
    for i in 0..nn {
        let parent = u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let (pact, player, n) = (b[o + 4], b[o + 5], b[o + 6] as usize);
        o += 7;
        let mut node = Node { player, n: n as u8, acts: [(0, 0.0); MAXA], child: [u32::MAX; MAXA], off: t.slots, parent, pact };
        for a in 0..n {
            node.acts[a] = (b[o], f32::from_le_bytes(b[o + 1..o + 5].try_into().unwrap()));
            o += 5;
        }
        visits.push(u32::from_le_bytes(b[o..o + 4].try_into().unwrap()));
        o += 4;
        strat.extend(b[o..o + NC * n].iter().map(|&x| x as f32));
        o += NC * n;
        t.slots += NC * n;
        if parent != u32::MAX {
            t.nodes[parent as usize].child[pact as usize] = i as u32;
        }
        t.nodes.push(node);
    }
    (t, strat, visits)
}
fn grid(tree: &Tree, strat: &[f32], ni: u32) {
    let node = &tree.nodes[ni as usize];
    let n = node.n as usize;
    println!("path [{}]  {} to act", path_of(tree, ni), POS[node.player as usize]);
    for (l, x) in freq(strat, node) {
        print!("{l}: {x:.1}%  ");
    }
    println!("\n(각 칸: 액션별 % — {})", (0..n).map(|a| act_label(node.acts[a])).collect::<Vec<_>>().join("/"));
    const R: &[u8] = b"AKQJT98765432";
    for i in 0..13 {
        for j in 0..13 {
            let (x, y) = (12 - i, 12 - j);
            let c = if i == j { x * 13 + x } else if i < j { x * 13 + y } else { x * 13 + y };
            // 위쪽 삼각(i<j)=수티드: hi=x(행), lo=y. 아래쪽(i>j)=오프수트: lo=x? (행 랭크가 더 낮다)
            let c = if i > j { x * 13 + y } else { c };
            let p = avg(strat, node, c);
            let nm = format!("{}{}{}", R[i.min(j)] as char, R[i.max(j)] as char, if i == j { "" } else if i < j { "s" } else { "o" });
            // 폴드 아닌 액션 합
            let cont: f32 = (0..n).filter(|&a| node.acts[a].0 != A_FOLD).map(|a| p[a]).sum();
            let agg: f32 = (0..n).filter(|&a| node.acts[a].0 >= A_RAISE).map(|a| p[a]).sum();
            print!("{:>4}{:3.0}/{:<3.0}", nm, agg * 100.0, (cont - agg) * 100.0);
        }
        println!();
    }
    println!("(칸 값 = 레이즈·올인% / 콜%)");
}

/// 웹용 내보내기: <dir>/meta.json + c{k}.bin (노드 CHUNK 개씩).
/// 청크: u32 count | u32 offset[count] | 레코드들.
/// 레코드: player u8, n u8, visits u32, (kind u8, amount f32, child u32)*n, 확률 u8 [169*n] (클래스 우선).
fn export(bin: &str, dir: &str) {
    const CHUNK: usize = 512;
    let (tree, strat, visits) = load(bin);
    std::fs::create_dir_all(dir).unwrap();
    let nn = tree.nodes.len();
    for (k, group) in tree.nodes.chunks(CHUNK).enumerate() {
        let mut body: Vec<u8> = Vec::new();
        let mut offs: Vec<u32> = Vec::new();
        for (j, node) in group.iter().enumerate() {
            let i = k * CHUNK + j;
            let n = node.n as usize;
            offs.push(body.len() as u32);
            body.extend([node.player, node.n]);
            body.extend(visits[i].to_le_bytes());
            for a in 0..n {
                body.push(node.acts[a].0);
                body.extend(node.acts[a].1.to_le_bytes());
                body.extend(node.child[a].to_le_bytes());
            }
            for c in 0..NC {
                let p = avg(&strat, node, c);
                for a in 0..n {
                    body.push((p[a] * 255.0).round() as u8);
                }
            }
        }
        let mut f = std::io::BufWriter::new(std::fs::File::create(format!("{dir}/c{k}.bin")).unwrap());
        f.write_all(&(group.len() as u32).to_le_bytes()).unwrap();
        for o in &offs {
            f.write_all(&o.to_le_bytes()).unwrap();
        }
        f.write_all(&body).unwrap();
    }
    let name = std::path::Path::new(bin).file_stem().unwrap().to_string_lossy().to_string();
    let cfg = Cfg::preset(&name);
    let meta = format!(
        "{{\"id\":\"{}\",\"stack\":{},\"ante\":{},\"rake\":{},\"nodes\":{},\"chunk\":{},\"positions\":[{}]}}",
        name, cfg.stack, cfg.ante, cfg.rake, nn, CHUNK,
        POS.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(",")
    );
    std::fs::write(format!("{dir}/meta.json"), meta).unwrap();
    println!("exported {name}: {nn} nodes, {} chunks -> {dir}", nn.div_ceil(CHUNK));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("");
    match cmd {
        "count" => {
            let cfg = Cfg::preset(&args[2]);
            let t = build(&cfg, 50_000_000);
            println!("{}: {} nodes, {:.2} GB", cfg.name, t.nodes.len(), t.slots as f64 * 8.0 / 1e9);
        }
        "solve" => {
            // solve <preset> <minutes> <out.bin>
            let cfg = Cfg::preset(&args[2]);
            let minutes: f64 = args[3].parse().unwrap();
            let out = &args[4];
            let model = Model::new();
            let tree = build(&cfg, 3_000_000);
            println!("{}: {} nodes, {:.2} GB, {minutes} min", cfg.name, tree.nodes.len(), tree.slots as f64 * 8.0 / 1e9);
            let mut regret = vec![0.0f32; tree.slots];
            let mut strat = vec![0.0f32; tree.slots];
            let mut visits = vec![0u32; tree.nodes.len()];
            let sh = Shared { regret: regret.as_mut_ptr(), strat: strat.as_mut_ptr(), visits: visits.as_mut_ptr() };
            let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8);
            let t0 = Instant::now();
            let epochs = 60usize;
            let epoch_secs = minutes * 60.0 / epochs as f64;
            let mut total = 0u64;
            for e in 1..=epochs {
                let ctx = Ctx { cfg: &cfg, model: &model, tree: &tree, sh: &sh, w: e as f32 };
                let deadline = Instant::now() + std::time::Duration::from_secs_f64(epoch_secs);
                let done: u64 = std::thread::scope(|s| {
                    let hs: Vec<_> = (0..threads)
                        .map(|t| {
                            let ctx = &ctx;
                            s.spawn(move || {
                                let mut rng = Rng(0x9E3779B97F4A7C15u64 ^ ((e as u64) << 20) ^ (t as u64 + 1).wrapping_mul(0xBF58476D1CE4E5B9));
                                let st = initial();
                                let mut it = 0u64;
                                loop {
                                    for _ in 0..256 {
                                        let d = deal(&mut rng);
                                        for trav in 0..N {
                                            ctx.traverse(0, &st, trav, &d, &mut rng);
                                        }
                                        it += 1;
                                    }
                                    if Instant::now() >= deadline {
                                        break;
                                    }
                                }
                                it
                            })
                        })
                        .collect();
                    hs.into_iter().map(|h| h.join().unwrap()).sum()
                });
                total += done;
                // 선형 CFR: 앞쪽 절반 동안 리그렛을 e/(e+1) 로 할인
                if e <= epochs / 2 {
                    let d = e as f32 / (e as f32 + 1.0);
                    for r in regret.iter_mut() {
                        *r *= d;
                    }
                }
                if e % 5 == 0 || e == 1 {
                    println!("[{:6.0}s] epoch {e}/{epochs} deals {:.1}M | {}", t0.elapsed().as_secs_f64(), total as f64 / 1e6, summary(&tree, &strat));
                    std::io::stdout().flush().unwrap();
                }
                if e % 20 == 0 {
                    save(out, &tree, &strat, &visits);
                }
            }
            save(out, &tree, &strat, &visits);
            println!("saved {out}");
        }
        "rfi" => {
            let (tree, strat, _) = load(&args[2]);
            println!("{}", summary(&tree, &strat));
        }
        "grid" => {
            let (tree, strat, _) = load(&args[2]);
            let ni = find(&tree, args.get(3).map(|s| s.as_str()).unwrap_or(""));
            grid(&tree, &strat, ni);
        }
        "export" => export(&args[2], &args[3]),
        "json" => {
            let (tree, strat, visits) = load(&args[2]);
            let ni = find(&tree, args.get(3).map(|s| s.as_str()).unwrap_or(""));
            println!("{}", node_json(&tree, &strat, &visits, ni));
        }
        _ => eprintln!("usage: count <preset> | solve <preset> <minutes> <out.bin> | rfi <bin> | grid <bin> <path> | json <bin> <path>\npresets: cash100 cash300 mtt100 mtt60 mtt40 mtt20 mtt10 (+pf 접미사 = 푸시/폴드 전용)"),
    }
}

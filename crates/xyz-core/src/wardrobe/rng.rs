//! CPython MT19937 的逐位复刻（`rng.ts`）。
//!
//! 造型台的随机序列必须与前端 / 插件完全一致，所以这里不是「任意 PRNG」，
//! 而是 CPython `random` 模块的 `init_by_array` + `genrand_res53` + `sample`。

const N: usize = 624;
const M: usize = 397;
const MATRIX_A: u32 = 0x9908_b0df;
const UPPER_MASK: u32 = 0x8000_0000;
const LOWER_MASK: u32 = 0x7fff_ffff;

#[derive(Debug, Clone)]
pub struct RandomState {
    pub mt: Vec<u32>,
    pub index: usize,
}

fn seed_words(seed: i64) -> Vec<u32> {
    let mut n = seed.unsigned_abs();
    let mut words: Vec<u32> = Vec::new();
    while n > 0 {
        words.push((n & 0xffff_ffff) as u32);
        n >>= 32;
    }
    if words.is_empty() {
        words.push(0);
    }
    words
}

#[derive(Debug, Clone)]
pub struct WardrobeRandom {
    mt: [u32; N],
    index: usize,
}

impl Default for WardrobeRandom {
    fn default() -> Self {
        Self::unseeded()
    }
}

impl WardrobeRandom {
    pub fn new(seed: i64) -> Self {
        let mut rng = WardrobeRandom {
            mt: [0; N],
            index: N + 1,
        };
        rng.init_by_array(&seed_words(seed));
        rng
    }

    /// 无种子：用时间与地址熵拼 8 个 32 位字（对应 TS 的 `Math.random()` 分支）。
    pub fn unseeded() -> Self {
        let mut rng = WardrobeRandom {
            mt: [0; N],
            index: N + 1,
        };
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let stack = &nanos as *const u128 as usize as u64;
        let mut state = (nanos as u64) ^ (stack.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut words: Vec<u32> = Vec::with_capacity(8);
        for _ in 0..8 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            words.push((state >> 16) as u32);
        }
        rng.init_by_array(&words);
        rng
    }

    fn init_genrand(&mut self, s: u32) {
        self.mt[0] = s;
        for i in 1..N {
            let prev = self.mt[i - 1];
            self.mt[i] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        self.index = N;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        self.init_genrand(19_650_218);
        let mut i = 1usize;
        let mut j = 0usize;
        let mut k = N.max(key.len());
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_664_525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                self.mt[0] = self.mt[N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
            k -= 1;
        }
        let mut k = N - 1;
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_566_083_941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                self.mt[0] = self.mt[N - 1];
                i = 1;
            }
            k -= 1;
        }
        self.mt[0] = UPPER_MASK;
    }

    fn generate(&mut self) {
        for k in 0..N {
            let y = (self.mt[k] & UPPER_MASK) | (self.mt[(k + 1) % N] & LOWER_MASK);
            self.mt[k] = self.mt[(k + M) % N] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
        }
        self.index = 0;
    }

    pub fn genrand_u32(&mut self) -> u32 {
        if self.index >= N {
            self.generate();
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    pub fn random(&mut self) -> f64 {
        let a = (self.genrand_u32() >> 5) as f64;
        let b = (self.genrand_u32() >> 6) as f64;
        (a * 67_108_864.0 + b) * (1.0 / 9_007_199_254_740_992.0)
    }

    pub fn getrandbits(&mut self, k: u32) -> u64 {
        if k == 0 {
            return 0;
        }
        if k <= 32 {
            return (self.genrand_u32() >> (32 - k)) as u64;
        }
        let mut result: u64 = 0;
        let mut shift: u32 = 0;
        let mut remaining = k;
        while remaining > 0 {
            let take = remaining.min(32);
            let word = (self.genrand_u32() >> (32 - take)) as u64;
            result |= word << shift;
            shift += 32;
            remaining -= take;
        }
        result
    }

    pub fn randbelow(&mut self, n: u64) -> u64 {
        assert!(n > 0, "randbelow 需要正整数，收到 {n}");
        let k = if n <= 1 { 1 } else { 64 - n.leading_zeros() };
        let mut r = self.getrandbits(k);
        while r >= n {
            r = self.getrandbits(k);
        }
        r
    }

    pub fn randrange(&mut self, start: i64, stop: Option<i64>, step: i64) -> i64 {
        let (lo, hi) = match stop {
            Some(s) => (start, s),
            None => (0, start),
        };
        let width = hi - lo;
        if step == 1 {
            return lo + self.randbelow(width.max(0) as u64) as i64;
        }
        let n = (width as f64 / step as f64).ceil() as u64;
        lo + step * self.randbelow(n.max(1)) as i64
    }

    pub fn sample<T: Copy>(&mut self, population: &[T], k: usize) -> Vec<T> {
        let n = population.len();
        assert!(k <= n, "sample 的 k ({k}) 大于总体 ({n})");
        let mut result: Vec<T> = Vec::with_capacity(k);
        let mut setsize: usize = 21;
        if k > 5 {
            let e = ((k as f64 * 3.0).ln() / 4f64.ln()).ceil();
            setsize += 4f64.powi(e as i32) as usize;
        }
        if n <= setsize {
            let mut pool: Vec<T> = population.to_vec();
            for i in 0..k {
                let j = self.randbelow((n - i) as u64) as usize;
                result.push(pool[j]);
                pool[j] = pool[n - i - 1];
            }
        } else {
            let mut selected: std::collections::HashSet<usize> = std::collections::HashSet::new();
            for _ in 0..k {
                let mut j = self.randbelow(n as u64) as usize;
                while selected.contains(&j) {
                    j = self.randbelow(n as u64) as usize;
                }
                selected.insert(j);
                result.push(population[j]);
            }
        }
        result
    }

    pub fn getstate(&self) -> RandomState {
        RandomState {
            mt: self.mt.to_vec(),
            index: self.index,
        }
    }

    pub fn setstate(&mut self, state: &RandomState) {
        assert_eq!(state.mt.len(), N, "setstate 状态非法");
        self.mt.copy_from_slice(&state.mt);
        self.index = state.index;
    }
}

fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    table
}

pub fn crc32(text: &str) -> u32 {
    let table = crc_table();
    let mut crc: u32 = 0xffff_ffff;
    for byte in text.as_bytes() {
        crc = (crc >> 8) ^ table[((crc ^ *byte as u32) & 0xff) as usize];
    }
    crc ^ 0xffff_ffff
}

pub fn derive_seed(parts: &[&str]) -> u32 {
    crc32(&parts.join("|"))
}

/// 银行家舍入（与 Python `round()` / TS `pyRound()` 一致）。
pub fn py_round(value: f64, nd: i32) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let negative = value < 0.0;
    let abs = value.abs();
    if abs >= 1e21 {
        return value;
    }
    let nd = nd.max(0) as usize;
    let places = (nd + 20).min(100);
    let text = format!("{abs:.places$}");
    let (int_part, frac_part) = match text.split_once('.') {
        Some((a, b)) => (a, b),
        None => (text.as_str(), ""),
    };
    let frac_bytes = frac_part.as_bytes();
    let mut kept: Vec<u8> = Vec::with_capacity(int_part.len() + nd);
    kept.extend_from_slice(int_part.as_bytes());
    for i in 0..nd {
        kept.push(*frac_bytes.get(i).unwrap_or(&b'0'));
    }
    let next = *frac_bytes.get(nd).unwrap_or(&b'0');
    let rest_nonzero = frac_bytes.iter().skip(nd + 1).any(|b| *b != b'0');
    let last_odd = kept.last().map(|b| (*b - b'0') % 2 == 1).unwrap_or(false);
    if next > b'5' || (next == b'5' && (rest_nonzero || last_odd)) {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let s = String::from_utf8(kept).unwrap_or_default();
    let scaled = s.parse::<f64>().unwrap_or(0.0) / 10f64.powi(nd as i32);
    if negative {
        -scaled
    } else {
        scaled
    }
}

pub fn clamp_prob(p: f64) -> f64 {
    let upper = if p < 1.0 { p } else { 1.0 };
    if upper > 0.0 {
        upper
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_matches_cpython() {
        let cases: [(i64, [f64; 10]); 3] = [
            (
                0,
                [
                    0.8444218515250481,
                    0.7579544029403025,
                    0.420571580830845,
                    0.25891675029296335,
                    0.5112747213686085,
                    0.4049341374504143,
                    0.7837985890347726,
                    0.30331272607892745,
                    0.4765969541523558,
                    0.5833820394550312,
                ],
            ),
            (
                42,
                [
                    0.6394267984578837,
                    0.025010755222666936,
                    0.27502931836911926,
                    0.22321073814882275,
                    0.7364712141640124,
                    0.6766994874229113,
                    0.8921795677048454,
                    0.08693883262941615,
                    0.4219218196852704,
                    0.029797219438070344,
                ],
            ),
            (
                4_294_967_295,
                [
                    0.6353574441341173,
                    0.20319993954407756,
                    0.6073666030347188,
                    0.29133552762158776,
                    0.3400278163075766,
                    0.3811162164237829,
                    0.6885722791691622,
                    0.8779348201241423,
                    0.27965726967964466,
                    0.8974354974718768,
                ],
            ),
        ];
        for (seed, expected) in cases {
            let mut rng = WardrobeRandom::new(seed);
            for (i, want) in expected.iter().enumerate() {
                let got = rng.random();
                assert_eq!(got, *want, "seed {seed} index {i}");
            }
        }
    }

    #[test]
    fn sample_matches_cpython() {
        let pop: Vec<i64> = (0..2383).collect();
        let mut rng = WardrobeRandom::new(42);
        assert_eq!(rng.sample(&pop, 3), vec![456, 102, 1126]);

        let pop: Vec<i64> = (0..50).collect();
        let mut rng = WardrobeRandom::new(42);
        assert_eq!(rng.sample(&pop, 7), vec![40, 7, 1, 17, 15, 14, 8]);

        let pop: Vec<i64> = (0..30).collect();
        let mut rng = WardrobeRandom::new(7);
        assert_eq!(rng.sample(&pop, 5), vec![10, 4, 12, 20, 1]);

        let pop: Vec<i64> = (0..6).collect();
        let mut rng = WardrobeRandom::new(7);
        assert_eq!(rng.sample(&pop, 5), vec![2, 1, 3, 5, 0]);
    }

    #[test]
    fn crc32_and_derive_seed() {
        assert_eq!(crc32("a"), 3_904_355_907);
        assert_eq!(crc32("hello"), 907_060_870);
        assert_eq!(crc32("中文"), 1_510_599_991);
        assert_eq!(crc32("hatsune miku"), 2_091_957_916);
        assert_eq!(derive_seed(&["42", "density", "1"]), 3_325_635_991);
        assert_eq!(derive_seed(&["42", "level_floor", "2"]), 2_915_477_129);
        assert_eq!(
            derive_seed(&["sc_rain_street_lookback", "scene_level", "0"]),
            2_837_948_209
        );
    }

    #[test]
    fn py_round_matches_bankers_rounding() {
        let cases: [(f64, i32, f64); 7] = [
            (0.3125, 3, 0.312),
            (0.9375, 3, 0.938),
            (2.675, 2, 2.67),
            (1.005, 2, 1.0),
            (0.925, 3, 0.925),
            (0.4875, 3, 0.487),
            (1.8, 3, 1.8),
        ];
        for (value, nd, want) in cases {
            assert_eq!(py_round(value, nd), want, "py_round({value}, {nd})");
        }
        assert_eq!(py_round(-0.3125, 3), -0.312);
    }

    #[test]
    fn clamp_prob_matches() {
        assert_eq!(clamp_prob(-1.0), 0.0);
        assert_eq!(clamp_prob(0.3), 0.3);
        assert_eq!(clamp_prob(2.0), 1.0);
        assert_eq!(clamp_prob(f64::NAN), 1.0);
    }

    #[test]
    fn state_roundtrip() {
        let mut rng = WardrobeRandom::new(42);
        let _ = rng.random();
        let state = rng.getstate();
        let a = rng.random();
        let mut copy = WardrobeRandom::new(1);
        copy.setstate(&state);
        assert_eq!(copy.random(), a);
    }
}

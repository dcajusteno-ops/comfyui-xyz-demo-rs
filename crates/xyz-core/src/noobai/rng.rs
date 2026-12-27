//! Go `math/rand` 兼容随机源（`rand.New(rand.NewSource(seed))` 的 rngSource 算法）。
//! 复刻 `Int63` / `Int31n` / `Intn` / `Float64` 的取值序列，使同 seed 的抽取结果与 Go 版逐字节一致。

use super::rng_cooked::RNG_COOKED;

const RNG_LEN: usize = 607;
const RNG_TAP: usize = 273;
const INT32_MAX: i32 = i32::MAX;

pub struct GoRand {
    tap: usize,
    feed: usize,
    vec: [i64; RNG_LEN],
}

fn seedrand(x: i32) -> i32 {
    const A: i64 = 48271;
    const Q: i64 = 44488;
    const R: i64 = 3399;
    let x64 = i64::from(x);
    let hi = x64 / Q;
    let lo = x64 % Q;
    let mut value = A * lo - R * hi;
    if value < 0 {
        value += i64::from(INT32_MAX);
    }
    value as i32
}

impl GoRand {
    pub fn new(seed: i64) -> Self {
        let mut rng = Self {
            tap: 0,
            feed: RNG_LEN - RNG_TAP,
            vec: [0; RNG_LEN],
        };
        rng.seed(seed);
        rng
    }

    fn seed(&mut self, seed: i64) {
        self.tap = 0;
        self.feed = RNG_LEN - RNG_TAP;
        let mut seed = seed % i64::from(INT32_MAX);
        if seed < 0 {
            seed += i64::from(INT32_MAX);
        }
        if seed == 0 {
            seed = 89482311;
        }
        let mut x = seed as i32;
        for i in -20..RNG_LEN as i32 {
            x = seedrand(x);
            if i >= 0 {
                let mut u: i64 = i64::from(x) << 40;
                x = seedrand(x);
                u ^= i64::from(x) << 20;
                x = seedrand(x);
                u ^= i64::from(x);
                u ^= RNG_COOKED[i as usize];
                self.vec[i as usize] = u;
            }
        }
    }

    pub fn uint64(&mut self) -> u64 {
        self.tap = if self.tap == 0 {
            RNG_LEN - 1
        } else {
            self.tap - 1
        };
        self.feed = if self.feed == 0 {
            RNG_LEN - 1
        } else {
            self.feed - 1
        };
        let x = self.vec[self.feed].wrapping_add(self.vec[self.tap]);
        self.vec[self.feed] = x;
        x as u64
    }

    pub fn int63(&mut self) -> i64 {
        (self.uint64() & 0x7fff_ffff_ffff_ffff) as i64
    }

    pub fn int31(&mut self) -> i32 {
        (self.int63() >> 32) as i32
    }

    pub fn int31n(&mut self, n: i32) -> i32 {
        if n & (n - 1) == 0 {
            return self.int31() & (n - 1);
        }
        let max = ((1i64 << 31) - 1 - ((1i64 << 31) % i64::from(n))) as i32;
        let mut v = self.int31();
        while v > max {
            v = self.int31();
        }
        v % n
    }

    pub fn int63n(&mut self, n: i64) -> i64 {
        if n & (n - 1) == 0 {
            return self.int63() & (n - 1);
        }
        let max = (i64::MAX as u64 - ((1u64 << 63) % n as u64)) as i64;
        let mut v = self.int63();
        while v > max {
            v = self.int63();
        }
        v % n
    }

    pub fn intn(&mut self, n: usize) -> usize {
        if n <= i32::MAX as usize {
            self.int31n(n as i32) as usize
        } else {
            self.int63n(n as i64) as usize
        }
    }

    pub fn float64(&mut self) -> f64 {
        loop {
            let f = self.int63() as f64 / (1u64 << 63) as f64;
            if f != 1.0 {
                return f;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_go_math_rand_sequence() {
        let mut rng = GoRand::new(1);
        assert_eq!(rng.intn(100), 81);
        assert_eq!(rng.intn(100), 87);
        assert_eq!(rng.float64(), 0.6645600532184904);
        assert_eq!(rng.intn(7), 0);
        let mut rng = GoRand::new(2026);
        assert_eq!(rng.intn(100), 88);
        assert_eq!(rng.float64(), 0.39558876479189636);
    }
}

//! C# の `System.Random`（種あり）と同じ列。Unity のエディタの Mono（.NET Framework の referencesource と同じ Knuth の引き算の
//! 列）で確かめた値と一致する。ブラシのゆらぎ・色の変化・デュアルブラシ・組み込みの筆先が使う（種と引く順も C# と同じにする）。
//!
//! 整数の計算は C# の既定（unchecked）と同じく桁あふれで回る。

const MBIG: i32 = i32::MAX;
const MSEED: i32 = 161_803_398;

/// C# の `new System.Random(seed)` と同じ列を出す乱数。
#[derive(Clone, Debug)]
pub struct NetRandom {
    seed_array: [i32; 56],
    inext: usize,
    inextp: usize,
}

impl NetRandom {
    /// C# の `new Random(seed)`。
    pub fn new(seed: i32) -> NetRandom {
        let mut a = [0i32; 56];
        let subtraction = if seed == i32::MIN {
            i32::MAX
        } else {
            seed.wrapping_abs()
        };
        let mut mj = MSEED.wrapping_sub(subtraction);
        a[55] = mj;
        let mut mk: i32 = 1;
        for i in 1..55 {
            let ii = (21 * i) % 55;
            a[ii] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 {
                mk = mk.wrapping_add(MBIG);
            }
            mj = a[ii];
        }
        for _ in 1..5 {
            for i in 1..56 {
                a[i] = a[i].wrapping_sub(a[1 + (i + 30) % 55]);
                if a[i] < 0 {
                    a[i] = a[i].wrapping_add(MBIG);
                }
            }
        }
        NetRandom {
            seed_array: a,
            inext: 0,
            inextp: 21,
        }
    }

    #[inline]
    fn internal_sample(&mut self) -> i32 {
        let mut next = self.inext + 1;
        if next >= 56 {
            next = 1;
        }
        let mut nextp = self.inextp + 1;
        if nextp >= 56 {
            nextp = 1;
        }
        let mut value = self.seed_array[next].wrapping_sub(self.seed_array[nextp]);
        if value == MBIG {
            value -= 1;
        }
        if value < 0 {
            value = value.wrapping_add(MBIG);
        }
        self.seed_array[next] = value;
        self.inext = next;
        self.inextp = nextp;
        value
    }

    /// C# の `NextDouble()`（0 以上 1 未満）。
    #[inline]
    pub fn next_double(&mut self) -> f64 {
        self.internal_sample() as f64 * (1.0 / MBIG as f64)
    }

    /// C# の `Next(maxValue)`（0 以上 max 未満。max は 0 以上）。
    #[inline]
    pub fn next_below(&mut self, max: i32) -> i32 {
        debug_assert!(max >= 0);
        (self.next_double() * max as f64) as i32
    }
}


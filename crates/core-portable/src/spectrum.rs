//! Analyse du son : transformée de Fourier, 64 bandes, temps forts.

use std::f32::consts::{PI, TAU};

pub const SIZE: usize = 2048;
pub const BANDS: usize = 64;
/// Réglages de l'égaliseur d'analyse, du grave à l'aigu.
pub const EQ: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    pub gain: f32,
    pub smooth: f32,
    pub eq: [f32; EQ],
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            gain: 1.0,
            smooth: 0.6,
            eq: [1.0; EQ],
        }
    }
}

pub struct Analyzer {
    ring: Vec<f32>,
    at: usize,
    window: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    edges: [usize; BANDS + 1],
    low_before: f32,
    low_mean: f32,
    since_beat: f32,
    pub bands: [f32; BANDS],
    /// 1 sur un temps fort, puis redescend.
    pub beat: f32,
}

impl Analyzer {
    pub fn new(rate: f32) -> Self {
        // Au moins une case par bande, puis une progression logarithmique jusqu'à 16 kHz.
        let bin = |hz: f32| hz * SIZE as f32 / rate.max(8000.0);
        let top = 16_000f32.min(rate / 2.2);
        let mut edges = [1; BANDS + 1];
        for i in 1..=BANDS {
            let hz = 35.0 * (top / 35.0).powf(i as f32 / BANDS as f32);
            edges[i] = (bin(hz) as usize).clamp(edges[i - 1] + 1, SIZE / 2 - BANDS + i);
        }
        Self {
            ring: vec![0.0; SIZE],
            at: 0,
            window: (0..SIZE)
                .map(|i| 0.5 - 0.5 * (TAU * i as f32 / SIZE as f32).cos())
                .collect(),
            re: vec![0.0; SIZE],
            im: vec![0.0; SIZE],
            edges,
            low_before: 0.0,
            low_mean: 0.0,
            since_beat: 1.0,
            bands: [0.0; BANDS],
            beat: 0.0,
        }
    }

    pub fn feed(&mut self, samples: impl Iterator<Item = f32>) {
        for s in samples {
            self.ring[self.at] = if s.is_finite() { s } else { 0.0 };
            self.at = (self.at + 1) % SIZE;
        }
    }

    /// Met les bandes à jour. Rend `true` si un temps fort commence.
    pub fn update(&mut self, elapsed: f32, t: &Tuning) -> bool {
        for i in 0..SIZE {
            self.re[i] = self.ring[(self.at + i) % SIZE] * self.window[i];
            self.im[i] = 0.0;
        }
        fft(&mut self.re, &mut self.im);
        let mut low = 0.0;
        for i in 0..BANDS {
            let (a, b) = (self.edges[i], self.edges[i + 1]);
            let peak = (a..b)
                .map(|k| self.re[k].hypot(self.im[k]))
                .fold(0.0, f32::max);
            // Une sinusoïde pleine échelle vaut 0 dB. Les aigus, plus faibles, sont relevés.
            let x = i as f32 / (BANDS - 1) as f32;
            let db = 20.0 * (peak * 4.0 / SIZE as f32 + 1e-7).log10() + 18.0 * x;
            let raw = ((db + 62.0) / 58.0).clamp(0.0, 1.0);
            if i < 8 {
                low += raw / 8.0;
            }
            let p = x * (EQ - 1) as f32;
            let k = (p as usize).min(EQ - 2);
            let eq = t.eq[k] + (t.eq[k + 1] - t.eq[k]) * (p - k as f32);
            let v = (raw * raw * eq * t.gain).clamp(0.0, 1.0);
            // Monte vite, redescend selon le lissage.
            let speed =
                if v > self.bands[i] { 30.0 } else { 16.0 } * (1.15 - t.smooth.clamp(0.0, 1.0));
            self.bands[i] += (v - self.bands[i]) * (1.0 - (-elapsed * speed).exp());
        }
        self.since_beat += elapsed;
        let rise = low - self.low_before;
        let hit = rise > 0.045 && low > self.low_mean * 1.06 && self.since_beat > 0.22;
        self.low_mean += (low - self.low_mean) * (1.0 - (-elapsed * 1.5).exp());
        self.low_before = low;
        if hit {
            self.beat = 1.0;
            self.since_beat = 0.0;
        } else {
            self.beat *= (-elapsed * 6.0).exp();
        }
        hit
    }

    pub fn quiet(&self) -> bool {
        self.ring.iter().all(|s| s.abs() < 1e-4)
    }
}

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= n {
        let (sin, cos) = (-2.0 * PI / size as f32).sin_cos();
        for start in (0..n).step_by(size) {
            let (mut wr, mut wi) = (1.0, 0.0);
            for a in start..start + size / 2 {
                let b = a + size / 2;
                let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                (re[b], im[b]) = (re[a] - xr, im[a] - xi);
                re[a] += xr;
                im[a] += xi;
                (wr, wi) = (wr * cos - wi * sin, wr * sin + wi * cos);
            }
        }
        size *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, level: f32) -> impl Iterator<Item = f32> {
        (0..SIZE).map(move |i| level * (TAU * hz * i as f32 / 48_000.0).sin())
    }

    #[test]
    fn une_note_allume_sa_bande() {
        let mut last = 0;
        for hz in [80.0, 440.0, 3000.0, 12_000.0] {
            let mut a = Analyzer::new(48_000.0);
            assert!(a.quiet());
            a.feed(tone(hz, 0.8));
            for _ in 0..20 {
                a.update(0.1, &Tuning::default());
            }
            let max = (0..BANDS)
                .max_by(|x, y| a.bands[*x].total_cmp(&a.bands[*y]))
                .unwrap();
            assert!(max > last && a.bands[max] > 0.6, "{hz} {max}");
            assert!(!a.quiet() && a.bands.iter().all(|b| (0.0..=1.0).contains(b)));
            last = max;
        }
    }

    #[test]
    fn temps_forts_et_valeurs_absurdes() {
        let mut a = Analyzer::new(44_100.0);
        let mut hits = 0;
        for i in 0..90 {
            a.feed(tone(60.0, if i % 15 < 3 { 0.9 } else { 0.0 }));
            hits += usize::from(a.update(1.0 / 30.0, &Tuning::default()));
        }
        assert!((5..=7).contains(&hits), "{hits}");
        a.feed([f32::NAN, f32::INFINITY].into_iter().cycle().take(5000));
        a.update(0.1, &Tuning::default());
        assert!(a.bands.iter().all(|b| b.is_finite()));
        Analyzer::new(0.0);
    }
}

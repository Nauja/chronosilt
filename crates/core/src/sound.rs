//! The sound of the simulation, made from recordings. It is meant to be relaxing: slow changes, soft attacks
//! and few high frequencies.
//!
//! Filters and pans are computed the way the Web Audio specification defines them.

use crate::{Metrics, Rng};
use alloc::{vec, vec::Vec};
use core::f32::consts::{FRAC_PI_2, TAU};

/// Frames per second, of the recordings and of the result.
pub const SAMPLE_RATE: u32 = 48_000;
/// Most chimes that ring at the same time.
pub const MAX_CHIMES: usize = 28;

/// Left and right.
pub type Frame = [f32; 2];

const RATE: f32 = SAMPLE_RATE as f32;
/// Frames computed at once. Filters only change between blocks, and levels go in a straight line in each.
const BLOCK: usize = 128;
/// The notes that the ambient sound is split into, one for each direction of the sand.
const NOTES: [f32; 4] = [130.81, 196.0, 293.66, 440.0];
/// Pitch of a chime by its place in the world: two rows of four, in semitones from the recording.
/// None is deeper than this: a deep chime sounds like a church bell.
const CHORD: [i8; 8] = [-5, -1, 2, 4, 2, 6, 7, 11];
/// Most that a chime is out of tune, up or down, in semitones: no two sound exactly the same.
const DETUNE: f64 = 0.12;
/// Level of the chord, next to the chimes.
const CHORD_LEVEL: f32 = 0.225;
/// Seconds that the chord takes to follow the sand (see `Smooth`).
const CHORD_TIME: f32 = 1.5;
/// The chord is louder in worlds larger than 1, by their area to this power. Without this, it would fade as the same
/// agents spread out, and the chimes would cover it on a whole screen.
const SPREAD: f64 = 1.12;
/// The chord swells and fades this many times per second, like slow breathing, and loses this part of its level.
const SWELL_RATE: f64 = 0.1;
const SWELL_DEPTH: f64 = 0.25;
/// Frames between a chime and its echo: 0.38 seconds.
const ECHO_DELAY: usize = SAMPLE_RATE as usize * 38 / 100;
/// Frames between an echo and its own echo: browsers take one more block to feed it back.
const ECHO_LOOP: usize = ECHO_DELAY + BLOCK;
/// The chord ducks under the chimes: it loses up to this part of its level, 6 dB, when they reach this one. It is
/// about half the peak of a common chime, so that the chord comes back while the chime still rings.
const DUCK_DEPTH: f32 = 0.5;
const DUCK_LEVEL: f32 = 0.025;
/// Seconds that the chord takes to duck, then to come back (see `Smooth`). Faster, and it seems to cut at each chime.
const DUCK_TIME: f32 = 0.25;
const UNDUCK_TIME: f32 = 1.5;
/// Seconds to follow a change of volume without a click (see `Smooth`).
const VOLUME_TIME: f32 = 0.05;
/// Seconds to go silent or come back without a click.
const FADE: f32 = 0.01;

/// The recordings, in stereo.
#[derive(Clone, Copy)]
pub struct Samples<'a> {
    /// Loops, so its end has to continue into its start.
    pub ambient: &'a [[i16; 2]],
    pub chime: &'a [[i16; 2]],
    pub wind: &'a [[i16; 2]],
}

/// Finds the samples in a WAV file. Only accepts 16-bit stereo at `SAMPLE_RATE`, at an even address.
pub fn wav(file: &[u8]) -> Option<&[[i16; 2]]> {
    let header = file.first_chunk::<12>()?;
    if cfg!(target_endian = "big") || &header[..4] != b"RIFF" || &header[8..] != b"WAVE" {
        return None;
    }
    let mut chunks = &file[12..];
    let mut known_format = false;
    loop {
        let (header, rest) = chunks.split_first_chunk::<8>()?;
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let content = rest.get(..size)?;
        match &header[..4] {
            b"fmt " => {
                let format = content.first_chunk::<16>()?;
                known_format = format[..4] == [1, 0, 2, 0]
                    && format[4..8] == SAMPLE_RATE.to_le_bytes()
                    && format[14..] == [16, 0];
            }
            b"data" => {
                // SAFETY: any bytes are valid integers.
                let (before, samples, _) = unsafe { content.align_to::<[i16; 2]>() };
                return (known_format && before.is_empty() && !samples.is_empty()).then_some(samples);
            }
            _ => {}
        }
        // Chunks start at even positions.
        chunks = rest.get(size.next_multiple_of(2)..)?;
    }
}

/// Mixes the ambient chord, the wind of the stir brush and the chimes.
pub struct Mixer<'a> {
    samples: Samples<'a>,
    /// Seconds played so far.
    time: f64,
    playing: bool,
    /// Volume of everything, to go silent without a click.
    level: f32,
    /// Volume of everything that the user chose.
    global_volume: Smooth,
    chimes_volume: Smooth,
    ambient_volume: Smooth,
    /// Level of the chord under the chimes: 1 without any.
    duck: Smooth,

    ambient_position: usize,
    notes: [Filter; 4],
    note_gains: [Smooth; 4],
    ambient_filter: Filter,
    ambient_cutoff: Smooth,
    ambient_resonance: Smooth,
    ambient_pan: Smooth,

    wind_position: usize,
    wind_fraction: f32,
    wind_filter: Filter,
    wind_gain: Smooth,
    wind_cutoff: Smooth,
    wind_speed: Smooth,
    wind_pan: Smooth,

    chimes: Vec<Chime>,
    rng: Rng,
    /// The last `ECHO_LOOP` frames that echo, and the place of the oldest one.
    echo: Vec<Frame>,
    echo_position: usize,
}

impl<'a> Mixer<'a> {
    pub fn new(samples: Samples<'a>) -> Self {
        Self {
            samples,
            time: 0.0,
            playing: true,
            level: 1.0,
            global_volume: Smooth::new(1.0, VOLUME_TIME),
            chimes_volume: Smooth::new(1.0, VOLUME_TIME),
            ambient_volume: Smooth::new(1.0, VOLUME_TIME),
            duck: Smooth::new(1.0, UNDUCK_TIME),
            ambient_position: 0,
            notes: NOTES.map(|frequency| Filter::band_pass(frequency, 3.2)),
            note_gains: [Smooth::new(0.0, CHORD_TIME); 4],
            ambient_filter: Filter::default(),
            ambient_cutoff: Smooth::new(300.0, CHORD_TIME),
            ambient_resonance: Smooth::new(0.8, CHORD_TIME),
            ambient_pan: Smooth::new(0.0, 0.3),
            wind_position: 0,
            wind_fraction: 0.0,
            wind_filter: Filter::default(),
            wind_gain: Smooth::new(0.0, 0.055),
            wind_cutoff: Smooth::new(220.0, 0.075),
            wind_speed: Smooth::new(1.0, 0.075),
            wind_pan: Smooth::new(0.0, 0.09),
            // Twice as many, for those that fade.
            chimes: Vec::with_capacity(MAX_CHIMES * 2),
            rng: Rng::new(0),
            echo: vec![[0.0; 2]; ECHO_LOOP],
            echo_position: 0,
        }
    }

    /// Goes silent, or continues where it was.
    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
    }

    /// Changes the volumes of everything, of the chimes and of the ambient chord. They are 1 by default, and 0 is silent.
    pub fn set_volumes(&mut self, global: f32, chimes: f32, ambient: f32) {
        self.global_volume.target = global.max(0.0);
        self.chimes_volume.target = chimes.max(0.0);
        self.ambient_volume.target = ambient.max(0.0);
    }

    /// Makes the ambient chord follow the sand.
    pub fn update(&mut self, metrics: &Metrics) {
        let energy = libm::sqrt(f64::max(0.0, metrics.energy));
        let spread = libm::pow(metrics.area.max(1.0), SPREAD);
        for (gain, quadrant) in self.note_gains.iter_mut().zip(metrics.quadrants) {
            gain.target = (quadrant * (0.08 + energy * 0.42) * spread).clamp(0.0, 0.42) as f32;
        }
        let curl = metrics.curl.clamp(0.0, 1.0);
        self.ambient_cutoff.target = (300.0 + 600.0 * curl) as f32;
        self.ambient_resonance.target = (0.8 + 1.4 * curl) as f32;
        let shimmer = libm::sin(self.time * 2.1) * 0.18 * curl;
        self.ambient_pan.target = (metrics.curl_bias * 0.12 * curl + shimmer).clamp(-0.3, 0.3) as f32;
    }

    /// Plays a chime for an event at (x, y) from 0 to 1, louder with strength (0 to 1).
    /// Returns whether it was played.
    pub fn chime(&mut self, x: f64, y: f64, strength: f64) -> bool {
        let zone = |v: f64, count: usize| ((v.clamp(0.0, 1.0) * count as f64) as usize).min(count - 1);
        self.note(CHORD[zone(y, 2) * 4 + zone(x, 4)], x, strength)
    }

    /// Plays a chime about this many semitones from the recording (-24 to 24), from the left (x = 0) to the right (1).
    /// Returns whether it was played.
    pub fn note(&mut self, semitones: i8, x: f64, strength: f64) -> bool {
        if !self.playing {
            return false;
        }
        let ringing = self.chimes.iter().filter(|chime| !chime.fades);
        if ringing.count() >= MAX_CHIMES {
            // It takes the place of the one that is the closest to its end, if that one is quiet enough.
            let last = self.chimes.iter_mut().filter(|chime| !chime.fades).max_by_key(|chime| chime.position);
            match last {
                Some(chime) if chime.position >= Chime::QUIET => chime.fades = true,
                _ => return false,
            }
        }
        let detune = (self.rng.random() * 2.0 - 1.0) * DETUNE;
        let semitones = semitones.clamp(-24, 24) as f32 + detune as f32;
        self.chimes.push(Chime {
            position: 0,
            fades: false,
            speed: (libm::exp2f(semitones / 12.0) * Chime::ONE as f32 + 0.5) as u32,
            level: 0.03 + 0.08 * libm::sqrt(strength.clamp(0.0, 1.0)) as f32,
            pan: pan((x * 2.0 - 1.0).clamp(-1.0, 1.0) as f32),
        });
        true
    }

    /// Makes wind for a brush that moves at this speed, in sizes of the world per second, at x from 0 to 1.
    pub fn brush(&mut self, speed: f64, x: f64) {
        let intensity = (speed / 1.1).clamp(0.0, 1.0) as f32;
        self.wind_gain.target = intensity * 0.2;
        self.wind_cutoff.target = 220.0 + intensity * 2380.0;
        self.wind_speed.target = 0.7 + intensity * 1.5;
        self.wind_pan.target = (x * 2.0 - 1.0).clamp(-1.0, 1.0) as f32 * 0.65;
    }

    /// Computes the next frames. They can go past -1 and 1 when many sounds are loud.
    pub fn render(&mut self, out: &mut [Frame]) {
        for block in out.chunks_mut(BLOCK) {
            block.fill([0.0; 2]);
            if !self.playing && self.level == 0.0 {
                continue;
            }
            self.add_chimes(block);
            self.add_ambient(block);
            self.add_wind(block);
            let (mut volume, step) = self.global_volume.advance(block.len());
            for frame in block.iter_mut() {
                volume += step;
                *frame = frame.map(|v| v * volume);
            }
            self.time += block.len() as f64 / SAMPLE_RATE as f64;

            let step = if self.playing { 1.0 } else { -1.0 } / (FADE * RATE);
            if !self.playing || self.level < 1.0 {
                for frame in block {
                    self.level = (self.level + step).clamp(0.0, 1.0);
                    *frame = frame.map(|v| v * self.level);
                }
            }
        }
    }

    /// Adds the chimes and their echoes to an empty block.
    fn add_chimes(&mut self, out: &mut [Frame]) {
        self.chimes.retain_mut(|chime| chime.add(self.samples.chime, out));
        let (mut volume, step) = self.chimes_volume.advance(out.len());
        for frame in out {
            let heard = self.echo_position + (ECHO_LOOP - ECHO_DELAY);
            let echo = self.echo[if heard < ECHO_LOOP { heard } else { heard - ECHO_LOOP }];
            for (side, late) in self.echo[self.echo_position].iter_mut().enumerate() {
                // Too quiet to hear, and numbers close to 0 can be slow to compute.
                *late = Some(frame[side] + *late * 0.26).filter(|v| v.abs() > 1e-9).unwrap_or(0.0);
                frame[side] += echo[side] * 0.22;
            }
            // After the echoes, so that they follow it too.
            volume += step;
            *frame = frame.map(|v| v * volume);
            self.echo_position += 1;
            if self.echo_position == ECHO_LOOP {
                self.echo_position = 0;
            }
        }
    }

    /// Moves the chord down or up, for a block that only has the chimes.
    fn duck_under(&mut self, chimes: &[Frame]) {
        let loudest = chimes.iter().flatten().fold(0.0, |max: f32, v| max.max(v.abs()));
        self.duck.target = 1.0 - DUCK_DEPTH * (loudest / DUCK_LEVEL).min(1.0);
        self.duck.time = if self.duck.target < self.duck.value { DUCK_TIME } else { UNDUCK_TIME };
        self.duck.advance(chimes.len());
    }

    /// Adds the chord to a block that only has the chimes.
    fn add_ambient(&mut self, out: &mut [Frame]) {
        let count = out.len();
        let mut input = [[0.0; 2]; BLOCK];
        for frame in &mut input[..count] {
            *frame = self.samples.ambient[self.ambient_position].map(level);
            self.ambient_position += 1;
            if self.ambient_position == self.samples.ambient.len() {
                self.ambient_position = 0;
            }
        }
        let mut sum = [[0.0; 2]; BLOCK];
        for (filter, gain) in self.notes.iter_mut().zip(&mut self.note_gains) {
            let (mut gain, step) = gain.advance(count);
            for (frame, sum) in input[..count].iter().zip(&mut sum) {
                let note = filter.apply(*frame);
                gain += step;
                sum[0] += note[0] * gain;
                sum[1] += note[1] * gain;
            }
        }
        let (cutoff, resonance) = (self.ambient_cutoff.middle(count), self.ambient_resonance.middle(count));
        self.ambient_filter.set_low_pass(cutoff, resonance);
        let mut pan = PanRamp::new(&mut self.ambient_pan, count);
        let mut volume = CHORD_LEVEL * swell(self.time) * self.ambient_volume.value * self.duck.value;
        self.ambient_volume.advance(count);
        self.duck_under(out);
        let end = CHORD_LEVEL * swell(self.time + count as f64 / SAMPLE_RATE as f64) * self.ambient_volume.value * self.duck.value;
        let step = (end - volume) / count as f32;
        for (frame, out) in sum[..count].iter().zip(out) {
            volume += step;
            pan.add(self.ambient_filter.apply(*frame).map(|v| v * volume), out);
        }
    }

    fn add_wind(&mut self, out: &mut [Frame]) {
        let count = out.len();
        let cutoff = self.wind_cutoff.middle(count);
        // Browsers use the speed at the start of a block for all of it.
        let (speed, _) = self.wind_speed.advance(count);
        let (mut gain, step) = self.wind_gain.advance(count);
        let mut pan = PanRamp::new(&mut self.wind_pan, count);
        let samples = self.samples.wind;
        if self.wind_gain.target == 0.0 && gain < 1e-5 {
            // Too quiet to hear: only move on.
            self.wind_position = (self.wind_position + (speed * count as f32) as usize) % samples.len();
            return;
        }
        self.wind_filter.set_low_pass(cutoff, 0.65);
        for out in out {
            let next = if self.wind_position + 1 == samples.len() { 0 } else { self.wind_position + 1 };
            let frame = between(samples[self.wind_position], samples[next], self.wind_fraction);
            self.wind_fraction += speed;
            let whole = self.wind_fraction as usize;
            self.wind_fraction -= whole as f32;
            self.wind_position += whole;
            if self.wind_position >= samples.len() {
                self.wind_position -= samples.len();
            }
            gain += step;
            pan.add(self.wind_filter.apply(frame).map(|v| v * gain), out);
        }
    }
}

/// Level of the chord at this time: starts at 1, and never goes above.
fn swell(time: f64) -> f32 {
    let phase = time * SWELL_RATE * core::f64::consts::TAU;
    (1.0 - SWELL_DEPTH * 0.5 * (1.0 - libm::cos(phase))) as f32
}

/// A chime that is ringing.
struct Chime {
    /// Position in the recording, and how much it advances per frame, in units of `1 / ONE` frame.
    position: u64,
    speed: u32,
    /// Whether it goes silent, to leave its place to another one.
    fades: bool,
    level: f32,
    pan: Pan,
}

impl Chime {
    const ONE: u32 = 1 << 15;
    /// The part of `position` below one frame.
    const FRACTION: u64 = Self::ONE as u64 - 1;

    /// The position from which another chime can take its place: one second into the recording.
    const QUIET: u64 = SAMPLE_RATE as u64 * Self::ONE as u64;
    /// What is left of the level after each frame, to go silent.
    const FADE: f32 = 0.997;

    /// Adds the next frames to `out`. Returns whether there are more after them.
    fn add(&mut self, samples: &[[i16; 2]], out: &mut [Frame]) -> bool {
        for out in out {
            let index = (self.position / Self::ONE as u64) as usize;
            let Some(&sample) = samples.get(index) else { return false };
            let next = samples.get(index + 1).copied().unwrap_or(sample);
            let fraction = (self.position & Self::FRACTION) as f32 / Self::ONE as f32;
            self.pan.add(between(sample, next, fraction).map(|v| v * self.level), out);
            self.position += self.speed as u64;
            if self.fades {
                self.level *= Self::FADE;
            }
        }
        // Too quiet to hear.
        self.level > 1e-5
    }
}

/// A value that gets closer and closer to its target: `setTargetAtTime`.
#[derive(Clone, Copy)]
struct Smooth {
    value: f32,
    target: f32,
    /// Seconds to cover 63% of the way.
    time: f32,
}

impl Smooth {
    fn new(value: f32, time: f32) -> Self {
        Self { value, target: value, time }
    }

    /// Moves on by some frames. Returns the value before, and the change per frame.
    fn advance(&mut self, frames: usize) -> (f32, f32) {
        let before = self.value;
        self.value = self.target + (before - self.target) * libm::expf(-(frames as f32) / (RATE * self.time));
        (before, (self.value - before) / frames as f32)
    }

    /// Moves on by some frames. Returns the value halfway.
    fn middle(&mut self, frames: usize) -> f32 {
        let (before, _) = self.advance(frames);
        (before + self.value) * 0.5
    }
}

/// A second-order filter: `BiquadFilterNode`.
#[derive(Default)]
struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    state: [Frame; 2],
}

impl Filter {
    fn band_pass(frequency: f32, q: f32) -> Self {
        let angle = TAU * frequency / RATE;
        let alpha = libm::sinf(angle) / (2.0 * q);
        let scale = 1.0 / (1.0 + alpha);
        Self {
            b: [alpha * scale, 0.0, -alpha * scale],
            a: [-2.0 * libm::cosf(angle) * scale, (1.0 - alpha) * scale],
            state: Default::default(),
        }
    }

    /// The resonance is in decibels.
    fn set_low_pass(&mut self, frequency: f32, resonance: f32) {
        let angle = TAU * frequency / RATE;
        let alpha = libm::sinf(angle) / (2.0 * libm::expf(resonance * core::f32::consts::LN_10 / 20.0));
        let cos = libm::cosf(angle);
        let scale = 1.0 / (1.0 + alpha);
        let b = (1.0 - cos) * 0.5 * scale;
        self.b = [b, 2.0 * b, b];
        self.a = [-2.0 * cos * scale, (1.0 - alpha) * scale];
    }

    #[inline(always)]
    fn apply(&mut self, input: Frame) -> Frame {
        let ([b0, b1, b2], [a1, a2]) = (self.b, self.a);
        let [first, second] = &mut self.state;
        core::array::from_fn(|side| {
            let x = input[side];
            let y = b0 * x + first[side];
            first[side] = b1 * x - a1 * y + second[side];
            second[side] = b2 * x - a2 * y;
            y
        })
    }
}

/// How much of the left and right inputs go to the left output, then to the right one: `StereoPannerNode`.
struct Pan([f32; 4]);

/// From -1, left, to 1, right.
fn pan(position: f32) -> Pan {
    let x = if position <= 0.0 { position + 1.0 } else { position } * FRAC_PI_2;
    let (cos, sin) = (libm::cosf(x), libm::sinf(x));
    Pan(if position <= 0.0 { [1.0, cos, 0.0, sin] } else { [cos, 0.0, sin, 1.0] })
}

impl Pan {
    #[inline(always)]
    fn add(&self, [left, right]: Frame, out: &mut Frame) {
        let [left_left, right_left, left_right, right_right] = self.0;
        out[0] += left * left_left + right * right_left;
        out[1] += left * left_right + right * right_right;
    }
}

/// A pan that moves during a block.
struct PanRamp {
    pan: Pan,
    step: [f32; 4],
}

impl PanRamp {
    fn new(position: &mut Smooth, frames: usize) -> Self {
        let from = pan(position.value);
        position.advance(frames);
        let to = pan(position.value);
        let step = core::array::from_fn(|i| (to.0[i] - from.0[i]) / frames as f32);
        Self { pan: from, step }
    }

    #[inline(always)]
    fn add(&mut self, frame: Frame, out: &mut Frame) {
        self.pan.add(frame, out);
        for (v, step) in self.pan.0.iter_mut().zip(self.step) {
            *v += step;
        }
    }
}

#[inline(always)]
fn level(sample: i16) -> f32 {
    sample as f32 * (1.0 / 32768.0)
}

#[inline(always)]
fn between(from: [i16; 2], to: [i16; 2], fraction: f32) -> Frame {
    core::array::from_fn(|side| {
        let (from, to) = (level(from[side]), level(to[side]));
        from + (to - from) * fraction
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loudest(frames: &[Frame]) -> f32 {
        frames.iter().flatten().fold(0.0, |max, v| max.max(v.abs()))
    }

    fn samples() -> Samples<'static> {
        // A square wave.
        static WAVE: [[i16; 2]; 40_000] = {
            let mut wave = [[8000; 2]; 40_000];
            let mut i = 0;
            while i < wave.len() {
                if i / 100 % 2 == 0 {
                    wave[i] = [-8000; 2];
                }
                i += 1;
            }
            wave
        };
        Samples { ambient: &WAVE, chime: &WAVE, wind: &WAVE }
    }

    #[test]
    fn a_chime_rings_echoes_and_ends() {
        let mut mixer = Mixer::new(samples());
        let mut out = vec![[0.0; 2]; SAMPLE_RATE as usize * 2];
        mixer.render(&mut out);
        assert_eq!(loudest(&out), 0.0);
        // On the left, so the right side stays silent.
        assert!(mixer.chime(0.0, 0.0, 1.0));
        mixer.render(&mut out);
        assert!(loudest(&out) > 0.03);
        assert!(out.iter().all(|frame| frame[1].abs() < 1e-6));
        assert!(mixer.chimes.is_empty());
        for _ in 0..9 {
            mixer.render(&mut out);
        }
        assert_eq!(loudest(&out), 0.0);
    }

    #[test]
    fn there_is_a_limit_to_chimes() {
        let mut mixer = Mixer::new(samples());
        assert_eq!((0..100).filter(|_| mixer.chime(0.5, 0.5, 1.0)).count(), MAX_CHIMES);
    }

    #[test]
    fn chimes_are_slightly_out_of_tune() {
        let mut mixer = Mixer::new(samples());
        while mixer.note(0, 0.5, 1.0) {}
        let cents = |chime: &Chime| 1200.0 * libm::log2(chime.speed as f64 / Chime::ONE as f64);
        let (low, high) = mixer.chimes.iter().map(cents).fold((0.0, 0.0), |(l, h), c| (f64::min(l, c), f64::max(h, c)));
        assert!((-12.1..-6.0).contains(&low) && (6.0..12.1).contains(&high), "{low} to {high}");
    }

    #[test]
    fn the_chord_swells_slowly() {
        assert_eq!(swell(0.0), 1.0);
        assert!((swell(5.0) - 0.75).abs() < 1e-6);
        assert!((swell(10.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_chord_makes_up_for_larger_worlds() {
        let gain = |area, quadrant| {
            let mut mixer = Mixer::new(samples());
            mixer.update(&Metrics { energy: 0.05, quadrants: [quadrant; 4], area, ..Metrics::default() });
            mixer.note_gains[0].target
        };
        assert_eq!(gain(0.4, 0.1), gain(1.0, 0.1));
        assert!((gain(4.0, 0.1) / gain(1.0, 0.1) - 4.72).abs() < 0.01);
        // There is a limit.
        assert_eq!(gain(100.0, 1.0), 0.42);
    }

    #[test]
    fn each_volume_only_changes_its_own_sound() {
        let play = |chimes, ambient, with_chime: bool, with_ambient: bool| {
            let mut mixer = Mixer::new(samples());
            mixer.set_volumes(1.0, chimes, ambient);
            let mut out = vec![[0.0; 2]; SAMPLE_RATE as usize];
            // Time to reach the volumes.
            mixer.render(&mut out);
            if with_ambient {
                mixer.update(&Metrics { energy: 1.0, quadrants: [1.0; 4], area: 1.0, ..Metrics::default() });
            }
            if with_chime {
                mixer.note(0, 0.5, 1.0);
            }
            mixer.render(&mut out);
            loudest(&out)
        };
        let (chime, ambient) = (play(1.0, 1.0, true, false), play(1.0, 1.0, false, true));
        assert!(chime > 0.01 && ambient > 0.01, "{chime} {ambient}");
        assert!((play(0.5, 1.0, true, false) / chime - 0.5).abs() < 0.001);
        assert!((play(1.0, 2.0, false, true) / ambient - 2.0).abs() < 0.001);
        assert!(play(0.0, 1.0, true, false) < 1e-6 && play(1.0, 0.0, false, true) < 1e-6);
        assert_eq!(play(0.0, 1.0, false, true), ambient);
        assert_eq!(play(1.0, 0.0, true, false), chime);
    }

    #[test]
    fn the_chord_ducks_under_a_chime_then_comes_back() {
        // The level of the chord every 10 ms, for a chime after 1 s.
        let ducks = |strength, volume| {
            let mut mixer = Mixer::new(samples());
            mixer.set_volumes(1.0, volume, 1.0);
            let mut out = vec![[0.0; 2]; SAMPLE_RATE as usize / 100];
            let mut levels = vec![];
            for i in 0..1000 {
                if i == 100 {
                    mixer.note(0, 0.5, strength);
                }
                mixer.render(&mut out);
                levels.push(mixer.duck.value);
            }
            levels
        };
        let levels = ducks(1.0, 1.0);
        assert_eq!(levels[99], 1.0);
        let lowest = levels.iter().copied().fold(1.0, f32::min);
        assert!((0.5..0.6).contains(&lowest), "{lowest}");
        assert!(levels[150] < 0.65 && levels[999] > 0.95, "{} {}", levels[150], levels[999]);
        // Without a sudden change.
        assert!(levels.windows(2).all(|w| (w[1] - w[0]).abs() < 0.03));
        // Chimes that are not heard do not count.
        assert!(ducks(1.0, 0.0)[100..].iter().all(|&level| level > 0.99));
    }

    #[test]
    fn the_global_volume_changes_everything() {
        let play = |global| {
            let mut mixer = Mixer::new(samples());
            mixer.set_volumes(global, 1.0, 1.0);
            let mut out = vec![[0.0; 2]; SAMPLE_RATE as usize];
            // Time to reach the volume.
            mixer.render(&mut out);
            mixer.update(&Metrics { energy: 1.0, quadrants: [1.0; 4], area: 1.0, ..Metrics::default() });
            mixer.brush(1.0, 0.5);
            mixer.note(0, 0.5, 1.0);
            mixer.render(&mut out);
            out
        };
        let normal = play(1.0);
        for volume in [0.0, 0.5, 2.0] {
            let same = play(volume).iter().flatten().zip(normal.iter().flatten()).all(|(v, n)| (v - n * volume).abs() < 1e-5);
            assert!(same, "{volume}");
        }
    }

    #[test]
    fn a_new_chime_takes_the_place_of_a_quiet_one() {
        static LONG: [[i16; 2]; 400_000] = [[8000; 2]; 400_000];
        let mut mixer = Mixer::new(Samples { chime: &LONG, ..samples() });
        while mixer.note(0, 0.5, 1.0) {}
        let mut out = vec![[0.0; 2]; SAMPLE_RATE as usize / 2];
        mixer.render(&mut out);
        assert!(!mixer.note(0, 0.5, 1.0));
        mixer.render(&mut out);
        mixer.render(&mut out);
        assert!(mixer.note(0, 0.5, 1.0));
        mixer.render(&mut out);
        assert_eq!(mixer.chimes.len(), MAX_CHIMES);
        // They all end, even when the recording is long.
        for _ in 0..20 {
            mixer.render(&mut out);
        }
        assert!(mixer.chimes.is_empty());
    }

    #[test]
    fn it_goes_silent_and_continues() {
        let mut mixer = Mixer::new(samples());
        mixer.update(&Metrics { energy: 1.0, quadrants: [1.0; 4], curl: 1.0, curl_bias: 0.5, area: 1.0 });
        mixer.brush(1.0, 0.8);
        let mut out = vec![[0.0; 2]; 20_000];
        mixer.render(&mut out);
        assert!(loudest(&out) > 0.05);
        mixer.set_playing(false);
        mixer.render(&mut out);
        assert_eq!(loudest(&out[1000..]), 0.0);
        assert!(!mixer.chime(0.5, 0.5, 1.0));
        mixer.set_playing(true);
        mixer.render(&mut out);
        assert!(loudest(&out) > 0.05);
        assert!(loudest(&out[..10]) < 0.02);
    }

    #[test]
    fn wav_files_are_checked() {
        #[repr(align(4))]
        struct Aligned([u8; 58]);
        let mut file = Aligned([0; 58]);
        file.0[..12].copy_from_slice(b"RIFF\x32\0\0\0WAVE");
        file.0[12..36].copy_from_slice(b"fmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\xee\x02\0\x04\0\x10\0");
        file.0[36..46].copy_from_slice(b"LIST\x01\0\0\0??");
        file.0[46..58].copy_from_slice(b"data\x04\0\0\0\x01\0\xff\xff");
        assert_eq!(wav(&file.0), Some(&[[1, -1]][..]));
        assert_eq!(wav(&file.0[..57]), None);
        file.0[22] = 1; // Mono
        assert_eq!(wav(&file.0), None);
    }
}

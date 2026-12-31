// Makes public/gyre-chime.wav, the chime of crates/core/src/sound.rs: node sound/make-chime.mjs
//
// It is a singing bowl hit by a soft mallet. The walls of a bowl bend in several ways at once, each with its own pitch:
// these are not multiples of the lowest one, unlike those of a string. No bowl is perfectly round, so each pitch is in
// fact two that are very close, and their sum swells and fades slowly.
import { writeFileSync } from 'node:fs';

const RATE = 48000, SECONDS = 4.5, FADE = 0.5, PEAK = 0.45;
/** The synth plays the chime from an octave below this pitch to an octave above. */
const PITCH = 523.25;
/** How much stronger and longer the high pitches are than in the table below: 0 is dark, and 1 is very bright. */
const BRIGHTNESS = Number(process.argv[2] ?? 0.15);
/** Ratio to the pitch, level, seconds to lose 60 dB, and hertz between the two close pitches. */
const PARTIALS = [
  [1, 0.85, 4.5, 0.35],
  [2.71, 0.7, 3.8, 0.6],
  [5.15, 0.42, 2.6, 0.9],
  [8.2, 0.24, 1.7, 1.3],
  [11.9, 0.13, 1.1, 1.8],
  [16.1, 0.07, 0.7, 2.3],
  [20.8, 0.035, 0.45, 2.9],
];

// Always the same numbers, so that the file only changes when this script does.
let seed = 1;
const random = () => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return seed / 2 ** 32; };

const frames = Math.round(RATE * SECONDS), sides = [new Float64Array(frames), new Float64Array(frames)];
for (const [ratio, level, seconds, split] of PARTIALS) {
  const pitch = PITCH * ratio, bright = ratio ** BRIGHTNESS, ring = seconds * ratio ** (BRIGHTNESS * 0.4);
  // The highest pitches answer at once, and the lowest ones take a little longer.
  const rise = 0.002 + 0.008 / ratio;
  for (const [i, close] of [pitch - split / 2, pitch + split / 2].entries()) {
    const phase = random() * 0.6;
    for (const [side, out] of sides.entries()) {
      // Each ear is nearer to one of the two.
      const gain = level * bright * (i === side ? 0.74 : 0.26);
      for (let n = 0; n < frames; n++) {
        const t = n / RATE;
        out[n] += gain * (1 - Math.exp(-t / rise)) * 10 ** (-3 * t / ring) * Math.sin(2 * Math.PI * close * t + phase);
      }
    }
  }
}
// The touch of the mallet: a very short and dull noise.
for (const out of sides) {
  let low = 0, lower = 0;
  for (let n = 0; n < RATE * 0.15; n++) {
    const t = n / RATE;
    low += (random() * 2 - 1 - low) * 0.18; lower += (low - lower) * 0.03;
    out[n] += (low - lower) * 0.3 * (1 - Math.exp(-t / 0.002)) * Math.exp(-t / 0.018);
  }
}

let loudest = 0;
for (const out of sides) for (let n = 0; n < frames; n++) {
  out[n] *= Math.min(1, (frames - 1 - n) / (RATE * FADE));
  loudest = Math.max(loudest, Math.abs(out[n]));
}
const file = Buffer.alloc(44 + frames * 4);
file.write('RIFF', 0); file.writeUInt32LE(file.length - 8, 4); file.write('WAVEfmt ', 8);
file.writeUInt32LE(16, 16); file.writeUInt16LE(1, 20); file.writeUInt16LE(2, 22); file.writeUInt32LE(RATE, 24);
file.writeUInt32LE(RATE * 4, 28); file.writeUInt16LE(4, 32); file.writeUInt16LE(16, 34);
file.write('data', 36); file.writeUInt32LE(frames * 4, 40);
for (let n = 0; n < frames; n++) for (const [side, out] of sides.entries()) file.writeInt16LE(Math.round(out[n] / loudest * PEAK * 32767), 44 + n * 4 + side * 2);
writeFileSync(new URL('../public/gyre-chime.wav', import.meta.url), file);

//! Writes the data and figures of the paper, from the results in the current directory.

use crate::results::{Run, Sample, group, invalid, mean, mean_error, measured, runs, samples};
use crate::{baselines::PHYSARUM_CELLS, theory};
use chronosilt_core::math::hypot;
use std::{f64::consts::PI, fmt::Write, fs, fs::File, io, path::Path};

/// Slower than this, in rad/s, the rotation has stopped.
const ARRESTED: f64 = 0.02;
/// When headings are randomized in the memory experiment, in seconds.
const SCRAMBLE: f64 = 100.0;

pub fn write(paper: &Path) -> io::Result<()> {
    let figures = paper.join("figures");
    for (snapshot, figure, style) in [
        ("snap_silt_63.bin", "silt-1s.png", Style::Silt),
        ("snap_silt_625.bin", "silt-10s.png", Style::Silt),
        ("snap_silt_6250.bin", "silt-100s.png", Style::Silt),
        ("snap_lock_12500.bin", "silt-locked.png", Style::Silt),
        ("snap_vic_6250.bin", "vicsek.png", Style::Vicsek),
        ("snap_phys_3750.bin", "physarum.png", Style::Physarum),
    ] {
        Snapshot::read(snapshot)?.draw(style).save(&figures.join(figure))?;
    }

    let data = paper.join("data");
    let mut all = runs("sweep.txt")?;
    all.extend(runs("fine.txt")?);
    sweeps(&all, &data)?;
    arrests(&all);
    let samples = samples("series.txt")?;
    ordering(&samples, &data)?;
    memory(&samples, &data)
}

/// Rotation and clustering against each parameter, and order against noise.
fn sweeps(all: &[Run], data: &Path) -> io::Result<()> {
    for (file, tags, name) in [("omega", &["omega", "fine"][..], "w"), ("lam", &["lam"], "lam"), ("alpha", &["alpha"], "a")] {
        let mut table = String::from("x Omega err theory fano\n");
        let runs = all.iter().filter(|r| tags.contains(&r.tag.as_str()));
        for ([x], runs) in group(runs, |r| [r.get(name)]) {
            let (rate, error) = measured(&runs, "Omega");
            let (theory, clustering) = (theory::rotation(&runs[0].settings()), measured(&runs, "fano").0);
            _ = writeln!(table, "{x} {rate:.4} {error:.4} {theory:.4} {clustering:.2}");
        }
        fs::write(data.join(format!("{file}.dat")), table)?;
    }
    for ([omega], runs) in group(all.iter().filter(|r| r.tag == "sig"), |r| [r.get("w")]) {
        let mut table = String::from("sigma phi err\n");
        for ([noise], runs) in group(runs, |r| [r.get("sig")]) {
            let (phi, error) = measured(&runs, "phi");
            _ = writeln!(table, "{noise} {phi:.4} {error:.4}");
        }
        fs::write(data.join(format!("noise-{omega}.dat")), table)?;
    }
    Ok(())
}

/// Prints how many runs stopped rotating, and which way they went.
fn arrests(all: &[Run]) {
    let mut offsets = Vec::new();
    let runs = all.iter().filter(|r| ["omega", "fine"].contains(&r.tag.as_str()) && r.get("w") >= 1.0);
    for ([omega], runs) in group(runs, |r| [r.get("w")]) {
        let arrested: Vec<_> = runs.iter().filter(|r| r.get("Omega").abs() < ARRESTED).collect();
        println!("w={omega} arrested {}/{}", arrested.len(), runs.len());
        offsets.extend(arrested.iter().map(|r| libm::remainder(r.get("arg"), PI / 2.0)));
    }
    offsets.sort_by(f64::total_cmp);
    let list: Vec<_> = offsets.iter().map(|v| format!("{v:.2}")).collect();
    println!("{} arrested runs, angle from the nearest axis (rad): {}", list.len(), list.join(" "));
}

/// Order and vortices over time, from random starts.
fn ordering(samples: &[Sample], data: &Path) -> io::Result<()> {
    for (tag, omega) in [("ts0", "0"), ("ts.55", "0.55")] {
        let mut table = String::from("t phi defects\n");
        for ([time], samples) in group(samples.iter().filter(|s| s.tag == tag && s.time <= 30.0), |s| [s.time]) {
            let average = |value: fn(&Sample) -> f64| mean(&samples.iter().map(|s| value(s)).collect::<Vec<_>>());
            _ = writeln!(table, "{time:.2} {:.4} {:.3}", average(|s| s.phi), average(|s| s.vortices));
        }
        fs::write(data.join(format!("order-{omega}.dat")), table)?;
    }
    Ok(())
}

/// How close the direction of scrambled runs is to that of the same runs left alone.
fn memory(samples: &[Sample], data: &Path) -> io::Result<()> {
    for (experiment, name) in [(0, "silt"), (9, "silt-w0"), (1, "vicsek"), (2, "chiral")] {
        let (alone, scrambled) = (format!("scr{experiment}_0"), format!("scr{experiment}_1"));
        let mut table = String::from("t overlap err\n");
        let samples = samples.iter().filter(|s| (s.tag == alone || s.tag == scrambled) && s.time > SCRAMBLE);
        for ([time], samples) in group(samples, |s| [s.time]) {
            let mut overlaps = Vec::new();
            for a in samples.iter().filter(|s| s.tag == alone) {
                let twin = samples.iter().find(|b| b.tag == scrambled && b.seed == a.seed);
                let b = twin.ok_or_else(|| invalid(format!("series.txt: {scrambled} has no seed {}", a.seed)))?;
                overlaps.push(libm::cos(a.direction - b.direction));
            }
            let (overlap, error) = mean_error(&overlaps);
            _ = writeln!(table, "{:.2} {overlap:.4} {error:.4}", time - SCRAMBLE);
        }
        fs::write(data.join(format!("memory-{name}.dat")), table)?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    /// Hue is the direction of the sand and saturation its strength.
    Silt,
    /// Agents are colored by heading.
    Vicsek,
    /// Gray is the trail and red the agents.
    Physarum,
}

/// A state saved by `Model::save`.
struct Snapshot {
    /// Cells per side.
    side: usize,
    field: Vec<[f64; 2]>,
    /// Position from 0 to 1, and heading.
    agents: Vec<[f64; 3]>,
}

impl Snapshot {
    fn read(path: &str) -> io::Result<Self> {
        let bytes = fs::read(path).map_err(|e| invalid(format!("{path}: {e}")))?;
        let words = bytes.as_chunks::<4>().0;
        let [side, count, values @ ..] = words else { return Err(invalid(format!("{path}: too short"))) };
        let (side, count) = (u32::from_le_bytes(*side) as usize, u32::from_le_bytes(*count) as usize);
        let values: Vec<f64> = values.iter().map(|&v| f32::from_le_bytes(v) as f64).collect();
        if values.len() != side * side * 2 + count * 3 {
            return Err(invalid(format!("{path}: unexpected size")));
        }
        let (field, agents) = values.split_at(side * side * 2);
        Ok(Self { side, field: field.as_chunks().0.to_vec(), agents: agents.as_chunks().0.to_vec() })
    }

    fn draw(&self, style: Style) -> Image {
        let scale = if self.side == PHYSARUM_CELLS { 3 } else { 6 };
        let mut image = Image::new(self.side * scale);
        let strongest = self.field.iter().map(|m| m[0]).fold(0.0, f64::max);
        for y in 0..image.side {
            for x in 0..image.side {
                let [mx, my] = self.field[y / scale * self.side + x / scale];
                let color = match style {
                    Style::Silt => hue(libm::atan2(my, mx), f64::min(1.0, hypot(mx, my) * 1.1)),
                    Style::Physarum if strongest > 0.0 => [1.0 - libm::sqrt(mx / strongest); 3],
                    _ => [1.0; 3],
                };
                image.set(x as i64, y as i64, color.map(|c| (c * 255.0) as u8));
            }
        }

        for &[x, y, heading] in &self.agents {
            let color = match style {
                Style::Silt => [0; 3],
                Style::Vicsek => hue(heading, 1.0).map(|c| (c * 200.0) as u8),
                Style::Physarum => [0xd0, 0x20, 0x20],
            };
            // A thick head and a thin tail, or a dot for the many agents of the Physarum type.
            for t in 0..if style == Style::Physarum { 1 } else { 14 } {
                let px = (x * image.side as f64 - t as f64 * libm::cos(heading)) as i64;
                let py = (y * image.side as f64 - t as f64 * libm::sin(heading)) as i64;
                let radius = if t < 4 && style != Style::Physarum { 1 } else { 0 };
                for v in -radius..=radius {
                    for u in -radius..=radius {
                        image.set(px + u, py + v, color);
                    }
                }
            }
        }
        image
    }
}

/// The color of an angle, at full brightness.
fn hue(angle: f64, saturation: f64) -> [f64; 3] {
    let h = (angle / (2.0 * PI)).rem_euclid(1.0) * 6.0;
    let f = h.fract();
    let (low, down, up) = (1.0 - saturation, 1.0 - saturation * f, 1.0 - saturation * (1.0 - f));
    match h as u32 % 6 {
        0 => [1.0, up, low],
        1 => [down, 1.0, low],
        2 => [low, 1.0, up],
        3 => [low, down, 1.0],
        4 => [up, low, 1.0],
        _ => [1.0, low, down],
    }
}

/// A square picture.
struct Image {
    side: usize,
    pixels: Vec<u8>,
}

impl Image {
    fn new(side: usize) -> Self {
        Self { side, pixels: vec![255; side * side * 3] }
    }

    /// Colors a pixel. Coordinates wrap, like the world.
    fn set(&mut self, x: i64, y: i64, color: [u8; 3]) {
        let wrap = |v: i64| v.rem_euclid(self.side as i64) as usize;
        let k = (wrap(y) * self.side + wrap(x)) * 3;
        self.pixels[k..k + 3].copy_from_slice(&color);
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let mut encoder = png::Encoder::new(File::create(path)?, self.side as u32, self.side as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::High);
        // These pictures have flat colors, which filters make larger.
        encoder.set_filter(png::Filter::NoFilter);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.pixels)?;
        writer.finish()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hues_go_around_the_circle() {
        assert_eq!(hue(0.0, 1.0), [1.0, 0.0, 0.0]);
        assert_eq!(hue(PI, 1.0), [0.0, 1.0, 1.0]);
        assert_eq!(hue(1.0, 0.0), [1.0; 3]);
        for i in -20..20 {
            let color = hue(i as f64 / 3.0, 1.0);
            assert!(color.iter().all(|c| (0.0..=1.0).contains(c)) && color.contains(&1.0), "{color:?}");
        }
    }
}

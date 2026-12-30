//! Reads the results of experiments, and summarises them.

use crate::theory;
use chronosilt_core::Settings;
use std::{cmp::Ordering, collections::HashMap, fs, io};

/// The averages that a run printed.
pub struct Run {
    pub tag: String,
    values: HashMap<String, f64>,
}

impl Run {
    /// A setting or a measurement, by the name it is printed with.
    pub fn get(&self, name: &str) -> f64 {
        *self.values.get(name).unwrap_or_else(|| panic!("a run of {} has no {name}", self.tag))
    }

    pub fn settings(&self) -> Settings {
        Settings {
            omega: self.get("w"),
            alpha: self.get("a"),
            decay: self.get("lam"),
            noise: self.get("sig"),
            ..Settings::default()
        }
    }
}

/// A line of a time series.
pub struct Sample {
    pub tag: String,
    pub seed: u64,
    pub time: f64,
    pub phi: f64,
    pub direction: f64,
    pub vortices: f64,
}

fn read<T>(path: &str, parse: impl Fn(&str) -> Option<T>) -> io::Result<Vec<T>> {
    let text = fs::read_to_string(path).map_err(|e| invalid(format!("{path}: {e}")))?;
    text.lines().map(|line| parse(line).ok_or_else(|| invalid(format!("{path}: unexpected line: {line}")))).collect()
}

pub fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub fn runs(path: &str) -> io::Result<Vec<Run>> {
    read(path, |line| {
        let (tag, values) = line.split_once(' ')?;
        let value = |item: &str| {
            let (name, value) = item.split_once('=')?;
            Some((name.to_string(), value.parse().ok()?))
        };
        Some(Run { tag: tag.into(), values: values.split(' ').map(value).collect::<Option<_>>()? })
    })
}

pub fn samples(path: &str) -> io::Result<Vec<Sample>> {
    read(path, |line| {
        let [tag, seed, time, phi, direction, vortices] = line.split(' ').collect::<Vec<_>>().try_into().ok()?;
        Some(Sample {
            tag: tag.into(),
            seed: seed.parse().ok()?,
            time: time.parse().ok()?,
            phi: phi.parse().ok()?,
            direction: direction.parse().ok()?,
            vortices: vortices.parse().ok()?,
        })
    })
}

/// Groups items that have the same key, in increasing order.
pub fn group<T, const N: usize>(items: impl IntoIterator<Item = T>, key: impl Fn(&T) -> [f64; N]) -> Vec<([f64; N], Vec<T>)> {
    let mut groups: Vec<([f64; N], Vec<T>)> = Vec::new();
    for item in items {
        let k = key(&item);
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.1.push(item),
            None => groups.push((k, vec![item])),
        }
    }
    groups.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    groups
}

pub fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// Mean and standard error.
pub fn mean_error(values: &[f64]) -> (f64, f64) {
    let (m, n) = (mean(values), values.len() as f64);
    let variance = values.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / (n - 1.0);
    (m, libm::sqrt(variance / n))
}

/// Mean and standard error of a measurement.
pub fn measured(runs: &[&Run], name: &str) -> (f64, f64) {
    mean_error(&runs.iter().map(|r| r.get(name)).collect::<Vec<_>>())
}

/// Prints the mean and standard error of what the sweeps measured, next to the theory.
pub fn summarise() -> io::Result<()> {
    for omega in [0.0, 0.55, 1.5] {
        println!("critical noise w={omega} theory {:.3}", theory::critical_noise(&Settings { omega, ..Settings::default() }));
    }
    let sweep = runs("sweep.txt")?;
    let mut tags: Vec<&str> = sweep.iter().map(|r| r.tag.as_str()).collect();
    tags.sort();
    tags.dedup();
    for tag in tags {
        let runs = sweep.iter().filter(|r| r.tag == tag);
        for (key, runs) in group(runs, |r| ["model", "w", "a", "lam", "sig"].map(|name| r.get(name))) {
            let [model, omega, alpha, decay, noise] = key;
            print!("{tag} model={model} w={omega} a={alpha} lam={decay} sig={noise} n={}", runs.len());
            for name in ["phi", "Q", "local", "fano", "Omega"] {
                let (mean, error) = measured(&runs, name);
                print!(" {name} {mean:.4}({error:.4})");
            }
            // The theory is only about this work, not about the baselines.
            if model == 0.0 {
                print!(" theory {:.4}", theory::rotation(&runs[0].settings()));
            }
            println!();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_averages() {
        let groups = group([3.0, 1.0, 3.5, 1.2], |v: &f64| [v.trunc()]);
        assert_eq!(groups, [([1.0], vec![1.0, 1.2]), ([3.0], vec![3.0, 3.5])]);
        let (mean, error) = mean_error(&[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(mean, 2.5);
        assert!((error - (5.0f64 / 3.0 / 4.0).sqrt()).abs() < 1e-15);
    }
}

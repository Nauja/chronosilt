//! Runs the experiments of the paper, and analyses them. Usage:
//!
//! - `chronosilt-paper key=value ...` runs one experiment and prints its measurements;
//! - `chronosilt-paper summary` summarises the results in the current directory;
//! - `chronosilt-paper figures <paper directory>` turns them into the data and figures of the paper.
//!
//! The model of the paper is `chronosilt_core::Simulation`, the code that the website runs. Only the models
//! it is compared with are written here, in `baselines`.

mod baselines;
mod figures;
mod measure;
mod results;
mod theory;

use baselines::{Physarum, Vicsek};
use chronosilt_core::{Agent, DT, Rng, Settings, Simulation, Viewport};
use std::{f64::consts::PI, fs, io, process::exit};

/// Agents per unit of area.
const DENSITY: usize = 350;
/// Screen pixels per world unit, for `Viewport`.
const UNIT: f64 = 700.0;

struct Options {
    tag: String,
    /// 0: this work, 1: Vicsek type, 2: chiral Vicsek type, 3: Physarum type.
    model: u32,
    seed: u64,
    /// Side of the domain.
    size: usize,
    /// Seconds to simulate.
    duration: f64,
    settings: Settings,
    /// Randomize all headings after this many seconds.
    scramble: Option<f64>,
    /// Print a time series, with a line every this many steps, instead of averages.
    series: usize,
    /// Save the state at a few moments.
    snapshots: bool,
}

impl Options {
    fn parse(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut o = Self {
            tag: "run".into(),
            model: 0,
            seed: 1,
            size: 1,
            duration: 200.0,
            settings: Settings::default(),
            scramble: None,
            series: 0,
            snapshots: false,
        };
        for arg in args {
            let (key, value) = arg.split_once('=').ok_or(format!("expected key=value: {arg}"))?;
            let number = || value.parse::<f64>().map_err(|_| format!("not a number: {arg}"));
            let integer = || value.parse::<usize>().map_err(|_| format!("not an integer: {arg}"));
            match key {
                "tag" => o.tag = value.into(),
                "model" => o.model = integer()? as u32,
                "seed" => o.seed = integer()? as u64,
                "L" => o.size = integer()?.max(1),
                "T" => o.duration = number()?,
                "w" => o.settings.omega = number()?,
                "a" => o.settings.alpha = number()?,
                "lam" => o.settings.decay = number()?,
                "sig" => o.settings.noise = number()?,
                "scr" => o.scramble = Some(number()?),
                "ts" => o.series = integer()?,
                "snap" => o.snapshots = integer()? != 0,
                _ => return Err(format!("unknown option: {key}")),
            }
        }
        if o.model > 3 {
            return Err(format!("unknown model: {}", o.model));
        }
        if o.model == 3 && o.size != 1 {
            return Err("the Physarum type only runs with L=1".into());
        }
        Ok(o)
    }
}

enum Model {
    Silt(Simulation),
    Vicsek(Vicsek),
    Physarum(Physarum),
}

impl Model {
    fn new(o: &Options, rng: &mut Rng) -> Self {
        let size = o.size as f64;
        let mut agents = |count: usize| -> Vec<Agent> {
            let mut random = |scale: f64| rng.random() * scale;
            (0..count).map(|_| Agent::new(random(size), random(size), random(2.0 * PI))).collect()
        };
        let count = DENSITY * o.size * o.size;
        match o.model {
            0 => {
                let mut simulation = Simulation::new(Viewport::new(UNIT * size, UNIT * size), o.seed);
                simulation.settings = o.settings;
                // Set directly: `reset` stops at the most agents that the website allows.
                simulation.agents = agents(count);
                Self::Silt(simulation)
            }
            1 | 2 => {
                let spin = if o.model == 2 { o.settings.omega } else { 0.0 };
                Self::Vicsek(Vicsek::new(agents(count), size, spin, o.settings, o.seed))
            }
            _ => Self::Physarum(Physarum::new(agents(baselines::PHYSARUM_AGENTS), o.seed)),
        }
    }

    fn step(&mut self) {
        match self {
            Self::Silt(m) => _ = m.step(),
            Self::Vicsek(m) => m.step(),
            Self::Physarum(m) => m.step(),
        }
    }

    fn agents(&mut self) -> &mut Vec<Agent> {
        match self {
            Self::Silt(m) => &mut m.agents,
            Self::Vicsek(m) => &mut m.agents,
            Self::Physarum(m) => &mut m.agents,
        }
    }

    fn vortices(&self) -> usize {
        match self {
            Self::Silt(m) => measure::vortices(&m.field, m.viewport().cols, m.viewport().rows),
            _ => 0,
        }
    }

    /// Writes the cells per side, the number of agents, two values per cell, then the position and heading of agents.
    fn save(&mut self, path: &str, size: f64) -> io::Result<()> {
        let (side, field) = match self {
            Self::Silt(m) => (m.viewport().cols, m.field.clone()),
            Self::Vicsek(_) => (90, vec![0.0; 90 * 90 * 2]),
            Self::Physarum(m) => (baselines::PHYSARUM_CELLS, m.trail.iter().flat_map(|&t| [t, 0.0]).collect()),
        };
        let agents = self.agents();
        let mut bytes = Vec::new();
        for n in [side, agents.len()] {
            bytes.extend((n as u32).to_le_bytes());
        }
        let agents = agents.iter().flat_map(|a| [a.x / size, a.y / size, a.psi].map(|v| v as f32));
        bytes.extend(field.into_iter().chain(agents).flat_map(f32::to_le_bytes));
        fs::write(path, bytes)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["summary"] => results::summarise(),
        ["figures", paper] => figures::write(paper.as_ref()),
        _ => {
            let options = Options::parse(args.into_iter()).unwrap_or_else(|error| {
                eprintln!("{error}");
                exit(2)
            });
            run(&options)
        }
    };
    if let Err(error) = result {
        eprintln!("{error}");
        exit(1);
    }
}

fn run(o: &Options) -> io::Result<()> {
    let size = o.size as f64;
    // Models draw their noise from `seed`: start from other numbers.
    let mut rng = Rng::new(o.seed ^ 0x5eed_0000_0000);
    let mut model = Model::new(o, &mut rng);

    let steps = (o.duration / DT).round() as usize;
    let half = steps / 2;
    let scramble = o.scramble.map(|t| (t / DT).round() as usize);
    let (mut phi, mut nematic, mut turned, mut last) = (0.0, 0.0, 0.0, 0.0);
    let (mut local, mut clustering, mut samples) = (0.0, 0.0, 0.0);

    for k in 0..steps {
        if scramble == Some(k) {
            for a in model.agents() {
                a.psi = rng.random() * 2.0 * PI;
            }
        }
        model.step();

        let polar = measure::order(model.agents(), 1.0);
        let direction = polar.direction();
        if k >= half {
            if k > half {
                turned += libm::remainder(direction - last, 2.0 * PI);
            }
            phi += polar.length();
            nematic += measure::order(model.agents(), 2.0).length();
            if k % 25 == 0 {
                let boxes = measure::Boxes::new(model.agents(), size, 10 * o.size);
                local += boxes.local_order();
                clustering += boxes.clustering();
                samples += 1.0;
            }
        }
        last = direction;

        let done = k + 1;
        if o.series > 0 && done % o.series == 0 {
            let (t, phi) = (done as f64 * DT, polar.length());
            println!("{} {} {t:.3} {phi:.4} {direction:.4} {}", o.tag, o.seed, model.vortices());
        }
        if o.snapshots && ([63, 625].contains(&done) || done == steps) {
            model.save(&format!("snap_{}_{done}.bin", o.tag), size)?;
        }
    }

    if o.series == 0 {
        let Settings { omega, alpha, decay, noise, .. } = o.settings;
        let n = (steps - half) as f64;
        println!(
            "{} model={} seed={} L={} w={omega} a={alpha} lam={decay} sig={noise} phi={:.4} Q={:.4} local={:.4} fano={:.3} Omega={:.4} arg={last:.4}",
            o.tag, o.model, o.seed, o.size, phi / n, nematic / n, local / samples, clustering / samples, turned / ((n - 1.0) * DT),
        );
    }
    Ok(())
}

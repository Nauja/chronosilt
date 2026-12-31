//! Start-up and main loop.

use crate::board::cores::{self, Overlay};
use crate::board::{display::Display, gpio, mailbox, micros, random_seed, sound, touch, uart};
use crate::log;
use alloc::vec::Vec;
use chronosilt_core::sound::{MAX_CHIMES, Mixer, Samples, wav};
use chronosilt_core::{Agent, Clock, Collisions, MAX_AGENTS, Preset, Simulation, Tool};
use chronosilt_pi2b::intro::{self, Title, WRITERS};
use chronosilt_pi2b::panel::{Caption, Panel};
use chronosilt_pi2b::render::{Renderer, SCREEN_HEIGHT, SCREEN_WIDTH, WORLD, ZOOM};
use chronosilt_pi2b::touch::{Reading, Tracker};

// The settings at startup. The panel on the screen can change them.

/// Starting layout.
const PRESET: Preset = Preset::SpontaneousWhirlpools;
/// Number of agents: the default of the website, in a world 4 times smaller.
const AGENTS: usize = 350;
/// Radius of the stir brush, in cells of 11 pixels: large enough to be seen around a finger.
const BRUSH: i32 = 6;
/// How fast time goes: 1 is the speed of the website, 0.5 is half of it. The zoom makes everything look
/// `ZOOM` times faster on the screen.
const SPEED: f64 = 0.5;
/// Whether the sound is on.
const SOUND: bool = true;
/// The weakest trail that plays a chime when an agent runs into it, from 0 to 1. The website has 0.25, but here
/// all agents soon go the same way, because the world is smaller, and only cross trails that faded.
const CHIME_STRENGTH: f64 = 0.1;

/// The recordings of the website, at an address that suits 16-bit numbers.
#[repr(align(4))]
struct Aligned<T: ?Sized>(T);
static AMBIENT: &Aligned<[u8]> = &Aligned(*include_bytes!("../../../public/gyre-ambient.wav"));
static CHIME: &Aligned<[u8]> = &Aligned(*include_bytes!("../../../public/gyre-chime.wav"));
static WIND: &Aligned<[u8]> = &Aligned(*include_bytes!("../../../public/gyre-wind.wav"));

#[unsafe(no_mangle)]
extern "C" fn main() -> ! {
    uart::init();
    log!("Chrono Silt");
    mailbox::run_at_full_speed();
    let mut display = Display::new().expect("no 800x480 display");
    assert!(cores::start(), "some cores did not start");
    touch::init();

    let mut simulation = Simulation::new(WORLD, random_seed());
    simulation.settings.brush = BRUSH;
    let website = Collisions::default();
    simulation.settings.collisions = Collisions {
        strength: CHIME_STRENGTH,
        // The same distance on the screen and the same time for the ear as on the website.
        radius: website.radius / ZOOM as f64,
        quiet: website.quiet * SPEED,
        glow: website.glow * SPEED,
        ..website
    };
    let renderer = Renderer::new();
    let mut audio = Audio::new();
    play_intro(&renderer, &mut simulation, &mut display, &mut audio);
    simulation.reset(PRESET, AGENTS);
    run(&renderer, &mut simulation, &mut display, &mut audio)
}

struct Audio {
    mixer: Mixer<'static>,
    output: Option<sound::Output>,
}

impl Audio {
    fn new() -> Self {
        let samples = |file| wav(file).expect("unknown sound format");
        let samples = Samples { ambient: samples(&AMBIENT.0), chime: samples(&CHIME.0), wind: samples(&WIND.0) };
        let mut mixer = Mixer::new(samples);
        mixer.set_playing(SOUND);
        let output = sound::Output::new();
        if output.is_none() {
            log!("no sound");
        }
        Self { mixer, output }
    }

    /// Computes the sound that follows. Has to be called for each frame.
    fn play(&mut self) {
        if let Some(output) = &mut self.output {
            output.fill(|frames| self.mixer.render(frames));
        }
    }
}

fn play_intro(renderer: &Renderer, simulation: &mut Simulation, display: &mut Display, audio: &mut Audio) {
    // The sound takes 50 ms to come out, and the picture about 20.
    const LEAD: f64 = 0.03;
    let mut played = 0.0;
    let mut writers = [Agent::new(0.0, 0.0, 0.0); WRITERS];
    let start = micros();
    loop {
        let t = micros().wrapping_sub(start) as f64 / 1e6;
        if t >= intro::DURATION {
            return;
        }
        for note in intro::notes(played, t + LEAD) {
            for &pitch in note.pitches {
                audio.mixer.note(pitch, note.x(), 1.0);
            }
        }
        played = t + LEAD;
        intro::draw(t, &mut simulation.field, &mut writers);
        let overlay = Overlay { title: Some(Title { time: t }), ..Overlay::default() };
        cores::draw(renderer, (&simulation.field, &writers), overlay, display, || audio.play());
        display.show();
    }
}

/// The web version's animation loop: fixed steps driven by real time, then one drawing.
fn run(renderer: &Renderer, simulation: &mut Simulation, display: &mut Display, audio: &mut Audio) -> ! {
    let mut finger = Tracker::new();
    let mut panel = Panel::new(PRESET, AGENTS);
    panel.sound = SOUND;
    let mut ringing = Vec::with_capacity(MAX_CHIMES);
    let mut field = simulation.field.clone();
    let mut agents = Vec::with_capacity(MAX_AGENTS);
    // Position and time of the last move of the finger.
    let (mut brush_x, mut brush_time) = (0.0, 0);
    let mut reading = Reading::default();
    let mut caption = None;
    let mut position = None;
    let mut clock = Clock::default();
    let mut last = micros();
    let (mut frames, mut busy, mut report) = (0, 0, last);
    let (mut fps, mut work, mut fps_frames, mut fps_start, mut fps_busy) = (0.0, 0.0, 0, last, 0);
    loop {
        let now = micros();
        let elapsed = now.wrapping_sub(last) as f64 / 1e6;
        last = now;

        let down = finger.update(reading);
        if cfg!(feature = "debug") {
            fps_frames += 1;
            let duration = now.wrapping_sub(fps_start);
            if duration >= 500_000 {
                fps = fps_frames as f64 * 1e6 / duration as f64;
                work = fps_busy as f64 / fps_frames as f64 / 1e3;
                (fps_frames, fps_start, fps_busy) = (0, now, 0);
            }
            if frames % 10 == 0 {
                let agents = simulation.agents.len();
                let (x, y) = reading.position.unwrap_or_default();
                let state = if down.is_some() { "DOWN" } else { "" };
                caption = Some(Caption::new(format_args!(
                    "{fps:.0} FPS {work:.1} MS  {agents} AGENTS  PRESSURE {:04}  X {x:04} Y {y:04}  {state}",
                    reading.pressure
                )));
            }
        }
        let touching = panel.update(down, elapsed, simulation);
        let before = core::mem::replace(&mut position, touching);
        if let Some((x, y)) = position {
            let x = x / SCREEN_WIDTH as f64 * WORLD.width;
            let y = y / SCREEN_HEIGHT as f64 * WORLD.height;
            let speed = if before.is_none() {
                simulation.pointer_down(x, y);
                Some(0.0)
            } else if before != position {
                let seconds = now.wrapping_sub(brush_time) as f64 / 1e6;
                Some(simulation.pointer_move(x, y) / seconds.max(0.008))
            } else {
                None
            };
            if let Some(speed) = speed {
                (brush_x, brush_time) = (x / WORLD.width, now);
                if simulation.settings.tool == Tool::Stir {
                    audio.mixer.brush(speed, brush_x);
                }
            }
        } else if before.is_some() {
            simulation.pointer_up();
            audio.mixer.brush(0.0, brush_x);
        }
        audio.mixer.set_playing(panel.sound && !panel.paused);

        let steps = if panel.paused {
            clock.reset();
            0
        } else {
            clock.advance(elapsed * SPEED)
        };
        let view = panel.view(&simulation.settings);
        let overlay = Overlay { panel: view.as_ref(), caption: caption.as_ref(), title: None };
        // The other cores draw a copy, so that this one can already compute the next frame.
        field.copy_from_slice(&simulation.field);
        agents.clone_from(&simulation.agents);
        reading = cores::draw(renderer, (&field, &agents), overlay, display, || {
            for _ in 0..steps {
                // Agents glow when their collision plays a chime.
                ringing.clear();
                for hit in simulation.step() {
                    if audio.mixer.chime(hit.x / WORLD.width, hit.y / WORLD.height, hit.strength) {
                        ringing.push(hit.agent);
                    }
                }
                for &agent in &ringing {
                    simulation.agents[agent].glow = 1.0;
                }
            }
            if frames % 6 == 0 {
                audio.mixer.update(&simulation.measure());
            }
            audio.play();
            touch::read()
        });
        let duration = micros().wrapping_sub(now);
        busy += duration;
        fps_busy += duration;
        display.show();

        frames += 1;
        if frames == 300 {
            let seconds = micros().wrapping_sub(report) as f64 / 1e6;
            log!("{:.1} fps, {:.1} ms of work per frame", 300.0 / seconds, busy as f64 / 300e3);
            (frames, busy, report) = (0, 0, micros());
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn exception(kind: usize, address: usize) -> ! {
    log!("{} near {address:#x}", ["undefined instruction", "prefetch abort", "data abort"][kind]);
    gpio::blink_forever()
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    log!("{info}");
    gpio::blink_forever()
}

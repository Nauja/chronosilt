//! Start-up and main loop.

use crate::board::cores::{self, Overlay};
use crate::board::{display::Display, gpio, mailbox, micros, random_seed, touch, uart};
use crate::log;
use chronosilt_core::{Agent, Clock, Preset, Simulation};
use chronosilt_pi2b::intro::{self, WRITERS};
use chronosilt_pi2b::panel::{Caption, Panel};
use chronosilt_pi2b::render::{Renderer, SCREEN_HEIGHT, SCREEN_WIDTH, WORLD};
use chronosilt_pi2b::touch::{Reading, Tracker};

// The settings at startup. The panel on the screen can change them.

/// Starting layout.
const PRESET: Preset = Preset::SpontaneousWhirlpools;
/// Number of agents. The website has 350 by default, but in a world 4 times larger.
const AGENTS: usize = 100;
/// Radius of the stir brush, in cells of 11 pixels: large enough to be seen around a finger.
const BRUSH: i32 = 6;
/// How fast time goes: 1 is the speed of the website, 0.5 is half of it. The zoom makes everything look
/// `ZOOM` times faster on the screen.
const SPEED: f64 = 0.5;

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
    let renderer = Renderer::new();
    play_intro(&renderer, &mut simulation, &mut display);
    simulation.reset(PRESET, AGENTS);
    run(&renderer, &mut simulation, &mut display)
}

fn play_intro(renderer: &Renderer, simulation: &mut Simulation, display: &mut Display) {
    let mut writers = [Agent::new(0.0, 0.0, 0.0); WRITERS];
    let start = micros();
    loop {
        let t = micros().wrapping_sub(start) as f64 / 1e6;
        if t >= intro::DURATION {
            return;
        }
        intro::draw(t, &mut simulation.field, &mut writers);
        cores::draw(renderer, (&simulation.field, &writers), Overlay::default(), display, || ());
        display.show();
    }
}

/// The web version's animation loop: fixed steps driven by real time, then one drawing.
fn run(renderer: &Renderer, simulation: &mut Simulation, display: &mut Display) -> ! {
    let mut finger = Tracker::new();
    let mut panel = Panel::new(PRESET, AGENTS);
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
            if before.is_none() {
                simulation.pointer_down(x, y);
            } else if before != position {
                simulation.pointer_move(x, y);
            }
        } else {
            simulation.pointer_up();
        }

        if panel.paused {
            clock.reset();
        } else {
            for _ in 0..clock.advance(elapsed * SPEED) {
                simulation.step();
            }
        }
        let view = panel.view(&simulation.settings);
        let overlay = Overlay { panel: view.as_ref(), caption: caption.as_ref() };
        let scene = (&simulation.field[..], &simulation.agents[..]);
        // Reading the screen is slow, but keeps only this core waiting.
        reading = cores::draw(renderer, scene, overlay, display, touch::read);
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

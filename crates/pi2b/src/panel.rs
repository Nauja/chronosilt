//! The settings panel: swipe from the right edge of the screen to open it, as on a phone. It hides by
//! itself when it is not used, or when it is swiped back.

use crate::font;
use crate::render::{SCREEN_HEIGHT, SCREEN_WIDTH, TILE_HEIGHT, TILE_WIDTH, Tile, tile_position};
use chronosilt_core::math::sqrtf;
use chronosilt_core::{Preset, Settings, Simulation, Tool};
use core::fmt::{self, Write};

/// Seconds without a touch on the panel before it hides.
const HIDE_AFTER: f64 = 6.0;
/// A touch that starts this close to the right edge, in pixels, pulls the panel instead of stirring.
const EDGE: f64 = 22.0;
/// How much of the panel has to be pulled in or pushed out, from 0 to 1, for it to go on by itself.
const PULL: f64 = 0.2;
/// A finger that leaves faster than this, in pixels per second, opens or closes the panel by its direction.
const FLICK: f64 = 150.0;
/// A finger that stays still for this long, in seconds, is not flicking anymore. The touch filter reports a
/// finger for a few frames after it left.
const STILL: f64 = 0.12;
/// Moving a pressed button this far to the right, in pixels, swipes the panel instead.
const SWIPE: f64 = 24.0;

const SCREEN: f64 = SCREEN_WIDTH as f64;
const WIDTH: f64 = 320.0;

// Layout, in pixels from the top left corner of the panel. The strip on the left holds the grip.
const LEFT: i32 = 24;
const INNER: i32 = 280;
const GAP: i32 = 8;
const BUTTONS_TOP: i32 = 12;
const BUTTON_HEIGHT: i32 = 42;
const SLIDERS_TOP: i32 = 212;
const SLIDER_HEIGHT: i32 = 52;
const TRACK_LEFT: i32 = LEFT + KNOB;
const TRACK: i32 = INNER - 2 * KNOB;
const KNOB: i32 = 10;

const BACKGROUND: Color = Color(11, 15, 25);
const LINE: Color = Color(41, 51, 69);
const BUTTON: Color = Color(24, 33, 48);
const PRESSED: Color = Color(52, 66, 92);
const GOLD: Color = Color(224, 168, 46);
const TEXT: Color = Color(232, 237, 246);
const MUTED: Color = Color(141, 154, 177);

#[derive(Clone, Copy, PartialEq)]
enum Button {
    Preset(Preset),
    Tool(Tool),
    Sound,
    Pause,
    Reset,
    Clear,
}

const ROWS: [&[(Button, &str)]; 4] = [
    &[(Button::Preset(Preset::SpontaneousWhirlpools), "Whirlpools"), (Button::Preset(Preset::BraidedHighway), "Highway")],
    &[(Button::Preset(Preset::TwinVortices), "Vortices"), (Button::Preset(Preset::RadialBurst), "Burst")],
    &[(Button::Tool(Tool::Stir), "Stir"), (Button::Tool(Tool::Spawn), "Spawn"), (Button::Sound, "Sound")],
    &[(Button::Pause, "Pause"), (Button::Reset, "Reset"), (Button::Clear, "Clear")],
];

/// A slider, with the same range as on the website, except for the number of agents.
struct Slider {
    label: &'static str,
    min: f64,
    max: f64,
    step: f64,
}

const SLIDERS: [Slider; 5] = [
    Slider { label: "Brush size", min: 2.0, max: 12.0, step: 1.0 },
    Slider { label: "Trail rotation", min: -1.5, max: 1.5, step: 0.05 },
    Slider { label: "Steering strength", min: 0.5, max: 10.0, step: 0.25 },
    Slider { label: "Memory decay", min: 0.95, max: 0.998, step: 0.001 },
    Slider { label: "Agent count", min: 25.0, max: 800.0, step: 25.0 },
];

/// What the finger is doing.
#[derive(Clone, Copy, PartialEq)]
enum Touch {
    None,
    Sand,
    /// Moving the panel, held at this distance from its left side.
    Swipe(f64),
    /// Pressing a button, from this position.
    Button(Button, f64),
    Slider(usize),
}

pub struct Panel {
    /// Whether the simulation is paused.
    pub paused: bool,
    /// Whether the sound is on.
    pub sound: bool,
    preset: Preset,
    /// The number of agents.
    agents: usize,
    open: bool,
    /// How much of the panel is on screen, from 0 to 1.
    shown: f64,
    /// Seconds since the panel was last touched.
    idle: f64,
    touch: Touch,
    finger: (f64, f64),
    /// Horizontal speed of the finger when it last moved, in pixels per second.
    speed: f64,
    /// Seconds since then.
    still: f64,
}

impl Panel {
    /// A closed panel, for a simulation that started from this preset with this many agents.
    pub const fn new(preset: Preset, agents: usize) -> Self {
        Self {
            paused: false,
            sound: true,
            preset,
            agents,
            open: false,
            shown: 0.0,
            idle: 0.0,
            touch: Touch::None,
            finger: (0.0, 0.0),
            speed: 0.0,
            still: 0.0,
        }
    }

    /// Takes the position of the finger in pixels, and the seconds elapsed since the last frame.
    /// Applies changes to the simulation, and returns the finger if it is touching the sand.
    pub fn update(
        &mut self,
        finger: Option<(f64, f64)>,
        elapsed: f64,
        simulation: &mut Simulation,
    ) -> Option<(f64, f64)> {
        if let Some((x, y)) = finger {
            if self.touch == Touch::None {
                self.touch = self.touched(x, y);
                self.speed = 0.0;
                self.still = 0.0;
            } else if (x, y) == self.finger {
                self.still += elapsed;
            } else {
                self.speed += ((x - self.finger.0) / (self.still + elapsed).max(0.001) - self.speed) * 0.5;
                self.still = 0.0;
            }
            self.finger = (x, y);
            match self.touch {
                Touch::Button(_, from) if x - from > SWIPE => self.touch = Touch::Swipe(x - self.left()),
                Touch::Swipe(held) => self.shown = ((SCREEN - (x - held)) / WIDTH).clamp(0.0, 1.0),
                Touch::Slider(index) => self.slide(index, x - self.left(), simulation),
                _ => {}
            }
        } else {
            match core::mem::replace(&mut self.touch, Touch::None) {
                Touch::Swipe(_) if self.speed.abs() > FLICK && self.still < STILL => self.open = self.speed < 0.0,
                Touch::Swipe(_) => self.open = self.shown > if self.open { 1.0 - PULL } else { PULL },
                Touch::Button(button, _) if self.button_at(self.finger) == Some(button) => {
                    self.press(button, simulation);
                }
                _ => {}
            }
        }

        if matches!(self.touch, Touch::None | Touch::Sand) {
            self.idle += elapsed;
            if self.idle > HIDE_AFTER {
                self.open = false;
            }
        } else {
            self.idle = 0.0;
        }
        if !matches!(self.touch, Touch::Swipe(_)) {
            let target = self.open as u8 as f64;
            self.shown += (target - self.shown) * (1.0 - libm::exp(-elapsed * 14.0));
            if (target - self.shown).abs() < 0.002 {
                self.shown = target;
            }
        }
        finger.filter(|_| self.touch == Touch::Sand)
    }

    /// Where the left side of the panel is on screen.
    fn left(&self) -> f64 {
        SCREEN - self.shown * WIDTH
    }

    /// What a finger that lands here does.
    fn touched(&self, x: f64, y: f64) -> Touch {
        let left = self.left();
        if self.shown > 0.0 && x >= left {
            let slider = (y as i32 - SLIDERS_TOP).div_euclid(SLIDER_HEIGHT);
            if x - left >= LEFT as f64 && (0..SLIDERS.len() as i32).contains(&slider) {
                Touch::Slider(slider as usize)
            } else if let Some(button) = self.button_at((x, y)) {
                Touch::Button(button, x)
            } else {
                Touch::Swipe(x - left)
            }
        } else if x >= SCREEN - EDGE {
            Touch::Swipe(x - left)
        } else {
            Touch::Sand
        }
    }

    fn button_at(&self, (x, y): (f64, f64)) -> Option<Button> {
        let (x, y) = ((x - self.left()) as i32, y as i32);
        buttons().find(|(_, _, area)| area.contains(x, y)).map(|(button, ..)| button)
    }

    fn press(&mut self, button: Button, simulation: &mut Simulation) {
        match button {
            Button::Preset(preset) => {
                self.preset = preset;
                simulation.reset(preset, self.agents);
            }
            Button::Tool(tool) => simulation.settings.tool = tool,
            Button::Sound => self.sound = !self.sound,
            Button::Pause => self.paused = !self.paused,
            Button::Reset => simulation.reset(self.preset, self.agents),
            Button::Clear => simulation.clear_sand(),
        }
    }

    /// Moves a slider to a position inside the panel.
    fn slide(&mut self, index: usize, x: f64, simulation: &mut Simulation) {
        let Slider { min, max, step, .. } = SLIDERS[index];
        let part = ((x - TRACK_LEFT as f64) / TRACK as f64).clamp(0.0, 1.0);
        let steps = (part * (max - min) / step + 0.5) as u32;
        let value = f64::min(max, min + steps as f64 * step);
        let settings = &mut simulation.settings;
        match index {
            0 => settings.brush = value as i32,
            1 => settings.omega = value,
            2 => settings.alpha = value,
            3 => settings.decay = value,
            _ if self.agents != value as usize => {
                self.agents = value as usize;
                simulation.set_agent_count(self.agents);
            }
            _ => {}
        }
    }

    /// What to draw, or `None` when the panel is hidden.
    pub fn view(&self, settings: &Settings) -> Option<View> {
        let left = libm::round(self.left()) as i32;
        if left >= SCREEN_WIDTH as i32 {
            return None;
        }
        let Settings { omega, alpha, decay, tool, brush, .. } = *settings;
        let mut labels = [Label::default(); SLIDERS.len()];
        // A label is long enough for all values in range; a longer one would only be cut.
        let _ = write!(labels[0], "{brush}");
        let _ = write!(labels[1], "{omega:+.2}");
        let _ = write!(labels[2], "{alpha:.2}");
        let _ = write!(labels[3], "{decay:.3}");
        let _ = write!(labels[4], "{}", self.agents);
        let values = [brush as f64, omega, alpha, decay, self.agents as f64];
        let mut knobs = [0; SLIDERS.len()];
        for ((knob, value), slider) in knobs.iter_mut().zip(values).zip(&SLIDERS) {
            let part = ((value - slider.min) / (slider.max - slider.min)).clamp(0.0, 1.0);
            *knob = TRACK_LEFT + (part * TRACK as f64 + 0.5) as i32;
        }
        Some(View {
            left,
            labels,
            knobs,
            preset: self.preset,
            tool,
            paused: self.paused,
            sound: self.sound,
            pressed: match self.touch {
                Touch::Button(button, _) if self.button_at(self.finger) == Some(button) => Some(button),
                _ => None,
            },
        })
    }
}

/// All buttons, with their text and their place in the panel.
fn buttons() -> impl Iterator<Item = (Button, &'static str, Area)> {
    ROWS.iter().enumerate().flat_map(|(row, buttons)| {
        let count = buttons.len() as i32;
        let width = (INNER - GAP * (count - 1)) / count;
        buttons.iter().enumerate().map(move |(col, &(button, text))| {
            let x = LEFT + col as i32 * (width + GAP);
            let y = BUTTONS_TOP + row as i32 * (BUTTON_HEIGHT + GAP);
            (button, text, Area { x, y, width, height: BUTTON_HEIGHT })
        })
    })
}

/// The panel as it is during one frame: all that the cores need to draw it.
pub struct View {
    left: i32,
    labels: [Label; SLIDERS.len()],
    knobs: [i32; SLIDERS.len()],
    preset: Preset,
    tool: Tool,
    paused: bool,
    sound: bool,
    pressed: Option<Button>,
}

impl View {
    /// Whether the panel hides all of a tile, so that nothing has to be drawn behind it.
    pub fn hides(&self, index: usize) -> bool {
        tile_position(index).0 as i32 >= self.left
    }

    /// Draws the part of the panel that is in one tile, over the simulation.
    pub fn draw_tile(&self, index: usize, out: &mut Tile) {
        if tile_position(index).0 as i32 + TILE_WIDTH as i32 <= self.left {
            return;
        }
        let mut canvas = Canvas::new(index, self.left, out);
        let height = SCREEN_HEIGHT as i32;
        canvas.fill(Area { x: 0, y: 0, width: WIDTH as i32, height }, 0, BACKGROUND);
        canvas.fill(Area { x: 0, y: 0, width: 1, height }, 0, LINE);
        canvas.fill(Area { x: 10, y: height / 2 - 28, width: 4, height: 56 }, 2, LINE);

        for (button, text, area) in buttons() {
            let selected = match button {
                Button::Preset(preset) => preset == self.preset,
                Button::Tool(tool) => tool == self.tool,
                Button::Sound => self.sound,
                Button::Pause => self.paused,
                Button::Reset | Button::Clear => false,
            };
            let text = if button == Button::Pause && self.paused { "Play" } else { text };
            let (color, text_color) = if self.pressed == Some(button) {
                (PRESSED, TEXT)
            } else if selected {
                (GOLD, BACKGROUND)
            } else {
                (BUTTON, TEXT)
            };
            canvas.fill(area, 6, color);
            let x = area.x + (area.width - text_width(text)) / 2;
            canvas.text(x, area.y + (area.height - TEXT_HEIGHT) / 2, text, text_color);
        }

        for (i, slider) in SLIDERS.iter().enumerate() {
            let y = SLIDERS_TOP + i as i32 * SLIDER_HEIGHT;
            canvas.text(LEFT, y + 4, slider.label, MUTED);
            let value = self.labels[i].as_str();
            canvas.text(LEFT + INNER - text_width(value), y + 4, value, GOLD);
            let (track, knob) = (y + 34, self.knobs[i]);
            canvas.fill(Area { x: TRACK_LEFT, y: track - 2, width: TRACK, height: 4 }, 2, LINE);
            canvas.fill(Area { x: TRACK_LEFT, y: track - 2, width: knob - TRACK_LEFT, height: 4 }, 2, GOLD);
            let knob = Area { x: knob - KNOB, y: track - KNOB, width: KNOB * 2, height: KNOB * 2 };
            canvas.fill(knob, KNOB, GOLD);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Color(pub u8, pub u8, pub u8);

impl Color {
    fn pack(self) -> u32 {
        self.0 as u32 | (self.1 as u32) << 8 | (self.2 as u32) << 16
    }
}

#[derive(Clone, Copy)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Area {
    fn contains(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// Pixels per dot of the font.
const DOT: i32 = 2;
const TEXT_HEIGHT: i32 = font::HEIGHT * DOT;

fn text_width(text: &str) -> i32 {
    (text.len() as i32 * font::ADVANCE - 1) * DOT
}

/// Draws in a tile, from coordinates that start at the top of the screen and at some column of it.
struct Canvas<'a> {
    /// What to add to coordinates to get a position in the tile.
    x: i32,
    y: i32,
    out: &'a mut Tile,
}

impl<'a> Canvas<'a> {
    fn new(index: usize, left: i32, out: &'a mut Tile) -> Self {
        let (tile_x, tile_y) = tile_position(index);
        Self { x: left - tile_x as i32, y: -(tile_y as i32), out }
    }

    /// Fills an area with rounded corners.
    fn fill(&mut self, area: Area, radius: i32, color: Color) {
        let (left, top) = (area.x + self.x, area.y + self.y);
        let right = left + area.width;
        if right <= 0 || left >= TILE_WIDTH as i32 {
            return;
        }
        // How far a pixel is inside the square around a corner. Negative along the straight sides.
        let corner = |i: i32, size: i32| (radius - i).max(i + 1 + radius - size).max(0) as f32 - 0.5;
        for y in top.max(0)..(top + area.height).min(TILE_HEIGHT as i32) {
            let line = &mut self.out[y as usize * TILE_WIDTH..][..TILE_WIDTH];
            let dy = corner(y - top, area.height);
            // Corners pixel by pixel, and the rest all at once.
            let rounded = if dy > 0.0 { radius } else { 0 };
            let ends = (left..left + rounded).chain(right - rounded..right);
            for x in ends.filter(|x| (0..TILE_WIDTH as i32).contains(x)) {
                let dx = corner(x - left, area.width);
                let coverage = (radius as f32 + 0.5 - sqrtf(dx * dx + dy * dy)).clamp(0.0, 1.0);
                blend(&mut line[x as usize], color, coverage);
            }
            let clip = |x: i32| x.clamp(0, TILE_WIDTH as i32) as usize;
            let (from, to) = (clip(left + rounded), clip(right - rounded));
            if from < to {
                line[from..to].fill(color.pack());
            }
        }
    }

    fn text(&mut self, x: i32, y: i32, text: &str, color: Color) {
        if y + self.y + TEXT_HEIGHT <= 0 || y + self.y >= TILE_HEIGHT as i32 {
            return;
        }
        for (i, c) in text.bytes().enumerate() {
            let left = x + self.x + i as i32 * font::ADVANCE * DOT;
            if left + font::ADVANCE * DOT <= 0 || left >= TILE_WIDTH as i32 {
                continue;
            }
            for (col, dots) in font::columns(c).into_iter().enumerate() {
                let x = x + (i as i32 * font::ADVANCE + col as i32) * DOT;
                for row in (0..font::HEIGHT).filter(|row| dots >> row & 1 != 0) {
                    self.fill(Area { x, y: y + row * DOT, width: DOT, height: DOT }, 0, color);
                }
            }
        }
    }
}

/// Mixes a color into a pixel.
pub(crate) fn blend(pixel: &mut u32, color: Color, opacity: f32) {
    let alpha = (opacity * 256.0) as u32;
    // Red and blue are far enough apart to be computed together.
    let mix = |mask: u32| ((*pixel & mask) * (256 - alpha) + (color.pack() & mask) * alpha) >> 8 & mask;
    *pixel = mix(0xff_00ff) | mix(0x00_ff00);
}

/// A line of text at the bottom of the screen, for the `debug` feature.
#[derive(Default)]
pub struct Caption(Text<64>);

impl Caption {
    pub fn new(text: fmt::Arguments) -> Self {
        let mut caption = Self::default();
        // A text that is too long is only cut.
        let _ = caption.0.write_fmt(text);
        caption
    }

    pub fn draw_tile(&self, index: usize, out: &mut Tile) {
        let mut canvas = Canvas::new(index, 0, out);
        canvas.text(8, SCREEN_HEIGHT as i32 - TEXT_HEIGHT - 8, self.0.as_str(), TEXT);
    }
}

/// The value next to a slider.
type Label = Text<8>;

#[derive(Clone, Copy)]
struct Text<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Default for Text<N> {
    fn default() -> Self {
        Self { bytes: [0; N], len: 0 }
    }
}

impl<const N: usize> Text<N> {
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or_default()
    }
}

impl<const N: usize> Write for Text<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.len + s.len();
        self.bytes.get_mut(self.len..end).ok_or(fmt::Error)?.copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::WORLD;

    const FRAME: f64 = 1.0 / 60.0;

    struct Screen {
        panel: Panel,
        simulation: Simulation,
    }

    impl Screen {
        fn new() -> Self {
            let mut simulation = Simulation::new(WORLD, 1);
            simulation.reset(Preset::default(), 350);
            Self { panel: Panel::new(Preset::default(), 350), simulation }
        }

        /// Drags a finger over some frames, then lifts it. Returns whether it touched the sand.
        fn drag(&mut self, from: (f64, f64), to: (f64, f64), frames: usize) -> bool {
            let mut sand = false;
            for i in 0..=frames {
                let part = i as f64 / frames as f64;
                let at = (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
                sand |= self.panel.update(Some(at), FRAME, &mut self.simulation).is_some();
            }
            self.panel.update(None, FRAME, &mut self.simulation);
            sand
        }

        fn tap(&mut self, x: f64, y: f64) {
            self.drag((x, y), (x, y), 3);
        }

        fn wait(&mut self, seconds: f64) {
            for _ in 0..(seconds / FRAME) as usize {
                self.panel.update(None, FRAME, &mut self.simulation);
            }
        }

        fn open(&mut self) {
            assert!(!self.drag((790.0, 240.0), (600.0, 240.0), 10));
            self.wait(1.0);
            assert_eq!(self.panel.shown, 1.0);
        }
    }

    #[test]
    fn opens_with_a_swipe_and_hides_when_unused() {
        let mut s = Screen::new();
        assert!(s.panel.view(&s.simulation.settings).is_none());
        s.open();
        s.wait(4.0);
        assert_eq!(s.panel.shown, 1.0);
        s.tap(500.0, 233.0 + 7.0); // The grip: only keeps it open.
        s.wait(5.0);
        assert_eq!(s.panel.shown, 1.0);
        s.wait(2.0);
        assert_eq!(s.panel.shown, 0.0);
    }

    #[test]
    fn closes_with_a_swipe_from_the_grip_or_a_button() {
        for (x, y) in [(490.0, 240.0), (560.0, 30.0)] {
            let mut s = Screen::new();
            s.open();
            s.drag((x, y), (x + 200.0, y), 10);
            s.wait(1.0);
            assert_eq!(s.panel.shown, 0.0);
            assert_eq!(s.simulation.agents.len(), 350);
        }
    }

    #[test]
    fn a_flick_opens_it_but_a_short_pull_does_not() {
        for (held, shown) in [(3, 1.0), (30, 0.0)] {
            let mut s = Screen::new();
            for i in 0..5 {
                s.panel.update(Some((790.0 - 10.0 * i as f64, 240.0)), FRAME, &mut s.simulation);
            }
            for _ in 0..held {
                s.panel.update(Some((750.0, 240.0)), FRAME, &mut s.simulation);
            }
            s.wait(1.0);
            assert_eq!(s.panel.shown, shown);
        }
    }

    #[test]
    fn only_the_edge_pulls_it() {
        for (from, shown) in [(780.0, 1.0), (770.0, 0.0)] {
            let mut s = Screen::new();
            assert_eq!(s.drag((from, 240.0), (from - 100.0, 240.0), 20), shown == 0.0);
            s.wait(1.0);
            assert_eq!(s.panel.shown, shown);
        }
    }

    #[test]
    fn small_or_unrelated_touches_do_not_open_it() {
        let mut s = Screen::new();
        s.tap(790.0, 240.0);
        s.wait(1.0);
        assert_eq!(s.panel.shown, 0.0);
        assert!(s.drag((400.0, 240.0), (100.0, 240.0), 10));
        assert!(s.drag((400.0, 240.0), (799.0, 240.0), 10));
        s.wait(1.0);
        assert_eq!(s.panel.shown, 0.0);
    }

    #[test]
    fn the_sand_can_be_stirred_beside_the_open_panel() {
        let mut s = Screen::new();
        s.open();
        assert!(s.drag((100.0, 100.0), (300.0, 100.0), 10));
        assert!(!s.drag((600.0, 30.0), (600.0, 35.0), 5));
    }

    #[test]
    fn sliders_reach_both_ends() {
        let mut s = Screen::new();
        s.open();
        let row = |i: i32| (SLIDERS_TOP + i * SLIDER_HEIGHT + SLIDER_HEIGHT / 2) as f64;
        for i in 0..5 {
            s.drag((650.0, row(i)), (799.0, row(i)), 5);
        }
        let Settings { omega, alpha, decay, brush, .. } = s.simulation.settings;
        assert_eq!((brush, omega, alpha, decay), (12, 1.5, 10.0, 0.998));
        assert_eq!(s.simulation.agents.len(), 800);
        for i in 0..5 {
            s.drag((650.0, row(i)), (506.0, row(i)), 5);
        }
        let Settings { omega, alpha, decay, brush, .. } = s.simulation.settings;
        assert_eq!((brush, omega, alpha, decay), (2, -1.5, 0.5, 0.95));
        assert_eq!(s.simulation.agents.len(), 25);
    }

    #[test]
    fn buttons_act_when_released() {
        let mut s = Screen::new();
        s.open();
        let center = |wanted: Button| {
            let (_, _, a) = buttons().find(|(button, ..)| *button == wanted).unwrap();
            ((480 + a.x + a.width / 2) as f64, (a.y + a.height / 2) as f64)
        };
        let (x, y) = center(Button::Tool(Tool::Spawn));
        s.tap(x, y);
        assert_eq!(s.simulation.settings.tool, Tool::Spawn);
        let (x, y) = center(Button::Pause);
        s.tap(x, y);
        assert!(s.panel.paused);
        // Sliding off a button cancels it.
        s.drag((x, y), (x, y + 100.0), 5);
        assert!(s.panel.paused);
        let (x, y) = center(Button::Preset(Preset::RadialBurst));
        s.tap(x, y);
        assert!(s.simulation.agents.iter().all(|a| (a.x - WORLD.width / 2.0).abs() < 0.1));
        s.simulation.field.fill(0.5);
        let (x, y) = center(Button::Clear);
        s.tap(x, y);
        assert!(s.simulation.field.iter().all(|&v| v == 0.0));
    }
}

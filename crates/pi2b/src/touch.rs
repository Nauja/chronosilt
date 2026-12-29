//! Turns raw XPT2046 readings into a steady finger position.

use crate::render::{SCREEN_HEIGHT, SCREEN_WIDTH};

/// Raw readings at the edges of the screen, measured in the corners of a real one. Panels vary a
/// little: adjust these if the sand is stirred beside your finger.
const X_RANGE: (f64, f64) = (175.0, 3950.0);
const Y_RANGE: (f64, f64) = (310.0, 3850.0);

/// Pressure needed to start a touch, from 0 to about 4000.
///
/// On a real screen, it varies from 0 to 60 when nothing touches it, and the lightest contact gives 1600:
/// there is nothing in between, so going lower does not make it more sensitive.
const PRESS: u16 = 400;
/// Pressure needed to continue one: less, so that a light finger does not lose contact while it moves.
/// It has to stay well above the pressure without contact, or else the finger never seems to leave.
pub const HOLD: u16 = 200;

/// Readings outside of this cannot come from a finger: the controller answers 0 or 4095 when nothing touches it.
const VALID: core::ops::Range<u16> = 80..4040;
/// Readings in a row that have to agree, and by how much, for a position to be steady.
const STEADY: usize = 4;
const STEADY_SPREAD: u16 = 24;
/// Most readings of one axis. A light touch barely connects the two layers of the screen, so its position
/// takes time to appear.
const MAX_READINGS: usize = 32;
/// A position that is still not steady by then is used anyway, unless its last readings differ by more than this.
const MAX_SPREAD: u16 = 600;
/// Frames without contact before the finger counts as lifted: a light touch comes and goes.
const LIFTED: u8 = 4;
/// A touch starts where its first reading was, so that a quick swipe from an edge counts as such, unless the
/// second one is farther than this, in pixels, from it.
const LANDING: f64 = 80.0;
/// Movements shorter than this, in pixels, are noise.
const DEAD_ZONE: f64 = 2.0;

/// What the controller measures in one frame.
#[derive(Clone, Copy, Default)]
pub struct Reading {
    pub pressure: u16,
    /// Before calibration. `None` when the screen is not touched, or when the position is not clear.
    pub position: Option<(u16, u16)>,
}

/// The pressure, from the voltages across the two layers of the screen: they get closer as it is pressed.
pub fn pressure(z1: u16, z2: u16) -> u16 {
    (z1 + 4095).saturating_sub(z2)
}

/// Reads one axis until it is steady.
pub fn settle(mut read: impl FnMut() -> Option<u16>) -> Option<u16> {
    let mut last = [0; STEADY];
    let mut spread = u16::MAX;
    for count in 1..=MAX_READINGS {
        last.rotate_left(1);
        last[STEADY - 1] = read()?;
        if count >= STEADY {
            spread = last.iter().max()? - last.iter().min()?;
            if spread <= STEADY_SPREAD {
                break;
            }
        }
    }
    let average = last.iter().sum::<u16>() / STEADY as u16;
    (spread <= MAX_SPREAD && VALID.contains(&average)).then_some(average)
}

/// Follows the finger from frame to frame.
#[derive(Default)]
pub struct Tracker {
    position: Option<(f64, f64)>,
    /// The first reading of a touch, until a second one confirms it.
    landing: Option<(f64, f64)>,
    /// Frames in a row without contact, while the finger is down.
    changing: u8,
}

impl Tracker {
    pub const fn new() -> Self {
        Self { position: None, landing: None, changing: 0 }
    }

    /// Takes this frame's reading and returns the finger position in pixels.
    pub fn update(&mut self, reading: Reading) -> Option<(f64, f64)> {
        let Some(last) = self.position else {
            // A single reading can be a glitch: wait for a second one.
            let position = reading.position.filter(|_| reading.pressure >= PRESS).map(to_screen);
            if let (Some(first), Some(second)) = (self.landing.take(), position) {
                let close = (first.0 - second.0).abs() < LANDING && (first.1 - second.1).abs() < LANDING;
                self.position = Some(if close { first } else { second });
            } else {
                self.landing = position;
            }
            return self.position;
        };
        let Some(position) = reading.position.filter(|_| reading.pressure >= HOLD) else {
            self.changing += 1;
            if self.changing == LIFTED {
                self.changing = 0;
                self.position = None;
            }
            return self.position;
        };
        self.changing = 0;
        let (x, y) = to_screen(position);
        if (x - last.0).abs() >= DEAD_ZONE || (y - last.1).abs() >= DEAD_ZONE {
            self.position = Some((x, y));
        }
        self.position
    }
}

fn to_screen((x, y): (u16, u16)) -> (f64, f64) {
    (to_pixels(x, X_RANGE, SCREEN_WIDTH), to_pixels(y, Y_RANGE, SCREEN_HEIGHT))
}

fn to_pixels(raw: u16, (min, max): (f64, f64), size: usize) -> f64 {
    ((raw as f64 - min) / (max - min) * size as f64).clamp(0.0, size as f64 - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle_all(samples: impl IntoIterator<Item = u16>) -> Option<u16> {
        let mut samples = samples.into_iter();
        settle(|| samples.next())
    }

    #[test]
    fn settle_waits_for_a_slow_position() {
        // A firm touch is steady at once.
        assert_eq!(settle_all([2000, 2004, 1998, 2002]), Some(2001));
        // A light one gets there slowly.
        let slow = (1..).map(|i| 2000 - (1500.0 * libm::exp(-i as f64 / 5.0)) as u16);
        assert!((1950..=2000).contains(&settle_all(slow).unwrap()));
        // Noise is averaged, unless there is only noise.
        assert_eq!(settle_all([1900, 2100].into_iter().cycle()), Some(2000));
        assert_eq!(settle_all([300, 3500].into_iter().cycle()), None);
        // Nothing touches the screen, or the controller does not answer.
        assert_eq!(settle_all([0; 4]), None);
        assert_eq!(settle_all([4095; 4]), None);
        assert_eq!(settle_all([]), None);
    }

    const FIRM: u16 = 1000;
    const NOTHING: Reading = Reading { pressure: 0, position: None };

    fn at(x: u16, y: u16, pressure: u16) -> Reading {
        Reading { pressure, position: Some((x, y)) }
    }

    #[test]
    fn tracker_maps_corners_and_debounces() {
        let mut t = Tracker::new();
        assert_eq!(t.update(at(170, 300, FIRM)), None);
        assert_eq!(t.update(at(170, 300, FIRM)), Some((0.0, 0.0)));
        assert_eq!(t.update(at(180, 315, FIRM)), Some((0.0, 0.0)));
        for _ in 1..LIFTED {
            assert_eq!(t.update(NOTHING), Some((0.0, 0.0)));
        }
        assert_eq!(t.update(at(3950, 3850, FIRM)), Some((799.0, 479.0)));
        for _ in 1..LIFTED {
            t.update(NOTHING);
        }
        assert_eq!(t.update(NOTHING), None);
    }

    #[test]
    fn a_touch_continues_with_less_pressure_than_it_starts() {
        let mut t = Tracker::new();
        for _ in 0..5 {
            assert_eq!(t.update(at(170, 300, PRESS - 1)), None);
        }
        t.update(at(170, 300, PRESS));
        assert!(t.update(at(170, 300, PRESS)).is_some());
        for _ in 0..10 {
            assert!(t.update(at(170, 300, HOLD)).is_some());
        }
    }

    #[test]
    fn a_touch_starts_where_it_landed() {
        let mut t = Tracker::new();
        assert_eq!(t.update(at(3950, 2000, FIRM)), None);
        assert_eq!(t.update(at(3750, 2000, FIRM)).unwrap().0, 799.0);
        assert!(t.update(at(3650, 2000, FIRM)).unwrap().0 < 750.0);
        // Not if the first reading makes no sense.
        let mut t = Tracker::new();
        t.update(at(3950, 2000, FIRM));
        assert!(t.update(at(1000, 2000, FIRM)).unwrap().0 < 200.0);
    }

    #[test]
    fn a_finger_that_leaves_is_noticed_despite_the_noise() {
        let mut t = Tracker::new();
        t.update(at(2000, 2000, 1600));
        assert!(t.update(at(2000, 2000, 1600)).is_some());
        for i in 0..LIFTED as u16 {
            t.update(at(2000 + i * 500, 2000, 60));
        }
        assert_eq!(t.update(at(2000, 2000, 60)), None);
    }

    #[test]
    fn pressure_is_zero_without_contact() {
        assert_eq!(pressure(0, 4095), 0);
        assert_eq!(pressure(400, 3000), 1495);
    }
}

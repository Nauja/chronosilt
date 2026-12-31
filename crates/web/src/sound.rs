//! The sound of the simulation. `src/soundWorklet.js` is the other side of this interface.
//!
//! It runs in an instance of the module of its own, on the audio thread of the browser: that instance has no
//! simulation, and hears about the other one through messages.

use alloc::{vec, vec::Vec};
use chronosilt_core::{
    Metrics,
    sound::{Frame, Mixer, Samples, wav},
};

/// The recordings are never freed: there is one mixer per instance, until the page closes.
static SOUND: crate::Global<Sound> = crate::Global::new();

#[derive(Default)]
struct Sound {
    /// WAV files: ambient, chime and wind. Made of `u32` so that the samples are aligned.
    files: [Vec<u32>; 3],
    mixer: Option<Mixer<'static>>,
    out: Vec<Frame>,
}

fn with_mixer<T: Default>(f: impl FnOnce(&mut Mixer<'static>) -> T) -> T {
    SOUND.with(Sound::default, |s| s.mixer.as_mut().map(f).unwrap_or_default())
}

/// Makes room for a WAV file of this many bytes, to write at the address returned.
/// `file` is 0 for the ambient sound, 1 for the chime and 2 for the wind.
#[unsafe(no_mangle)]
pub extern "C" fn sound_file(file: usize, bytes: usize) -> *mut u32 {
    SOUND.with(Sound::default, |s| {
        s.files[file] = vec![0; bytes.div_ceil(4)];
        s.files[file].as_mut_ptr()
    })
}

/// Starts the sound, once the three files are written. Returns 0 if one of them is not in the right format.
#[unsafe(no_mangle)]
pub extern "C" fn sound_init() -> u32 {
    SOUND.with(Sound::default, |s| {
        let [ambient, chime, wind] = core::mem::take(&mut s.files).map(|file| {
            // SAFETY: integers are valid bytes.
            let (_, bytes, _) = unsafe { file.leak().align_to::<u8>() };
            wav(bytes)
        });
        s.mixer = match (ambient, chime, wind) {
            (Some(ambient), Some(chime), Some(wind)) => Some(Mixer::new(Samples { ambient, chime, wind })),
            _ => None,
        };
        s.mixer.is_some() as u32
    })
}

/// Makes the ambient chord follow the sand: these are the numbers of `measure`.
#[unsafe(no_mangle)]
pub extern "C" fn sound_update(
    energy: f64,
    north: f64,
    east: f64,
    south: f64,
    west: f64,
    curl: f64,
    curl_bias: f64,
    area: f64,
) {
    with_mixer(|m| m.update(&Metrics { energy, quadrants: [north, east, south, west], curl, curl_bias, area }));
}

/// Changes the volumes of everything, of the chimes and of the ambient chord: 1 by default, and 0 is silent.
#[unsafe(no_mangle)]
pub extern "C" fn sound_volumes(global: f64, chimes: f64, ambient: f64) {
    with_mixer(|m| m.set_volumes(global as f32, chimes as f32, ambient as f32));
}

/// Plays a chime for a collision, as `hits` describes it. Returns 0 if too many are ringing.
#[unsafe(no_mangle)]
pub extern "C" fn sound_chime(x: f64, y: f64, strength: f64) -> u32 {
    with_mixer(|m| m.chime(x, y, strength) as u32)
}

/// Makes wind for a brush at x, from 0 to 1, that covers this part of the canvas per second.
#[unsafe(no_mangle)]
pub extern "C" fn sound_brush(speed: f64, x: f64) {
    with_mixer(|m| m.brush(speed, x));
}

/// Computes the next frames: pairs of `f32`, left and right.
#[unsafe(no_mangle)]
pub extern "C" fn sound_render(frames: usize) -> *const Frame {
    SOUND.with(Sound::default, |s| {
        s.out.resize(frames, [0.0; 2]);
        if let Some(mixer) = &mut s.mixer {
            mixer.render(&mut s.out);
        }
        s.out.as_ptr()
    })
}

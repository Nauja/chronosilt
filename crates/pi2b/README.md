# chronosilt-pi2b

[Chrono Silt](https://nauja.github.io/chronosilt/) as a firmware for the Raspberry Pi 2B: no operating system, just the simulation in fullscreen on the [Waveshare 5inch HDMI LCD](https://www.waveshare.com/wiki/5inch_HDMI_LCD) (800×480, XPT2046 touch controller). It starts with a short animation and jingle that write the name in the sand, then runs the default preset. Touch the screen to stir, and swipe from its right edge for the settings. Sound comes out of the headphone jack of the Raspberry Pi.

## Install

You need [Rust](https://rustup.rs/) and an SD card formatted as FAT32.

```sh
./make-sdcard.sh
```

This builds the firmware, downloads the Raspberry Pi boot files and puts everything in `sdcard/boot/`. Copy the content of that directory to the SD card, plug the screen onto the first 26 GPIO pins, connect HDMI, turn on the backlight switch and power the Raspberry Pi.

For the sound, plug headphones or a speaker with its own power into the 3.5 mm jack of the Raspberry Pi: the screen has no audio output. The jack is too weak for a speaker without power.

## Same as the web version

- **Simulation:** the same code, in [`crates/core`](../core), with the website's default settings. Because of the zoom (below), the world is 4 times smaller in area, for the same number of agents.
- **Rendering:** the shaders are evaluated on the processor, on all four cores. Without the zoom, compared with Chrome on an Intel GPU, 99.6% of the pixels are within 1/255, and the others within 8/255 except for a few pixels of the wakes, which can land one pixel away.
- **Zoom:** everything is drawn twice as big as on the website, to suit a small screen.
- **Title:** the boot animation ends on the title of the website, from an image of it in `src/title.pgm`.
- **Sound:** the same recordings and filters, in [`crates/core/src/sound.rs`](../core/src/sound.rs). Compared with a recording of the website in Chrome, the chord and the chimes differ by less than 1%. The jack itself adds some noise. Agents glow when they play a chime, as on the website. Chimes also ring for weaker trails: in a smaller world, agents soon all go the same way, and there would be almost none.

When the shaders of the website change (`src/webglRenderer.ts` at the root of the repository), `src/render.rs` has to follow. When its sound changes (`src/sandAudio.ts`), so does `crates/core/src/sound.rs`.

## Change the settings

Swipe from the right edge of the screen to open the settings panel. It has the same settings as the website: preset, stir or spawn, sound, pause, reset, clear, brush size, trail rotation, steering strength, memory decay and number of agents (25 to 800). It hides after 6 seconds without a touch, or when you swipe it back to the right. You can still touch the sand beside it.

Changes last until the Raspberry Pi is turned off. To change the settings it starts with, edit [`src/firmware.rs`](src/firmware.rs). These are constants at the top of the file:

```rust
const PRESET: Preset = Preset::SpontaneousWhirlpools; // Or BraidedHighway, TwinVortices, RadialBurst
const AGENTS: usize = 350;                            // Number of agents, up to 900
const BRUSH: i32 = 6;                                 // Radius of the stir brush, in cells
const SPEED: f64 = 0.5;                               // 1.0 is the speed of the website
const SOUND: bool = true;                             // false starts without sound
const CHIME_STRENGTH: f64 = 0.1;                      // Lower plays more chimes; the website has 0.25
```

`SPEED` slows down or speeds up everything: the agents, and how the sand turns and fades. The zoom makes movements look twice as fast on the screen, and 0.5 compensates for it: they look the same as on the website. Above about 4, the simulation cannot go faster.

To change the others, add lines in `main`, after `simulation.settings.brush = BRUSH;`:

```rust
simulation.settings.omega = 0.8;
simulation.settings.decay = 0.992;
```

| Setting | Effect | Default | Range of the panel |
|---|---|---|---|
| `omega` | Trail rotation: speed and direction in which the sand turns | 0.55 | -1.5 to 1.5 |
| `alpha` | Steering strength: how strongly agents follow traces | 4.5 | 0.5 to 10 |
| `decay` | Memory decay: higher values make traces last longer | 0.988 | 0.95 to 0.998 |

To see the simulation at the same scale as on the website, set `ZOOM` to 1 in [`src/render.rs`](src/render.rs), then `BRUSH` to 12: the world is 4 times larger, and cells are half as big.

Then run `./make-sdcard.sh` again and copy `sdcard/boot/kernel7.img` to the SD card. More agents take more time to draw: if the animation becomes less smooth, use fewer. `./make-sdcard.sh --features debug` builds a version that shows the frame rate, the milliseconds of work per frame and the number of agents at the bottom of the screen. Above 16.7 ms, the frame rate drops from 60 to 30.

## Touch calibration

The default values were measured on a real screen, but panels vary a little. Calibrate yours if the sand is stirred beside your finger, if touches are missed, or if the screen reacts on its own.

### 1. Build the debug version

```sh
./make-sdcard.sh --features debug
```

Copy `sdcard/boot/kernel7.img` to the SD card and start the Raspberry Pi. After the boot animation, the bottom of the screen shows the frame rate, the milliseconds of work per frame, the number of agents and what the touch controller measures:

```
60 FPS 9.5 MS  350 AGENTS  PRESSURE 1874  X 2051 Y 1987  DOWN
```

`X` and `Y` are raw values, not pixels. They stay at 0 when the position cannot be read. `DOWN` appears while the firmware accepts the touch.

### 2. Note the values

| Do this | Note | Measured on the original screen |
|---|---|---|
| Touch nothing for a few seconds | The highest pressure | 60 |
| Touch as lightly as you can | The lowest pressure that shows a contact | 1600 |
| Press the top left corner | X and Y | 175 and 333 |
| Press the bottom right corner | X and Y | 3950 and 3850 |

A fingernail or a plastic stylus is more precise than a fingertip in the corners.

### 3. Change the values in the code

They are at the top of [`src/touch.rs`](src/touch.rs):

```rust
const X_RANGE: (f64, f64) = (175.0, 3950.0); // X at the left and right edges
const Y_RANGE: (f64, f64) = (310.0, 3850.0); // Y at the top and bottom edges
const PRESS: u16 = 400;                      // Pressure that starts a touch
pub const HOLD: u16 = 200;                   // Pressure that keeps it going
```

- **`X_RANGE` and `Y_RANGE`:** use the values of the two corners. You cannot press exactly on the edge, so the first number can be slightly lower than what you read, and the second slightly higher.
- **`PRESS` and `HOLD`:** choose them between the pressure without a touch and that of your lightest touch, with `HOLD` lower than `PRESS`. If `HOLD` is too close to the pressure without a touch, the finger never seems to leave: the sand keeps being stirred and the panel does not open.

The screen is resistive: it only reacts once its two layers touch. If your lightest touch is already well above `PRESS`, lowering it further does not make the screen more sensitive.

### 4. Check, then build the normal version

Build the debug version again with your values: `DOWN` should appear with a light touch and disappear when you lift your finger, and the sand should be stirred right under it. Then go back to the normal version, and copy `sdcard/boot/kernel7.img` once more:

```sh
./make-sdcard.sh
```

## Problems

- **The green LED blinks quickly:** the firmware stopped on an error. The reason is on the serial port (GPIO 14, 115200 baud), which also reports the frame rate every 300 frames.
- **A lightning bolt in the corner:** the Raspberry Pi does not get enough power, and may slow down. Power it through its own micro-USB port, with a supply of at least 2.5 A, and leave the USB port of the screen empty.
- **No sound:** check that *Sound* is gold in the settings panel and that nothing is paused. The jack is the one on the Raspberry Pi. The chord follows the sand, so it is quiet when the sand is almost clear.
- **Nothing on the screen:** check the backlight switch and that the files are at the root of the SD card.

## Test

From the root of the repository, after building the firmware:

```sh
cargo test --release
qemu-system-arm -M raspi2b -serial stdio -kernel target/armv7a-none-eabihf/release/chronosilt-pi2b
```

QEMU shows the picture but does not emulate the touch controller or the sound.

## License

[MIT](LICENSE)

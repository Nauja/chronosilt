#!/bin/sh
# Builds the firmware and gathers everything the SD card needs in sdcard/boot/.
# Arguments go to Cargo: `--features debug` shows the frame rate, agents and touch readings on the screen.
set -eu
cd "$(dirname "$0")"

# The Raspberry Pi's own boot files, from a fixed release.
release=1.20260915
source=https://raw.githubusercontent.com/raspberrypi/firmware/$release/boot

cargo build --release "$@"
mkdir -p sdcard/boot
objcopy=$(find "$(rustc --print sysroot)" -name llvm-objcopy | head -n 1)
"$objcopy" -O binary ../../target/armv7a-none-eabihf/release/chronosilt-pi2b sdcard/boot/kernel7.img
cp sdcard/config.txt sdcard/boot/
for file in bootcode.bin start.elf fixup.dat LICENCE.broadcom; do
    [ -s "sdcard/boot/$file" ] && continue
    curl -fsSL --retry 3 -o "sdcard/boot/$file.part" "$source/$file"
    mv "sdcard/boot/$file.part" "sdcard/boot/$file"
done
echo "Copy the content of $(pwd)/sdcard/boot/ to an SD card formatted as FAT32."

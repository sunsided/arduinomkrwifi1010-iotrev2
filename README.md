# Touch games on the MKR IoT Carrier Rev2

Bare-metal Rust firmware for an Arduino MKR WiFi 1010 (ATSAMD21G18A) on the
Arduino MKR IoT Carrier Rev2. It plays two games on the carrier's round
display using its five capacitive touch pads and five RGB LEDs.

| Mastermind | Color Rush |
|------------|------------|
| ![Mastermind on the round display](docs/mastermind.png) | ![Color Rush on the round display](docs/color-rush.png) |

*Rendered from the firmware's own game and screen modules with
`embedded-graphics-simulator` (see `tools/screenshot`).*

## Menu

After reset, the menu names each game next to the pad that starts it: upper
left (04) for Mastermind, upper right (00) for Color Rush. Keep fingers off the
pads for the first second after reset while they calibrate. When a game is
over, either upper pad returns to the menu.

## Mastermind

Guess a hidden code of four pegs in four colours (repeats allowed) within ten
tries.

| Pad | Position    | Action                                        |
|-----|-------------|-----------------------------------------------|
| 04  | upper left  | selected peg: red, or toggle red ↔ yellow     |
| 00  | upper right | selected peg: blue, or toggle blue ↔ green    |
| 03  | lower left  | cursor left (wraps)                           |
| 01  | lower right | cursor right (wraps)                          |
| 02  | bottom      | submit guess; after a win or loss, new game   |

After each guess, a white dot marks a peg of the right colour in the right
place, a grey dot one of a right colour in the wrong place.

## Color Rush

Each pad's LED shows a colour; press the pad whose colour fills the screen.
The round starts with 10 s on the clock. A correct press scores a point and
adds time (1.5 s at first, shrinking to 0.4 s as the score rises, capped at
10 s on the clock); a wrong press costs 1 s. Every three points the colours
move to other pads. When the clock runs out, the bottom pad plays again. The
best score is kept until reset.

## Building and flashing

Needs the `thumbv6m-none-eabi` Rust target, `llvm-objcopy`, and the Arduino
`arduino:samd` core (for its `bossac`).

```sh
cargo run --release
```

The cargo runner (`scripts/flash.sh`) converts the image to `.bin` and flashes
it through the Arduino SAM-BA bootloader over USB. The firmware has no USB
stack, so double-tap the reset button when the script asks; the bootloader
then waits until it is flashed.

## Hardware notes

- The image is linked at `0x2000`, behind the 8 KiB bootloader, which is
  protected by the `BOOTPROT` fuse. SWD tools erase in 16 KiB blocks from
  `0x0` and therefore cannot flash with the fuse set; flash over USB.
- The bootloader leaves the SysTick interrupt enabled. `main` disables it
  before using SysTick as a delay, or the core traps in `DefaultHandler`.
- The touch pads use the SAMD21's undocumented Peripheral Touch Controller,
  driven by address after Adafruit's reverse-engineered FreeTouch
  (`src/touch/ptc.rs`, the only `unsafe` code). The carrier's pads need the
  maximum compensation capacitor (`0x3FFF`); at FreeTouch's default they
  saturate and ignore touches.
- Display: ST7789, 240×240, on SERCOM1 SPI (CS D13, DC D14, backlight D3).
  RGB LEDs: five APA102 on D5 (data) and D4 (clock), bit-banged.

## Screenshot

```sh
cd tools/screenshot
cargo run --release --target x86_64-unknown-linux-gnu
```

writes `docs/mastermind.png` and `docs/color-rush.png`.

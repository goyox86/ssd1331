# ssd1331

A `no_std` driver for the Solomon Systech SSD1331 OLED display controller (up to
96x64, 65K colors).

## Features

- Works over any bus, through `ControllerInterface`, and any reset line, through
  `ResetInterface`.
- `embedded-graphics` `DrawTarget`, with or without a framebuffer.
- Sends only the rectangle that changed.
- Blocking or async flushes, with `flush()` or `flush_async()`.
- Framebuffer read-back through `ReadbackTarget`.
- Landscape and portrait, with `with_remap()`.
- Your panel's own init sequence, with `with_init_commands()`.
- Constants for the datasheet's commands, in `commands`.

It needs `alloc`.

## Usage

```toml
[dependencies]
ssd1331 = { git = "https://github.com/goyox86/ssd1331" }
```

```rust,ignore
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle};
use ssd1331::{ColorMode, DisplaySize, Framebuffer, Ssd1331, framebuffer_size};

const SIZE: DisplaySize = DisplaySize::NATIVE;
const FB_SIZE: usize = framebuffer_size(SIZE, ColorMode::Rgb565);

let mut display = Ssd1331::builder(interface, reset, SIZE)
    .with_init_commands(PANEL_INIT)
    .buffered::<Rgb565>(Framebuffer::heap::<FB_SIZE>())
    .build(ColorMode::Rgb565, &mut delay)?;

Circle::new(Point::new(32, 16), 32)
    .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
    .draw(&mut display)
    .unwrap(); // cannot fail

display.flush()?;
```

`PANEL_INIT` is a list of `(command, parameters, delay_ms)`. It replaces the
default sequence, so it must also send `SET_MASTER_CONFIGURATION` and turn the
display on.

### Orientation

`with_remap()` takes the bits in `commands::remap`. These are for panels whose COM
lines are split into odd and even, the default:

| Rotation | Bits                                           | `DisplaySize` |
| -------- | ---------------------------------------------- | ------------- |
| 0°       | `SPLIT_COM`                                    | 96x64         |
| 90°      | `SPLIT_COM \| VERTICAL \| REVERSE_COLUMNS`     | 64x96         |
| 180°     | `SPLIT_COM \| REVERSE_COLUMNS \| REVERSE_ROWS` | 96x64         |
| 270°     | `SPLIT_COM \| VERTICAL \| REVERSE_ROWS`        | 64x96         |

Add `BGR` if red and blue are swapped.

### Modes

| Builder call         | Framebuffers | To show a frame                        |
| -------------------- | ------------ | -------------------------------------- |
| `.buffered()`        | 1            | `flush()`, sends what changed          |
| `.double_buffered()` | 2            | `swap_buffers()`, then `flush_front()` |
| `.unbuffered()`      | none         | nothing, each draw goes to the panel   |
| none                 | none         | `set_window()`, then `send_pixels()`   |

The last one is not a `DrawTarget`, and the only one without the default
`embedded-graphics` feature.

In the buffered mode, call `mark_dirty()` after writing to `framebuffer_mut()`,
or `full_flush()` to send everything.

### Implementing `ControllerInterface` for SPI

```rust,ignore
use embedded_hal::{digital::OutputPin, spi::{Operation, SpiDevice}};
use ssd1331::ControllerInterface;

struct SpiInterface<SPI, DC> {
    spi: SPI,
    dc: DC, // low for commands and their parameters, high for pixels
}

impl<SPI: SpiDevice, DC: OutputPin> ControllerInterface for SpiInterface<SPI, DC> {
    type Error = SPI::Error;

    fn send_command(&mut self, cmd: u8) -> Result<(), Self::Error> {
        self.send_command_with_data(cmd, &[])
    }

    fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), Self::Error> {
        let _ = self.dc.set_low();
        self.spi
            .transaction(&mut [Operation::Write(&[cmd]), Operation::Write(data)])
    }

    fn send_pixels(&mut self, pixels: &[u8]) -> Result<(), Self::Error> {
        let _ = self.dc.set_high();
        self.spi.write(pixels)
    }
}
```

With an `SpiBus` instead, call `flush()` before changing `dc`.

For `flush_async()`, also implement `AsyncControllerInterface`.

The SPI clock can be up to 6.6 MHz. `ResetInterface::reset()` must hold the line
low for at least 3 µs.

## Datasheet

[SSD1331 Rev 1.2](doc/ssd1331.pdf)

## Acknowledgements

Based on the design of
[sh8601-rs](https://github.com/theembeddedrustacean/sh8601-rs).

This is a fork of [James Waples' driver](https://github.com/rust-embedded-community/ssd1331).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

# Changelog

All notable changes to the `ssd1331` crate are documented here. The
format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

While the crate is pre-`1.0`, breaking changes bump the **minor**
version (`0.y`), per SemVer's `0.x` rule.

## [Unreleased]

Version 0.5.0: a new driver, with a different API. A **minor** (breaking) bump.
Versions up to 0.3 are
[James Waples' driver](https://github.com/rust-embedded-community/ssd1331).

To move from 0.4:

- Implement `ControllerInterface` for your SPI bus and D/C pin, and
  `ResetInterface` for the reset line. The README has an example for SPI.
- Replace `Ssd1331::new`, `reset` and `init` with `Ssd1331::builder` and `build`.
- Pass your panel's contrast, voltages and timings with `with_init_commands`.
  0.4 always sent its own.
- Replace `DisplayRotation` with the bits in `commands::remap`. For 90° and 270°,
  use `DisplaySize::new(64, 96)`.
- Replace the `graphics` feature with `embedded-graphics`.
- The crate now needs `alloc`.

### Added

- **Core driver** — `ControllerInterface` and `ResetInterface` traits,
  builder pattern, `set_window`, `send_pixels`, `set_remap`, `set_contrast`,
  `set_master_current`.
- **SSD1331 command set** from the datasheet (Rev 1.2, Solomon Systech,
  November 2007), including the graphic acceleration commands.
- **`embedded-graphics` feature** (on by default), with:
  - Three modes with a `DrawTarget`: unbuffered, single-buffered and
    double-buffered. The single-buffered `flush()` sends only the
    rectangle that changed.
  - `ReadbackTarget` for the two buffered modes, through
    `embedded-graphics-readback`.
  - `Ssd1331Color`, a color trait with an implementation for `Rgb565`.
- **`flush_async`** in the single-buffered mode, over an
  `AsyncControllerInterface`.
- **`Framebuffer`** — static or heap allocated.
- **`DriverResult<T, IFACE, RST>`** — type alias for cleaner function
  signatures.

### Fixed

- The init sequence sends `SET_MASTER_CONFIGURATION`, which the controller needs
  after every reset.
- The pre-charge periods have their own command, `SET_PHASE_PERIODS` (`0xB1`).
  0.4 sent them with `0x3E`, which the controller does not have.

## [0.3.0] - 2021-07-11

### Changed

- **(breaking)** [#12](https://github.com/jamwaffles/ssd1331/pull/12) Upgrade to `embedded-graphics` 0.7.

## [0.2.3] - 2021-04-06

### Added

- [#11](https://github.com/jamwaffles/ssd1331/pull/11) Add `turn_on` and `turn_off` methods.

## [0.2.2] - 2020-03-21

### Fixed

- Fix docs.rs build config

## [0.2.1] - 2020-03-20

## [0.2.0] - 2020-03-20

### Changed

- **(breaking)** [#6](https://github.com/jamwaffles/ssd1331/pull/6) Upgrade to embedded-graphics 0.6.0

### Fixed

- [#4](https://github.com/jamwaffles/ssd1331/pull/4) Guard against negative pixel coordinates panicking `draw_pixel()` calls.

## [0.2.0-alpha.2]

### Changed

- **(breaking)** Upgraded to embedded-graphics 0.6.0-alpha.3

## [0.2.0-alpha.1]

The driver has been drastically simplified with removal of the `RawMode` and `GraphicsMode` structs, as well as the `Builder`.

[embedded-graphics](https://crates.io/crates/embedded-graphics) is also upgraded to version `0.6.0-alpha.2`, so there may be breaking changes around uses of embedded-graphics.

### Migrating from 0.1 to 0.2

Version 0.1.x

```rust
use ssd1331::{prelude::*, Builder};

let mut disp: GraphicsMode<_> = Builder::new().connect_spi(spi, dc).into();

disp.reset(&mut rst, &mut delay);
disp.init().unwrap();
disp.flush().unwrap();

disp.get_dimensions();
disp.get_rotation();
```

Version 0.2.x

```rust
use ssd1331::{Ssd1331, DisplayRotation};

let mut disp = Ssd1331::new(spi, dc, DisplayRotation::Rotate0);

disp.reset(&mut rst, &mut delay).unwrap();
disp.init().unwrap();
disp.flush().unwrap();

disp.dimensions();
disp.rotation();
```

### Added

- Added `ssd1331::Error` enum with pin (if DC pin fails to set) and communication error (if SPI write fails) variants. The return type of fallible methods has changed from `Result<(), ()>` to `Result<(), ssd1331::Error<CommE, PinE>>`. `CommE` and `PinE` default to `()` so no user code changes should be required.

### Changed

- Upgraded [embedded-graphics](https://crates.io/crates/embedded-graphics) to 0.6.0-alpha.2
- **(breaking)** `display.get_dimensions()` is renamed to `display.dimensions()`
- **(breaking)** The `Builder` struct has been removed. Use `Ssd1331::new()` instead. Code that looked like this:

  ```rust
  use ssd1331::{prelude::*, Builder};

  let mut disp: GraphicsMode<_> = Builder::new().connect_spi(spi, dc).into();

  disp.reset(&mut rst, &mut delay);
  disp.init().unwrap();
  disp.flush().unwrap();
  ```

  Should now look like this:

  ```rust
  use ssd1331::{Ssd1331, DisplayRotation};

  let mut disp = Ssd1331::new(spi, dc, DisplayRotation::Rotate0);

  disp.reset(&mut rst, &mut delay).unwrap();
  disp.init().unwrap();
  disp.flush().unwrap();
  ```

- **(breaking)** Crate import structure has been simplified. Imports that looked like this:

  ```rust
  use ssd1331::prelude::*;
  use ssd1331::Builder;
  ```

  Should now look like this:

  ```rust
  use ssd1331::{Ssd1331, DisplayRotation};
  ```

  See above items about removal of `Builder` struct.

### Removed

- **(breaking)** Removed `RawMode` and `GraphicsMode` traits. The `.set_pixel()` and `.draw()` methods can now be used directly on the `Ssd1331` struct.
- **(breaking)** Removed `Builder` struct.

<!-- next-url -->
[unreleased]: https://github.com/jamwaffles/ssd1331/compare/v0.3.0...HEAD

[0.3.0]: https://github.com/jamwaffles/ssd1331/compare/v0.2.3...v0.3.0
[0.2.3]: https://github.com/jamwaffles/ssd1331/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/jamwaffles/ssd1331/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/jamwaffles/ssd1331/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/jamwaffles/ssd1331/compare/v0.2.0-alpha.2...v0.2.0
[0.2.0-alpha.2]: https://github.com/jamwaffles/ssd1331/compare/v0.2.0-alpha.1...v0.2.0-alpha.2
[0.2.0-alpha.1]: https://github.com/jamwaffles/ssd1331/compare/0.1.3...v0.2.0-alpha.1

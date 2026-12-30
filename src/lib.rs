//! SSD1331 OLED display driver
//!
//! This crate is an SPI-based driver for the popular SSD1331 colour OLED display. This display uses
//! an RGB565 colour space on a canvas of 96x64 pixels and runs over SPI. This driver works with any
//! device implementing the [embedded-hal] 1.0 [`SpiBus`] trait.
//!
//! [`embedded-graphics`] is also supported behind the `graphics` feature flag (on by default).
//!
//! Note that the driver requires at least 12288 bytes (96 x 64 pixels, 16 bits per pixel) of memory
//! to store the display's framebuffer.
//!
//! This is a local fork of the crates.io `ssd1331` 0.3.0 driver, ported to embedded-hal 1.0 and
//! embedded-graphics-core 0.4.
//!
//! [embedded-hal]: https://docs.rs/embedded-hal
//! [`SpiBus`]: https://docs.rs/embedded-hal/1.0/embedded_hal/spi/trait.SpiBus.html
//! [`Ssd1331`]: ./struct.Ssd1331.html
//! [`embedded-graphics`]: https://docs.rs/embedded-graphics

#![no_std]
#![deny(missing_docs)]
#![deny(missing_copy_implementations)]
#![deny(trivial_casts)]
#![deny(trivial_numeric_casts)]
#![deny(unsafe_code)]
#![deny(unstable_features)]
#![deny(unused_import_braces)]
#![deny(unused_qualifications)]

const DISPLAY_WIDTH: u8 = 96;
const DISPLAY_HEIGHT: u8 = 64;

mod command;
mod display;
mod displayrotation;
mod error;

pub use crate::{display::Ssd1331, displayrotation::DisplayRotation, error::Error};

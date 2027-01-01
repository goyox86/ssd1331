//! # SSD1331 Driver Crate
//!
//! An `embedded-graphics` compatible driver for the Solomon Systech SSD1331 OLED
//! display controller (96x64, 65K color).
//!
//! The driver is generic over the communication interface and reset pin,
//! allowing it to work with SPI or any other bus by implementing
//! [`ControllerInterface`] and [`ResetInterface`].
//!
//! ## Buffering modes
//!
//! Without a mode, the builder makes a driver without `embedded-graphics`
//! drawing. Three modes add it, with the `embedded-graphics` feature (default):
//!
//! | Mode | Type | RAM | `DrawTarget` | Flush |
//! |------|------|-----|-------------|-------|
//! | None | `Ssd1331<I, R>` | 0 | No | `send_pixels()` |
//! | Unbuffered | `Ssd1331<I, R, Unbuffered<C>>` | 1 row | Yes (fallible) | Each draw -> HW |
//! | **Single-buffered** | `Ssd1331<I, R, Buffered<C>>` | 1x FB | Yes (infallible) | `flush()` (dirty-aware) |
//! | **Double-buffered** | `Ssd1331<I, R, DoubleBuffered<C>>` | 2x FB | Yes (infallible) | `swap_buffers()` + `flush_front()` |
//!
//! ## Single-buffered with dirty tracking
//!
//! The recommended mode for most applications. All `DrawTarget` operations
//! automatically track the rectangle they modified. `flush()`
//! sends only that rectangle, widened by up to 3 pixels a side so that its rows
//! are whole 32-bit words, with no allocation: one slice when it spans
//! whole rows, otherwise its rows gathered a few at a time.
//! If nothing changed, `flush()` is a no-op.
//!
//! ```ignore
//! let mut display = Ssd1331::builder(iface, reset, size)
//!     .with_init_commands(PANEL_INIT)
//!     .buffered::<Rgb565>(Framebuffer::heap::<FB_SIZE>())
//!     .build(ColorMode::Rgb565, &mut delay)?;
//!
//! Circle::new(Point::new(32, 16), 32)
//!     .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
//!     .draw(&mut display)
//!     .unwrap(); // cannot fail
//! display.flush()?;  // sends only the affected rectangle
//! ```
//!
//! ## Init commands
//!
//! The default sequence leaves the panel settings, such as contrast and
//! voltages, at their reset values. Pass your panel's with
//! [`with_init_commands`](Ssd1331Builder::with_init_commands).
//!
//! ## Orientation
//!
//! [`with_remap`](Ssd1331Builder::with_remap) takes the bits in
//! [`commands::remap`]. For a portrait display, include
//! [`VERTICAL`](commands::remap::VERTICAL) and swap the sides of [`DisplaySize`].
//!
//! ## Platform access
//!
//! [`interface_mut()`](Ssd1331::interface_mut) exposes the underlying
//! [`ControllerInterface`] for platform-specific operations (e.g.
//! non-blocking DMA flush) that go beyond the trait's synchronous API.
//!
//! See [`commands`] for the command set from the datasheet.

#![no_std]
#![warn(missing_docs)]

extern crate alloc;

pub mod commands;

// -- embedded-graphics integration (single feature gate) --------------------
#[cfg(feature = "embedded-graphics")]
mod embedded_graphics;
#[cfg(feature = "embedded-graphics")]
pub use embedded_graphics::*;

use embedded_hal::delay::DelayNs;

// ---------------------------------------------------------------------------
// Display geometry
// ---------------------------------------------------------------------------

/// Display dimensions in pixels.
///
/// The display starts at the controller's column 0 and row 0. There is no
/// offset for smaller panels wired to the middle of its columns.
///
/// At most 96x64, or 64x96 with [`commands::remap::VERTICAL`].
#[derive(Debug, Clone, Copy)]
pub struct DisplaySize {
    /// Pixels per row.
    pub width: u16,
    /// Number of rows.
    pub height: u16,
}

impl DisplaySize {
    /// A display of `width` by `height` pixels.
    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }

    /// All of the controller's 96x64 pixels.
    pub const NATIVE: Self = Self::new(96, 64);

    /// Whether the controller has this many pixels with `remap`.
    const fn fits(self, remap: u8) -> bool {
        let (columns, rows) = if remap & commands::remap::VERTICAL != 0 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        };
        columns >= 1 && columns <= Self::NATIVE.width && rows >= 1 && rows <= Self::NATIVE.height
    }
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Driver errors, generic over interface and reset error types.
#[derive(Debug)]
pub enum DriverError<InterfaceError, ResetError> {
    /// The [`ControllerInterface`] failed.
    InterfaceError(InterfaceError),
    /// The [`ResetInterface`] failed.
    ResetError(ResetError),
    /// The settings do not fit together; the text says why.
    InvalidConfiguration(&'static str),
}

/// Convenience alias for results from driver operations.
pub type DriverResult<T, IFACE, RST> =
    Result<T, DriverError<<IFACE as ControllerInterface>::Error, <RST as ResetInterface>::Error>>;

// ---------------------------------------------------------------------------
// Interface traits
// ---------------------------------------------------------------------------

/// Communication interface for the SSD1331 (SPI, parallel, etc.).
///
/// The controller reads D/C# with the last bit of each byte. Change it only once
/// the bus has sent everything before: some HALs return from a write earlier, and
/// need a flush.
pub trait ControllerInterface {
    /// What a failed transfer returns.
    type Error;

    /// Send a command byte with no parameters, with D/C# low.
    fn send_command(&mut self, cmd: u8) -> Result<(), Self::Error>;

    /// Send a command byte followed by its parameters, all with D/C# low.
    fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), Self::Error>;

    /// Send pixel data to the display RAM, with D/C# high.
    ///
    /// Called after `set_window()` has defined the target region. There is no
    /// command to send first. One window's pixels may arrive over several calls,
    /// and the controller continues where the last one ended. The implementation
    /// handles any transport-level chunking (e.g. DMA size limits).
    fn send_pixels(&mut self, pixels: &[u8]) -> Result<(), Self::Error>;
}

/// A [`ControllerInterface`] that can also send without blocking, such as over DMA.
///
/// The methods do what their blocking counterparts do. Like there, D/C# may only
/// change once the bus has sent everything before, also after a future was
/// dropped early.
pub trait AsyncControllerInterface: ControllerInterface {
    /// Send a command byte followed by its parameters, all with D/C# low.
    fn send_command_with_data_async(
        &mut self,
        cmd: u8,
        data: &[u8],
    ) -> impl Future<Output = Result<(), Self::Error>>;

    /// Send pixel data to the display RAM, with D/C# high.
    fn send_pixels_async(&mut self, pixels: &[u8])
    -> impl Future<Output = Result<(), Self::Error>>;
}

/// Hardware reset control for the SSD1331.
pub trait ResetInterface {
    /// What a failed reset returns.
    type Error;

    /// Perform the hardware reset sequence.
    ///
    /// Pull RES# low for at least 3 µs, then high. For boards that do not connect
    /// it, do nothing.
    fn reset(&mut self) -> Result<(), Self::Error>;
}

// ---------------------------------------------------------------------------
// Color mode
// ---------------------------------------------------------------------------

/// Pixel color format on the bus and in the framebuffer.
pub enum ColorMode {
    /// 16-bit RGB565. Red goes to the controller's color C and blue to color A,
    /// or the other way round with [`commands::remap::BGR`].
    Rgb565,
}

impl ColorMode {
    /// Bytes each pixel takes on the bus and in a framebuffer.
    pub const fn bytes_per_pixel(&self) -> usize {
        match self {
            ColorMode::Rgb565 => 2,
        }
    }
}

/// The [`SET_REMAP`](commands::SET_REMAP) parameter for `value`, with the bits of
/// the color format set to RGB565.
const fn remap_param(value: u8) -> u8 {
    (value & 0x3F) | commands::remap::RGB565
}

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

/// Driver for the SSD1331 OLED display controller.
///
/// Generic over:
/// - `IFACE`: communication interface ([`ControllerInterface`])
/// - `RST`: reset pin ([`ResetInterface`])
/// - `BUF`: `()` for no drawing (default), or `Unbuffered`, `Buffered` or
///   `DoubleBuffered`, with the `embedded-graphics` feature.
pub struct Ssd1331<IFACE, RST, BUF = ()>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    pub(crate) interface: IFACE,
    pub(crate) reset: RST,
    pub(crate) config: DisplaySize,
    pub(crate) remap: u8,
    #[allow(dead_code)] // typestate parameter; read only by buffered variants
    pub(crate) buffer: BUF,
}

// ---------------------------------------------------------------------------
// Builder
// ---------------------------------------------------------------------------

/// Builder for [`Ssd1331`].
///
/// Makes a driver without `embedded-graphics` drawing, unless you call
/// `.buffered()`, `.double_buffered()` or `.unbuffered()` before `.build()`.
/// These need the `embedded-graphics` feature.
pub struct Ssd1331Builder<IFACE, RST, BUF = ()>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    pub(crate) interface: IFACE,
    pub(crate) reset: RST,
    pub(crate) config: DisplaySize,
    pub(crate) remap: u8,
    pub(crate) init_commands: Option<&'static [(u8, &'static [u8], u16)]>,
    #[allow(dead_code)] // typestate parameter; read only by buffered variants
    pub(crate) buffer: BUF,
}

impl<IFACE, RST, BUF> Ssd1331Builder<IFACE, RST, BUF>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Provide a custom init command sequence.
    ///
    /// Each entry is `(command, &parameters, delay_ms)`. The sequence must include
    /// [`SET_MASTER_CONFIGURATION`](commands::SET_MASTER_CONFIGURATION) and
    /// [`DISPLAY_ON`](commands::DISPLAY_ON). Leave out
    /// [`SET_REMAP`](commands::SET_REMAP), which the driver sends before it; see
    /// [`with_remap`](Self::with_remap).
    pub fn with_init_commands(mut self, commands: &'static [(u8, &'static [u8], u16)]) -> Self {
        self.init_commands = Some(commands);
        self
    }

    /// Set the orientation, color order and COM wiring, from the bits in
    /// [`commands::remap`]. [`SPLIT_COM`](commands::remap::SPLIT_COM) alone is the
    /// default.
    pub fn with_remap(mut self, value: u8) -> Self {
        self.remap = remap_param(value);
        self
    }
}

impl<IFACE, RST> Ssd1331Builder<IFACE, RST, ()>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Build a driver without `embedded-graphics` drawing.
    ///
    /// Fails with [`DriverError::InvalidConfiguration`], before touching the
    /// panel, if the display is larger than the controller's.
    pub fn build<DELAY>(
        self,
        color: ColorMode,
        delay: &mut DELAY,
    ) -> DriverResult<Ssd1331<IFACE, RST>, IFACE, RST>
    where
        DELAY: DelayNs,
    {
        let ColorMode::Rgb565 = color;
        build_driver(self, delay)
    }
}

// ---------------------------------------------------------------------------
// Shared init helpers
// ---------------------------------------------------------------------------

/// Internal: construct + init a driver with any buffer type.
pub(crate) fn build_driver<IFACE, RST, BUF, DELAY>(
    builder: Ssd1331Builder<IFACE, RST, BUF>,
    delay: &mut DELAY,
) -> DriverResult<Ssd1331<IFACE, RST, BUF>, IFACE, RST>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    DELAY: DelayNs,
{
    let mut driver = Ssd1331 {
        interface: builder.interface,
        reset: builder.reset,
        config: builder.config,
        remap: builder.remap,
        buffer: builder.buffer,
    };
    if !driver.config.fits(driver.remap) {
        return Err(DriverError::InvalidConfiguration(TOO_LARGE));
    }
    driver.hard_reset()?;
    driver.send_command_with_data(commands::SET_REMAP, &[driver.remap])?;
    for &(cmd, data, delay_ms) in builder.init_commands.unwrap_or(DEFAULT_INIT) {
        if data.is_empty() {
            driver.send_command(cmd)?;
        } else {
            driver.send_command_with_data(cmd, data)?;
        }
        if delay_ms > 0 {
            delay.delay_ms(delay_ms as u32);
        }
    }
    Ok(driver)
}

const TOO_LARGE: &str = "Display size does not fit the controller";

const DEFAULT_INIT: &[(u8, &[u8], u16)] = &[
    (commands::DISPLAY_OFF, &[], 0),
    (
        commands::SET_MASTER_CONFIGURATION,
        &[commands::MASTER_CONFIGURATION_EXTERNAL_VCC],
        0,
    ),
    (commands::DISPLAY_ON, &[], 100),
];

// ---------------------------------------------------------------------------
// Methods available on ALL variants
// ---------------------------------------------------------------------------

impl<IFACE, RST> Ssd1331<IFACE, RST>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Create a builder.
    ///
    /// ```ignore
    /// let display = Ssd1331::builder(iface, reset, size)
    ///     .build(ColorMode::Rgb565, &mut delay)?;
    /// ```
    pub fn builder(
        interface: IFACE,
        reset: RST,
        config: DisplaySize,
    ) -> Ssd1331Builder<IFACE, RST> {
        Ssd1331Builder {
            interface,
            reset,
            config,
            remap: remap_param(commands::remap::SPLIT_COM),
            init_commands: None,
            buffer: (),
        }
    }
}

impl<IFACE, RST, BUF> Ssd1331<IFACE, RST, BUF>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Mutable access to the underlying communication interface.
    pub fn interface_mut(&mut self) -> &mut IFACE {
        &mut self.interface
    }

    /// Hardware reset via the [`ResetInterface`].
    pub fn hard_reset(&mut self) -> DriverResult<(), IFACE, RST> {
        self.reset.reset().map_err(DriverError::ResetError)
    }

    /// Send a command with no data.
    pub fn send_command(&mut self, cmd: u8) -> DriverResult<(), IFACE, RST> {
        self.interface
            .send_command(cmd)
            .map_err(DriverError::InterfaceError)
    }

    /// Send a command with data parameters.
    pub fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> DriverResult<(), IFACE, RST> {
        self.interface
            .send_command_with_data(cmd, data)
            .map_err(DriverError::InterfaceError)
    }

    /// Send pixel data to the display.
    pub fn send_pixels(&mut self, pixels: &[u8]) -> DriverResult<(), IFACE, RST> {
        self.interface
            .send_pixels(pixels)
            .map_err(DriverError::InterfaceError)
    }

    /// Set the active drawing window, `x_end` and `y_end` included. It must lie
    /// within the display.
    pub fn set_window(
        &mut self,
        x_start: u16,
        y_start: u16,
        x_end: u16,
        y_end: u16,
    ) -> DriverResult<(), IFACE, RST> {
        for (cmd, range) in self.window_commands(x_start, y_start, x_end, y_end)? {
            self.send_command_with_data(cmd, &range)?;
        }
        Ok(())
    }

    /// The commands that set a window, with their parameters.
    pub(crate) fn window_commands(
        &self,
        x_start: u16,
        y_start: u16,
        x_end: u16,
        y_end: u16,
    ) -> DriverResult<[(u8, [u8; 2]); 2], IFACE, RST> {
        if x_start > x_end
            || y_start > y_end
            || x_end >= self.config.width
            || y_end >= self.config.height
        {
            return Err(DriverError::InvalidConfiguration(
                "Window outside the display",
            ));
        }
        // No side is over 96 pixels.
        let x = [x_start as u8, x_end as u8];
        let y = [y_start as u8, y_end as u8];
        let (columns, rows) = if self.remap & commands::remap::VERTICAL != 0 {
            (y, x)
        } else {
            (x, y)
        };
        Ok([
            (commands::SET_COLUMN_ADDRESS, columns),
            (commands::SET_ROW_ADDRESS, rows),
        ])
    }

    /// Convenience: set window to full display and send pixels.
    pub fn flush_pixels(&mut self, pixels: &[u8]) -> DriverResult<(), IFACE, RST> {
        self.set_window(0, 0, self.config.width - 1, self.config.height - 1)?;
        self.send_pixels(pixels)
    }

    /// Turn display off. This is also the controller's sleep mode.
    pub fn display_off(&mut self) -> DriverResult<(), IFACE, RST> {
        self.send_command(commands::DISPLAY_OFF)
    }

    /// Turn display on. The panel lights up 100 ms later.
    pub fn display_on(&mut self) -> DriverResult<(), IFACE, RST> {
        self.send_command(commands::DISPLAY_ON)
    }

    /// Set the orientation, color order and COM wiring, from the bits in
    /// [`commands::remap`].
    ///
    /// Send the whole picture again after it. Fails with
    /// [`DriverError::InvalidConfiguration`] if the display size does not fit the
    /// new orientation, as a 96x64 one does not fit a vertical one.
    pub fn set_remap(&mut self, value: u8) -> DriverResult<(), IFACE, RST> {
        let remap = remap_param(value);
        if !self.config.fits(remap) {
            return Err(DriverError::InvalidConfiguration(TOO_LARGE));
        }
        self.send_command_with_data(commands::SET_REMAP, &[remap])?;
        self.remap = remap;
        Ok(())
    }

    /// Set the contrast of the controller's colors A, B and C. Each is 0x80 after
    /// a reset.
    pub fn set_contrast(&mut self, a: u8, b: u8, c: u8) -> DriverResult<(), IFACE, RST> {
        self.send_command_with_data(commands::SET_CONTRAST_A, &[a])?;
        self.send_command_with_data(commands::SET_CONTRAST_B, &[b])?;
        self.send_command_with_data(commands::SET_CONTRAST_C, &[c])
    }

    /// Set the brightness of all colors, from 0 to 15. Higher values count as 15,
    /// which is also the value after a reset.
    pub fn set_master_current(&mut self, value: u8) -> DriverResult<(), IFACE, RST> {
        self.send_command_with_data(commands::MASTER_CURRENT, &[value.min(15)])
    }

    /// Get the configured display size.
    pub fn size(&self) -> DisplaySize {
        self.config
    }
}

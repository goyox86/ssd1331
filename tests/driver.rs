#![cfg(feature = "embedded-graphics")]

extern crate alloc;

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::pixelcolor::raw::RawU8;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics_readback::ReadbackTarget;
use ssd1331::commands::{self, remap};
use ssd1331::{
    AsyncControllerInterface, ColorMode, ControllerInterface, DisplaySize, DriverError,
    Framebuffer, ResetInterface, Ssd1331, Ssd1331Color, framebuffer_size,
};
use std::cell::RefCell;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

// ---------------------------------------------------------------------------
// Mock interface that records all commands sent
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Call {
    Command(u8),
    CommandWithData(u8, Vec<u8>),
    Pixels(Vec<u8>),
}

/// Shared call log so we can inspect it after the driver takes ownership.
type CallLog = std::rc::Rc<RefCell<Vec<Call>>>;

struct MockInterface {
    calls: CallLog,
}

impl MockInterface {
    fn new() -> Self {
        Self {
            calls: std::rc::Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn with_log(log: &CallLog) -> Self {
        Self {
            calls: std::rc::Rc::clone(log),
        }
    }
}

impl ControllerInterface for MockInterface {
    type Error = ();

    fn send_command(&mut self, cmd: u8) -> Result<(), ()> {
        self.calls.borrow_mut().push(Call::Command(cmd));
        Ok(())
    }

    fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), ()> {
        self.calls
            .borrow_mut()
            .push(Call::CommandWithData(cmd, data.to_vec()));
        Ok(())
    }

    fn send_pixels(&mut self, pixels: &[u8]) -> Result<(), ()> {
        self.calls.borrow_mut().push(Call::Pixels(pixels.to_vec()));
        Ok(())
    }
}

impl AsyncControllerInterface for MockInterface {
    async fn send_command_with_data_async(&mut self, cmd: u8, data: &[u8]) -> Result<(), ()> {
        yield_once().await;
        self.send_command_with_data(cmd, data)
    }

    async fn send_pixels_async(&mut self, pixels: &[u8]) -> Result<(), ()> {
        yield_once().await;
        self.send_pixels(pixels)
    }
}

/// Pending once, as a bus that is still sending.
async fn yield_once() {
    let mut yielded = false;
    std::future::poll_fn(|_| {
        if std::mem::replace(&mut yielded, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await
}

struct MockReset;

impl ResetInterface for MockReset {
    type Error = ();

    fn reset(&mut self) -> Result<(), ()> {
        Ok(())
    }
}

struct NoDelay;

impl embedded_hal::delay::DelayNs for NoDelay {
    fn delay_ns(&mut self, _ns: u32) {}
}

// ---------------------------------------------------------------------------
// framebuffer_size
// ---------------------------------------------------------------------------

#[test]
fn framebuffer_size_rgb565() {
    let size = DisplaySize::NATIVE;
    assert_eq!(framebuffer_size(size, ColorMode::Rgb565), 96 * 64 * 2);
}

// ---------------------------------------------------------------------------
// Color encoding
// ---------------------------------------------------------------------------

#[test]
fn rgb565_encode() {
    let color = Rgb565::new(0x1F, 0x3F, 0x1F); // white
    let mut buf = [0u8; 2];
    color.encode(&mut buf);
    assert_eq!(buf, [0xFF, 0xFF]);
}

#[test]
fn rgb565_encode_red() {
    let color = Rgb565::new(0x1F, 0, 0);
    let mut buf = [0u8; 2];
    color.encode(&mut buf);
    assert_eq!(buf, [0xF8, 0x00]);
}

#[test]
fn rgb565_encode_black() {
    let color = Rgb565::new(0, 0, 0);
    let mut buf = [0u8; 2];
    color.encode(&mut buf);
    assert_eq!(buf, [0x00, 0x00]);
}

#[test]
fn rgb565_fill_buf_uniform() {
    let mut buf = [0xFFu8; 10];
    Rgb565::fill_buf(Rgb565::new(0, 0, 0), &mut buf);
    assert!(buf.iter().all(|&b| b == 0x00));
}

#[test]
fn rgb565_fill_buf_non_uniform() {
    let color = Rgb565::new(0x1F, 0, 0); // 0xF800
    let mut buf = [0u8; 6];
    Rgb565::fill_buf(color, &mut buf);
    assert_eq!(buf, [0xF8, 0x00, 0xF8, 0x00, 0xF8, 0x00]);
}

// ---------------------------------------------------------------------------
// Unbuffered: default init
// ---------------------------------------------------------------------------

#[test]
fn unbuffered_default_init() {
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));
    let display = Ssd1331::builder(
        MockInterface::with_log(&log),
        MockReset,
        DisplaySize::NATIVE,
    )
    .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
    assert_eq!(
        *log.borrow(),
        [
            Call::CommandWithData(0xA0, vec![0x60]),
            Call::Command(0xAE),
            Call::CommandWithData(0xAD, vec![0x8E]),
            Call::Command(0xAF),
        ]
    );
}

// ---------------------------------------------------------------------------
// Unbuffered: custom init
// ---------------------------------------------------------------------------

#[test]
fn unbuffered_custom_init() {
    let log = CallLog::default();
    let size = DisplaySize::new(4, 4);
    static INIT: &[(u8, &[u8], u16)] = &[(0xAD, &[0x8E], 0), (0x81, &[0x91], 0), (0xAF, &[], 100)];

    let display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .with_init_commands(INIT)
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
    assert_eq!(
        *log.borrow(),
        [
            Call::CommandWithData(0xA0, vec![0x60]),
            Call::CommandWithData(0xAD, vec![0x8E]),
            Call::CommandWithData(0x81, vec![0x91]),
            Call::Command(0xAF),
        ]
    );
}

// ---------------------------------------------------------------------------
// Unbuffered: send_pixels / flush_pixels
// ---------------------------------------------------------------------------

#[test]
fn unbuffered_send_pixels() {
    let size = DisplaySize::new(2, 2);
    let mut display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let pixels = [0xF8, 0x00, 0xF8, 0x00, 0xF8, 0x00, 0xF8, 0x00];
    display.set_window(0, 0, 1, 1).unwrap();
    display.send_pixels(&pixels).unwrap();
}

#[test]
fn unbuffered_flush_pixels() {
    let size = DisplaySize::new(2, 2);
    let mut display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let pixels = [0u8; 2 * 2 * 2];
    display.flush_pixels(&pixels).unwrap();
}

#[test]
fn unbuffered_size() {
    let size = DisplaySize::NATIVE;
    let display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let s = display.size();
    assert_eq!(s.width, 96);
    assert_eq!(s.height, 64);
}

// ---------------------------------------------------------------------------
// Buffered: build via .buffered()
// ---------------------------------------------------------------------------

#[test]
fn buffered_build() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    let display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
}

#[test]
fn buffered_custom_init() {
    let log = CallLog::default();
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    static INIT: &[(u8, &[u8], u16)] = &[(0xAD, &[0x8E], 0), (0x81, &[0x91], 0), (0xAF, &[], 100)];

    let display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .with_init_commands(INIT)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
    assert_eq!(
        *log.borrow(),
        [
            Call::CommandWithData(0xA0, vec![0x60]),
            Call::CommandWithData(0xAD, vec![0x8E]),
            Call::CommandWithData(0x81, vec![0x91]),
            Call::Command(0xAF),
        ]
    );
}

// ---------------------------------------------------------------------------
// Buffered: flush
// ---------------------------------------------------------------------------

#[test]
fn buffered_flush() {
    let size = DisplaySize::new(2, 2);
    const FB: usize = 2 * 2 * 2;

    let mut display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display.flush().unwrap();
}

/// An 8x6 buffered display and its call log, cleared after init.
fn buffered_8x6() -> (
    Ssd1331<MockInterface, MockReset, ssd1331::Buffered<Rgb565>>,
    CallLog,
) {
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));
    let display = Ssd1331::builder(
        MockInterface::with_log(&log),
        MockReset,
        DisplaySize::new(8, 6),
    )
    .buffered::<Rgb565>(Framebuffer::heap::<{ 8 * 6 * 2 }>())
    .build(ColorMode::Rgb565, &mut NoDelay)
    .unwrap();
    log.borrow_mut().clear();
    (display, log)
}

/// The window commands for columns `x0..=x1` and rows `y0..=y1`.
fn window(x0: u8, x1: u8, y0: u8, y1: u8) -> [Call; 2] {
    [
        Call::CommandWithData(0x15, vec![x0, x1]),
        Call::CommandWithData(0x75, vec![y0, y1]),
    ]
}

fn red(pixels: usize) -> Call {
    Call::Pixels([0xF8, 0x00].repeat(pixels))
}

#[test]
fn buffered_flush_sends_only_the_changed_columns() {
    let (mut display, log) = buffered_8x6();
    let area = Rectangle::new(Point::new(2, 1), Size::new(4, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    let mut want = window(2, 5, 1, 2).to_vec();
    want.push(red(8));
    assert_eq!(*log.borrow(), want);
}

#[test]
fn buffered_flush_widens_rows_to_whole_words() {
    let (mut display, log) = buffered_8x6();
    let area = Rectangle::new(Point::new(3, 1), Size::new(2, 1));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    let black = [0u8, 0];
    let mut want = window(2, 5, 1, 1).to_vec();
    want.push(Call::Pixels(
        [&black[..], &[0xF8, 0, 0xF8, 0], &black].concat(),
    ));
    assert_eq!(*log.borrow(), want);
}

/// A buffered display `width` wide and `height` tall, and its call log.
fn buffered<const FB: usize>(
    width: u16,
    height: u16,
) -> (
    Ssd1331<MockInterface, MockReset, ssd1331::Buffered<Rgb565>>,
    CallLog,
) {
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));
    let size = DisplaySize::new(width, height);
    let display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
    log.borrow_mut().clear();
    (display, log)
}

#[test]
fn buffered_flush_gathers_rows_into_few_sends() {
    // 120-byte rows: 17 fit the driver's 2048-byte stage.
    let (mut display, log) = buffered::<{ 64 * 40 * 2 }>(64, 40);
    let area = Rectangle::new(Point::new(2, 0), Size::new(60, 40));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    let mut want = vec![
        Call::CommandWithData(0x15, vec![2, 61]),
        Call::CommandWithData(0x75, vec![0, 39]),
    ];
    want.extend([red(17 * 60), red(17 * 60), red(6 * 60)]);
    assert_eq!(*log.borrow(), want);
}

#[test]
fn buffered_flush_sends_whole_rows_as_one_slice() {
    let (mut display, log) = buffered_8x6();
    let area = Rectangle::new(Point::new(-2, 2), Size::new(12, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    let mut want = window(0, 7, 2, 3).to_vec();
    want.push(red(16));
    assert_eq!(*log.borrow(), want);
}

#[test]
fn buffered_flush_bounds_every_draw() {
    let (mut display, log) = buffered_8x6();
    // Two pixels, a clipped fill and a contiguous fill, partly off screen.
    display
        .draw_iter([
            Pixel(Point::new(5, 3), Rgb565::RED),
            Pixel(Point::new(9, 0), Rgb565::RED),
        ])
        .unwrap();
    let area = Rectangle::new(Point::new(3, -1), Size::new(1, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    let area = Rectangle::new(Point::new(2, 4), Size::new(2, 1));
    display.fill_contiguous(&area, [Rgb565::RED; 2]).unwrap();
    display.flush().unwrap();
    let calls = log.borrow();
    assert_eq!(calls[..2], window(2, 5, 0, 4));
    assert_eq!(calls.len(), 3);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 5 * 4 * 2));
}

#[test]
fn buffered_draw_iter_bounds_pixels_in_any_order() {
    let (mut display, log) = buffered_8x6();
    let at = |x, y| Pixel(Point::new(x, y), Rgb565::RED);
    display
        .draw_iter([at(5, 2), at(2, 4), at(4, 1), at(3, 3)])
        .unwrap();
    display.flush().unwrap();
    let calls = log.borrow();
    assert_eq!(calls[..2], window(2, 5, 1, 4));
    assert_eq!(calls.len(), 3);
}

#[test]
fn buffered_draw_iter_bounds_match_the_pixels() {
    let mut seed = 1u32;
    let mut next = |n: i32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as i32 % n
    };
    for _ in 0..2000 {
        let (mut display, log) = buffered_8x6();
        let pixels: Vec<_> = (0..1 + next(8))
            .map(|_| Point::new(next(12) - 2, next(10) - 2))
            .collect();
        display
            .draw_iter(pixels.iter().map(|&p| Pixel(p, Rgb565::RED)))
            .unwrap();
        display.flush().unwrap();
        let on: Vec<_> = pixels
            .iter()
            .filter(|p| (0..8).contains(&p.x) && (0..6).contains(&p.y))
            .collect();
        let calls = log.borrow();
        if on.is_empty() {
            assert!(calls.is_empty(), "{pixels:?}");
            continue;
        }
        let x0 = on.iter().map(|p| p.x).min().unwrap() as u8 & !1;
        let x1 = on.iter().map(|p| p.x).max().unwrap() as u8 | 1;
        let y0 = on.iter().map(|p| p.y).min().unwrap() as u8;
        let y1 = on.iter().map(|p| p.y).max().unwrap() as u8;
        // Rows are sent as drawn.
        assert_eq!(calls[..2], window(x0, x1, y0, y1), "{pixels:?}");
    }
}

#[test]
fn buffered_marked_rows_flush_whole() {
    let (mut display, log) = buffered_8x6();
    display.mark_dirty(4, 5);
    display.flush().unwrap();
    let calls = log.borrow();
    assert_eq!(calls[..2], window(0, 7, 4, 5));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 2 * 8 * 2));
    assert_eq!(calls.len(), 3);
}

// ---------------------------------------------------------------------------
// Buffered: hard_reset
// ---------------------------------------------------------------------------

#[test]
fn buffered_hard_reset() {
    let size = DisplaySize::new(2, 2);
    const FB: usize = 2 * 2 * 2;

    let mut display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display.hard_reset().unwrap();
}

// ---------------------------------------------------------------------------
// Buffered: set_window
// ---------------------------------------------------------------------------

#[test]
fn buffered_set_window() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    let mut display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display.set_window(0, 0, 3, 3).unwrap();
}

// ---------------------------------------------------------------------------
// Command constants
// ---------------------------------------------------------------------------

#[test]
fn command_values() {
    assert_eq!(commands::SET_COLUMN_ADDRESS, 0x15);
    assert_eq!(commands::SET_ROW_ADDRESS, 0x75);
    assert_eq!(commands::MASTER_CURRENT, 0x87);
    assert_eq!(commands::SET_REMAP, 0xA0);
    assert_eq!(commands::SET_MASTER_CONFIGURATION, 0xAD);
    assert_eq!(commands::DISPLAY_OFF, 0xAE);
    assert_eq!(commands::DISPLAY_ON, 0xAF);
    assert_eq!(commands::SET_PHASE_PERIODS, 0xB1);
    assert_eq!(commands::SET_DISPLAY_CLOCK, 0xB3);
    assert_eq!(commands::SET_PRECHARGE_VOLTAGE, 0xBB);
    assert_eq!(commands::SET_VCOMH, 0xBE);
}

// ---------------------------------------------------------------------------
// Orientation
// ---------------------------------------------------------------------------

#[test]
fn portrait_windows_swap_columns_and_rows() {
    let log = CallLog::default();
    let mut display = Ssd1331::builder(
        MockInterface::with_log(&log),
        MockReset,
        DisplaySize::new(64, 96),
    )
    .with_remap(remap::VERTICAL | remap::REVERSE_COLUMNS | remap::SPLIT_COM)
    .buffered::<Rgb565>(Framebuffer::heap::<{ 64 * 96 * 2 }>())
    .build(ColorMode::Rgb565, &mut NoDelay)
    .unwrap();
    assert_eq!(log.borrow()[0], Call::CommandWithData(0xA0, vec![0x63]));
    log.borrow_mut().clear();
    let area = Rectangle::new(Point::new(2, 70), Size::new(4, 20));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    display.flush().unwrap();
    assert_eq!(
        *log.borrow(),
        [
            Call::CommandWithData(0x15, vec![70, 89]),
            Call::CommandWithData(0x75, vec![2, 5]),
            red(80),
        ]
    );
}

#[test]
fn set_remap_keeps_the_color_format() {
    let (mut display, log) = buffered_8x6();
    display.set_remap(0x80 | remap::REVERSE_ROWS).unwrap();
    assert_eq!(*log.borrow(), [Call::CommandWithData(0xA0, vec![0x50])]);
}

#[test]
fn set_remap_switches_the_windows() {
    let (mut display, log) = buffered_8x6();
    display.set_remap(remap::VERTICAL).unwrap();
    log.borrow_mut().clear();
    display.set_window(1, 2, 3, 5).unwrap();
    assert_eq!(*log.borrow(), window(2, 5, 1, 3));
}

#[test]
fn set_remap_rejects_an_orientation_the_size_does_not_fit() {
    let (mut display, log) = buffered::<{ 96 * 64 * 2 }>(96, 64);
    assert!(matches!(
        display.set_remap(remap::VERTICAL),
        Err(DriverError::InvalidConfiguration(_))
    ));
    assert!(log.borrow().is_empty());
    // The windows are still those of a landscape display.
    display.set_window(0, 0, 95, 63).unwrap();
    assert_eq!(*log.borrow(), window(0, 95, 0, 63));
}

#[test]
fn set_window_rejects_windows_outside_the_display() {
    let (mut display, log) = buffered_8x6();
    for (x0, y0, x1, y1) in [(0, 0, 8, 5), (0, 0, 7, 6), (0, 0, 256, 0), (3, 0, 2, 0)] {
        assert!(matches!(
            display.set_window(x0, y0, x1, y1),
            Err(DriverError::InvalidConfiguration(_))
        ));
    }
    assert!(log.borrow().is_empty());
}

// ---------------------------------------------------------------------------
// Brightness
// ---------------------------------------------------------------------------

#[test]
fn set_contrast_sets_each_color() {
    let (mut display, log) = buffered_8x6();
    display.set_contrast(1, 2, 3).unwrap();
    assert_eq!(
        *log.borrow(),
        [
            Call::CommandWithData(0x81, vec![1]),
            Call::CommandWithData(0x82, vec![2]),
            Call::CommandWithData(0x83, vec![3]),
        ]
    );
}

#[test]
fn set_master_current_stops_at_15() {
    let (mut display, log) = buffered_8x6();
    display.set_master_current(6).unwrap();
    display.set_master_current(200).unwrap();
    assert_eq!(
        *log.borrow(),
        [
            Call::CommandWithData(0x87, vec![6]),
            Call::CommandWithData(0x87, vec![15]),
        ]
    );
}

// ---------------------------------------------------------------------------
// Unbuffered DrawTarget (.unbuffered::<COLOR>())
// ---------------------------------------------------------------------------

#[test]
fn unbuffered_draw_target_build() {
    let size = DisplaySize::new(4, 4);
    let display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
}

#[test]
fn unbuffered_draw_target_fill_solid() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    let area = Rectangle::new(Point::new(1, 1), Size::new(2, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();

    let calls = log.borrow();

    assert!(
        calls.len() >= 3,
        "expected at least 3 calls, got {}",
        calls.len()
    );

    assert!(matches!(&calls[0], Call::CommandWithData(0x15, _)));
    assert!(matches!(&calls[1], Call::CommandWithData(0x75, _)));

    // 2 rows of pixels (2 pixels x 2 bytes = 4 bytes each)
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 4));
    assert!(matches!(&calls[3], Call::Pixels(p) if p.len() == 4));

    // Verify pixel data is red (0xF800 big-endian)
    if let Call::Pixels(ref data) = calls[2] {
        assert_eq!(data, &[0xF8, 0x00, 0xF8, 0x00]);
    }
}

#[test]
fn unbuffered_draw_target_clear() {
    let size = DisplaySize::new(2, 2);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.clear(Rgb565::BLACK).unwrap();

    let calls = log.borrow();
    assert_eq!(calls.len(), 4);
    if let Call::Pixels(ref data) = calls[2] {
        assert_eq!(data, &[0x00, 0x00, 0x00, 0x00]);
    }
}

#[test]
fn unbuffered_draw_target_draw_iter_single_pixel() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    let pixel = Pixel(Point::new(2, 3), Rgb565::BLUE);
    display.draw_iter([pixel]).unwrap();

    let calls = log.borrow();
    assert_eq!(calls.len(), 3);

    if let Call::CommandWithData(0x15, ref data) = calls[0] {
        assert_eq!(data, &[2, 2]);
    } else {
        panic!("expected the columns");
    }

    if let Call::CommandWithData(0x75, ref data) = calls[1] {
        assert_eq!(data, &[3, 3]);
    } else {
        panic!("expected the rows");
    }

    if let Call::Pixels(ref data) = calls[2] {
        assert_eq!(data, &[0x00, 0x1F]);
    }
}

#[test]
fn unbuffered_draw_target_skips_out_of_bounds() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    let pixel = Pixel(Point::new(10, 10), Rgb565::RED);
    display.draw_iter([pixel]).unwrap();

    assert!(
        log.borrow().is_empty(),
        "out-of-bounds pixel should not send anything"
    );
}

#[test]
fn unbuffered_draw_target_fill_contiguous() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    let area = Rectangle::new(Point::new(0, 0), Size::new(2, 2));
    let colors = [Rgb565::RED, Rgb565::GREEN, Rgb565::BLUE, Rgb565::WHITE];
    display.fill_contiguous(&area, colors).unwrap();

    let calls = log.borrow();
    assert_eq!(calls.len(), 4);

    if let Call::Pixels(ref data) = calls[2] {
        assert_eq!(data.len(), 4);
        assert_eq!(data[0..2], [0xF8, 0x00]);
        assert_eq!(data[2..4], [0x07, 0xE0]);
    }

    if let Call::Pixels(ref data) = calls[3] {
        assert_eq!(data[0..2], [0x00, 0x1F]);
        assert_eq!(data[2..4], [0xFF, 0xFF]);
    }
}

#[test]
fn unbuffered_draw_target_embedded_graphics_rect() {
    let size = DisplaySize::new(8, 8);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();

    Rectangle::new(Point::new(2, 2), Size::new(3, 3))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
        .draw(&mut display)
        .unwrap();

    let calls = log.borrow();
    assert!(calls.len() >= 3);
    assert!(matches!(&calls[0], Call::CommandWithData(0x15, _)));
    assert!(matches!(&calls[1], Call::CommandWithData(0x75, _)));
}

// ---------------------------------------------------------------------------
// Dirty region tracking
// ---------------------------------------------------------------------------

#[test]
fn flush_skips_when_clean() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    assert!(
        log.borrow().is_empty(),
        "flush on clean display should be a no-op"
    );
}

#[test]
fn flush_sends_only_the_dirty_rectangle() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let area = Rectangle::new(Point::new(2, 1), Size::new(2, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x15, d) if d == &[2, 3]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x75, d) if d == &[1, 2]));
    assert_eq!(calls.len(), 3);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 2 * 2 * 2));
}

#[test]
fn flush_resets_dirty_after_flush() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 0), Size::new(2, 2)),
            Rgb565::RED,
        )
        .unwrap();
    display.flush().unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();
    assert!(
        log.borrow().is_empty(),
        "second flush should be a no-op after reset"
    );
}

#[test]
fn clear_marks_entire_display_dirty() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display.clear(Rgb565::BLACK).unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x15, d) if d == &[0, 3]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x75, d) if d == &[0, 3]));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 32));
}

#[test]
fn draw_iter_tracks_the_dirty_rectangle() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display
        .draw_iter([
            Pixel(Point::new(0, 1), Rgb565::RED),
            Pixel(Point::new(0, 3), Rgb565::BLUE),
        ])
        .unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    // Column 0, widened to a whole word
    assert!(matches!(&calls[0], Call::CommandWithData(0x15, d) if d == &[0, 1]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x75, d) if d == &[1, 3]));
    assert_eq!(calls.len(), 3);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 3 * 2 * 2));
}

#[test]
fn multiple_draws_expand_the_dirty_rectangle() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 0), Size::new(1, 1)),
            Rgb565::RED,
        )
        .unwrap();
    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 3), Size::new(1, 1)),
            Rgb565::BLUE,
        )
        .unwrap();

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    // Column 0, widened to a whole word
    assert!(matches!(&calls[0], Call::CommandWithData(0x15, d) if d == &[0, 1]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x75, d) if d == &[0, 3]));
    assert_eq!(calls.len(), 3);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 4 * 2 * 2));
}

#[test]
fn full_flush_sends_everything() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 2), Size::new(1, 1)),
            Rgb565::RED,
        )
        .unwrap();

    log.borrow_mut().clear();
    display.full_flush().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x15, d) if d == &[0, 3]));
    assert!(matches!(&calls[1], Call::CommandWithData(0x75, d) if d == &[0, 3]));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 32));
}

#[test]
fn partial_flush_sends_rows_directly() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.partial_flush(1, 2, 1, 2).unwrap();

    let calls = log.borrow();
    assert_eq!(calls.len(), 4);
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 4));
    assert!(matches!(&calls[3], Call::Pixels(p) if p.len() == 4));
}

#[test]
fn mark_dirty_for_direct_framebuffer_writes() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    let fb = display.framebuffer_mut();
    fb[0] = 0xFF;
    display.mark_dirty(2, 3);

    log.borrow_mut().clear();
    display.flush().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[1], Call::CommandWithData(0x75, d) if d == &[2, 3]));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 16));
}

#[test]
fn is_clean_reflects_state() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    let mut display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    assert!(display.is_clean());

    display
        .fill_solid(
            &Rectangle::new(Point::new(0, 0), Size::new(1, 1)),
            Rgb565::RED,
        )
        .unwrap();
    assert!(!display.is_clean());

    display.flush().unwrap();
    assert!(display.is_clean());
}

// ---------------------------------------------------------------------------
// Double-buffered
// ---------------------------------------------------------------------------

#[test]
fn double_buffered_build() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;

    let display = Ssd1331::builder(MockInterface::new(), MockReset, size)
        .double_buffered::<Rgb565>(Framebuffer::heap::<FB>(), Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(display.is_ok());
}

#[test]
fn double_buffered_swap_and_flush() {
    let size = DisplaySize::new(4, 4);
    const FB: usize = 4 * 4 * 2;
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .double_buffered::<Rgb565>(Framebuffer::heap::<FB>(), Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    // Draw to back buffer
    display.clear(Rgb565::RED).unwrap();

    // Swap and flush front
    display.swap_buffers();
    log.borrow_mut().clear();
    display.flush_front().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::CommandWithData(0x15, _)));
    assert!(matches!(&calls[1], Call::CommandWithData(0x75, _)));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 32));
}

// ---------------------------------------------------------------------------
// Read-back
// ---------------------------------------------------------------------------

#[test]
fn decode_inverts_encode() {
    let mut buf = [0u8; 2];
    for c in [
        Rgb565::RED,
        Rgb565::new(5, 37, 19),
        Rgb565::WHITE,
        Rgb565::BLACK,
    ] {
        c.encode(&mut buf);
        assert_eq!(Rgb565::decode(&buf), c);
    }
}

#[test]
fn buffered_reads_back_what_was_drawn() {
    let (mut display, _log) = buffered_8x6();
    let area = Rectangle::new(Point::new(2, 1), Size::new(4, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    Pixel(Point::new(7, 5), Rgb565::GREEN)
        .draw(&mut display)
        .unwrap();

    assert_eq!(display.read_pixel(Point::new(2, 1)), Some(Rgb565::RED));
    assert_eq!(display.read_pixel(Point::new(7, 5)), Some(Rgb565::GREEN));
    assert_eq!(display.read_pixel(Point::new(0, 0)), Some(Rgb565::BLACK));
    assert_eq!(display.read_pixel(Point::new(8, 0)), None);

    let mut out = [Rgb565::BLUE; 4];
    let n = display.read_area(&Rectangle::new(Point::new(5, 2), Size::new(4, 1)), &mut out);
    assert_eq!(n, 3);
    assert_eq!(
        out,
        [Rgb565::RED, Rgb565::BLACK, Rgb565::BLACK, Rgb565::BLUE]
    );
}

#[test]
fn double_buffered_reads_back_the_frame_being_drawn() {
    const FB: usize = 4 * 4 * 2;
    let mut display = Ssd1331::builder(MockInterface::new(), MockReset, DisplaySize::new(4, 4))
        .double_buffered::<Rgb565>(Framebuffer::heap::<FB>(), Framebuffer::heap::<FB>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
    display.clear(Rgb565::RED).unwrap();
    assert_eq!(display.read_pixel(Point::new(3, 3)), Some(Rgb565::RED));
}

// ---------------------------------------------------------------------------
// Power management
// ---------------------------------------------------------------------------

#[test]
fn display_on_off() {
    let size = DisplaySize::new(4, 4);
    let log: CallLog = std::rc::Rc::new(RefCell::new(Vec::new()));

    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();

    log.borrow_mut().clear();
    display.display_off().unwrap();
    display.display_on().unwrap();

    let calls = log.borrow();
    assert!(matches!(&calls[0], Call::Command(0xAE)));
    assert!(matches!(&calls[1], Call::Command(0xAF)));
}

// ---------------------------------------------------------------------------
// Drawing past the left and top edges
// ---------------------------------------------------------------------------

/// 5x5 areas with nothing on an 8x6 display, one past each edge, and an
/// empty one on it.
fn invisible_areas() -> [Rectangle; 5] {
    let size = Size::new(5, 5);
    [
        Rectangle::new(Point::new(-10, 1), size),
        Rectangle::new(Point::new(1, -10), size),
        Rectangle::new(Point::new(10, 1), size),
        Rectangle::new(Point::new(1, 10), size),
        Rectangle::new(Point::zero(), Size::zero()),
    ]
}

fn double_buffered_8x6() -> Ssd1331<MockInterface, MockReset, ssd1331::DoubleBuffered<Rgb565>> {
    Ssd1331::builder(MockInterface::new(), MockReset, DisplaySize::new(8, 6))
        .double_buffered::<Rgb565>(
            Framebuffer::heap::<{ 8 * 6 * 2 }>(),
            Framebuffer::heap::<{ 8 * 6 * 2 }>(),
        )
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap()
}

#[test]
fn buffered_fill_solid_ignores_invisible_areas() {
    for area in invisible_areas() {
        let (mut display, _) = buffered_8x6();
        display.fill_solid(&area, Rgb565::RED).unwrap();
        assert!(display.is_clean(), "{area:?}");
        assert!(display.framebuffer().iter().all(|&b| b == 0), "{area:?}");
    }
}

#[test]
fn double_buffered_fill_solid_ignores_invisible_areas() {
    for area in invisible_areas() {
        let mut display = double_buffered_8x6();
        display.fill_solid(&area, Rgb565::RED).unwrap();
        assert!(
            display.back_buffer_mut().iter().all(|&b| b == 0),
            "{area:?}"
        );
    }
}

#[test]
fn unbuffered_fill_solid_ignores_invisible_areas() {
    for area in invisible_areas() {
        let log = CallLog::default();
        let mut display = Ssd1331::builder(
            MockInterface::with_log(&log),
            MockReset,
            DisplaySize::new(8, 6),
        )
        .unbuffered::<Rgb565>()
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
        log.borrow_mut().clear();
        display.fill_solid(&area, Rgb565::RED).unwrap();
        assert!(log.borrow().is_empty(), "{area:?}");
    }
}

#[test]
fn double_buffered_fill_contiguous_ignores_invisible_areas() {
    for area in invisible_areas() {
        let mut display = double_buffered_8x6();
        display.fill_contiguous(&area, [Rgb565::RED; 25]).unwrap();
        assert!(
            display.back_buffer_mut().iter().all(|&b| b == 0),
            "{area:?}"
        );
    }
}

#[test]
fn double_buffered_fill_contiguous_clips_to_the_display() {
    // Hangs over each corner in turn; every source pixel is distinct.
    for top_left in [
        Point::new(-2, -3),
        Point::new(5, -3),
        Point::new(-2, 3),
        Point::new(5, 3),
    ] {
        let area = Rectangle::new(top_left, Size::new(5, 5));
        let color = |i: usize| Rgb565::new(i as u8 + 1, 0, 0);
        let mut want = [0u8; 8 * 6 * 2];
        for (i, p) in area.points().enumerate() {
            if (0..8).contains(&p.x) && (0..6).contains(&p.y) {
                let at = (p.y * 8 + p.x) as usize * 2;
                color(i).encode(&mut want[at..at + 2]);
            }
        }
        let mut display = double_buffered_8x6();
        display.fill_contiguous(&area, (0..25).map(color)).unwrap();
        assert_eq!(display.back_buffer_mut(), want, "{area:?}");
    }
}

// ---------------------------------------------------------------------------
// Configurations build() must reject
// ---------------------------------------------------------------------------

/// Asserts that a build fails as misconfigured, before touching the panel.
macro_rules! assert_rejected {
    ($mode:expr, $($buffering:tt)*) => {{
        let log = CallLog::default();
        let result = Ssd1331::builder(
            MockInterface::with_log(&log),
            MockReset,
            DisplaySize::new(8, 6),
        )
        .$($buffering)*
        .build($mode, &mut NoDelay);
        assert!(matches!(
            result,
            Err(DriverError::InvalidConfiguration(_))
        ));
        assert!(log.borrow().is_empty());
    }};
}

/// A color of one byte, which no color mode takes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct OneByte;

impl PixelColor for OneByte {
    type Raw = RawU8;
}

impl Ssd1331Color for OneByte {
    const BYTES_PER_PIXEL: usize = 1;

    fn encode(self, out: &mut [u8]) {
        out[0] = 0;
    }

    fn decode(_: &[u8]) -> Self {
        Self
    }
}

#[test]
fn build_rejects_a_color_the_color_mode_does_not_match() {
    // Big enough for any format, so only the color can be at fault.
    const FB: usize = 8 * 6 * 3;
    let mode = || ColorMode::Rgb565;
    assert_rejected!(mode(), unbuffered::<OneByte>());
    assert_rejected!(mode(), buffered::<OneByte>(Framebuffer::heap::<FB>()));
    assert_rejected!(
        mode(),
        double_buffered::<OneByte>(Framebuffer::heap::<FB>(), Framebuffer::heap::<FB>())
    );
}

#[test]
fn build_rejects_sizes_the_controller_does_not_have() {
    let landscape = remap::SPLIT_COM;
    let portrait = landscape | remap::VERTICAL;
    for (width, height, value, fits) in [
        (96, 64, landscape, true),
        (64, 96, portrait, true),
        (64, 96, landscape, false),
        (96, 64, portrait, false),
        (97, 64, landscape, false),
        (96, 65, landscape, false),
        (0, 64, landscape, false),
        (96, 0, landscape, false),
    ] {
        let log = CallLog::default();
        let size = DisplaySize::new(width, height);
        let result = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
            .with_remap(value)
            .build(ColorMode::Rgb565, &mut NoDelay);
        assert_eq!(result.is_ok(), fits, "{width}x{height}, {value:#x}");
        assert_eq!(log.borrow().is_empty(), !fits);
    }
}

#[test]
fn build_rejects_a_framebuffer_smaller_than_the_display() {
    const FB: usize = 8 * 6 * 2;
    const SHORT: usize = FB - 1;
    let mode = || ColorMode::Rgb565;
    assert_rejected!(mode(), buffered::<Rgb565>(Framebuffer::heap::<SHORT>()));
    assert_rejected!(
        mode(),
        double_buffered::<Rgb565>(Framebuffer::heap::<SHORT>(), Framebuffer::heap::<FB>())
    );
    assert_rejected!(
        mode(),
        double_buffered::<Rgb565>(Framebuffer::heap::<FB>(), Framebuffer::heap::<SHORT>())
    );
}

// ---------------------------------------------------------------------------
// Rows and framebuffers past the display
// ---------------------------------------------------------------------------

#[test]
fn mark_dirty_ignores_rows_past_the_display() {
    let (mut display, log) = buffered_8x6();
    display.mark_dirty(6, 9);
    display.mark_dirty(500, 600);
    assert!(display.is_clean());
    display.flush().unwrap();
    assert!(log.borrow().is_empty());
}

#[test]
fn mark_dirty_clips_to_the_last_row() {
    let (mut display, log) = buffered_8x6();
    display.mark_dirty(4, u16::MAX);
    display.flush().unwrap();
    let calls = log.borrow();
    assert_eq!(calls[..2], window(0, 7, 4, 5));
    assert!(matches!(&calls[2], Call::Pixels(p) if p.len() == 2 * 8 * 2));
}

#[test]
fn mark_dirty_ignores_an_empty_band() {
    let (mut display, log) = buffered_8x6();
    display.mark_dirty(3, 2);
    assert!(display.is_clean());
    // Nor does it stretch what is already marked.
    display.mark_dirty(4, 5);
    display.mark_dirty(1, 0);
    display.flush().unwrap();
    assert_eq!(log.borrow()[..2], window(0, 7, 4, 5));
}

#[test]
fn whole_frame_flushes_send_one_frame_of_a_larger_framebuffer() {
    const FRAME: usize = 8 * 6 * 2;
    const BIG: usize = FRAME + 32;
    let size = DisplaySize::new(8, 6);
    let sent = |log: &CallLog| -> usize {
        let calls = log.take();
        calls
            .iter()
            .map(|c| if let Call::Pixels(p) = c { p.len() } else { 0 })
            .sum()
    };

    let log = CallLog::default();
    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .buffered::<Rgb565>(Framebuffer::heap::<BIG>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
    display.full_flush().unwrap();
    assert_eq!(sent(&log), FRAME);

    let log = CallLog::default();
    let mut display = Ssd1331::builder(MockInterface::with_log(&log), MockReset, size)
        .double_buffered::<Rgb565>(Framebuffer::heap::<BIG>(), Framebuffer::heap::<BIG>())
        .build(ColorMode::Rgb565, &mut NoDelay)
        .unwrap();
    display.flush().unwrap();
    assert_eq!(sent(&log), FRAME);
    display.flush_front().unwrap();
    assert_eq!(sent(&log), FRAME);
}

// ---------------------------------------------------------------------------
// Async flush
// ---------------------------------------------------------------------------

/// Polls `future` to its end, at most `polls` times.
fn run<F: Future>(future: F, polls: usize) -> Option<F::Output> {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    (0..polls).find_map(|_| match future.as_mut().poll(&mut cx) {
        Poll::Ready(output) => Some(output),
        Poll::Pending => None,
    })
}

/// The pixels of the log, and the window they went to.
fn sent(log: &CallLog) -> (Vec<Call>, Vec<u8>) {
    let (mut window, mut bytes) = (Vec::new(), Vec::new());
    for call in log.take() {
        match call {
            Call::Pixels(p) => bytes.extend(p),
            call => window.push(call),
        }
    }
    (window, bytes)
}

#[test]
fn async_flush_sends_each_changed_pixel() {
    const FB: usize = 96 * 64 * 2;
    for (x, y, w, h) in [
        (0, 0, 96, 64),
        (0, 5, 96, 3),
        (7, 3, 1, 1),
        (95, 63, 1, 1),
        (3, 2, 90, 60),
        (1, 0, 95, 64),
    ] {
        let (mut display, log) = buffered::<FB>(96, 64);
        let area = Rectangle::new(Point::new(x, y), Size::new(w, h));
        let color = |p: Point| Rgb565::new(p.x as u8 & 31, p.y as u8 & 63, 9);
        display
            .fill_contiguous(&area, area.points().map(color))
            .unwrap();
        run(display.flush_async(), 100).unwrap().unwrap();
        let (commands, bytes) = sent(&log);
        let (x0, y0) = (x as u8, y as u8);
        let (x1, y1) = (x0 + w as u8 - 1, y0 + h as u8 - 1);
        assert_eq!(commands, window(x0, x1, y0, y1));
        let mut want = vec![0; (w * h * 2) as usize];
        for (px, p) in want.chunks_mut(2).zip(area.points()) {
            color(p).encode(px);
        }
        assert_eq!(bytes, want, "{area:?}");
        assert!(display.is_clean());
        run(display.flush_async(), 1).unwrap().unwrap();
        assert!(log.borrow().is_empty());
    }
}

#[test]
fn a_dropped_async_flush_is_sent_again() {
    let (mut display, log) = buffered_8x6();
    display.clear(Rgb565::RED).unwrap();
    // Both window commands, and then waiting to send the pixels.
    assert!(run(display.flush_async(), 3).is_none());
    assert!(!display.is_clean());
    log.borrow_mut().clear();
    run(display.flush_async(), 100).unwrap().unwrap();
    let mut want = window(0, 7, 0, 5).to_vec();
    want.push(red(8 * 6));
    assert_eq!(*log.borrow(), want);
}

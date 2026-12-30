//! SSD1331 command set.
//!
//! Reference: SSD1331 Datasheet Rev 1.2, Solomon Systech, November 2007.
//!
//! Section and page numbers are the datasheet's. It gives the commands no short
//! names, so these follow its descriptions. The command table is in section 8,
//! from page 28.
//!
//! D/C# is low for a command and for all its parameters.

// ---------------------------------------------------------------------------
// Address window (Section 9.1)
// ---------------------------------------------------------------------------

/// Set Column Address (Section 9.1.1, p.35).
/// Parameters: start and end column, 0 to 95. Moves the write position to the
/// start.
pub const SET_COLUMN_ADDRESS: u8 = 0x15;

/// Set Row Address (Section 9.1.2, p.35).
/// Parameters: start and end row, 0 to 63. Moves the write position to the start.
pub const SET_ROW_ADDRESS: u8 = 0x75;

// ---------------------------------------------------------------------------
// Brightness (Section 9.1)
// ---------------------------------------------------------------------------

/// Set Contrast for Color A (Section 9.1.3, p.36). 0x80 after a reset.
pub const SET_CONTRAST_A: u8 = 0x81;

/// Set Contrast for Color B (Section 9.1.3, p.36). 0x80 after a reset.
pub const SET_CONTRAST_B: u8 = 0x82;

/// Set Contrast for Color C (Section 9.1.3, p.36). 0x80 after a reset.
pub const SET_CONTRAST_C: u8 = 0x83;

/// Master Current Control (Section 9.1.4, p.36).
/// Parameter: 0 to 15, for 1/16 to 16/16 of the current. 15 after a reset.
pub const MASTER_CURRENT: u8 = 0x87;

/// Set Second Pre-charge Speed for Color A (Section 9.1.5, p.37).
///
/// The controller needs all three speeds, one after the other:
/// this, [`SET_PRECHARGE_SPEED_B`] and [`SET_PRECHARGE_SPEED_C`]. The datasheet
/// suggests starting from the contrast values.
pub const SET_PRECHARGE_SPEED_A: u8 = 0x8A;

/// Set Second Pre-charge Speed for Color B (Section 9.1.5, p.37). See
/// [`SET_PRECHARGE_SPEED_A`].
pub const SET_PRECHARGE_SPEED_B: u8 = 0x8B;

/// Set Second Pre-charge Speed for Color C (Section 9.1.5, p.37). See
/// [`SET_PRECHARGE_SPEED_A`].
pub const SET_PRECHARGE_SPEED_C: u8 = 0x8C;

// ---------------------------------------------------------------------------
// Panel setup (Section 9.1)
// ---------------------------------------------------------------------------

/// Set Re-map and Data Format (Section 9.1.6, p.37).
/// Parameter: the bits in [`remap`].
///
/// Change it with [`Ssd1331::set_remap`](crate::Ssd1331::set_remap), which keeps
/// the driver's windows in step.
pub const SET_REMAP: u8 = 0xA0;

/// Set Display Start Line (Section 9.1.7, p.42). Parameter: 0 to 63.
pub const SET_START_LINE: u8 = 0xA1;

/// Set Display Offset (Section 9.1.8, p.42). Parameter: 0 to 63.
pub const SET_DISPLAY_OFFSET: u8 = 0xA2;

/// Normal Display (Section 9.1.9, p.45)
pub const NORMAL_DISPLAY: u8 = 0xA4;

/// Entire Display ON, whatever the RAM holds (Section 9.1.9, p.45)
pub const ALL_PIXELS_ON: u8 = 0xA5;

/// Entire Display OFF, whatever the RAM holds (Section 9.1.9, p.45)
pub const ALL_PIXELS_OFF: u8 = 0xA6;

/// Inverse Display (Section 9.1.9, p.45). [`NORMAL_DISPLAY`] ends it.
pub const INVERSE_DISPLAY: u8 = 0xA7;

/// Set Multiplex Ratio (Section 9.1.10, p.45).
/// Parameter: the number of rows minus 1, from 15 to 63. 63 after a reset.
pub const SET_MULTIPLEX_RATIO: u8 = 0xA8;

/// Dim Mode Setting (Section 9.1.11, p.45).
/// Parameters: 0x00, contrast of colors A, B and C, pre-charge voltage (0 to 31).
/// [`DISPLAY_ON_DIM`] uses them.
pub const SET_DIM_MODE: u8 = 0xAB;

/// Set Master Configuration (Section 9.1.12, p.45).
/// Parameter: [`MASTER_CONFIGURATION_EXTERNAL_VCC`]. Takes effect at
/// [`DISPLAY_ON`].
pub const SET_MASTER_CONFIGURATION: u8 = 0xAD;

/// The only valid parameter of [`SET_MASTER_CONFIGURATION`]. It must be sent after
/// every reset.
pub const MASTER_CONFIGURATION_EXTERNAL_VCC: u8 = 0x8E;

/// Power Save Mode (Section 9.1.14, p.46).
/// Parameter: 0x1A enables it, 0x0B disables it. Enabled after a reset.
pub const POWER_SAVE_MODE: u8 = 0xB0;

/// Phase 1 and 2 Period Adjustment (Section 9.1.15, p.46).
/// Parameter: phase 1 in bits 3 to 0 and phase 2 in bits 7 to 4, 1 to 15 each.
/// 0x74 after a reset.
pub const SET_PHASE_PERIODS: u8 = 0xB1;

/// Set Display Clock Divide Ratio and Oscillator Frequency (Section 9.1.16,
/// p.46).
/// Parameter: the divide ratio minus 1 in bits 3 to 0, and the frequency in bits
/// 7 to 4. 0xD0 after a reset.
pub const SET_DISPLAY_CLOCK: u8 = 0xB3;

/// Set Gray Scale Table (Section 9.1.17, p.46).
/// Parameters: 32 pulse widths, up to 125 each.
pub const SET_GRAY_SCALE_TABLE: u8 = 0xB8;

/// Enable Linear Gray Scale Table (Section 9.1.18, p.47)
pub const LINEAR_GRAY_SCALE_TABLE: u8 = 0xB9;

/// Set Pre-charge Voltage (Section 9.1.19, p.47).
/// Parameter: the level in bits 5 to 1, from 0x00 (0.10 x VCC) to 0x3E
/// (0.50 x VCC). 0x3E after a reset.
pub const SET_PRECHARGE_VOLTAGE: u8 = 0xBB;

/// Set VCOMH Voltage (Section 9.1.20, p.47).
/// Parameter: 0x00 (0.44 x VCC), 0x10 (0.52), 0x20 (0.61), 0x30 (0.71) or 0x3E
/// (0.83). 0x3E after a reset.
pub const SET_VCOMH: u8 = 0xBE;

// ---------------------------------------------------------------------------
// Display on and off (Section 9.1.13)
// ---------------------------------------------------------------------------

/// Display ON in dim mode (Section 9.1.13, p.45). See [`SET_DIM_MODE`].
pub const DISPLAY_ON_DIM: u8 = 0xAC;

/// Display OFF, the sleep mode (Section 9.1.13, p.45)
pub const DISPLAY_OFF: u8 = 0xAE;

/// Display ON in normal mode (Section 9.1.13, p.45). The panel lights up 100 ms
/// later.
pub const DISPLAY_ON: u8 = 0xAF;

// ---------------------------------------------------------------------------
// Other (Section 9.1)
// ---------------------------------------------------------------------------

/// No Operation (Section 9.1.21, p.47)
pub const NOP: u8 = 0xE3;

/// Set Command Lock (Section 9.1.22, p.47).
/// Parameter: 0x16 makes the controller ignore everything but this command, 0x12
/// ends that.
pub const SET_COMMAND_LOCK: u8 = 0xFD;

// ---------------------------------------------------------------------------
// Graphic acceleration (Section 9.2)
//
// These change the controller's RAM, not the driver's framebuffer.
// ---------------------------------------------------------------------------

/// Draw Line (Section 9.2.1, p.48).
/// Parameters: start column and row, end column and row, color C, B and A.
pub const DRAW_LINE: u8 = 0x21;

/// Draw Rectangle (Section 9.2.2, p.48).
/// Parameters: start column and row, end column and row, outline color C, B and
/// A, fill color C, B and A. [`FILL_ENABLE`] turns the fill on.
pub const DRAW_RECTANGLE: u8 = 0x22;

/// Copy (Section 9.2.3, p.49).
/// Parameters: start column and row, end column and row, new start column and row.
pub const COPY: u8 = 0x23;

/// Dim Window (Section 9.2.4, p.49).
/// Parameters: start column and row, end column and row.
pub const DIM_WINDOW: u8 = 0x24;

/// Clear Window (Section 9.2.5, p.50).
/// Parameters: start column and row, end column and row.
pub const CLEAR_WINDOW: u8 = 0x25;

/// Fill Enable/Disable (Section 9.2.6, p.50).
/// Parameter: bit 0 fills rectangles, bit 4 inverts the colors of copies.
pub const FILL_ENABLE: u8 = 0x26;

/// Continuous Horizontal and Vertical Scrolling Setup (Section 9.2.7, p.51).
/// Parameters: columns per step, first row, number of rows, rows per step, and
/// 0 to 3 for a step every 6, 10, 100 or 200 frames.
pub const SETUP_SCROLLING: u8 = 0x27;

/// Deactivate Scrolling (Section 9.2.8, p.51). Send the picture again after it.
pub const DEACTIVATE_SCROLLING: u8 = 0x2E;

/// Activate Scrolling (Section 9.2.9, p.51)
pub const ACTIVATE_SCROLLING: u8 = 0x2F;

/// Bits of the [`SET_REMAP`] parameter (Section 9.1.6, p.37).
pub mod remap {
    /// Write down the columns instead of along the rows, for portrait displays.
    pub const VERTICAL: u8 = 1 << 0;
    /// Map column 0 to the last segment: mirrors left and right.
    pub const REVERSE_COLUMNS: u8 = 1 << 1;
    /// Swap colors A and C, for panels that show red as blue.
    pub const BGR: u8 = 1 << 2;
    /// Swap the left and right COM pins. Depends on how the panel is wired.
    pub const SWAP_COM_SIDES: u8 = 1 << 3;
    /// Scan from the last COM to the first: mirrors top and bottom.
    pub const REVERSE_ROWS: u8 = 1 << 4;
    /// Odd rows on one side and even rows on the other. Depends on how the panel
    /// is wired.
    pub const SPLIT_COM: u8 = 1 << 5;
    /// 65k colors, two bytes per pixel. The driver sets it.
    pub const RGB565: u8 = 1 << 6;
}

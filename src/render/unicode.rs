//! UTF-8 rendering, with 2 pixels per symbol.

use crate::render::{Canvas as RenderCanvas, Color, Pixel};

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

const CODEPAGE: [&str; 4] = [" ", "\u{2584}", "\u{2580}", "\u{2588}"];

/// An image pixel for UTF-8 rendering.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Dense1x2 {
    /// The pixel is dark colored.
    Dark,
    /// The pixel is light colored.
    Light,
}

impl Pixel for Dense1x2 {
    type Image = String;
    type Canvas = Canvas1x2;
    fn default_color(color: Color) -> Self {
        color.select(Self::Dark, Self::Light)
    }
    fn default_unit_size() -> (u32, u32) {
        (1, 1)
    }
}

impl Dense1x2 {
    const fn value(self) -> u8 {
        match self {
            Self::Dark => 1,
            Self::Light => 0,
        }
    }
    fn parse_2_bits(sym: u8) -> &'static str {
        CODEPAGE[usize::from(sym)]
    }
}

/// A canvas for UTF-8 rendering with a resolution of 1×2 modules per character.
pub struct Canvas1x2 {
    canvas: Vec<u8>,
    width: u32,
    dark_pixel: u8,
}

impl RenderCanvas for Canvas1x2 {
    type Pixel = Dense1x2;
    type Image = String;

    fn new(width: u32, height: u32, dark_pixel: Dense1x2, light_pixel: Dense1x2) -> Self {
        let a = vec![light_pixel.value(); (width * height) as usize];
        Self { width, canvas: a, dark_pixel: dark_pixel.value() }
    }

    fn draw_dark_pixel(&mut self, x: u32, y: u32) {
        self.canvas[(x + y * self.width) as usize] = self.dark_pixel;
    }

    fn into_image(self) -> String {
        self.canvas
            // Chopping array into 1-line sized fragments
            .chunks_exact(self.width as usize)
            .collect::<Vec<&[u8]>>()
            // And then glueing every 2 lines.
            .chunks(2)
            .map(|rows| {
                {
                    // Then zipping those 2 lines together into a single 2-bit number list.
                    if rows.len() == 2 {
                        rows[0].iter().zip(rows[1]).map(|(top, bot)| top * 2 + bot).collect::<Vec<u8>>()
                    } else {
                        rows[0].iter().map(|top| top * 2).collect::<Vec<u8>>()
                    }
                }
                .into_iter()
                // Mapping those 2-bit numbers to corresponding pixels.
                .map(Dense1x2::parse_2_bits)
                .collect::<Vec<&str>>()
                .concat()
            })
            .collect::<Vec<String>>()
            .join("\n")
    }
}

/// An image pixel for UTF-8 ANSI rendering using only spaces and lower half blocks (`U+2584`).
///
/// Unlike [`Dense1x2`], this renderer avoids `U+2580` (upper half block, `▀`) and `U+2588`
/// (full block, `█`), which are missing from some legacy Windows PowerShell console fonts
/// (such as `NSimSun` under CP936) and otherwise render as replacement boxes or misaligned columns.
/// Instead, it encodes all four vertical 2-module combinations with ` ` and `▄` paired with
/// ANSI SGR foreground/background colors, emitting style codes only when the cell style changes
/// and resetting with `\x1b[0m` at the end of each line.
///
/// # Examples
///
/// ```
/// use qrcode::QrCode;
/// use qrcode::render::unicode::AnsiDense1x2;
///
/// let code = QrCode::new(b"Hello").unwrap();
/// let rendered = code.render::<AnsiDense1x2>().build();
/// assert!(!rendered.contains('\u{2580}'));
/// assert!(!rendered.contains('\u{2588}'));
/// ```
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AnsiDense1x2 {
    /// The pixel is dark colored.
    Dark,
    /// The pixel is light colored.
    Light,
}

impl Pixel for AnsiDense1x2 {
    type Image = String;
    type Canvas = AnsiCanvas1x2;

    fn default_color(color: Color) -> Self {
        color.select(Self::Dark, Self::Light)
    }

    fn default_unit_size() -> (u32, u32) {
        (1, 1)
    }
}

impl AnsiDense1x2 {
    const fn value(self) -> u8 {
        match self {
            Self::Dark => 1,
            Self::Light => 0,
        }
    }

    const fn sgr_prefix(sym: u8) -> &'static str {
        match sym {
            0 => "\x1b[107m",    // Light / Light
            1 => "\x1b[30;107m", // Light / Dark
            2 => "\x1b[97;40m",  // Dark / Light
            _ => "\x1b[40m",     // Dark / Dark
        }
    }

    const fn glyph(sym: u8) -> char {
        match sym {
            0 | 3 => ' ',
            _ => '\u{2584}',
        }
    }
}

/// A canvas for UTF-8 ANSI rendering with a resolution of 1×2 modules per character.
pub struct AnsiCanvas1x2 {
    canvas: Vec<u8>,
    width: u32,
    dark_pixel: u8,
    light_pixel: u8,
}

impl RenderCanvas for AnsiCanvas1x2 {
    type Pixel = AnsiDense1x2;
    type Image = String;

    fn new(width: u32, height: u32, dark_pixel: AnsiDense1x2, light_pixel: AnsiDense1x2) -> Self {
        let light = light_pixel.value();
        let canvas = vec![light; (width * height) as usize];
        Self { width, canvas, dark_pixel: dark_pixel.value(), light_pixel: light }
    }

    fn draw_dark_pixel(&mut self, x: u32, y: u32) {
        self.canvas[(x + y * self.width) as usize] = self.dark_pixel;
    }

    fn into_image(self) -> String {
        let width = self.width as usize;
        if width == 0 {
            return String::new();
        }
        let rows: Vec<&[u8]> = self.canvas.chunks_exact(width).collect();
        let mut lines = Vec::with_capacity(rows.len().div_ceil(2));
        for pair in rows.chunks(2) {
            let mut line = String::with_capacity(width * 4);
            let mut active_sym: Option<u8> = None;
            let top_row = pair[0];
            let bot_row = pair.get(1).copied();
            for (x, &top) in top_row.iter().enumerate() {
                let bot = bot_row.map_or(self.light_pixel, |row| row[x]);
                let sym = top * 2 + bot;
                if active_sym != Some(sym) {
                    line.push_str(AnsiDense1x2::sgr_prefix(sym));
                    active_sym = Some(sym);
                }
                line.push(AnsiDense1x2::glyph(sym));
            }
            line.push_str("\x1b[0m");
            lines.push(line);
        }
        lines.join("\n")
    }
}

#[test]
fn test_render_to_ansi_lower_half_string() {
    use crate::render::Renderer;
    let colors = &[Color::Dark, Color::Light, Color::Light, Color::Dark];
    let image: String = Renderer::<AnsiDense1x2>::new(colors, 2, 1).build();

    assert_eq!(image, "\x1b[107m \x1b[30;107m▄\x1b[107m  \x1b[0m\n\x1b[107m  \x1b[97;40m▄\x1b[107m \x1b[0m");
    assert!(!image.contains('\u{2580}'));
    assert!(!image.contains('\u{2588}'));
}

#[test]
fn test_render_ansi_lower_half_coalesces_styles_and_handles_odd_height() {
    use crate::render::Renderer;
    // 3x3 modules with quiet_zone=0 ->
    //   row pair 0 (rows 0 & 1): (D,D), (D,D), (L,L) -> coalesced SGR run
    //   row pair 1 (row 2 & implicit Light): (D,L), (L,L), (D,L)
    let colors = &[
        Color::Dark,
        Color::Dark,
        Color::Light,
        Color::Dark,
        Color::Dark,
        Color::Light,
        Color::Dark,
        Color::Light,
        Color::Dark,
    ];
    let image: String = Renderer::<AnsiDense1x2>::new(colors, 3, 0).build();
    assert_eq!(image, "\x1b[40m  \x1b[107m \x1b[0m\n\x1b[97;40m▄\x1b[107m \x1b[97;40m▄\x1b[0m");
}

#[test]
fn integration_render_ansi_1x2_avoids_upper_and_full_blocks() {
    use crate::{EcLevel, QrCode, Version};

    let code = QrCode::with_version(b"09876542", Version::Micro(2), EcLevel::L).unwrap();
    let image = code.render::<AnsiDense1x2>().module_dimensions(1, 1).build();

    assert!(!image.contains('\u{2580}'));
    assert!(!image.contains('\u{2588}'));
    assert_eq!(image.lines().count(), 9);
    assert!(image.lines().all(|line| line.ends_with("\x1b[0m")));
}

#[test]
fn integration_render_ansi_1x2_inverted() {
    use crate::{EcLevel, QrCode, Version};

    let code = QrCode::with_version(b"12345678", Version::Micro(2), EcLevel::L).unwrap();
    let image = code
        .render::<AnsiDense1x2>()
        .dark_color(AnsiDense1x2::Light)
        .light_color(AnsiDense1x2::Dark)
        .module_dimensions(1, 1)
        .build();

    assert!(!image.contains('\u{2580}'));
    assert!(!image.contains('\u{2588}'));
    let first_line = image.lines().next().unwrap();
    assert_eq!(first_line, "\x1b[40m                 \x1b[0m");
    let last_line = image.lines().last().unwrap();
    // Odd height (17 rows) pads the bottom half of the final row with light_pixel (Dark when inverted).
    assert_eq!(last_line, "\x1b[40m                 \x1b[0m");
}

#[test]
fn test_render_to_utf8_string() {
    use crate::render::Renderer;
    let colors = &[Color::Dark, Color::Light, Color::Light, Color::Dark];
    let image: String = Renderer::<Dense1x2>::new(colors, 2, 1).build();

    assert_eq!(&image, " ▄  \n  ▀ ");

    let image2 = Renderer::<Dense1x2>::new(colors, 2, 1).module_dimensions(2, 2).build();

    assert_eq!(&image2, "        \n  ██    \n    ██  \n        ");
}

#[test]
fn integration_render_utf8_1x2() {
    use crate::render::unicode::Dense1x2;
    use crate::{EcLevel, QrCode, Version};

    let code = QrCode::with_version(b"09876542", Version::Micro(2), EcLevel::L).unwrap();
    let image = code.render::<Dense1x2>().module_dimensions(1, 1).build();
    assert_eq!(
        image,
        String::new()
            + "                 \n"
            + "  █▀▀▀▀▀█ ▀ █ ▀  \n"
            + "  █ ███ █  ▀ █   \n"
            + "  █ ▀▀▀ █  ▀█ █  \n"
            + "  ▀▀▀▀▀▀▀ ▄▀▀ █  \n"
            + "  ▀█ ▀▀▀▀▀██▀▀▄  \n"
            + "  ▀███▄ ▀▀ █ ██  \n"
            + "  ▀▀▀ ▀ ▀▀ ▀  ▀  \n"
            + "                 "
    );
}

#[test]
fn integration_render_utf8_1x2_inverted() {
    use crate::render::unicode::Dense1x2;
    use crate::{EcLevel, QrCode, Version};

    let code = QrCode::with_version(b"12345678", Version::Micro(2), EcLevel::L).unwrap();
    let image = code
        .render::<Dense1x2>()
        .dark_color(Dense1x2::Light)
        .light_color(Dense1x2::Dark)
        .module_dimensions(1, 1)
        .build();
    assert_eq!(
        image,
        "█████████████████\n\
         ██ ▄▄▄▄▄ █▄▀▄█▄██\n\
         ██ █   █ █   █ ██\n\
         ██ █▄▄▄█ █▄▄██▀██\n\
         ██▄▄▄▄▄▄▄█▄▄▄▀ ██\n\
         ██▄ ▀ ▀ ▀▄▄  ████\n\
         ██▄▄▀▄█ ▀▀▀ ▀▄▄██\n\
         ██▄▄▄█▄▄█▄██▄█▄██\n\
         ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀"
    );
}

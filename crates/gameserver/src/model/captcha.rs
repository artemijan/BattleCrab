//! Java `CaptchaManager`'s and `CaptchaGenerator`'s state, and the captcha
//! image (`CaptchaGenerator.generateCaptcha`, `DXT1ImageCompressor`,
//! `TextureBlock`). The game-loop half is `game_loop::character::captcha`.
//!
//! The image is 128×32: a black ground, the six-digit code with each digit in
//! one of five colours at a random height, 20 white dots and 6 white lines,
//! sent as a DXT1 `.dds`.
//!
//! Not kept: Java draws the digits with AWT's `SansSerif` bold 22, whose
//! glyphs depend on the fonts the server has installed, so no two Java hosts
//! need agree. Here the digits are a built-in 5×7 face drawn at twice the
//! size, advancing as a 22-pixel bold sans digit does (12, plus Java's 5).
//! The dots, lines, colours, the random draws and their order, and the DXT1
//! encoder, its quirks with it, are Java's.
//!
//! Java quirks kept by the encoder:
//! - The two end colours are ordered by **signed** 16-bit compare, so a block
//!   whose brighter colour has red ≥ 128 can come out with `color0 < color1`,
//!   which a DXT1 reader takes for the three-colour mode.
//! - The end colours are the pair of texels furthest apart, the first such
//!   pair found; a single-colour block repeats it in both.

use std::collections::HashMap;

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 32;

/// Java `Captcha`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captcha {
    pub id: i32,
    pub code: i32,
    /// The `.dds` file.
    pub data: Vec<u8>,
}

/// The static maps of `CaptchaManager` and `CaptchaGenerator`, by object
/// id; they outlive a logout.
#[derive(Debug, Default)]
pub struct CaptchaState {
    /// `CaptchaGenerator.CAPTCHAS`: every captcha made, by id, reused.
    pub captchas: HashMap<i32, Captcha>,
    /// `MONSTER_COUNTER`.
    pub monster_counter: HashMap<i32, i32>,
    /// `LAST_KILL_TIME`, epoch ms.
    pub last_kill_time: HashMap<i32, i64>,
}

const BLACK: u32 = 0xFF00_0000;
const WHITE: u32 = 0xFFFF_FFFF;
const RED: u32 = 0xFFFF_0000;
const YELLOW: u32 = 0xFFFF_FF00;
const CYAN: u32 = 0xFF00_FFFF;
const GREEN: u32 = 0xFF00_FF00;

/// A 22-pixel bold sans digit's advance; `charWidth` adds 5.
const DIGIT_ADVANCE: i32 = 12;
/// The face's pixels are drawn this many times over.
const SCALE: i32 = 2;

/// 5×7 digits, a row per byte, the leftmost pixel in bit 4.
const DIGITS: [[u8; 7]; 10] = [
    [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
    [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
    [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
    [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
    [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
    [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
    [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
    [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
    [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
    [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
];

/// The canvas, ARGB per pixel, row by row.
struct Canvas([u32; WIDTH * HEIGHT]);

impl Canvas {
    fn set(&mut self, x: i32, y: i32, color: u32) {
        if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            self.0[y as usize * WIDTH + x as usize] = color;
        }
    }

    fn get(&self, x: usize, y: usize) -> u32 {
        self.0[y * WIDTH + x]
    }

    /// A digit with its baseline at `baseline`.
    fn digit(&mut self, digit: usize, x: i32, baseline: i32, color: u32) {
        let top = baseline - 7 * SCALE;
        for (row, bits) in DIGITS[digit].iter().enumerate() {
            for col in 0..5 {
                if bits & (0x10 >> col) == 0 {
                    continue;
                }
                for dy in 0..SCALE {
                    for dx in 0..SCALE {
                        self.set(x + col * SCALE + dx, top + row as i32 * SCALE + dy, color);
                    }
                }
            }
        }
    }

    /// `fillOval(x, y, 4, 4)`, unsmoothed: a 4×4 square less its corners.
    fn dot(&mut self, x: i32, y: i32, color: u32) {
        for dy in 0..4 {
            for dx in 0..4 {
                let corner = (dx == 0 || dx == 3) && (dy == 0 || dy == 3);
                if !corner {
                    self.set(x + dx, y + dy, color);
                }
            }
        }
    }

    /// `drawLine`, one pixel wide (Bresenham).
    fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u32) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            self.set(x, y, color);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }
}

/// `Rnd.get(min, max)`, both ends in, over `roll(bound)` in `[0, bound)`.
fn between(roll: &mut dyn FnMut(i32) -> i32, min: i32, max: i32) -> i32 {
    min + roll(max - min + 1)
}

/// `getColor()`.
fn color(roll: &mut dyn FnMut(i32) -> i32) -> u32 {
    match roll(5) {
        1 => WHITE,
        2 => RED,
        3 => YELLOW,
        4 => CYAN,
        _ => GREEN,
    }
}

/// `generateCaptcha(id)`, drawing from `roll(bound)` in `[0, bound)` in
/// Java's order: the code, each digit's colour then height, each dot's x then
/// y, each line's four ends.
pub fn generate(id: i32, roll: &mut dyn FnMut(i32) -> i32) -> Captcha {
    let mut canvas = Canvas([BLACK; WIDTH * HEIGHT]);
    let code = between(roll, 111_111, 999_999);
    let text = code.to_string();
    let char_width = DIGIT_ADVANCE + 5;
    for (i, ch) in text.bytes().enumerate() {
        let c = color(roll);
        let baseline = between(roll, 24, 32);
        canvas.digit(
            usize::from(ch - b'0'),
            10 + i as i32 * char_width,
            baseline,
            c,
        );
    }
    for _ in 0..20 {
        let x = between(roll, 10, 122);
        let y = between(roll, 6, 20);
        canvas.dot(x, y, WHITE);
    }
    for _ in 0..6 {
        let x0 = between(roll, 30, 90);
        let y0 = between(roll, 6, 28);
        let x1 = between(roll, 80, 120);
        let y1 = between(roll, 10, 26);
        canvas.line(x0, y0, x1, y1, WHITE);
    }
    Captcha {
        id,
        code,
        data: compress(&canvas),
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Rgb {
    r: i32,
    g: i32,
    b: i32,
}

impl Rgb {
    fn of(argb: u32) -> Self {
        Self {
            r: ((argb >> 16) & 0xFF) as i32,
            g: ((argb >> 8) & 0xFF) as i32,
            b: (argb & 0xFF) as i32,
        }
    }

    /// `toShortRGB565`.
    fn rgb565(self) -> i16 {
        (((0xF8 & self.r) << 8) | ((0xFC & self.g) << 3) | (self.b >> 3)) as i16
    }

    fn distance(self, o: Rgb) -> i32 {
        (self.r - o.r).abs() + (self.g - o.g).abs() + (self.b - o.b).abs()
    }
}

/// `compare(a, b)`: 1 when `a > b`.
fn gt(a: i32, b: i32) -> u32 {
    (b.wrapping_sub(a) as u32) >> 31
}

/// `TextureBlock.of` and `computColorIndexes`: the block's two end colours
/// and its sixteen 2-bit indexes.
fn encode_block(texels: &[Rgb; 16]) -> (i16, i16, u32) {
    let (mut min_i, mut max_i, mut max_distance) = (0, 0, -1);
    for i in 0..16 {
        for j in (0..i).rev() {
            let (a, b) = (texels[i], texels[j]);
            let d = (a.r - b.r).pow(2) + (a.g - b.g).pow(2) + (a.b - b.b).pow(2);
            if d > max_distance {
                max_distance = d;
                min_i = j;
                max_i = i;
            }
        }
    }
    let (mut max_c, mut min_c) = (texels[max_i].rgb565(), texels[min_i].rgb565());
    if max_c < min_c {
        std::mem::swap(&mut max_c, &mut min_c);
        std::mem::swap(&mut max_i, &mut min_i);
    }
    let (p0, p1) = (texels[max_i], texels[min_i]);
    let palette = [
        p0,
        p1,
        Rgb {
            r: (2 * p0.r + p1.r) / 3,
            g: (2 * p0.g + p1.g) / 3,
            b: (2 * p0.b + p1.b) / 3,
        },
        Rgb {
            r: (2 * p1.r + p0.r) / 3,
            g: (2 * p1.g + p0.g) / 3,
            b: (2 * p1.b + p0.b) / 3,
        },
    ];
    let mut indexes = 0u32;
    for i in (0..16).rev() {
        let d = palette.map(|p| p.distance(texels[i]));
        let (b0, b1, b2, b3, b4) = (
            gt(d[0], d[3]),
            gt(d[1], d[2]),
            gt(d[0], d[2]),
            gt(d[1], d[3]),
            gt(d[2], d[3]),
        );
        let index = (b0 & b4) | (((b1 & b2) | (b0 & b3)) << 1);
        indexes |= index << (i << 1);
    }
    (max_c, min_c, indexes)
}

/// `DXT1ImageCompressor.compress`: the `.dds` header, then each 4×4 block
/// row by row.
fn compress(canvas: &Canvas) -> Vec<u8> {
    let mut out = Vec::with_capacity(128 + WIDTH * HEIGHT / 2);
    let int = |v: u32, out: &mut Vec<u8>| out.extend_from_slice(&v.to_le_bytes());
    int(0x2053_4444, &mut out); // "DDS "
    int(124, &mut out);
    int(0x1000 | 0x01 | 0x02 | 0x04, &mut out);
    int(HEIGHT as u32, &mut out);
    int(WIDTH as u32, &mut out);
    for _ in 0..3 {
        int(0, &mut out); // pitch, depth, mipmaps
    }
    out.extend_from_slice(&[0; 44]);
    int(32, &mut out); // the pixel format's size
    int(0x04, &mut out); // DDPF_FOURCC
    int(0x3154_5844, &mut out); // "DXT1"
    for _ in 0..5 {
        int(0, &mut out); // bit count, four masks
    }
    int(0x1000, &mut out); // DDSCAPS_TEXTURE
    for _ in 0..4 {
        int(0, &mut out); // caps 2–4, reserved
    }
    for by in (0..HEIGHT).step_by(4) {
        for bx in (0..WIDTH).step_by(4) {
            let mut texels = [Rgb::default(); 16];
            for (k, t) in texels.iter_mut().enumerate() {
                *t = Rgb::of(canvas.get(bx + k % 4, by + k / 4));
            }
            let (max_c, min_c, indexes) = encode_block(&texels);
            out.extend_from_slice(&max_c.to_le_bytes());
            out.extend_from_slice(&min_c.to_le_bytes());
            out.extend_from_slice(&indexes.to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_of_one_colour_repeats_it() {
        let (c0, c1, idx) = encode_block(&[Rgb::of(BLACK); 16]);
        assert_eq!((c0, c1, idx), (0, 0, 0));
    }

    #[test]
    fn the_end_colours_compare_signed() {
        // Red (0xF800, negative) and green (0x07E0): green comes first.
        let mut t = [Rgb::of(RED); 16];
        t[5] = Rgb::of(GREEN);
        let (c0, c1, idx) = encode_block(&t);
        assert_eq!((c0 as u16, c1 as u16), (0x07E0, 0xF800));
        // Texel 5 is colour 0, the rest colour 1.
        assert_eq!(idx, 0x5555_5555 & !(0b11 << 10));
    }

    #[test]
    fn the_file_is_a_dxt1_dds() {
        let mut n = 0;
        let c = generate(7, &mut |b| {
            n += 1;
            n % b
        });
        assert_eq!(c.data.len(), 128 + 2048);
        assert_eq!(&c.data[0..4], b"DDS ");
        assert_eq!(&c.data[84..88], b"DXT1");
        assert_eq!(c.id, 7);
        assert!((111_111..=999_999).contains(&c.code));
    }
}

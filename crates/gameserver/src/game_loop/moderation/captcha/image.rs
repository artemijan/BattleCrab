//! The captcha picture — Java `model.captcha.Captcha.generateCaptcha` and
//! `util.DDSConverter.convertToDxt1NoTransparency`.
//!
//! Java draws with AWT ("comic sans ms" bold 24); there is no font here, so
//! the twenty letters are a 5×7 bitmap, enlarged. The layout is Java's: a
//! 256×64 dark field, eight circle outlines, five green letters spread over
//! the width and each turned by up to 0.35 rad.

use commons::number::ToNumber;

/// The picture's size; the client shows it as a 256×64 crest.
pub(super) const WIDTH: usize = 256;
pub(super) const HEIGHT: usize = 64;

/// `CAPTCHA_TEXT_POSSIBILITIES`: the letters that cannot be mistaken for one
/// another or for a digit.
pub(super) const LETTERS: [char; 20] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'K', 'L', 'M', 'P', 'R', 'S', 'T', 'U', 'W', 'X', 'Y',
    'Z',
];

/// One row of five pixels a byte, top row first, in [`LETTERS`]' order.
const GLYPHS: [[u8; 7]; 20] = [
    [
        0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
    ], // A
    [
        0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
    ], // B
    [
        0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
    ], // C
    [
        0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
    ], // D
    [
        0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
    ], // E
    [
        0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
    ], // F
    [
        0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
    ], // G
    [
        0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
    ], // H
    [
        0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
    ], // K
    [
        0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
    ], // L
    [
        0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
    ], // M
    [
        0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
    ], // P
    [
        0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
    ], // R
    [
        0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
    ], // S
    [
        0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
    ], // T
    [
        0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
    ], // U
    [
        0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010,
    ], // W
    [
        0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
    ], // X
    [
        0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
    ], // Y
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
    ], // Z
];

type Rgb = [u8; 3];

const BACKGROUND: Rgb = [30, 31, 31];
const CIRCLE: Rgb = [73, 100, 151];
const TEXT: Rgb = [38, 213, 30];

const CIRCLES: usize = 8;
const HORIZ_MARGIN: f64 = 20.0;
const ROTATION_RANGE: f64 = 0.7;
/// A letter's own square, turned as one piece.
const CELL: i32 = 40;
/// How many pixels one bit of a glyph covers.
const SCALE: f64 = 4.0;

/// The picture of `text` as a DXT1 `.dds`, what `PledgeCrest` carries.
/// `random` is `Math.random()`: a number in `[0, 1)` a call.
pub(super) fn dds_of(text: &str, mut random: impl FnMut() -> f64) -> Vec<u8> {
    to_dxt1(&draw(text, &mut random))
}

fn draw(text: &str, random: &mut impl FnMut() -> f64) -> Vec<Rgb> {
    let mut image = vec![BACKGROUND; WIDTH * HEIGHT];
    let mut put = |x: i32, y: i32, colour: Rgb| {
        if (0..WIDTH.to_i32()).contains(&x) && (0..HEIGHT.to_i32()).contains(&y) {
            image[y.to_usize() * WIDTH + x.to_usize()] = colour;
        }
    };

    for _ in 0..CIRCLES {
        let radius = (random() * HEIGHT.to_f64() / 2.0).floor();
        let centre_x = (random() * WIDTH.to_f64() - radius).floor() + radius;
        let centre_y = (random() * HEIGHT.to_f64() - radius).floor() + radius;
        let (left, top) = ((centre_x - radius).to_i32(), (centre_y - radius).to_i32());
        for y in top..=top + 2 * radius.to_i32() {
            for x in left..=left + 2 * radius.to_i32() {
                let distance = (f64::from(x) - centre_x).hypot(f64::from(y) - centre_y);
                if (distance - radius).abs() < 0.6 {
                    put(x, y, CIRCLE);
                }
            }
        }
    }

    let letters = text.chars().count().max(2);
    let space_per_char = (WIDTH.to_f64() - HORIZ_MARGIN * 2.0) / (letters.to_f64() - 1.0);
    let half = f64::from(CELL) / 2.0;
    for (i, letter) in text.chars().enumerate() {
        let Some(glyph) = LETTERS.iter().position(|&l| l == letter).map(|n| GLYPHS[n]) else {
            continue;
        };
        let angle = (random() - 0.5) * ROTATION_RANGE;
        let (sin, cos) = angle.sin_cos();
        let left = (HORIZ_MARGIN + space_per_char * i.to_f64() - half).to_i32();
        let top = (HEIGHT.to_i32() - CELL) / 2;
        for y in 0..CELL {
            for x in 0..CELL {
                // Back from the turned square to the upright glyph.
                let (dx, dy) = (f64::from(x) + 0.5 - half, f64::from(y) + 0.5 - half);
                let (sx, sy) = (dx * cos + dy * sin, dy * cos - dx * sin);
                let column = (sx / SCALE + 2.5).floor().to_i32();
                let row = (sy / SCALE + 3.5).floor().to_i32();
                if (0..5).contains(&column)
                    && (0..7).contains(&row)
                    && glyph[row.to_usize()] >> (4 - column) & 1 == 1
                {
                    put(left + x, top + y, TEXT);
                }
            }
        }
    }
    image
}

/// `convertToDxt1NoTransparency`: the 128-byte header, then one eight-byte
/// block for every 4×4 pixels.
fn to_dxt1(image: &[Rgb]) -> Vec<u8> {
    let mut out = Vec::with_capacity(128 + WIDTH * HEIGHT / 2);
    out.extend_from_slice(b"DDS ");
    let int = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    int(&mut out, 124);
    int(&mut out, 0x000a_1007);
    int(&mut out, HEIGHT.to_u32());
    int(&mut out, WIDTH.to_u32());
    int(&mut out, (WIDTH * HEIGHT / 2).to_u32());
    int(&mut out, 0);
    int(&mut out, 0);
    out.extend_from_slice(&[0; 44]);
    int(&mut out, 32);
    int(&mut out, 4);
    out.extend_from_slice(b"DXT1");
    for _ in 0..5 {
        int(&mut out, 0);
    }
    int(&mut out, 4096);
    int(&mut out, 0);
    out.extend_from_slice(&[0; 12]);

    for block_y in 0..HEIGHT / 4 {
        for block_x in 0..WIDTH / 4 {
            let mut pixels = [BACKGROUND; 16];
            for (n, pixel) in pixels.iter_mut().enumerate() {
                *pixel = image[(block_y * 4 + n / 4) * WIDTH + block_x * 4 + n % 4];
            }
            out.extend_from_slice(&block(&pixels));
        }
    }
    out
}

fn rgb565(c: Rgb) -> u16 {
    u16::from(c[0] >> 3) << 11 | u16::from(c[1] >> 2) << 5 | u16::from(c[2] >> 3)
}

/// `getColor565`: the 5-, 6- and 5-bit parts as they are, not widened back
/// to eight bits — distances and the two mixed palette entries are measured
/// in these units, as Java measures them.
fn parts565(c: u16) -> [i32; 3] {
    [
        i32::from(c >> 11 & 0x1f),
        i32::from(c >> 5 & 0x3f),
        i32::from(c & 0x1f),
    ]
}

fn distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    (0..3).map(|n| (a[n] - b[n]).pow(2)).sum()
}

/// One block: its two furthest-apart colours, the larger first (which is what
/// tells the client all four palette entries are colours), then two bits a
/// pixel naming the nearest of the four.
fn block(pixels: &[Rgb; 16]) -> [u8; 8] {
    let packed = pixels.map(rgb565);
    let colours = packed.map(parts565);
    let (mut first, mut second, mut widest) = (0, 0, -1);
    for a in 0..15 {
        for b in a + 1..16 {
            let d = distance(colours[a], colours[b]);
            if d > widest {
                (first, second, widest) = (a, b, d);
            }
        }
    }
    if packed[first] < packed[second] {
        std::mem::swap(&mut first, &mut second);
    }
    let (c0, c1) = (colours[first], colours[second]);
    // `computeBitMask`: `(2 * c0 + c1 + 1) / 3` and `(c0 + 2 * c1 + 1) / 3`.
    let mix = |a: [i32; 3], b: [i32; 3]| [0, 1, 2].map(|n| (2 * a[n] + b[n] + 1) / 3);
    let palette = [c0, c1, mix(c0, c1), mix(c1, c0)];
    let mut mask = 0u32;
    if packed[first] != packed[second] {
        for (n, colour) in colours.iter().enumerate() {
            let nearest = (0..palette.len())
                .min_by_key(|&p| distance(*colour, palette[p]))
                .unwrap_or(0)
                .to_u32();
            mask |= nearest << (2 * n);
        }
    }
    let mut out = [0; 8];
    out[..2].copy_from_slice(&packed[first].to_le_bytes());
    out[2..4].copy_from_slice(&packed[second].to_le_bytes());
    out[4..].copy_from_slice(&mask.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file is the header and half a byte a pixel, and says so itself.
    #[test]
    fn the_picture_is_a_dxt1_dds_of_the_crest_size() {
        let dds = dds_of("ABCDE", || 0.5);
        assert_eq!(dds.len(), 128 + WIDTH * HEIGHT / 2);
        assert_eq!(&dds[..4], b"DDS ");
        assert_eq!(u32::from_le_bytes(dds[12..16].try_into().unwrap()), 64);
        assert_eq!(u32::from_le_bytes(dds[16..20].try_into().unwrap()), 256);
        assert_eq!(&dds[84..88], b"DXT1");
    }

    /// Every letter is drawn, in the text colour, in its own fifth of the
    /// width; a blank text leaves the field to the circles.
    #[test]
    fn each_letter_is_drawn_in_its_place() {
        let image = draw("KLMPR", &mut || 0.5);
        for i in 0..5 {
            let centre = 20 + 54 * i;
            let inked = (0..HEIGHT)
                .flat_map(|y| (centre - 12..centre + 12).map(move |x| (x, y)))
                .filter(|&(x, y)| image[y * WIDTH + x] == TEXT)
                .count();
            assert!(inked > 100, "letter {i} has {inked} pixels");
        }
        assert!(!draw("", &mut || 0.5).contains(&TEXT));
    }

    /// A block of one colour is that colour twice and no choices; a block of
    /// two keeps both, the larger first.
    #[test]
    fn a_block_keeps_its_two_colours() {
        let flat = block(&[TEXT; 16]);
        assert_eq!(flat[..2], flat[2..4]);
        assert_eq!(flat[4..], [0; 4]);

        let mut pixels = [BACKGROUND; 16];
        pixels[0] = TEXT;
        let mixed = block(&pixels);
        let (c0, c1) = (
            u16::from_le_bytes([mixed[0], mixed[1]]),
            u16::from_le_bytes([mixed[2], mixed[3]]),
        );
        assert!(c0 > c1);
        assert_eq!([c0, c1].iter().filter(|&&c| c == rgb565(TEXT)).count(), 1);
        // Pixel 0 names one end, the other fifteen the other end.
        let mask = u32::from_le_bytes(mixed[4..].try_into().unwrap());
        let of = |n: u32| mask >> (2 * n) & 3;
        assert_ne!(of(0), of(1));
        assert!((1..16).all(|n| of(n) == of(1)));
    }
}

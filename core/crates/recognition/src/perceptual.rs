//! `card-dct256-1`: a perceptual hash of the card itself, flattened from the photograph by
//! its four corners, which any platform can make and which gives the same bytes on every
//! binding.
//!
//! The host finds the card and gives its corners with the picture's pixels. The card is
//! seen straight on through the perspective its corners describe, averaged into 64 by 64
//! cells of luminance, and the 16 by 16 lowest frequencies of their discrete cosine
//! transform each give one bit: whether the coefficient is above their median. Two
//! fingerprints are compared bit by bit.
//!
//! # Why this hash
//!
//! The low frequencies of the DCT describe the card's broad layout and colour masses, which
//! blur, resampling, noise, and a uniform change of brightness leave in place, so the bits
//! that compare them to their median survive a photograph (Zauner, 2010, chapters 3 and 6).
//! A difference hash, which compares neighbouring cells, is cheaper, but on a card's flat
//! frame and text box neighbouring cells are nearly equal, so noise and resampling decide
//! its bits (Krawetz, 2013). The size and the median follow Meta's PDQ, which keeps 256
//! bits from a 16 by 16 block of DCT coefficients for images that have been recompressed
//! and resized (Dalins, Wilson, and Boudry, 2019; Meta, PDQ). Measured on 200 drawn cards
//! that share one layout and differ in their art, this hash kept every card nearest to its
//! own picture under turning, tilting, blur, dimming, uneven light, and noise, where a
//! difference hash of 128 bits lost bits to rotation, blur, and noise and a DCT hash of 64
//! bits left half the gap between cards (the crate's README holds the table).
//!
//! The hash is not turned with the card: an index holds cards upright, and a card is read
//! upright, its top the higher of its two short sides in the picture. Nor does it tell
//! printings with the same art apart; that is left to the printed text.
//!
//! - C. Zauner, *Implementation and Benchmarking of Perceptual Image Hash Functions*,
//!   diploma thesis, Upper Austria University of Applied Sciences, Hagenberg, 2010.
//! - N. Krawetz, "Kind of Like That", *The Hacker Factor Blog*, 21 January 2013.
//! - J. Dalins, C. Wilson, and D. Boudry, "PDQ & TMK + PDQF: A Test Drive of Facebook's
//!   Perceptual Hashing Algorithms", arXiv:1912.07745, 2019.
//! - Meta, PDQ, in `facebook/ThreatExchange` on GitHub, `pdq/README.md` and `hashing.pdf`.
//!
//! # The same bytes everywhere
//!
//! Every step is additions, multiplications, divisions, square roots, and floors of
//! doubles in a fixed order, which IEEE 754 rounds exactly and every target computes alike.
//! The one cosine is written as a number, and the others are made from it by a recurrence,
//! since a platform's own cosine may differ in its last bit.

use riffle_core_api::{CardPicture, Code, Corner, Problem};

/// The method's name, as an index records it.
pub const CARD_DCT: &str = "card-dct256-1";

/// The number of cells along each side of the flattened card.
const CELLS: usize = 64;

/// The number of lowest frequencies kept along each side, so `FREQUENCIES²` bits.
const FREQUENCIES: usize = 16;

/// The most samples taken along each side of one cell.
const MOST_SAMPLES: usize = 8;

/// Fingerprint the card in a picture: 32 bytes, each bit one of the 256 lowest frequencies
/// of the flattened card, the first frequency in the highest bit of the first byte.
pub fn fingerprint(card: &CardPicture) -> Result<Vec<u8>, Problem> {
    let invalid = |what: &str| {
        Problem::new(
            Code::RecognitionPictureInvalid,
            "",
            &[("what", what.into())],
        )
    };
    let picture = Picture::new(card).ok_or_else(|| invalid("pixels"))?;
    let corners = upright(&card.corners).ok_or_else(|| invalid("corners"))?;
    let cells = flatten(&picture, &corners);
    Ok(bits(&transform(&cells)))
}

/// A picture's luminance, read where it lies.
struct Picture<'a> {
    width: usize,
    height: usize,
    pixels: &'a [u8],
}

impl<'a> Picture<'a> {
    fn new(card: &'a CardPicture) -> Option<Self> {
        let (width, height) = (card.width as usize, card.height as usize);
        let size = width.checked_mul(height)?.checked_mul(4)?;
        (width > 0 && height > 0 && card.pixels.len() == size).then_some(Self {
            width,
            height,
            pixels: &card.pixels,
        })
    }

    /// The luminance of a pixel by the weights of ITU-R BT.601, as a whole number to 255,000.
    fn luminance(&self, column: usize, row: usize) -> f64 {
        let at = (row * self.width + column) * 4;
        let [red, green, blue] = [0, 1, 2].map(|channel| u32::from(self.pixels[at + channel]));
        f64::from(299 * red + 587 * green + 114 * blue)
    }

    /// The luminance at a point, between the four nearest pixels' centres, and the nearest
    /// edge's outside the picture.
    fn sample(&self, x: f64, y: f64) -> f64 {
        let x = (x - 0.5).clamp(0.0, (self.width - 1) as f64);
        let y = (y - 0.5).clamp(0.0, (self.height - 1) as f64);
        let (left, top) = (x.floor(), y.floor());
        let (across, down) = (x - left, y - top);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the point was held within the picture and floored, so each is a pixel's place"
        )]
        let (left, top) = (left as usize, top as usize);
        let right = (left + 1).min(self.width - 1);
        let bottom = (top + 1).min(self.height - 1);
        let upper =
            self.luminance(left, top) * (1.0 - across) + self.luminance(right, top) * across;
        let lower =
            self.luminance(left, bottom) * (1.0 - across) + self.luminance(right, bottom) * across;
        upper * (1.0 - down) + lower * down
    }
}

fn cross(origin: &Corner, one: &Corner, other: &Corner) -> f64 {
    (one.x - origin.x) * (other.y - origin.y) - (one.y - origin.y) * (other.x - origin.x)
}

fn length(one: &Corner, other: &Corner) -> f64 {
    let (across, down) = (other.x - one.x, other.y - one.y);
    (across * across + down * down).sqrt()
}

/// The card's corners from its top left, clockwise as the picture shows them, or none when
/// they are not four corners of a convex outline.
///
/// The corners are put in order around their centre. The card is upright: its short sides
/// are its top and its bottom, and its top is the one higher in the picture, or, on a card
/// lying exactly sideways, the one further left.
fn upright(corners: &[Corner]) -> Option<[Corner; 4]> {
    let finite = corners
        .iter()
        .all(|corner| corner.x.is_finite() && corner.y.is_finite());
    let mut corners: [Corner; 4] = corners.to_vec().try_into().ok().filter(|_| finite)?;
    let centre = Corner {
        x: corners.iter().map(|corner| corner.x).sum::<f64>() / 4.0,
        y: corners.iter().map(|corner| corner.y).sum::<f64>() / 4.0,
    };
    // By angle around the centre, from the right and turning down, which is clockwise in
    // a picture whose y runs down. The half a corner is in, then the sign of a cross
    // product, give the order exactly.
    let half = |corner: &Corner| (corner.y, corner.x) < (centre.y, centre.x);
    corners.sort_by(|one, other| {
        let by_half = half(one).cmp(&half(other));
        by_half.then_with(|| 0.0_f64.total_cmp(&cross(&centre, one, other)))
    });
    let turns =
        (0..4).all(|at| cross(&corners[at], &corners[(at + 1) % 4], &corners[(at + 2) % 4]) > 0.0);
    if !turns {
        return None;
    }
    let side = |at: usize| length(&corners[at], &corners[(at + 1) % 4]);
    let short = if side(0) + side(2) <= side(1) + side(3) {
        0
    } else {
        1
    };
    let middle = |at: usize| {
        let (one, other) = (&corners[at], &corners[(at + 1) % 4]);
        (one.y + other.y, one.x + other.x)
    };
    let top = if middle(short + 2) < middle(short) {
        short + 2
    } else {
        short
    };
    corners.rotate_left(top);
    Some(corners)
}

/// The projective map from the unit square to the card: (0, 0) to its top left, (1, 0) to
/// its top right, (1, 1) to its bottom right, and (0, 1) to its bottom left (Heckbert,
/// *Fundamentals of Texture Mapping and Image Warping*, master's thesis, University of
/// California, Berkeley, 1989).
struct Perspective([f64; 8]);

impl Perspective {
    fn new([top_left, top_right, bottom_right, bottom_left]: &[Corner; 4]) -> Self {
        let sum_x = top_left.x - top_right.x + bottom_right.x - bottom_left.x;
        let sum_y = top_left.y - top_right.y + bottom_right.y - bottom_left.y;
        let (dx1, dy1) = (top_right.x - bottom_right.x, top_right.y - bottom_right.y);
        let (dx2, dy2) = (
            bottom_left.x - bottom_right.x,
            bottom_left.y - bottom_right.y,
        );
        // Not zero: the corners turn the same way at every corner.
        let denominator = dx1 * dy2 - dx2 * dy1;
        let g = (sum_x * dy2 - dx2 * sum_y) / denominator;
        let h = (dx1 * sum_y - sum_x * dy1) / denominator;
        Self([
            top_right.x - top_left.x + g * top_right.x,
            bottom_left.x - top_left.x + h * bottom_left.x,
            top_left.x,
            top_right.y - top_left.y + g * top_right.y,
            bottom_left.y - top_left.y + h * bottom_left.y,
            top_left.y,
            g,
            h,
        ])
    }

    fn map(&self, u: f64, v: f64) -> (f64, f64) {
        let [a, b, c, d, e, f, g, h] = self.0;
        let w = g * u + h * v + 1.0;
        ((a * u + b * v + c) / w, (d * u + e * v + f) / w)
    }
}

/// The card's mean luminance in `CELLS` by `CELLS` cells, a row at a time from its top.
///
/// Each cell is the mean of a square of samples spaced about two pixels apart along the
/// card's longest side, and never more than `MOST_SAMPLES` to a side, so a large photograph
/// is averaged, not picked from.
fn flatten(picture: &Picture, corners: &[Corner; 4]) -> Vec<f64> {
    let perspective = Perspective::new(corners);
    let longest = (0..4)
        .map(|at| length(&corners[at], &corners[(at + 1) % 4]))
        .fold(0.0, f64::max);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the samples are held between one and `MOST_SAMPLES`"
    )]
    let samples = (longest / (2 * CELLS) as f64)
        .ceil()
        .clamp(1.0, MOST_SAMPLES as f64) as usize;
    let across = (CELLS * samples) as f64;
    let mut cells = Vec::with_capacity(CELLS * CELLS);
    for row in 0..CELLS {
        for column in 0..CELLS {
            let mut sum = 0.0;
            for down in 0..samples {
                let v = ((row * samples + down) as f64 + 0.5) / across;
                for right in 0..samples {
                    let u = ((column * samples + right) as f64 + 0.5) / across;
                    let (x, y) = perspective.map(u, v);
                    sum += picture.sample(x, y);
                }
            }
            cells.push(sum / (samples * samples) as f64);
        }
    }
    cells
}

/// `cos(π n / 128)` for `n` from 0 to 128, by the recurrence
/// `cos((n + 1) θ) = 2 cos θ cos(n θ) - cos((n - 1) θ)`.
fn cosines() -> [f64; 2 * CELLS + 1] {
    // cos(π / 128), the nearest double.
    const FIRST: f64 = 0.999_698_818_696_204_2;
    let mut cosines = [1.0; 2 * CELLS + 1];
    cosines[1] = FIRST;
    for n in 2..cosines.len() {
        cosines[n] = 2.0 * FIRST * cosines[n - 1] - cosines[n - 2];
    }
    cosines
}

/// The `FREQUENCIES` by `FREQUENCIES` lowest coefficients of the cells' discrete cosine
/// transform (DCT-II, unscaled), the lowest vertical frequency's row first.
fn transform(cells: &[f64]) -> Vec<f64> {
    let cosines = cosines();
    // cos(π (2 n + 1) k / 128), folded into 0 to π, where the table runs.
    let basis = |k: usize, n: usize| {
        let turn = ((2 * n + 1) * k) % (4 * CELLS);
        cosines[turn.min(4 * CELLS - turn)]
    };
    let mut rows = vec![0.0; CELLS * FREQUENCIES];
    for row in 0..CELLS {
        for k in 0..FREQUENCIES {
            rows[row * FREQUENCIES + k] = (0..CELLS)
                .map(|column| cells[row * CELLS + column] * basis(k, column))
                .sum();
        }
    }
    let mut coefficients = Vec::with_capacity(FREQUENCIES * FREQUENCIES);
    for j in 0..FREQUENCIES {
        for k in 0..FREQUENCIES {
            let coefficient = (0..CELLS)
                .map(|row| rows[row * FREQUENCIES + k] * basis(j, row))
                .sum();
            coefficients.push(coefficient);
        }
    }
    coefficients
}

/// One bit for each coefficient: whether it is above the median of them all.
fn bits(coefficients: &[f64]) -> Vec<u8> {
    let mut sorted = coefficients.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    let median = (sorted[middle - 1] + sorted[middle]) / 2.0;
    let mut bytes = vec![0; coefficients.len() / 8];
    for (at, coefficient) in coefficients.iter().enumerate() {
        if *coefficient > median {
            bytes[at / 8] |= 0x80 >> (at % 8);
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(x: f64, y: f64) -> Corner {
        Corner { x, y }
    }

    fn at(corners: &[Corner; 4]) -> Vec<(f64, f64)> {
        corners.iter().map(|corner| (corner.x, corner.y)).collect()
    }

    #[test]
    fn the_cosines_are_the_platforms_to_within_rounding() {
        for (n, cosine) in cosines().iter().enumerate() {
            let expected = (std::f64::consts::PI * n as f64 / 128.0).cos();
            assert!((cosine - expected).abs() < 1e-13, "cos({n}π/128)");
        }
    }

    #[test]
    fn corners_in_any_order_are_put_upright_from_the_top_left() {
        let upright_card = [
            corner(0.0, 0.0),
            corner(63.0, 0.0),
            corner(63.0, 88.0),
            corner(0.0, 88.0),
        ];
        let expected = at(&upright_card);
        for start in 0..4 {
            let mut given = upright_card.to_vec();
            given.rotate_left(start);
            assert_eq!(at(&upright(&given).unwrap()), expected);
            given.reverse();
            assert_eq!(at(&upright(&given).unwrap()), expected);
        }
    }

    #[test]
    fn a_card_lying_on_its_side_is_read_with_its_left_side_as_its_top() {
        let sideways = [
            corner(0.0, 0.0),
            corner(88.0, 0.0),
            corner(88.0, 63.0),
            corner(0.0, 63.0),
        ];
        assert_eq!(
            at(&upright(&sideways).unwrap()),
            [(0.0, 63.0), (0.0, 0.0), (88.0, 0.0), (88.0, 63.0)]
        );
    }

    #[test]
    fn corners_that_outline_no_card_are_refused() {
        let line = [
            corner(0.0, 0.0),
            corner(1.0, 1.0),
            corner(2.0, 2.0),
            corner(3.0, 3.0),
        ];
        let dart = [
            corner(0.0, 0.0),
            corner(10.0, 0.0),
            corner(2.0, 2.0),
            corner(0.0, 10.0),
        ];
        let three = [corner(0.0, 0.0), corner(10.0, 0.0), corner(0.0, 10.0)];
        let endless = [
            corner(0.0, 0.0),
            corner(f64::INFINITY, 0.0),
            corner(1.0, 1.0),
            corner(0.0, 1.0),
        ];
        for corners in [&line[..], &dart, &three, &endless] {
            assert!(upright(corners).is_none(), "{corners:?}");
        }
    }

    #[test]
    fn the_perspective_takes_the_square_to_the_corners() {
        let corners = [
            corner(10.0, 5.0),
            corner(70.0, 12.0),
            corner(64.0, 100.0),
            corner(3.0, 90.0),
        ];
        let perspective = Perspective::new(&corners);
        for ((u, v), expected) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
            .into_iter()
            .zip(&corners)
        {
            let (x, y) = perspective.map(u, v);
            assert!((x - expected.x).abs() < 1e-9 && (y - expected.y).abs() < 1e-9);
        }
    }

    #[test]
    fn half_the_bits_are_set() {
        let coefficients: Vec<f64> = (0..256).map(|n| f64::from((n * 37) % 256)).collect();
        let ones: u32 = bits(&coefficients)
            .iter()
            .map(|byte| byte.count_ones())
            .sum();
        assert_eq!(ones, 128);
    }
}

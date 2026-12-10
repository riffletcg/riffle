//! Drawn stand-ins for cards, and photographs of them: turned, tilted, blurred, lit
//! unevenly, and noisy, with the corners a card finder would give.
//!
//! Every card shares one layout, as a game's cards do, and differs in the colour of its
//! frame, the shapes of its art, and the length of its lines of text. No card is a real one.

#![allow(dead_code)]

use riffle_core_api::{CardPicture, Corner};

/// A small seeded generator, so that a seed always draws the same card and photograph.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Roughly normal, with a standard deviation of 1.
    fn normal(&mut self) -> f64 {
        (0..12).map(|_| self.between(0.0, 1.0)).sum::<f64>() - 6.0
    }

    fn colour(&mut self) -> Colour {
        [0; 3].map(|_| self.between(0.0, 255.0))
    }
}

type Colour = [f64; 3];

/// A picture in red, green, and blue from 0 to 255.
#[derive(Clone)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pixels: Vec<Colour>,
}

impl Image {
    fn new(width: usize, height: usize, colour: Colour) -> Self {
        Self {
            width,
            height,
            pixels: vec![colour; width * height],
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a shape is drawn inside the picture, so each edge is a pixel's place"
    )]
    fn fill(&mut self, [left, top, right, bottom]: [f64; 4], round: bool, colour: Colour) {
        let (rows, columns) = (top as usize..bottom as usize, left as usize..right as usize);
        for row in rows {
            for column in columns.clone() {
                let across = (column as f64 + 0.5 - (left + right) / 2.0) / ((right - left) / 2.0);
                let down = (row as f64 + 0.5 - (top + bottom) / 2.0) / ((bottom - top) / 2.0);
                if !round || across * across + down * down <= 1.0 {
                    self.pixels[row * self.width + column] = colour;
                }
            }
        }
    }

    fn at(&self, x: f64, y: f64) -> Colour {
        let x = (x - 0.5).clamp(0.0, (self.width - 1) as f64);
        let y = (y - 0.5).clamp(0.0, (self.height - 1) as f64);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the point was held within the picture, so its whole part is a pixel's place"
        )]
        let (left, top) = (x as usize, y as usize);
        let (right, bottom) = (
            (left + 1).min(self.width - 1),
            (top + 1).min(self.height - 1),
        );
        let (across, down) = (x - left as f64, y - top as f64);
        let pixel = |column: usize, row: usize| self.pixels[row * self.width + column];
        [0, 1, 2].map(|channel| {
            let upper =
                pixel(left, top)[channel] * (1.0 - across) + pixel(right, top)[channel] * across;
            let lower = pixel(left, bottom)[channel] * (1.0 - across)
                + pixel(right, bottom)[channel] * across;
            upper * (1.0 - down) + lower * down
        })
    }

    /// The picture's pixels with the given corners.
    fn picture(&self, corners: [(f64, f64); 4]) -> CardPicture {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the value is held between nought and 255"
        )]
        let channel = |value: f64| value.round().clamp(0.0, 255.0) as u8;
        let pixels = self.pixels.iter();
        CardPicture {
            width: u32::try_from(self.width).unwrap(),
            height: u32::try_from(self.height).unwrap(),
            pixels: pixels
                .flat_map(|[red, green, blue]| {
                    [channel(*red), channel(*green), channel(*blue), 255]
                })
                .collect(),
            corners: corners.map(|(x, y)| Corner { x, y }).to_vec(),
        }
    }

    /// The card straight on and filling the picture, as a catalog's scan shows it.
    pub fn straight_on(&self) -> CardPicture {
        let (width, height) = (self.width as f64, self.height as f64);
        self.picture([(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)])
    }

    /// Blur by a box of the radius three times over, which is close to a Gaussian blur.
    fn blur(&mut self, radius: usize) {
        let (width, height) = (self.width, self.height);
        for _pass in 0..3 {
            for (step, lines, length, start) in
                [(1, height, width, width), (width, width, height, 1)]
            {
                for line in 0..lines {
                    let at = |offset: usize| line * start + offset * step;
                    let before: Vec<Colour> =
                        (0..length).map(|offset| self.pixels[at(offset)]).collect();
                    // A running sum over the window, which moves one pixel at a time.
                    let mut sum = [0.0; 3];
                    for pixel in &before[..radius.min(length)] {
                        (0..3).for_each(|channel| sum[channel] += pixel[channel]);
                    }
                    for offset in 0..length {
                        if let Some(entering) = before.get(offset + radius) {
                            (0..3).for_each(|channel| sum[channel] += entering[channel]);
                        }
                        if offset > radius {
                            let leaving = before[offset - radius - 1];
                            (0..3).for_each(|channel| sum[channel] -= leaving[channel]);
                        }
                        let count = ((offset + radius).min(length - 1) + 1
                            - offset.saturating_sub(radius))
                            as f64;
                        self.pixels[at(offset)] = sum.map(|total| total / count);
                    }
                }
            }
        }
    }
}

const FRAMES: [Colour; 6] = [
    [235.0, 230.0, 205.0],
    [40.0, 90.0, 170.0],
    [50.0, 45.0, 45.0],
    [190.0, 60.0, 45.0],
    [45.0, 130.0, 70.0],
    [200.0, 170.0, 80.0],
];

/// A card drawn from a seed, 63 by 88 millimetres at four pixels to the millimetre.
pub fn card(seed: u64) -> Image {
    let unit = 4.0;
    let box_of = |left: f64, top: f64, right: f64, bottom: f64| {
        [left, top, right, bottom].map(|edge| edge * unit)
    };
    let mut random = Random::new(seed);
    let mut card = Image::new(252, 352, [13.0; 3]);
    let frame = FRAMES[(random.next() % 6) as usize];
    let frame = frame.map(|channel| (channel + random.between(-15.0, 15.0)).clamp(0.0, 255.0));
    card.fill(box_of(3.0, 3.0, 60.0, 85.0), false, frame);
    let (paper, ink) = ([242.0, 240.0, 232.0], [20.0; 3]);
    card.fill(box_of(5.0, 5.0, 58.0, 11.0), false, paper);
    let name = random.between(15.0, 40.0);
    card.fill(box_of(6.5, 7.0, 6.5 + name, 9.0), false, ink);
    let art = box_of(5.0, 12.0, 58.0, 52.0);
    card.fill(art, false, random.colour());
    for _shape in 0..14 {
        let colour = random.colour();
        let (width, height) = (
            random.between(4.0, 30.0) * unit,
            random.between(4.0, 30.0) * unit,
        );
        let (x, y) = (
            random.between(art[0], art[2]),
            random.between(art[1], art[3]),
        );
        let shape = [
            (x - width / 2.0).max(art[0]),
            (y - height / 2.0).max(art[1]),
            (x + width / 2.0).min(art[2]),
            (y + height / 2.0).min(art[3]),
        ];
        card.fill(shape, random.between(0.0, 1.0) < 0.5, colour);
    }
    card.fill(box_of(5.0, 53.0, 58.0, 58.0), false, paper);
    let kind = random.between(15.0, 40.0);
    card.fill(box_of(6.5, 54.5, 6.5 + kind, 56.5), false, ink);
    card.fill(box_of(5.0, 59.0, 58.0, 81.0), false, paper);
    for line in 0..2 + random.next() % 5 {
        let (top, length) = (61.0 + line as f64 * 3.5, random.between(20.0, 49.0));
        card.fill(box_of(6.5, top, 6.5 + length, top + 1.6), false, ink);
    }
    card.fill(box_of(6.0, 83.0, 30.0, 84.5), false, [230.0; 3]);
    card
}

/// How a card is photographed.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// Degrees the card is turned in the picture, clockwise.
    pub turn: f64,
    /// How much narrower the card's top is than its bottom, as a card leaned away.
    pub tilt: f64,
    /// The card's height as a share of the picture's.
    pub size: f64,
    /// How bright the light is, 1 for as drawn.
    pub light: f64,
    /// The exponent of the camera's tone curve, 1 for as drawn.
    pub gamma: f64,
    /// How much darker the right edge of the picture is than its left.
    pub shade: f64,
    /// The radius of the blur, in pixels.
    pub blur: usize,
    /// The standard deviation of the noise, out of 255.
    pub noise: f64,
    /// How far each corner the finder gives may be from the card's, as a share of its width.
    pub missed_by: f64,
}

impl Default for Shot {
    fn default() -> Self {
        Self {
            turn: 0.0,
            tilt: 0.0,
            size: 0.8,
            light: 1.0,
            gamma: 1.0,
            shade: 0.0,
            blur: 0,
            noise: 0.0,
            missed_by: 0.0,
        }
    }
}

/// Photograph a card lying on a table, and give the photograph with the corners a finder
/// would give: the card's own, missed by up to the shot's share.
pub fn photograph(
    card: &Image,
    shot: &Shot,
    seed: u64,
    (width, height): (usize, usize),
) -> CardPicture {
    let mut random = Random::new(seed);
    let card_height = height as f64 * shot.size;
    let card_width = card_height * 63.0 / 88.0;
    let centre_x = width as f64 / 2.0 + random.between(-10.0, 10.0);
    let centre_y = height as f64 / 2.0 + random.between(-10.0, 10.0);
    let (sine, cosine) = shot.turn.to_radians().sin_cos();
    let place = |x: f64, y: f64| {
        (
            centre_x + x * cosine - y * sine,
            centre_y + x * sine + y * cosine,
        )
    };
    let top = card_width / 2.0 * (1.0 - shot.tilt);
    let corners = [
        place(-top, -card_height / 2.0),
        place(top, -card_height / 2.0),
        place(card_width / 2.0, card_height / 2.0),
        place(-card_width / 2.0, card_height / 2.0),
    ];
    let unproject = inverse(&corners);
    let mut photo = Image::new(width, height, [0.0; 3]);
    for row in 0..height {
        for column in 0..width {
            let mut colour = [0.0; 3];
            for (right, down) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (u, v) = unproject(column as f64 + right, row as f64 + down);
                let seen = if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) {
                    card.at(u * card.width as f64, v * card.height as f64)
                } else {
                    let grain = ((column * 7 + row * 13) % 17) as f64 * 1.5 - 12.0;
                    [120.0 + grain, 100.0 + grain, 80.0 + grain]
                };
                (0..3).for_each(|channel| colour[channel] += seen[channel] / 4.0);
            }
            photo.pixels[row * width + column] = colour;
        }
    }
    if shot.blur > 0 {
        photo.blur(shot.blur);
    }
    for (at, pixel) in photo.pixels.iter_mut().enumerate() {
        let shade = 1.0 - shot.shade * (at % width) as f64 / width as f64;
        for channel in pixel.iter_mut() {
            let lit = (*channel / 255.0 * shot.light * shade).clamp(0.0, 1.0);
            let noise = if shot.noise > 0.0 {
                shot.noise * random.normal()
            } else {
                0.0
            };
            *channel = 255.0 * lit.powf(shot.gamma) + noise;
        }
    }
    let miss = shot.missed_by * card_width;
    photo.picture(corners.map(|(x, y)| {
        (
            x + random.between(-miss, miss),
            y + random.between(-miss, miss),
        )
    }))
}

/// The map from a point in the photograph to where it falls on the card, from 0 to 1 across
/// and down, for a card with these corners from its top left, clockwise.
fn inverse(corners: &[(f64, f64); 4]) -> impl Fn(f64, f64) -> (f64, f64) {
    let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = *corners;
    let (sum_x, sum_y) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
    let (dx1, dx2, dy1, dy2) = (x1 - x2, x3 - x2, y1 - y2, y3 - y2);
    let denominator = dx1 * dy2 - dx2 * dy1;
    let g = (sum_x * dy2 - dx2 * sum_y) / denominator;
    let h = (dx1 * sum_y - sum_x * dy1) / denominator;
    let [a, b, c] = [x1 - x0 + g * x1, x3 - x0 + h * x3, x0];
    let [d, e, f] = [y1 - y0 + g * y1, y3 - y0 + h * y3, y0];
    // The adjugate of [[a, b, c], [d, e, f], [g, h, 1]].
    let m = [
        e - f * h,
        c * h - b,
        b * f - c * e,
        f * g - d,
        a - c * g,
        c * d - a * f,
        d * h - e * g,
        b * g - a * h,
        a * e - b * d,
    ];
    move |x, y| {
        let w = m[6] * x + m[7] * y + m[8];
        (
            (m[0] * x + m[1] * y + m[2]) / w,
            (m[3] * x + m[4] * y + m[5]) / w,
        )
    }
}

/// The share of bits two fingerprints differ in.
pub fn distance(one: &[u8], other: &[u8]) -> f64 {
    let differing: u32 = one
        .iter()
        .zip(other)
        .map(|(one, other)| (one ^ other).count_ones())
        .sum();
    f64::from(differing) / (one.len() * 8) as f64
}

/// The named conditions the method is measured under, each changing one thing from a card
/// photographed straight on, and one changing all of them.
pub fn conditions() -> Vec<(&'static str, Shot)> {
    let shot = Shot::default();
    vec![
        ("straight on", shot),
        (
            "turned 15°",
            Shot {
                turn: 15.0,
                size: 0.55,
                ..shot
            },
        ),
        (
            "turned 40°",
            Shot {
                turn: 40.0,
                size: 0.55,
                ..shot
            },
        ),
        ("tilted, top 15% narrower", Shot { tilt: 0.15, ..shot }),
        ("small, 40% of the frame", Shot { size: 0.4, ..shot }),
        ("blurred, radius 2", Shot { blur: 2, ..shot }),
        ("blurred, radius 4", Shot { blur: 4, ..shot }),
        ("dim, 60% light", Shot { light: 0.6, ..shot }),
        ("tone curve, gamma 1.5", Shot { gamma: 1.5, ..shot }),
        (
            "uneven light, 40% darker across",
            Shot { shade: 0.4, ..shot },
        ),
        ("noise, σ 8", Shot { noise: 8.0, ..shot }),
        (
            "corners missed by 1%",
            Shot {
                missed_by: 0.01,
                ..shot
            },
        ),
        (
            "corners missed by 2%",
            Shot {
                missed_by: 0.02,
                ..shot
            },
        ),
        (
            "corners missed by 3%",
            Shot {
                missed_by: 0.03,
                ..shot
            },
        ),
        (
            "all at once",
            Shot {
                turn: 12.0,
                tilt: 0.1,
                size: 0.6,
                light: 0.75,
                gamma: 1.2,
                shade: 0.3,
                blur: 2,
                noise: 5.0,
                missed_by: 0.015,
            },
        ),
    ]
}

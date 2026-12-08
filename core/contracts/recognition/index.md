# A recognition index

A recognition index holds one fingerprint for each printing of a game's cards in each finish, with what is printed on the card, and the numbers a scan is decided by. It is one file that is searched where it lies: every section after the header has a fixed width, so nothing is parsed or copied to find an entry.

The core reads and writes this format in `core/crates/recognition`. Whatever builds an index and whatever scans against it must make fingerprints by the same method, which the index names in `model_version`. The core makes two methods itself, described under [Methods](#methods); a platform makes any other.

## Layout

All numbers are little-endian. Every section starts at a multiple of eight bytes from the start of the file, and the bytes that pad a section are zero.

| Section | Size in bytes | What it holds |
| --- | --- | --- |
| Magic | 8 | The ASCII text `RIFFLEIX`. |
| Major version | 2 | Unsigned. This document describes version 1. |
| Minor version | 2 | Unsigned. This document describes version 0. |
| Metadata length | 4 | Unsigned: the length of the metadata that follows. |
| Metadata | as given | One JSON object in UTF-8, described below. |
| Fingerprints | `entries` × `fingerprint_bytes` | Each entry's fingerprint, in the order of the entries. |
| Entries | `entries` × 24 | For each entry, six unsigned 32-bit string numbers: product, illustration, finish, printed code, printed number, and language. |
| String offsets | (`strings` + 1) × 4 | Unsigned 32-bit offsets into the string text. String `n` is the bytes from offset `n` to offset `n + 1`. |
| String text | `string_bytes` | Every string, one after another, in UTF-8. |

The file ends where the string text ends. A reader refuses a file of any other length.

### Strings

Every text of an entry is stored once in the string table, and an entry names it by its number. The strings are in ascending order of their bytes with no string twice, so a text is found by halving. String 0 is always the empty string, and an entry names it for a field the printing does not have: no illustration, no printed code, or no printed number.

Printed text is stored in the form it is compared in:

| Field | Stored as |
| --- | --- |
| Printed code, printed number | Outer spaces removed, upper case, and leading zeros removed, so `007` and `7` are one number. A text of zeros alone is `0`. |
| Language | Outer spaces removed, lower case. |
| Finish | Outer spaces removed, lower case. |
| Product, illustration | As given. |

Text read from a card, and a session's locks, are put in the same form before they are compared.

### Metadata

| Key | Type | Meaning |
| --- | --- | --- |
| `game` | string | The game the index is for. |
| `release` | string, optional | The data release the index was built from. A scan's stamp names it. |
| `model_version` | string | The method and version that made the fingerprints. |
| `metric` | `hamming` or `cosine` | How two fingerprints are compared, as below. |
| `fingerprint_bytes` | integer above 0 | The length of every fingerprint. |
| `entries` | integer | The number of entries. |
| `strings` | integer above 0 | The number of strings. |
| `string_bytes` | integer | The length of the string text. |
| `threshold` | number from 0 to 1 | The score a candidate must reach to be the card. |
| `margin` | number from 0 to 1 | The lead the best candidate must have over the next product to be accepted without asking. |
| `weights` | object | `picture` (above 0), `code`, `number`, and `language` (0 or more): how much each reading counts in a score. |
| `code_vetoes` | boolean | Whether a printed code that was read rules out every printing with another code. |

A reader ignores a key it does not know, which is how a later minor version adds one. A file whose major version is newer than the reader's is refused with `update_required`.

The threshold, the margin, the weights, and the veto are measured on labelled photographs when an index is built. They are part of the index and not of the code that reads it.

## How two fingerprints are compared

Both metrics give a likeness from 0 to 1.

- **`hamming`**: the share of bits that are the same in the two fingerprints.
- **`cosine`**: each byte is a signed component of a vector, from -128 to 127. The likeness is the cosine of the angle between the two vectors, the dot product divided by the product of the two lengths, with a negative cosine counted as 0. The sums are exact integers, and each length is the square root of its sum as a double, taken separately, so that every build gives the same bits.

## How a scan is decided

A scan gives a fingerprint and whichever of a printed code, a collector number, and a language were read from the card. A reading the index does not hold as a string is taken as not read, since it is more likely a misreading than a card the index lacks.

Every entry is scored:

```
score = (picture weight × likeness + the weights of the readings that agree with the entry)
        ÷ (picture weight + the weights of every reading that was read)
```

With nothing read, the score is the likeness. An entry is set aside, and is not scored against the others, when:

- one of the session's locks names another set or another language than the entry's (`lock`), or
- `code_vetoes` is true and the code that was read is not the entry's (`code_veto`).

A lock on a text the index does not hold sets every entry aside. The entries that remain are ranked by score, one for each product, with ties broken by the order of the product's and then the finish's strings. Then:

| When | Outcome | Reason |
| --- | --- | --- |
| The best score reaches the threshold, and leads the next product's by the margin | `accept` | |
| The best score reaches the threshold without that lead, and the session takes the first match | `accept` | |
| The best score reaches the threshold without that lead | `ask` | `thin_margin` |
| No remaining entry reaches the threshold, and the likeness of an entry that was set aside does | `ask` | `lock` or `code_veto`, whichever set it aside |
| Otherwise | `refuse` | `no_match` |

A product in two finishes is one candidate, because a fingerprint of a picture does not tell a foil from a card that is not.

## Methods

A method is named with its version, and a change to anything it computes is a new version. The core makes these two, from different kinds of picture; given the other kind, it refuses with `recognition.picture_kind`.

| Method | Made from | `metric` | `fingerprint_bytes` | Recognises |
| --- | --- | --- | --- | --- |
| `exact-bytes-1` | a picture's file | `hamming` | 32 | the same file, byte for byte, and no photograph |
| `card-dct256-1` | a picture's pixels and the four corners of the card in it | `hamming` | 32 | a photograph of a card an index holds a picture of |

A platform's own methods, such as `vision-featureprint2-int8-1` on Apple's systems, are made by its app, and the core refuses them with `recognition.method_unknown`. An index made by `card-dct256-1` serves every platform, since each makes the same bytes from the same picture.

### `exact-bytes-1`

The SHA-256 of the picture's file.

### `card-dct256-1`

A perceptual hash of the card, seen straight on. The host finds the card and gives the picture's pixels, as red, green, blue, and alpha bytes a row at a time from the top, with the card's four corners in pixels from the picture's top left, `x` to the right and `y` down. A picture of a card alone, such as a catalog's scan, has the picture's own corners. The steps:

1. **The corners, upright.** The four corners are put in order of their angle around their mean, clockwise as the picture shows them, starting from straight right. They are refused with `recognition.picture_invalid` (`corners`) unless there are four, each is finite, and the outline turns the same way at every corner. The card's top and bottom are the pair of opposite sides with the smaller sum of lengths, or, on a tie, the pair that holds the side from the first corner to the second. Its top is the one of those whose midpoint is higher in the picture, or, if neither is, further left. Its first corner is the top's left end. A card upside down is therefore read upside down; an index holds cards upright, and a person holds them so.
2. **The card, flattened.** The projective map takes the unit square to the corners: (0, 0) to the top left, (1, 0) to the top right, (1, 1) to the bottom right, and (0, 1) to the bottom left (Heckbert, 1989). The card is divided into 64 by 64 cells. Each cell's value is the mean of `s` by `s` samples, where `s` is the card's longest side in pixels divided by 128, rounded up, and kept between 1 and 8. Sample `(a, b)` of the cell in row `r` and column `c` is at `u = (c × s + a + 0.5) / (64 × s)` across and `v = (r × s + b + 0.5) / (64 × s)` down, and the samples are added a row of them at a time: `b` from 0, and within it `a` from 0. A sample at a point is the luminance between the four nearest pixel centres, by bilinear interpolation, with a point outside the picture taking the nearest edge's value. A pixel's luminance is `299 × red + 587 × green + 114 × blue`; alpha is not read.
3. **The frequencies.** The 16 by 16 lowest coefficients of the cells' two-dimensional discrete cosine transform, unscaled: `F(j, k) = Σ_row Σ_column cell(row, column) × cos(π (2 row + 1) j / 128) × cos(π (2 column + 1) k / 128)`, for vertical frequency `j` and horizontal frequency `k` from 0 to 15. Each sum runs in order from row 0 and from column 0, the rows' sums first. The cosines are `cos(π n / 128)` from a table made by the recurrence `c(n + 1) = 2 c(1) c(n) - c(n - 1)` from `c(0) = 1` and `c(1) = 0.9996988186962042`, so no platform's own cosine is used.
4. **The bits.** The median is the mean of the 128th and 129th of the 256 coefficients in ascending order. Each coefficient above it is a 1. The coefficients are taken with `j` before `k`, `F(0, 0)` first, into the highest bit of the first byte onward.

Every step is an addition, multiplication, division, square root, rounding up, or comparison of doubles in a fixed order, which IEEE 754 makes exact, so every build gives the same bytes. `recognition/photos.jsonl` holds this method's vectors, from `card.rgba`.

The pixels are refused with `recognition.picture_invalid` (`pixels`) when the width or the height is 0 or the pixels are not four bytes for each.

Why the DCT's low frequencies, why 256 bits, and how far the hash moves under turning, tilting, blur, light, noise, and a finder's error, on drawn cards, are in `core/crates/recognition/README.md`. No threshold or margin is part of the method: they are measured for each index, on labelled photographs.

## The fixture

`index.json` is a made-up index of seven entries with eight-byte fingerprints compared bit by bit, and `fixture.index` is the file the core writes from it. `vectors.jsonl` holds scans against it. Its threshold, margin, and weights were written for the vectors and were not measured on anything.

Each vector has a `name`, the `fingerprint` as base64url text without padding, the `signals` that were read, the session's `settings`, and `expected`, the `scan` result without its stamp.

`card.rgba` is a picture for `photos.jsonl`: 64 by 80 pixels, as red, green, blue, and alpha bytes a row at a time from the top, of a drawn card turned on a table. A vector names it as its `card`'s `pixels`, with the `width`, the `height`, and the `corners`.

//! A game's index of fingerprints, as one file that is searched where it lies.
//!
//! The format is written out in `core/contracts/recognition/index.md`. Every section after
//! the header has a fixed width, so an entry is found by arithmetic and nothing is copied
//! or parsed to search.

use std::collections::BTreeSet;

use riffle_core_api::{Code, IndexEntry, IndexSpec, Problem, text_to_bytes};
use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 8] = b"RIFFLEIX";
/// The version of the format this core reads and writes.
const MAJOR: u16 = 1;
const MINOR: u16 = 0;
/// The fixed part of the header: the magic, the two versions, and the metadata's length.
const FIXED: usize = 16;
/// The strings of an entry: product, illustration, finish, code, number, and language.
const FIELDS: usize = 6;
const ENTRY_BYTES: usize = FIELDS * 4;

/// How two fingerprints are compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// The share of bits that are the same.
    Hamming,
    /// The cosine between two vectors of signed bytes, with a negative one counted as none.
    Cosine,
}

/// How much each reading counts in a candidate's score.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weights {
    pub picture: f64,
    pub code: f64,
    pub number: f64,
    pub language: f64,
}

/// What an index says about itself and how its scans are decided, as JSON in the header.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Metadata {
    pub game: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    pub model_version: String,
    pub metric: Metric,
    pub fingerprint_bytes: u32,
    pub entries: u32,
    pub strings: u32,
    pub string_bytes: u32,
    pub threshold: f64,
    pub margin: f64,
    pub weights: Weights,
    pub code_vetoes: bool,
}

/// A printed code or number in the form it is compared in: no outer spaces, upper case,
/// and no leading zeros, so that `007` and `7` are one number.
pub fn fold_printed(text: &str) -> String {
    let folded = text.trim().to_uppercase();
    let stripped = folded.trim_start_matches('0');
    if stripped.is_empty() && !folded.is_empty() {
        "0".to_owned()
    } else {
        stripped.to_owned()
    }
}

/// A language code in the form it is compared in.
pub fn fold_language(text: &str) -> String {
    text.trim().to_lowercase()
}

fn invalid(what: &str) -> Problem {
    Problem::new(Code::RecognitionIndexInvalid, "", &[("what", what.into())])
}

fn padded(length: usize) -> usize {
    length.next_multiple_of(8)
}

fn number_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

/// One entry of an index, as numbers of strings in the index's table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub product: u32,
    pub illustration: u32,
    pub finish: u32,
    pub code: u32,
    pub number: u32,
    pub language: u32,
}

/// Where each section of an index lies, worked out once from its header.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub metadata: Metadata,
    fingerprints: usize,
    entries: usize,
    offsets: usize,
    text: usize,
}

impl Layout {
    /// Read an index's header and check the whole file against it, so that every later
    /// read is in bounds and every string is text.
    pub fn read(bytes: &[u8]) -> Result<Self, Problem> {
        if bytes.len() < FIXED || &bytes[..8] != MAGIC {
            return Err(invalid("magic"));
        }
        let major = u16::from_le_bytes([bytes[8], bytes[9]]);
        if major > MAJOR {
            let params = [("what", "index".into()), ("name", u32::from(major).into())];
            return Err(Problem::new(Code::UpdateRequired, "", &params));
        }
        let length = number_at(bytes, 12) as usize;
        let header = bytes
            .get(FIXED..FIXED + length)
            .ok_or_else(|| invalid("metadata"))?;
        let metadata: Metadata = serde_json::from_slice(header).map_err(|_| invalid("metadata"))?;
        let (count, width) = (
            metadata.entries as usize,
            metadata.fingerprint_bytes as usize,
        );
        let strings = metadata.strings as usize;
        let in_range = |score: f64| (0.0..=1.0).contains(&score);
        let weights = [
            metadata.weights.picture,
            metadata.weights.code,
            metadata.weights.number,
            metadata.weights.language,
        ];
        let weighable = weights
            .iter()
            .all(|weight| weight.is_finite() && *weight >= 0.0)
            && metadata.weights.picture > 0.0;
        if major != MAJOR
            || width == 0
            || strings == 0
            || !in_range(metadata.threshold)
            || !in_range(metadata.margin)
            || !weighable
        {
            return Err(invalid("metadata"));
        }

        // Sizes are summed in 64 bits, so a header that claims more than a browser's 32 bits
        // can address is a wrong length and not an overflow.
        let fingerprints = padded(FIXED + length);
        let entries_at = (fingerprints as u64 + count as u64 * width as u64).next_multiple_of(8);
        let offsets_at = entries_at + count as u64 * ENTRY_BYTES as u64;
        let text_at = offsets_at + (strings as u64 + 1) * 4;
        if bytes.len() as u64 != text_at + u64::from(metadata.string_bytes) {
            return Err(invalid("length"));
        }
        let (entries, offsets, text) = (entries_at as usize, offsets_at as usize, text_at as usize);
        let layout = Self {
            metadata,
            fingerprints,
            entries,
            offsets,
            text,
        };
        layout.check_strings(bytes)?;
        let numbers = &bytes[entries..offsets];
        let known = |at: usize| (number_at(numbers, at) as usize) < strings;
        if !(0..count * FIELDS).all(|field| known(field * 4)) {
            return Err(invalid("entries"));
        }
        Ok(layout)
    }

    /// The table of strings: its offsets rise, end where the text ends, and cut the text
    /// only between characters. The first string is the empty one, which stands for absent.
    fn check_strings(&self, bytes: &[u8]) -> Result<(), Problem> {
        let text = std::str::from_utf8(&bytes[self.text..]).map_err(|_| invalid("strings"))?;
        let offset = |string: usize| number_at(bytes, self.offsets + string * 4) as usize;
        let strings = self.metadata.strings as usize;
        let rising = (0..strings).all(|string| offset(string) <= offset(string + 1));
        let bounded = offset(0) == 0 && offset(1) == 0 && offset(strings) == text.len();
        if !rising || !bounded || !(1..strings).all(|string| text.is_char_boundary(offset(string)))
        {
            return Err(invalid("strings"));
        }
        Ok(())
    }
}

/// An index over the bytes of its file, wherever they are: read into memory or mapped.
#[derive(Clone, Copy)]
pub struct Index<'a> {
    bytes: &'a [u8],
    layout: &'a Layout,
}

impl<'a> Index<'a> {
    /// View bytes through the layout that was read from them.
    pub fn new(bytes: &'a [u8], layout: &'a Layout) -> Self {
        Self { bytes, layout }
    }

    pub fn metadata(&self) -> &'a Metadata {
        &self.layout.metadata
    }

    pub fn len(&self) -> usize {
        self.layout.metadata.entries as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every fingerprint, one after another, each `fingerprint_bytes` long.
    pub fn fingerprints(&self) -> &'a [u8] {
        &self.bytes[self.layout.fingerprints..][..self.len() * self.width()]
    }

    pub fn width(&self) -> usize {
        self.layout.metadata.fingerprint_bytes as usize
    }

    pub fn entry(&self, at: usize) -> Entry {
        let numbers = &self.bytes[self.layout.entries + at * ENTRY_BYTES..];
        let field = |field: usize| number_at(numbers, field * 4);
        Entry {
            product: field(0),
            illustration: field(1),
            finish: field(2),
            code: field(3),
            number: field(4),
            language: field(5),
        }
    }

    fn offset(&self, string: u32) -> usize {
        number_at(self.bytes, self.layout.offsets + string as usize * 4) as usize
    }

    /// The string with a number. The layout checked every offset when it was read.
    pub fn string(&self, string: u32) -> &'a str {
        let text = &self.bytes[self.layout.text..];
        std::str::from_utf8(&text[self.offset(string)..self.offset(string + 1)])
            .expect("the layout checked the strings")
    }

    /// The string with a number, or nothing for the empty string that stands for absent.
    pub fn optional(&self, string: u32) -> Option<String> {
        Some(self.string(string))
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    }

    /// The number of a string, found by halving, since the table is in order.
    pub fn find(&self, text: &str) -> Option<u32> {
        let (mut low, mut high) = (0, self.layout.metadata.strings);
        while low < high {
            let middle = low + (high - low) / 2;
            match self.string(middle).cmp(text) {
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Greater => high = middle,
                std::cmp::Ordering::Equal => return Some(middle),
            }
        }
        None
    }
}

/// Write an index from its entries.
pub fn build(spec: &IndexSpec, entries: &[IndexEntry]) -> Result<Vec<u8>, Problem> {
    let metric: Metric = serde_json::from_value(serde_json::Value::String(spec.metric.clone()))
        .map_err(|_| invalid("metric"))?;
    let width = spec.fingerprint_bytes as usize;
    let fields = |entry: &IndexEntry| {
        [
            entry.product_id.clone(),
            entry.illustration_id.clone().unwrap_or_default(),
            entry.finish.trim().to_lowercase(),
            entry
                .printed_code
                .as_deref()
                .map(fold_printed)
                .unwrap_or_default(),
            entry
                .printed_number
                .as_deref()
                .map(fold_printed)
                .unwrap_or_default(),
            fold_language(&entry.lang),
        ]
    };
    let rows: Vec<[String; FIELDS]> = entries.iter().map(fields).collect();
    let mut table: BTreeSet<&str> = rows.iter().flatten().map(String::as_str).collect();
    table.insert("");
    let table: Vec<&str> = table.into_iter().collect();
    let numbered = |text: &str| {
        table
            .binary_search(&text)
            .expect("every string is in the table")
    };
    let count = |length: usize| u32::try_from(length).map_err(|_| invalid("size"));

    let metadata = Metadata {
        game: spec.game.clone(),
        release: spec.release.clone(),
        model_version: spec.model_version.clone(),
        metric,
        fingerprint_bytes: spec.fingerprint_bytes,
        entries: count(entries.len())?,
        strings: count(table.len())?,
        string_bytes: count(table.iter().map(|text| text.len()).sum())?,
        threshold: spec.threshold,
        margin: spec.margin,
        weights: Weights {
            picture: spec.picture_weight,
            code: spec.code_weight,
            number: spec.number_weight,
            language: spec.language_weight,
        },
        code_vetoes: spec.code_vetoes,
    };
    let header = serde_json::to_vec(&metadata).expect("metadata has a JSON form");

    let mut bytes = MAGIC.to_vec();
    bytes.extend_from_slice(&MAJOR.to_le_bytes());
    bytes.extend_from_slice(&MINOR.to_le_bytes());
    bytes.extend_from_slice(&count(header.len())?.to_le_bytes());
    bytes.extend_from_slice(&header);
    bytes.resize(padded(bytes.len()), 0);
    for (at, entry) in entries.iter().enumerate() {
        let fingerprint = text_to_bytes(&entry.fingerprint).filter(|bytes| bytes.len() == width);
        let fingerprint = fingerprint.ok_or_else(|| {
            let path = format!("/entries/{at}/fingerprint");
            Problem::new(
                Code::RecognitionIndexInvalid,
                path,
                &[("what", "fingerprint".into())],
            )
        })?;
        bytes.extend_from_slice(&fingerprint);
    }
    bytes.resize(padded(bytes.len()), 0);
    for string in rows.iter().flatten() {
        bytes.extend_from_slice(&count(numbered(string))?.to_le_bytes());
    }
    let mut offset = 0;
    for text in &table {
        bytes.extend_from_slice(&count(offset)?.to_le_bytes());
        offset += text.len();
    }
    bytes.extend_from_slice(&count(offset)?.to_le_bytes());
    for text in &table {
        bytes.extend_from_slice(text.as_bytes());
    }
    // What was written must read back, so a spec that no index can hold is refused here.
    Layout::read(&bytes)?;
    Ok(bytes)
}

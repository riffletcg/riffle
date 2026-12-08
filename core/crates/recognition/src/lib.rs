//! Recognition's decision: which product a card is, from the fingerprint of its picture and
//! the text that was read from it.
//!
//! The crate does not read text, and it makes fingerprints by two methods only (see
//! [`fingerprint_card`] and [`fingerprint_picture`]). A host hands it a fingerprint, made by
//! whatever method the index was built with, and the lines its platform's text reader
//! found, which [`read_printed`] turns into what each game prints. The crate looks the
//! fingerprint up in the game's index, scores each candidate, and accepts the best, asks
//! the person, or refuses. It also counts a stack of cards frame by frame, and measures an
//! index's threshold and margin on labelled cards by the same rule a scan is decided by.
//! The threshold, the margin, and the weight of each reading are the index's own data,
//! measured on labelled photographs, and none of them is in this code.
//!
//! The decision owns nothing. The shelf of loaded indexes owns memory, which it fills from
//! bytes or from a file at a path its host gives; it never touches the network.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod calibrate;
pub mod index;
mod perceptual;
mod photo;
mod printed;
mod shelf;
mod stack;

use riffle_core_api::{
    BuiltIndex, Candidate, Code, IndexEntry, IndexInfo, IndexSpec, Outcome, Problem, Scan,
    ScanMode, ScanReason, ScanSettings, Signals, Stamp,
};

pub use calibrate::calibrate;
use index::{Entry, Index, Metric, fold_language, fold_printed};
pub use perceptual::CARD_DCT;
pub use photo::{EXACT_BYTES, fingerprint_card, fingerprint_picture, read_card, read_photo};
pub use printed::read_printed;
pub use shelf::{load, open, recognize, unload};
pub use stack::{see_frame, start_stack, tap_frame};

/// The bars the best candidate must clear to be accepted: a score, and a lead over the
/// next product.
#[derive(Clone, Copy, Debug)]
struct Bars {
    threshold: f64,
    margin: f64,
}

impl Bars {
    fn reached(self, score: f64) -> bool {
        score >= self.threshold
    }

    fn led(self, margin: f64) -> bool {
        margin >= self.margin
    }

    /// Whether a scan that asks on a thin lead accepts a candidate with this score and lead.
    fn accept(self, score: f64, margin: f64) -> bool {
        self.reached(score) && self.led(margin)
    }
}

/// A candidate while the index is searched: an entry, how alike its picture is, and its
/// score with the text that was read.
#[derive(Clone, Copy)]
struct Scored {
    entry: Entry,
    picture: f64,
    score: f64,
    excluded: Option<ScanReason>,
}

impl Scored {
    /// What a candidate is ranked by: its score, or, once it is set aside, its picture
    /// alone, since what matters then is whether the picture matched.
    fn rank(&self) -> f64 {
        if self.excluded.is_some() {
            self.picture
        } else {
            self.score
        }
    }

    /// Whether this candidate comes before another: by rank, the higher first, and then by
    /// the order of their strings, so that equal ranks always list the same way.
    fn before(&self, other: &Self) -> bool {
        let key = |scored: &Self| (scored.entry.product, scored.entry.finish);
        (self.rank(), key(other)) > (other.rank(), key(self))
    }
}

/// The best few candidates, one for each product, kept in order while entries stream by.
struct Best {
    kept: Vec<Scored>,
    most: usize,
}

impl Best {
    fn new(most: usize) -> Self {
        Self {
            kept: Vec::with_capacity(most.saturating_add(1)),
            most,
        }
    }

    fn offer(&mut self, scored: Scored) {
        let same = |kept: &Scored| kept.entry.product == scored.entry.product;
        if let Some(at) = self.kept.iter().position(same) {
            if !scored.before(&self.kept[at]) {
                return;
            }
            self.kept.remove(at);
        } else if self.kept.len() == self.most && !scored.before(&self.kept[self.most - 1]) {
            return;
        }
        let at = self.kept.partition_point(|kept| kept.before(&scored));
        self.kept.insert(at, scored);
        self.kept.truncate(self.most);
    }
}

/// How alike two fingerprints are, from 0 to 1.
fn likeness(metric: Metric, one: &[u8], other: &[u8]) -> f64 {
    match metric {
        Metric::Hamming => {
            let differing = |(one, other): (&u8, &u8)| (one ^ other).count_ones();
            let differing: u32 = one.iter().zip(other).map(differing).sum();
            1.0 - f64::from(differing) / (one.len() * 8) as f64
        }
        Metric::Cosine => {
            let signed = |byte: &u8| i64::from(byte.cast_signed());
            let (mut dot, mut one_squared, mut other_squared) = (0, 0, 0);
            for (one, other) in one.iter().map(signed).zip(other.iter().map(signed)) {
                dot += one * other;
                one_squared += one * one;
                other_squared += other * other;
            }
            if dot <= 0 {
                return 0.0;
            }
            // The two square roots are taken apart because each is exactly rounded, which
            // keeps the result the same bits in every build.
            (dot as f64 / ((one_squared as f64).sqrt() * (other_squared as f64).sqrt())).min(1.0)
        }
    }
}

/// The text that was read and the session's locks, as numbers of the index's strings.
///
/// A reading the index does not hold is taken as not read: it is more likely a misreading
/// than a card the index lacks. A lock the index does not hold matches no entry, because a
/// person set it.
struct Read {
    code: Option<u32>,
    number: Option<u32>,
    language: Option<u32>,
    set_lock: Option<Option<u32>>,
    language_lock: Option<Option<u32>>,
}

impl Read {
    fn new(index: &Index, signals: &Signals, settings: &ScanSettings) -> Self {
        let found = |text: &Option<String>, fold: fn(&str) -> String| {
            let folded = text.as_deref().map(fold).filter(|text| !text.is_empty());
            folded.map(|text| index.find(&text))
        };
        Self {
            code: found(&signals.code, fold_printed).flatten(),
            number: found(&signals.number, fold_printed).flatten(),
            language: found(&signals.language, fold_language).flatten(),
            set_lock: found(&settings.set_lock, fold_printed),
            language_lock: found(&settings.language_lock, fold_language),
        }
    }
}

/// Decide what a card is from its fingerprint and the text read from it.
pub fn decide(
    index: &Index,
    fingerprint: &[u8],
    signals: &Signals,
    settings: &ScanSettings,
) -> Scan {
    let metadata = index.metadata();
    let mut scan = Scan {
        stamp: Stamp::new(metadata.release.clone()),
        outcome: Outcome::Refuse,
        reason: None,
        product_id: None,
        finish: None,
        score: 0.0,
        margin: 0.0,
        threshold: metadata.threshold,
        required_margin: metadata.margin,
        model_version: Some(metadata.model_version.clone()),
        candidates: Vec::new(),
        problems: Vec::new(),
    };
    if fingerprint.len() != index.width() {
        let params = [
            ("size", fingerprint.len().into()),
            ("expected", index.width().into()),
        ];
        scan.problems
            .push(Problem::new(Code::RecognitionFingerprintSize, "", &params));
        return scan;
    }

    let read = Read::new(index, signals, settings);
    let weights = metadata.weights;
    let vetoing = read.code.filter(|_| metadata.code_vetoes);
    let votes = [
        (read.code, weights.code),
        (read.number, weights.number),
        (read.language, weights.language),
    ];
    let total: f64 = weights.picture
        + votes
            .iter()
            .filter_map(|(read, weight)| read.map(|_| weight))
            .sum::<f64>();

    // No more can be kept than the index holds, whatever number the host asked for.
    let most = usize::try_from(settings.candidates.max(2)).unwrap_or(usize::MAX);
    let mut eligible = Best::new(most.min(index.len()));
    let mut excluded = Best::new(1);
    let fingerprints = index.fingerprints().chunks_exact(index.width());
    for (at, other) in fingerprints.enumerate() {
        let entry = index.entry(at);
        let picture = likeness(metadata.metric, fingerprint, other);
        let printed = [entry.code, entry.number, entry.language];
        let agreed = |((read, weight), printed): (&(Option<u32>, f64), &u32)| {
            if *read == Some(*printed) {
                *weight
            } else {
                0.0
            }
        };
        let agreement: f64 = votes.iter().zip(&printed).map(agreed).sum();
        let locked_out = |lock: Option<Option<u32>>, printed: u32| {
            lock.is_some_and(|lock| lock != Some(printed))
        };
        let reason = if locked_out(read.set_lock, entry.code)
            || locked_out(read.language_lock, entry.language)
        {
            Some(ScanReason::Lock)
        } else if vetoing.is_some_and(|code| code != entry.code) {
            Some(ScanReason::CodeVeto)
        } else {
            None
        };
        let scored = Scored {
            entry,
            picture,
            score: (weights.picture * picture + agreement) / total,
            excluded: reason,
        };
        if reason.is_some() {
            excluded.offer(scored);
        } else {
            eligible.offer(scored);
        }
    }

    let bars = Bars {
        threshold: metadata.threshold,
        margin: metadata.margin,
    };
    let clears = |scored: &&Scored| bars.reached(scored.rank());
    let set_aside = excluded.kept.first().filter(clears);
    let top = eligible.kept.first();
    scan.score = top.map_or(0.0, |top| top.score);
    scan.margin = scan.score - eligible.kept.get(1).map_or(0.0, |second| second.score);
    (scan.outcome, scan.reason) = match (top.filter(clears), set_aside) {
        (Some(_), _) if bars.led(scan.margin) || settings.mode == ScanMode::FirstMatch => {
            (Outcome::Accept, None)
        }
        (Some(_), _) => (Outcome::Ask, Some(ScanReason::ThinMargin)),
        (None, Some(set_aside)) => (Outcome::Ask, set_aside.excluded),
        (None, None) => (Outcome::Refuse, Some(ScanReason::NoMatch)),
    };
    if scan.outcome == Outcome::Accept {
        let top = top.expect("an accepted scan has a best candidate");
        scan.product_id = Some(index.string(top.entry.product).to_owned());
        scan.finish = Some(index.string(top.entry.finish).to_owned());
    }
    let listed = eligible
        .kept
        .iter()
        .take(settings.candidates as usize)
        .chain(set_aside);
    scan.candidates = listed.map(|scored| candidate(index, scored)).collect();
    scan
}

fn candidate(index: &Index, scored: &Scored) -> Candidate {
    let entry = scored.entry;
    Candidate {
        product_id: index.string(entry.product).to_owned(),
        finish: index.string(entry.finish).to_owned(),
        illustration_id: index.optional(entry.illustration),
        printed_code: index.optional(entry.code),
        printed_number: index.optional(entry.number),
        lang: index.string(entry.language).to_owned(),
        picture: scored.picture,
        score: scored.score,
        excluded: scored.excluded,
    }
}

/// What an index says about itself, or why it cannot be read.
pub fn describe(index: Result<Index, Problem>) -> IndexInfo {
    let mut info = IndexInfo {
        stamp: Stamp::new(None),
        game: None,
        model_version: None,
        metric: None,
        fingerprint_bytes: 0,
        entries: 0,
        problems: Vec::new(),
    };
    match index {
        Ok(index) => {
            let metadata = index.metadata();
            info.stamp = Stamp::new(metadata.release.clone());
            info.game = Some(metadata.game.clone());
            info.model_version = Some(metadata.model_version.clone());
            let metric = serde_json::to_value(metadata.metric).expect("a metric has a JSON form");
            info.metric = metric.as_str().map(str::to_owned);
            info.fingerprint_bytes = metadata.fingerprint_bytes;
            info.entries = metadata.entries;
        }
        Err(problem) => info.problems.push(problem),
    }
    info
}

/// Write an index from its entries, as the bytes of its file.
pub fn build(spec: &IndexSpec, entries: &[IndexEntry]) -> BuiltIndex {
    let (bytes, problems) = match index::build(spec, entries) {
        Ok(bytes) => (bytes, Vec::new()),
        Err(problem) => (Vec::new(), vec![problem]),
    };
    BuiltIndex {
        stamp: Stamp::new(spec.release.clone()),
        bytes,
        problems,
    }
}

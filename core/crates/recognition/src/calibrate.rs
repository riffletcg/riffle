//! Measuring an index's threshold and margin on labelled cards.
//!
//! Each labelled card is shown to an index that does not hold its photograph, which gives
//! the product that scored best, its score, and its lead. A threshold and a margin are then
//! chosen from the scores and leads of the cards that were ranked rightly, so that the
//! rule a scan is decided by accepts as few cards wrongly, and as many rightly, as it can.

use riffle_core_api::{Calibration, Probe, Stamp};

use crate::Bars;

/// The most values of a score or a lead that are tried, which bounds the work to the
/// square of this whatever the number of cards.
const MOST_TRIED: usize = 64;

/// Measure a threshold and a margin on labelled cards.
///
/// Of every pair of a score and a lead seen among the cards ranked rightly, the pair taken
/// accepts the fewest cards wrongly, then the most cards rightly, and is then the stricter.
pub fn calibrate(probes: &[Probe]) -> Calibration {
    let right: Vec<&Probe> = probes
        .iter()
        .filter(|probe| ranked_rightly(probe))
        .collect();
    let tried = |value: fn(&Probe) -> f64| spread(right.iter().map(|probe| value(probe)));
    let mut best: Option<(Bars, (u32, u32))> = None;
    for threshold in tried(|probe| probe.score) {
        for margin in tried(|probe| probe.margin) {
            let bars = Bars { threshold, margin };
            let (accepted_right, accepted_wrong) = tally(probes, bars);
            let order = |(bars, (right, wrong)): (Bars, (u32, u32))| {
                (
                    wrong,
                    std::cmp::Reverse(right),
                    -bars.threshold,
                    -bars.margin,
                )
            };
            let better = best
                .is_none_or(|best| order((bars, (accepted_right, accepted_wrong))) < order(best));
            if better {
                best = Some((bars, (accepted_right, accepted_wrong)));
            }
        }
    }
    let (accepted_right, accepted_wrong) = best.map_or((0, 0), |(_, tally)| tally);
    Calibration {
        stamp: Stamp::new(None),
        threshold: best.map(|(bars, _)| bars.threshold),
        margin: best.map(|(bars, _)| bars.margin),
        accepted_right,
        accepted_wrong,
    }
}

fn ranked_rightly(probe: &Probe) -> bool {
    probe.best.is_some() && probe.best == probe.truth
}

/// How many cards the bars accept rightly and wrongly.
fn tally(probes: &[Probe], bars: Bars) -> (u32, u32) {
    let accepted = probes
        .iter()
        .filter(|probe| probe.best.is_some() && bars.accept(probe.score, probe.margin));
    accepted.fold((0, 0), |(right, wrong), probe| {
        if ranked_rightly(probe) {
            (right + 1, wrong)
        } else {
            (right, wrong + 1)
        }
    })
}

/// Up to [`MOST_TRIED`] of the distinct values, evenly spread through their order, the
/// lowest and the highest among them.
fn spread(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut sorted: Vec<f64> = values.collect();
    sorted.sort_by(f64::total_cmp);
    sorted.dedup();
    if sorted.len() <= MOST_TRIED {
        return sorted;
    }
    let last = sorted.len() - 1;
    (0..MOST_TRIED)
        .map(|at| sorted[at * last / (MOST_TRIED - 1)])
        .collect()
}

//! Measuring the threshold and the margin on labelled cards.

use riffle_core_api::Probe;
use riffle_core_recognition::calibrate;

fn probe(truth: Option<&str>, best: Option<&str>, score: f64, margin: f64) -> Probe {
    Probe {
        truth: truth.map(str::to_owned),
        best: best.map(str::to_owned),
        score,
        margin,
    }
}

/// Known cards score 0.90 and up with a clear lead; a look-alike pair has a thin lead and is
/// ranked wrongly once; a card outside the index scores 0.70.
fn probes() -> Vec<Probe> {
    vec![
        probe(Some("two"), Some("two"), 0.95, 0.55),
        probe(Some("two"), Some("two"), 0.90, 0.45),
        probe(Some("alpha"), Some("alpha"), 0.97, 0.02),
        probe(Some("alpha"), Some("first"), 0.96, 0.03),
        probe(None, Some("two"), 0.70, 0.40),
    ]
}

#[test]
fn the_measured_numbers_accept_every_clear_card_and_no_wrong_one() {
    let measured = calibrate(&probes());
    assert_eq!(
        (measured.threshold, measured.margin),
        (Some(0.90), Some(0.45))
    );
    assert_eq!((measured.accepted_right, measured.accepted_wrong), (2, 0));
}

#[test]
fn with_no_card_ranked_rightly_there_is_nothing_to_measure() {
    for probes in [&probes()[4..], &[]] {
        let measured = calibrate(probes);
        assert_eq!((measured.threshold, measured.margin), (None, None));
        assert_eq!((measured.accepted_right, measured.accepted_wrong), (0, 0));
    }
}

#[test]
fn a_card_with_no_best_product_is_never_accepted() {
    let measured = calibrate(&[
        probe(Some("two"), Some("two"), 0.0, 0.0),
        probe(Some("alpha"), None, 0.0, 0.0),
    ]);
    assert_eq!(
        (measured.threshold, measured.accepted_wrong),
        (Some(0.0), 0)
    );
}

#[test]
fn among_many_cards_the_numbers_are_still_ones_a_card_scored() {
    let many: Vec<Probe> = (0..500)
        .map(|at| {
            let score = 0.5 + f64::from(at) / 1000.0;
            probe(Some("card"), Some("card"), score, score / 2.0)
        })
        .collect();
    let measured = calibrate(&many);
    // Every card is right, so the loosest numbers accept them all.
    assert_eq!(
        (measured.threshold, measured.margin),
        (Some(0.5), Some(0.25))
    );
    assert_eq!(measured.accepted_right, 500);
}

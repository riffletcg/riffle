//! `card-dct256-1` on drawn cards: an index of cards seen straight on recognises their
//! photographs and refuses a card it does not hold. `examples/robustness.rs` measures the
//! same conditions on many more cards.

mod drawn;

use riffle_core_api::{
    CardPicture, Code, IndexEntry, IndexSpec, Outcome, ScanMode, ScanSettings, Signals,
    text_to_bytes,
};
use riffle_core_recognition::index::{Index, Layout, build};
use riffle_core_recognition::{CARD_DCT, decide, fingerprint_card};

const CARDS: u64 = 8;
const FRAME: (usize, usize) = (240, 320);

fn fingerprint(card: &CardPicture) -> Vec<u8> {
    let reading = fingerprint_card(CARD_DCT, card);
    assert_eq!(reading.problems, Vec::new());
    text_to_bytes(&reading.fingerprint.unwrap()).unwrap()
}

/// The index of the drawn cards straight on, with the threshold and margin the robustness
/// example supports: every photograph short of a finder that misses the corners by more
/// than 2% scores above 0.8, and no other card does.
fn index() -> Vec<u8> {
    let spec = IndexSpec {
        game: "fab".to_owned(),
        release: None,
        model_version: CARD_DCT.to_owned(),
        metric: "hamming".to_owned(),
        fingerprint_bytes: 32,
        threshold: 0.8,
        margin: 0.05,
        picture_weight: 1.0,
        code_weight: 0.0,
        number_weight: 0.0,
        language_weight: 0.0,
        code_vetoes: false,
    };
    let entries: Vec<IndexEntry> = (0..CARDS)
        .map(|seed| IndexEntry {
            product_id: format!("card-{seed}"),
            illustration_id: None,
            finish: "normal".to_owned(),
            printed_code: None,
            printed_number: None,
            lang: "en".to_owned(),
            fingerprint: riffle_core_api::bytes_to_text(&fingerprint(
                &drawn::card(seed).straight_on(),
            )),
        })
        .collect();
    build(&spec, &entries).unwrap()
}

fn decided(index: &[u8], photo: &CardPicture) -> (Outcome, Option<String>) {
    let layout = Layout::read(index).unwrap();
    let signals = Signals {
        code: None,
        number: None,
        language: None,
    };
    let settings = ScanSettings {
        mode: ScanMode::Ask,
        set_lock: None,
        language_lock: None,
        candidates: 3,
    };
    let scan = decide(
        &Index::new(index, &layout),
        &fingerprint(photo),
        &signals,
        &settings,
    );
    (scan.outcome, scan.product_id)
}

#[test]
fn each_card_is_recognised_however_it_was_photographed() {
    let index = index();
    let usable = drawn::conditions()
        .into_iter()
        .filter(|(_, shot)| shot.missed_by <= 0.02);
    for (number, (name, shot)) in usable.enumerate() {
        // Half the cards under each condition, a different half each time.
        for seed in (number as u64 % 2..CARDS).step_by(2) {
            let photo = drawn::photograph(
                &drawn::card(seed),
                &shot,
                number as u64 * CARDS + seed,
                FRAME,
            );
            let expected = (Outcome::Accept, Some(format!("card-{seed}")));
            assert_eq!(decided(&index, &photo), expected, "card {seed}, {name}");
        }
    }
}

#[test]
fn a_card_the_index_does_not_hold_is_refused() {
    let index = index();
    let (_, shot) = drawn::conditions().pop().unwrap();
    for seed in 100..110 {
        let photo = drawn::photograph(&drawn::card(seed), &shot, seed, FRAME);
        assert_eq!(decided(&index, &photo).0, Outcome::Refuse, "card {seed}");
    }
}

#[test]
fn the_order_the_corners_are_given_in_does_not_matter() {
    let photo = drawn::photograph(&drawn::card(3), &drawn::conditions()[2].1, 3, FRAME);
    let expected = fingerprint(&photo);
    for turn in 1..4 {
        let mut turned = photo.clone();
        turned.corners.rotate_left(turn);
        assert_eq!(fingerprint(&turned), expected);
        turned.corners.reverse();
        assert_eq!(fingerprint(&turned), expected);
    }
}

#[test]
fn pixels_that_do_not_fill_the_picture_are_refused() {
    let mut photo = drawn::card(1).straight_on();
    photo.pixels.pop();
    let reading = fingerprint_card(CARD_DCT, &photo);
    assert_eq!(reading.fingerprint, None);
    assert_eq!(
        reading.problems[0].code,
        Code::RecognitionPictureInvalid.as_str()
    );
}

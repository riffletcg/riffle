//! Counting a stack: a card counts once it holds steady, and once only until the view
//! changes or the person taps.

use riffle_core_api::StackCount;
use riffle_core_recognition::{see_frame, start_stack, tap_frame};

/// What a frame shows: nothing, a card the scanner knows nothing of, or a product.
#[derive(Clone, Copy)]
enum Frame {
    Empty,
    Unknown,
    Shows(&'static str),
}

use Frame::{Empty, Shows, Unknown};

const ALPHA: Frame = Shows("alpha");
const TWO: Frame = Shows("two");

fn see(count: &StackCount, frame: Frame) -> StackCount {
    match frame {
        Empty => see_frame(count, false, None),
        Unknown => see_frame(count, true, None),
        Shows(product) => see_frame(count, true, Some(product.to_owned())),
    }
}

/// Which of the frames are acted on, from a count that has seen nothing.
fn counted(frames: &[Frame]) -> Vec<bool> {
    counted_after(start_stack(2), frames)
}

fn counted_after(mut count: StackCount, frames: &[Frame]) -> Vec<bool> {
    let mut acted = Vec::new();
    for frame in frames {
        count = see(&count, *frame);
        acted.push(count.counts);
    }
    acted
}

#[test]
fn a_card_counts_once_it_has_held_steady_and_not_again_while_it_stays() {
    assert_eq!(
        counted(&[ALPHA, ALPHA, ALPHA, ALPHA]),
        [false, true, false, false]
    );
}

#[test]
fn a_different_card_coming_into_view_counts_as_a_new_scan() {
    assert_eq!(
        counted(&[ALPHA, ALPHA, TWO, TWO]),
        [false, true, false, true]
    );
}

#[test]
fn the_same_card_counts_again_after_it_has_left_the_view() {
    assert_eq!(
        counted(&[ALPHA, ALPHA, Empty, ALPHA, ALPHA]),
        [false, true, false, false, true]
    );
}

#[test]
fn a_flicker_between_two_answers_never_counts() {
    assert_eq!(counted(&[ALPHA, TWO, ALPHA, TWO]), [false; 4]);
}

#[test]
fn an_empty_view_never_counts() {
    assert_eq!(counted(&[Empty, Empty, Empty]), [false; 3]);
}

#[test]
fn a_card_counted_by_a_tap_is_not_counted_again_by_the_frames_that_follow() {
    let tapped = tap_frame(&start_stack(2), Some("alpha".to_owned()));
    assert!(tapped.counts);
    assert_eq!(counted_after(tapped, &[ALPHA, ALPHA]), [false, false]);
}

#[test]
fn a_card_the_index_does_not_know_counts_once_like_any_other() {
    assert_eq!(counted(&[Unknown, Unknown, Unknown]), [false, true, false]);
}

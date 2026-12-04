//! When the card in view counts as a new scan, so that every app counts a stack the same way.
//!
//! A host carries a [`StackCount`] from frame to frame and acts on a frame when the count
//! it gets back `counts`.

use riffle_core_api::StackCount;

/// A count of a stack that has seen nothing yet.
pub fn start_stack(steady_frames: u32) -> StackCount {
    StackCount {
        steady_frames,
        card: false,
        offered: None,
        run: 0,
        counted: false,
        counts: false,
    }
}

/// Take one frame: whether it shows a card, and the product the scanner offered for it.
pub fn see_frame(count: &StackCount, card: bool, offered: Option<String>) -> StackCount {
    // Without a card there is nothing to name.
    let offered = offered.filter(|_| card);
    let mut next = count.clone();
    if (card, &offered) == (count.card, &count.offered) {
        next.run = count.run.saturating_add(1);
    } else {
        (next.card, next.offered, next.run, next.counted) = (card, offered, 1, false);
    }
    next.counts = card && next.run >= count.steady_frames && !next.counted;
    next.counted |= next.counts;
    next
}

/// Count the card in view at once, as a tap does, whatever the frames before it showed.
pub fn tap_frame(count: &StackCount, offered: Option<String>) -> StackCount {
    StackCount {
        card: true,
        offered,
        run: count.steady_frames,
        counted: true,
        counts: true,
        ..count.clone()
    }
}

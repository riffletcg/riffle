//! The measures between lists are symmetric, and nothing is any distance from itself.

use std::collections::HashMap;

use proptest::prelude::*;
use riffle_core_api::Zone;
use riffle_core_lists::{distance, swaps};

fn zone() -> impl Strategy<Value = Zone> {
    let cards = prop::collection::hash_map("[a-e]", 0_u32..5, 0..5);
    cards.prop_map(|cards: HashMap<String, u32>| Zone { cards })
}

proptest! {
    #[test]
    fn the_swaps_between_two_zones_are_the_same_either_way(zones in prop::collection::vec(zone(), 0..6)) {
        let table = swaps(&zones).swaps;
        for (i, row) in table.iter().enumerate() {
            prop_assert_eq!(row[i], 0);
            for (j, swapped) in row.iter().enumerate() {
                prop_assert_eq!(*swapped, table[j][i]);
            }
        }
    }

    #[test]
    fn the_distance_between_two_shapes_is_the_same_either_way(
        pairs in prop::collection::vec((0.0_f64..1.0, 0.0_f64..1.0), 0..16),
    ) {
        let (a, b): (Vec<f64>, Vec<f64>) = pairs.into_iter().unzip();
        prop_assert_eq!(distance(&a, &b).distance, distance(&b, &a).distance);
        prop_assert_eq!(distance(&a, &a).distance, Some(0.0));
    }
}

use proptest::prelude::*;

use super::*;
use crate::choice::First;

fn sheet(name: &str, cards: impl IntoIterator<Item = u32>) -> Sheet {
    Sheet {
        name: name.to_owned(),
        cards: cards.into_iter().collect(),
    }
}

fn slot(count: u32, sheets: &[(usize, u32)]) -> Slot {
    Slot::new(count, sheets)
}

fn cube(cards: u32, size: u32) -> Recipe {
    Recipe::cube(cards, size)
}

/// Two sheets of thirty, with three vouchers on the first that open the second: a pack
/// is two cards of the first sheet, then one of either, the second three times in four.
fn two_sheets() -> Recipe {
    Recipe {
        sheets: vec![sheet("main", 0..30), sheet("rare", 100..130)],
        slots: vec![slot(2, &[(0, 1)]), slot(1, &[(0, 1), (1, 3)])],
        vouchers: vec![
            Voucher { item: 0, opens: 1 },
            Voucher { item: 1, opens: 1 },
            Voucher { item: 2, opens: 1 },
        ],
    }
}

fn stream(seed: u64) -> Stream {
    Stream::game(seed, 0)
}

/// The pools of a seeded deal of the format given, every seat picking at random.
fn dealt(pod: &mut Pod, seed: u64, format: Deal) -> Vec<Vec<u32>> {
    let policies = vec![Policy::Random; pod.seats().len()];
    format(pod, &mut stream(seed), &mut Pickers::new(policies, seed, 0));
    pod.seats().iter().map(|seat| seat.pool.clone()).collect()
}

type Deal = fn(&mut Pod, &mut Stream, &mut dyn Chooser<Seat>);

const FORMATS: [Deal; 3] = [Pod::draft, Pod::rochester, Pod::winston];

fn drafted(pod: &mut Pod, seed: u64) -> Vec<Vec<u32>> {
    dealt(pod, seed, Pod::draft)
}

/// The card a policy takes from a pack.
fn picked(policy: &Policy, pack: &[u32]) -> u32 {
    let decision = Decision {
        player: 0,
        asked: Asked::Pick { round: 0, pick: 0 },
        options: pack.iter().map(|item| Choice::Item(*item)).collect(),
    };
    let mut pickers = Pickers::new(vec![policy.clone()], 0, 0);
    pack[pickers.choose(&Seat::default(), &decision)]
}

/// Whether a policy takes a Winston pile.
fn takes(policy: &Policy, pile: &[u32]) -> bool {
    let decision = Decision {
        player: 0,
        asked: Asked::May,
        options: vec![Choice::No, Choice::Yes],
    };
    let seat = Seat {
        pool: Vec::new(),
        pack: pile.to_vec(),
    };
    let mut pickers = Pickers::new(vec![policy.clone()], 0, 0);
    decision.options[pickers.choose(&seat, &decision)] == Choice::Yes
}

/// Every pick put, with the seat asked, the question, and the cards it was shown.
struct Watch(Vec<(usize, Asked, Vec<u32>)>);

impl Chooser<Seat> for Watch {
    fn choose(&mut self, seat: &Seat, decision: &Decision) -> usize {
        self.0
            .push((decision.player, decision.asked.clone(), seat.pack.clone()));
        0
    }
}

fn sorted(mut cards: Vec<u32>) -> Vec<u32> {
    cards.sort_unstable();
    cards
}

#[test]
fn a_pack_holds_each_slots_cards_from_the_sheet_its_weights_choose() {
    let mut pod = Pod::new(two_sheets(), 1, 1).unwrap();
    let mut stream = stream(11);
    let mut rare = 0;
    for _ in 0..4000 {
        let pack = pod.pack(&mut stream).to_vec();
        assert_eq!(pack.len(), 3);
        assert!(pack[..2].iter().all(|card| *card < 30), "{pack:?}");
        assert!(pack[0] != pack[1] && pack[1] != pack[2] && pack[0] != pack[2]);
        rare += u32::from(pack[2] >= 100);
    }
    // Three packs in four: 3,000, and six standard deviations is about 165.
    assert!((2835..=3165).contains(&rare), "{rare}");
}

#[test]
fn a_seeded_draft_never_changes() {
    let mut pod = Pod::new(cube(12, 3), 2, 2).unwrap();
    assert_eq!(drafted(&mut pod, 3), PINNED_POOLS);
}

const PINNED_POOLS: [[u32; 6]; 2] = [[10, 6, 4, 1, 5, 9], [7, 8, 3, 11, 2, 0]];

#[test]
fn packs_go_left_in_the_first_round_and_right_in_the_second() {
    let mut pod = Pod::new(cube(24, 3), 4, 2).unwrap();
    let mut watch = Watch(Vec::new());
    pod.draft(&mut stream(3), &mut watch);
    let pack = |player: usize, round: u32, pick: u32| {
        let asked = Asked::Pick { round, pick };
        let seen = watch
            .0
            .iter()
            .find(|seen| seen.0 == player && seen.1 == asked);
        &seen.expect("the pick was put").2
    };
    for player in 0..4 {
        let (right, left) = ((player + 3) % 4, (player + 1) % 4);
        // The first seat takes the first card, so what it passes on is the rest.
        assert_eq!(pack(player, 0, 1), &pack(right, 0, 0)[1..]);
        assert_eq!(pack(player, 1, 1), &pack(left, 1, 0)[1..]);
    }
}

#[test]
fn a_seat_is_shown_its_own_pool_and_the_pack_in_its_hand_and_nothing_else() {
    struct Watch(Vec<(usize, Vec<u32>, u32)>);
    impl Chooser<Seat> for Watch {
        fn choose(&mut self, seat: &Seat, decision: &Decision) -> usize {
            // Naming every part of a seat keeps this test from compiling when a seat
            // is given another part to show.
            let Seat { pool, pack } = seat;
            let offered: Vec<Choice> = pack.iter().map(|item| Choice::Item(*item)).collect();
            assert_eq!(offered, decision.options);
            self.0.push((decision.player, pool.clone(), pack[1]));
            1
        }
    }
    let mut pod = Pod::new(cube(40, 5), 4, 2).unwrap();
    let mut watch = Watch(Vec::new());
    pod.draft(&mut stream(5), &mut watch);
    // Four picks of each pack of five are put; the last card is taken without asking.
    assert_eq!(watch.0.len(), 4 * 2 * 4);
    for (player, shown, took) in &watch.0 {
        let pool = &pod.seats()[*player].pool;
        assert_eq!(
            shown,
            &pool[..shown.len()],
            "seat {player} sees its own picks"
        );
        assert_eq!(*took, pool[shown.len()]);
    }
    let seen = |player: usize| watch.0.iter().filter(move |seen| seen.0 == player);
    for player in 0..4 {
        let sizes: Vec<usize> = seen(player).map(|seen| seen.1.len()).collect();
        assert_eq!(sizes, [0, 1, 2, 3, 5, 6, 7, 8]);
    }
}

#[test]
fn a_voucher_is_exchanged_for_a_card_of_the_sheet_it_opens() {
    for sealed in [true, false] {
        let mut pod = Pod::new(two_sheets(), 5, 2).unwrap();
        let mut stream = stream(8);
        let mut exchanged = 0;
        for _ in 0..200 {
            if sealed {
                pod.sealed(&mut stream);
            } else {
                pod.draft(&mut stream, &mut First);
            }
            let pools = pod.seats().iter().flat_map(|seat| &seat.pool);
            let pools: Vec<u32> = pools.copied().collect();
            assert_eq!(pools.len(), 30, "a card joins a pool for each card dealt");
            assert!(
                pools.iter().all(|card| *card >= 3),
                "no voucher is in a pool"
            );
            // Each card is in a pool, still on its sheet, or a voucher set aside.
            let left = &pod.stock.left;
            let aside: Vec<u32> = (0..3).filter(|item| !left[0].contains(item)).collect();
            let everywhere = [&pools, &left[0], &left[1], &aside];
            let everywhere: Vec<u32> = everywhere.into_iter().flatten().copied().collect();
            assert_eq!(
                sorted(everywhere),
                (0..30).chain(100..130).collect::<Vec<u32>>()
            );
            exchanged += aside.len();
        }
        assert!(exchanged > 0, "some voucher was drawn");
    }
}

#[test]
fn a_recipe_that_cannot_always_be_dealt_is_refused() {
    let refused =
        |recipe: Recipe, seats, packs| Pod::new(recipe, seats, packs).unwrap_err().to_string();
    assert!(Pod::new(cube(24, 3), 4, 2).is_ok());
    let short = refused(cube(23, 3), 4, 2);
    assert_eq!(
        short,
        r#"draft.sheet_short holds=23 needed=24 packs=8 sheet="cube""#
    );

    // A slot that may fall on either sheet may fall on the same one every time.
    let either = |rare| Recipe {
        sheets: vec![sheet("main", 0..10), sheet("rare", 0..rare)],
        slots: vec![slot(1, &[(0, 9), (1, 1)])],
        vouchers: Vec::new(),
    };
    assert!(Pod::new(either(10), 5, 2).is_ok());
    assert!(refused(either(9), 5, 2).contains(r#"needed=10 packs=10 sheet="rare""#));

    // Every voucher may be drawn, and each then takes a card of the sheet it opens.
    let mut vouchers = two_sheets();
    assert!(Pod::new(vouchers.clone(), 10, 1).is_ok());
    vouchers.sheets[1].cards.truncate(12);
    assert!(refused(vouchers.clone(), 10, 1).contains(r#"needed=13 packs=10 sheet="rare""#));
    vouchers.vouchers.push(Voucher { item: 0, opens: 0 });
    assert_eq!(refused(vouchers, 1, 1), "draft.voucher_repeated item=0");

    let mut unweighted = cube(24, 3);
    unweighted.slots[0].sheets[0].weight = 0;
    assert!(refused(unweighted, 1, 1).contains("draft.slot_weights_invalid"));
    let mut nowhere = cube(24, 3);
    nowhere.slots[0].sheets[0].sheet = 1;
    assert_eq!(
        refused(nowhere, 1, 1),
        "draft.slot_sheet_unknown sheet=1 sheets=1 slot=0"
    );
    assert_eq!(refused(cube(24, 0), 1, 1), "draft.pack_empty");
    assert!(refused(cube(24, 3), 0, 2).contains("seats=0"));
    assert!(refused(cube(24, 3), 2, 0).contains("packs=0"));
}

#[test]
fn first_of_groups_takes_the_first_card_of_the_earliest_group_in_the_pack() {
    let policy = Policy::FirstOfGroups(FirstOfGroups::new(&[vec![7, 8], vec![1, 8, 2]]));
    let pick = |pack: &[u32]| picked(&policy, pack);
    assert_eq!(pick(&[5, 2, 8, 7]), 8, "the first card of the first group");
    assert_eq!(
        pick(&[5, 2, 1, 40]),
        2,
        "the first card of the second group"
    );
    assert_eq!(
        pick(&[5, 40, 6]),
        5,
        "the first card when no group is offered"
    );
}

#[test]
fn a_policy_takes_a_winston_pile_that_holds_a_card_it_knows() {
    let groups = Policy::FirstOfGroups(FirstOfGroups::new(&[vec![7]]));
    let ratings = Policy::Ratings(Ratings::new(&[(7, 0.5)]).unwrap());
    for policy in [groups, ratings] {
        assert!(takes(&policy, &[3, 7]));
        assert!(!takes(&policy, &[3, 4]));
    }
}

#[test]
fn a_seat_that_picks_at_random_has_a_stream_of_its_own() {
    let first = |mut policy: Random| policy.0.word();
    let seat = first(random::seat(1, 5, 0));
    assert_eq!(seat, first(random::seat(1, 5, 0)));
    assert_ne!(seat, first(random::seat(1, 5, 1)));
    assert_ne!(seat, first(random::seat(1, 6, 0)));
    assert_ne!(seat, first(random::seat(2, 5, 0)));
    assert_ne!(seat, stream(1).word());
    assert_ne!(seat, Stream::game(1, 5).word());
}

#[test]
fn each_seat_picks_by_its_own_policy() {
    // Seat 0 wants the even cards most; seat 1 rates card 3 highest; seat 2 picks at
    // random, as a lone random seat would.
    let evens = FirstOfGroups::new(&[(0..12).step_by(2).collect()]);
    let ratings = Ratings::new(&[(3, 0.9), (5, 0.6)]).unwrap();
    let policies = vec![
        Policy::FirstOfGroups(evens),
        Policy::Ratings(ratings),
        Policy::Random,
    ];
    let mut pickers = Pickers::new(policies, 4, 2);
    let mut alone = random::seat(4, 2, 2);
    let decision = |player| Decision {
        player,
        asked: Asked::Pick { round: 0, pick: 0 },
        options: [7, 5, 3, 8].map(Choice::Item).to_vec(),
    };
    let seat = Seat::default();
    assert_eq!(pickers.choose(&seat, &decision(0)), 3, "the even card");
    assert_eq!(
        pickers.choose(&seat, &decision(1)),
        2,
        "the card rated highest"
    );
    for _v in 0..20 {
        let expected = alone.choose(&seat, &decision(2));
        assert_eq!(pickers.choose(&seat, &decision(2)), expected);
    }
}

#[test]
fn ratings_take_the_card_rated_highest() {
    let ratings = Ratings::new(&[(1, 0.4), (2, 0.55), (8, 0.55), (40, -1.0)]).unwrap();
    let policy = Policy::Ratings(ratings);
    let pick = |pack: &[u32]| picked(&policy, pack);
    assert_eq!(pick(&[1, 8, 2]), 8, "the first of the two rated highest");
    assert_eq!(pick(&[5, 40, 6]), 40, "a rated card before unrated ones");
    assert_eq!(pick(&[5, 6]), 5, "the first card when none is rated");
    let refused = |ratings: &[(u32, f64)]| Ratings::new(ratings).unwrap_err().code;
    assert_eq!(refused(&[]), "draft.ratings_missing");
    assert_eq!(refused(&[(1, f64::NAN)]), "draft.rating_invalid");
    assert_eq!(refused(&[(1, f64::INFINITY)]), "draft.rating_invalid");
    assert_eq!(refused(&[(1, 0.5), (1, 0.6)]), "draft.rating_invalid");
}

#[test]
fn a_rochester_pack_goes_round_the_table_and_back() {
    let mut pod = Pod::new(cube(60, 7), 3, 2).unwrap();
    let mut watch = Watch(Vec::new());
    pod.rochester(&mut stream(9), &mut watch);
    // Seven cards a pack and three seats: out and back, and out again for the seventh,
    // the last of which is taken without asking.
    let order = |round: u32, opened: u32| -> Vec<usize> {
        let picks = opened * 7..opened * 7 + 6;
        let asked = |seen: &&(usize, Asked, Vec<u32>)| matches!(seen.1, Asked::Pick { round: r, pick } if r == round && picks.contains(&pick));
        watch.0.iter().filter(asked).map(|seen| seen.0).collect()
    };
    assert_eq!(order(0, 0), [0, 1, 2, 2, 1, 0]);
    assert_eq!(order(0, 1), [1, 2, 0, 0, 2, 1]);
    assert_eq!(order(1, 0), [0, 2, 1, 1, 2, 0]);
    assert_eq!(order(1, 1), [2, 1, 0, 0, 1, 2]);
    // Every seat sees the open pack, less the cards taken from it so far.
    let first: Vec<&Vec<u32>> = watch.0[..6].iter().map(|seen| &seen.2).collect();
    assert!(first.windows(2).all(|pair| pair[1][..] == pair[0][1..]));
    assert!(pod.seats().iter().all(|seat| seat.pool.len() == 14));
}

#[test]
fn a_winston_seat_takes_a_pile_or_leaves_it_for_the_next() {
    // Two seats and a stack of twelve: one always takes, the other always leaves.
    struct Takes(bool, Vec<(usize, Vec<u32>)>);
    impl Chooser<Seat> for Takes {
        fn choose(&mut self, seat: &Seat, decision: &Decision) -> usize {
            assert_eq!(decision.asked, Asked::May);
            assert_eq!(decision.options, [Choice::Yes, Choice::No]);
            self.1.push((decision.player, seat.pack.clone()));
            usize::from(decision.player == 1 || !self.0)
        }
    }
    let mut pod = Pod::new(cube(12, 3), 2, 2).unwrap();
    let mut takes = Takes(true, Vec::new());
    pod.winston(&mut stream(2), &mut takes);
    let pools: Vec<usize> = pod.seats().iter().map(|seat| seat.pool.len()).collect();
    assert_eq!(pools.iter().sum::<usize>(), 12, "every card is taken");
    // Seat 0 takes its first pile at once; seat 1 leaves all three, each gaining a
    // card, and takes the stack's next card unseen.
    assert_eq!(takes.1[0], (0, vec![pod.seats()[0].pool[0]]));
    assert_eq!(takes.1[1].0, 1);
    assert!(takes.1[1..4].iter().all(|(player, _)| *player == 1));
    // Seat 0 then finds two cards in the first pile.
    assert_eq!((takes.1[4].0, takes.1[4].1.len()), (0, 2));
}

#[test]
fn every_format_deals_the_same_for_a_seed() {
    for format in FORMATS {
        let mut pod = Pod::new(two_sheets(), 3, 2).unwrap();
        let first = dealt(&mut pod, 21, format);
        assert_eq!(first, dealt(&mut pod, 21, format));
        assert_ne!(first, dealt(&mut pod, 22, format));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(96) })]

    #[test]
    fn every_card_dealt_ends_in_exactly_one_pool(
        seed in any::<u64>(),
        seats in 1u32..7,
        packs in 1u32..4,
        size in 1u32..6,
        spare in 0u32..5,
    ) {
        let cards = seats * packs * size;
        let mut pod = Pod::new(cube(cards + spare, size), seats, packs).unwrap();
        let mut sealed = stream(seed);
        pod.sealed(&mut sealed);
        let opened: Vec<Vec<u32>> = pod.seats().iter().map(|seat| seat.pool.clone()).collect();
        let mut deals = vec![opened];
        deals.extend(FORMATS.map(|format| dealt(&mut pod, seed, format)));
        for (number, pools) in deals.into_iter().enumerate() {
            // A Winston seat takes as many cards as its piles give it.
            let even = number < 3 || pools.len() == 1;
            prop_assert!(!even || pools.iter().all(|pool| pool.len() == (packs * size) as usize));
            let mut taken = sorted(pools.concat());
            prop_assert!(taken.iter().all(|card| *card < cards + spare));
            taken.dedup();
            prop_assert_eq!(taken.len(), cards as usize);
        }
        prop_assert!(pod.seats().iter().all(|seat| seat.pack.is_empty()));
    }

    #[test]
    fn a_seeded_deal_replays_identically(seed in any::<u64>(), seats in 1u32..7) {
        for format in FORMATS {
            let mut pod = Pod::new(cube(seats * 8 + 3, 4), seats, 2).unwrap();
            let first = dealt(&mut pod, seed, format);
            prop_assert_eq!(&first, &dealt(&mut pod, seed, format));
            let mut fresh = Pod::new(cube(seats * 8 + 3, 4), seats, 2).unwrap();
            prop_assert_eq!(&first, &dealt(&mut fresh, seed, format));
            prop_assert_ne!(&first, &dealt(&mut pod, seed ^ 1, format));
        }
    }
}

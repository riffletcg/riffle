//! The core as one library for every host language.
//!
//! Each function here is one call into a rule crate, with owned plain data in and out, and
//! is written once: the `python`, `uniffi`, and `wasm` features mark the same list for
//! PyO3, for UniFFI (Swift and Kotlin), and for `wasm-bindgen`. With no feature it is the
//! same list as plain Rust, which the contract tests run. No function holds logic.
//!
//! Two objects cross as well: [`SearchIndex`], which a host builds once from a release's
//! search tables and asks many searches, lists, and collection files, so the rows cross
//! once; and [`ResampledMatchups`], an archetype's matches resampled once and weighed
//! against many fields.
//!
//! The list also names every record and choice of `riffle-core-api`, which each generator
//! must be given, and every result, each of which gets a function that writes it as the
//! JSON the results schema describes. A test holds these lists to the crate's types and to
//! the functions' results.

use riffle_core_api::*;
use riffle_core_crypto as crypto;
use riffle_core_imports as imports;
use riffle_core_lists as lists;
use riffle_core_math as math;
use riffle_core_names as names;
use riffle_core_pairings as pairings;
use riffle_core_query as query;
use riffle_core_recognition as recognition;
use riffle_core_scan as scan;
use riffle_core_sync as sync;

mod index;
mod matchups;
#[cfg(feature = "python")]
mod python;
#[cfg(feature = "wasm")]
mod wasm;

pub use index::SearchIndex;
pub use matchups::ResampledMatchups;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

/// Defines each function once, and a writer for each result, and hands them and the types
/// to each generator's module.
macro_rules! exports {
    (
        records [ $( $record:ident ),* $(,)? ];
        choices [ $( $choice:ident ),* $(,)? ];
        results [ $( $result:ident ),* $(,)? ];
        $( $(#[$meta:meta])* fn $name:ident( $( $arg:ident : $ty:ty ),* ) -> $ret:ty $body:block )*
    ) => { pastey::paste! {
        $(
            $(#[$meta])*
            #[cfg_attr(feature = "python", pyo3::pyfunction)]
            #[cfg_attr(feature = "uniffi", uniffi::export)]
            pub fn $name( $( $arg: $ty ),* ) -> $ret $body
        )*

        $(
            #[doc = "Write a `" $result "` as the JSON its definition in the results schema describes."]
            #[cfg_attr(feature = "python", pyo3::pyfunction)]
            #[cfg_attr(feature = "uniffi", uniffi::export)]
            pub fn [<$result:snake _to_json>](result: $result) -> String {
                to_json(&result)
            }
        )*

        #[cfg(feature = "python")]
        python::module! {
            functions [ $( $name, )* $( [<$result:snake _to_json>], )* ]
            classes [ $( $record, )* $( $choice, )* ]
        }

        #[cfg(feature = "wasm")]
        wasm::records! { $( $record ),* }

        #[cfg(feature = "wasm")]
        wasm::functions! {
            $( $(#[$meta])* fn $name( $( $arg: $ty ),* ) -> $ret; )*
            $( fn [<$result:snake _to_json>](result: $result) -> String; )*
        }

        /// The names of the lists above, for the test that holds them to the types.
        #[cfg(test)]
        mod listed {
            pub const RECORDS: &[&str] = &[ $( stringify!($record) ),* ];
            pub const CHOICES: &[&str] = &[ $( stringify!($choice) ),* ];
            pub const RESULTS: &[&str] = &[ $( stringify!($result) ),* ];
            pub const RETURNS: &[&str] = &[ $( stringify!($ret) ),* ];
        }
    } };
}

exports! {
    records [
        AcceptedChange, AccountKeys, Alternative, Answer, Applied, AppliedAll, Booked, BuiltIndex,
        Bootstrap, Calibration, Candidate, CardCount, CardGroup, CardPicture, CardsSeen, Castability, Chance,
        Change, Check, Choice, Collection, CollectionRow, Corner, Cost, Counter, CutChance,
        CutOdds, DeviceKeys, Distance, Distribution, EntityDigest, Entry, EventPlan, Exact, ExpectedWinRate,
        FieldShare, FileText, GainTotal, Gains, GameLog, GameScoring, Holding, Hybrid, IfPlayed, Imported, IndexEntry, IndexInfo, IndexSpec,
        KdfParams, Kept, KeptSettings, Keyring, ListText, LoggedDeck, LoggedDraft, LoggedGame,
        LoggedInventory, LoggedMatch, LoggedPick, Look, Lot, LotGain, ManaCost, MatchRates, Matches,
        Matchup, Moment, Money, Mulligans, NameRow, NamedItem, NewAccount, NewScan, NewSpaceKey,
        Normalized, Notice, Odds, Opened, Operation, Ordered, Outgoing, Pairing, PassphraseWrap,
        PhotoReading, PlayedTable, PlayerCut, Printed, Printing, PrintingChoices, Printings, Probe,
        Problem, ProductPrinting, ProductRow, Progress, Projection, Proportion, Pulled, QueryCheck,
        QueryError, RankReading, Record, Recorded, Resealed, ResolvedEntry, ResolvedList, Round,
        Row, Rows, Saved, Scan, ScanRecord, ScanSettings, Scoring, Sealed, SearchDataset,
        SessionSettings, Shape, ShapeCard, Signals, Source, SpaceKey, Span, StackCount, Stamp,
        Standing, Standings, Swaps, TableRow, TextEntry, TextFound, TiebreakerRule, TypeShare,
        Verification, Zone,
    ];
    choices [
        AnswerKind, Condition, CutMethod, Decision, How, Outcome, PullKind, ScanMode, ScanReason,
        Severity, SyncState, Tiebreaker, Verdict,
    ];
    results [
        Applied, AppliedAll, Booked, Bootstrap, BuiltIndex, Calibration, CardsSeen, Castability, Chance, Check,
        Collection, CutOdds, DeviceKeys, Distance, Distribution, EventPlan, ExpectedWinRate,
        FileText, Gains, GameLog, GameScoring, Imported, IndexInfo, KeptSettings, ListText, ManaCost, Matches, Mulligans, NewAccount,
        NewSpaceKey, Normalized, Odds, Opened, Ordered, Outgoing, PassphraseWrap, PhotoReading,
        Printed, PrintingChoices, Printings, Progress, Proportion, QueryCheck, Recorded, Resealed,
        ResolvedList, Round, Rows, Saved, Scan, Sealed, SearchDataset, Shape, StackCount,
        Standings, Swaps, TextFound, Verification,
    ];

    /// The version of the core, which every result also names.
    fn version() -> String {
        riffle_core_api::VERSION.to_owned()
    }

    /// The core's words for a problem, in a language such as `en` or `en-GB`: its code's
    /// message filled in with its parameters, in English where the language has no words for
    /// the code, and the code itself where the core has none.
    fn message(problem: Problem, language: String) -> String {
        riffle_core_api::message(&problem.code, &problem.params, &language)
    }

    /// Read list text for a game into entries and problems.
    fn parse_list(game: String, text: String) -> ListText {
        lists::parse(&game, &text)
    }

    /// Match a list's entries against the names and products of a release.
    fn resolve_list(
        list: ListText,
        names: Vec<NameRow>,
        products: Vec<ProductRow>,
        release: Option<String>
    ) -> ResolvedList {
        lists::resolve(&list, &names, &products, release)
    }

    /// Check a resolved list against a format document, in one market.
    fn check_list(
        list: ResolvedList,
        format: String,
        items: Vec<Row>,
        market: String,
        release: Option<String>
    ) -> Check {
        lists::check(&list, &format, &items, &market, release)
    }

    /// The swaps between every two of a set of lists' zones, by their places in the set.
    fn list_swaps(zones: Vec<Zone>) -> Swaps {
        lists::swaps(&zones)
    }

    /// A main deck's shape: the share of its spells at each mana value and of its cards of
    /// each card type.
    fn list_shape(cards: Vec<ShapeCard>) -> Shape {
        lists::shape(&cards)
    }

    /// How far apart two shapes are, each given as its curve's shares and then its types'.
    fn shape_distance(a: Vec<f64>, b: Vec<f64>) -> Distance {
        lists::distance(&a, &b)
    }

    /// How a game scores a Swiss event, as its publisher's tournament rules set it.
    fn scoring(game: String) -> GameScoring {
        pairings::scoring(&game)
    }

    /// The Swiss rounds and top cut a game's tournament rules recommend for a number of
    /// players; a limited event that drafts again for its play-off is planned apart.
    fn recommended_plan(game: String, players: u32, draft_playoff: bool) -> EventPlan {
        pairings::recommended_plan(&game, players, draft_playoff)
    }

    /// The places of an event's players after the tables played, best first, by a game's
    /// scoring; the seed draws the numbers of a random tiebreaker.
    fn standings(players: Vec<String>, tables: Vec<PlayedTable>, scoring: Scoring, seed: u32) -> Standings {
        pairings::standings(&players, &tables, &scoring, seed)
    }

    /// The tables of an event's next round, paired by the Swiss system after the tables
    /// played and ranked by a game's scoring; the seed draws the numbers of a random
    /// tiebreaker.
    fn pair_round(players: Vec<String>, tables: Vec<PlayedTable>, scoring: Scoring, seed: u32) -> Round {
        pairings::pair_round(&players, &tables, &scoring, seed)
    }

    /// Each player's chance of making an event's cut after the tables played and those in
    /// progress, and the asked player's after each result of this round.
    fn cut_odds(players: Vec<String>, tables: Vec<PlayedTable>, projection: Projection) -> CutOdds {
        pairings::cut_odds(&players, &tables, &projection)
    }

    /// The errors in search text for a game; none when it can be read.
    fn check_query(game: String, text: String) -> QueryCheck {
        QueryCheck::new(query::check(&game, &text))
    }

    /// The rows a search matches, in the order given. To search the same rows again, build
    /// a `SearchIndex` of them once and search it.
    fn search(game: String, text: String, rows: Vec<Row>, release: Option<String>) -> Matches {
        SearchIndex::new(game, release, rows, Vec::new(), Vec::new()).search(text)
    }

    /// The entries a search of prose finds, such as rules sections or rules questions, by
    /// their places in the entries given, in the order they are shown.
    fn search_text(search: String, entries: Vec<TextEntry>) -> TextFound {
        query::search_text(&search, &entries)
    }

    /// The ids of a search's items in the order its answer shows them, given the name the
    /// search asks for, folded, as `search` gives it, and each item's own name.
    fn order_items(asked: Option<String>, items: Vec<NamedItem>) -> Ordered {
        query::order(asked.as_deref(), &items)
    }

    /// Join a game's rows of the three tables of a release's search dataset into the rows
    /// a search reads, the names a list line is matched by, and the printings.
    fn search_dataset(
        game: String,
        release: Option<String>,
        items: Vec<TableRow>,
        printings: Vec<TableRow>,
        names: Vec<TableRow>
    ) -> SearchDataset {
        query::search_dataset(&game, release, &items, &printings, &names)
    }

    /// Fold a name into the form names are compared in.
    fn fold_name(name: String) -> Normalized {
        Normalized::new(names::fold(&name))
    }

    /// Normalise a printed name for an identifier's seed.
    fn seed_name(name: String) -> Normalized {
        Normalized::new(names::seed(&name))
    }

    /// Normalise a player's handle.
    fn normalize_handle(handle: String) -> Normalized {
        Normalized::new(names::handle(&handle))
    }

    /// The cards a player has seen by a turn.
    fn cards_seen(hand: u32, turn: u32, on_the_play: bool) -> CardsSeen {
        CardsSeen::new(math::cards_seen(hand, turn, on_the_play))
    }

    /// The chance of drawing a number of wanted cards: exactly, at least, and at most.
    fn draw(population: u32, successes: u32, draws: u32, wanted: u32) -> Odds {
        math::draw(population, successes, draws, wanted)
    }

    /// The chance of each count of wanted cards in a draw, from none upward.
    fn draw_table(population: u32, successes: u32, draws: u32) -> Distribution {
        math::draw_table(population, successes, draws)
    }

    /// The chance that a draw holds, of each group, a number within the group's bounds.
    fn draw_groups(population: u32, groups: Vec<CardGroup>, draws: u32) -> Chance {
        math::draw_groups(population, &groups, draws)
    }

    /// The chance of keeping at each look of a mulligan rule.
    fn mulligans(population: u32, wanted: u32, looks: Vec<Look>) -> Mulligans {
        math::mulligans(population, wanted, &looks)
    }

    /// Whether a cost can be paid from the sources among the cards seen.
    fn castable(population: u32, sources: Vec<Source>, cost: Cost, seen: u32) -> Castability {
        math::castable(population, &sources, &cost, seen)
    }

    /// Read a Magic mana cost as it is written, such as `{2}{W}{U/P}`, into the cost
    /// `castable` takes.
    fn mana_cost(text: String) -> ManaCost {
        math::mana_cost(&text)
    }

    /// A share of successes out of a sample, with its 95 % Wilson score interval.
    fn wilson(successes: u64, n: u64) -> Proportion {
        math::wilson(successes, n)
    }

    /// How the bootstrap behind `expected_win_rate` resamples: its replicates and its seed.
    fn bootstrap() -> Bootstrap {
        math::bootstrap()
    }

    /// The match win rate an archetype can expect against a field, from its decided matches
    /// against each opponent, with a 95 % percentile bootstrap interval. To weigh the same
    /// matches against many fields, resample them once in a `ResampledMatchups`.
    fn expected_win_rate(
        archetype: String,
        matchups: Vec<Matchup>,
        field: Vec<FieldShare>
    ) -> ExpectedWinRate {
        math::expected_win_rate(&archetype, &matchups, &field)
    }

    /// The gains and losses of a collection's ledger, from its transactions as the local
    /// database keeps them: the copies each transaction took, by the acquisition they came
    /// from, oldest first unless a line names it, and the totals of each year and currency.
    fn ledger_gains(transactions: Vec<Record>) -> Gains {
        math::ledger::gains(&transactions)
    }

    /// Write a recognition index from its entries, as the bytes of its file.
    fn build_index(spec: IndexSpec, entries: Vec<IndexEntry>) -> BuiltIndex {
        recognition::build(&spec, &entries)
    }

    /// Keep a recognition index in memory under a name, in place of any index there.
    fn load_index(name: String, bytes: Vec<u8>) -> IndexInfo {
        recognition::load(&name, bytes)
    }

    /// Keep the recognition index in a file under a name, read from its path. The browser
    /// has no files, so its binding lacks this function and is given the bytes instead.
    #[cfg(not(target_family = "wasm"))]
    fn open_index(name: String, path: String) -> IndexInfo {
        recognition::open(&name, &path)
    }

    /// Forget the recognition index kept under a name, and say whether there was one.
    fn unload_index(name: String) -> bool {
        recognition::unload(&name)
    }

    /// Decide what a card is from its picture's fingerprint and the text read from it.
    fn recognize(name: String, fingerprint: String, signals: Signals, settings: ScanSettings) -> Scan {
        recognition::recognize(&name, &fingerprint, &signals, &settings)
    }

    /// The code, number, and language that the lines of text read from a card show, by
    /// how the game prints them.
    fn read_printed(game: String, lines: Vec<String>) -> Printed {
        Printed::new(recognition::read_printed(&game, &lines))
    }

    /// A count of a stack of cards that has seen nothing yet.
    fn start_stack(steady_frames: u32) -> StackCount {
        recognition::start_stack(steady_frames)
    }

    /// Take one camera frame into a stack's count: whether it shows a card, and the product
    /// the scanner offered for it.
    fn see_frame(count: StackCount, card: bool, offered: Option<String>) -> StackCount {
        recognition::see_frame(&count, card, offered)
    }

    /// Count the card in view at once, as a tap does.
    fn tap_frame(count: StackCount, offered: Option<String>) -> StackCount {
        recognition::tap_frame(&count, offered)
    }

    /// Measure an index's threshold and margin on labelled cards.
    fn calibrate(probes: Vec<Probe>) -> Calibration {
        recognition::calibrate(&probes)
    }

    /// Fingerprint a picture's file by a named method, with no text read.
    fn fingerprint_picture(method: String, picture: Vec<u8>) -> PhotoReading {
        recognition::fingerprint_picture(&method, &picture)
    }

    /// Fingerprint the card in a picture, from its pixels and corners, by a named method,
    /// with no text read.
    fn fingerprint_card(method: String, card: CardPicture) -> PhotoReading {
        recognition::fingerprint_card(&method, &card)
    }

    /// Read a photograph's file for a scan against the index kept under a name: its
    /// fingerprint by the index's method, and what the lines of its text show.
    fn read_photo(name: String, photo: Vec<u8>, lines: Vec<String>) -> PhotoReading {
        recognition::read_photo(&name, &photo, &lines)
    }

    /// Read the card in a photograph, from its pixels and corners, for a scan against the
    /// index kept under a name, as `read_photo` reads a file.
    fn read_card(name: String, card: CardPicture, lines: Vec<String>) -> PhotoReading {
        recognition::read_card(&name, &card, &lines)
    }

    /// Make a new account's keys: the master key, the recovery words, and what the
    /// service stores.
    fn new_account(user_id: String) -> NewAccount {
        crypto::new_account(&user_id)
    }

    /// Wrap the master key with the output of a passkey's PRF.
    fn wrap_by_prf(
        user_id: String,
        key_id: String,
        master_key: String,
        prf_output: String,
        credential_id: String
    ) -> Sealed {
        crypto::wrap_by_prf(&user_id, &key_id, &master_key, &prf_output, &credential_id)
    }

    /// Open the master key with the output of a passkey's PRF.
    fn unlock_by_prf(
        user_id: String,
        key_id: String,
        wrapped: String,
        prf_output: String,
        credential_id: String
    ) -> Opened {
        crypto::unlock_by_prf(&user_id, &key_id, &wrapped, &prf_output, &credential_id)
    }

    /// Wrap the master key with a passphrase.
    fn wrap_by_passphrase(
        user_id: String,
        key_id: String,
        master_key: String,
        passphrase: String
    ) -> PassphraseWrap {
        crypto::wrap_by_passphrase(&user_id, &key_id, &master_key, &passphrase)
    }

    /// Open the master key with a passphrase and the way it was stretched.
    fn unlock_by_passphrase(
        user_id: String,
        key_id: String,
        wrapped: String,
        kdf_params: KdfParams,
        passphrase: String
    ) -> Opened {
        crypto::unlock_by_passphrase(&user_id, &key_id, &wrapped, &kdf_params, &passphrase)
    }

    /// Open the master key with the recovery words.
    fn unlock_by_recovery(user_id: String, key_id: String, wrapped: String, words: String) -> Opened {
        crypto::unlock_by_recovery(&user_id, &key_id, &wrapped, &words)
    }

    /// Show the recovery words again to a person who holds the master key.
    fn recovery_words(
        user_id: String,
        key_id: String,
        master_key: String,
        recovery_wrapped_by_master: String
    ) -> Opened {
        crypto::recovery_words(&user_id, &key_id, &master_key, &recovery_wrapped_by_master)
    }

    /// Make a new device's own key pair, for a signed-in device to send it the master key.
    fn new_device_keys() -> DeviceKeys {
        crypto::new_device_keys()
    }

    /// Seal the master key to a new device's public key, for one request.
    fn approve_device(
        user_id: String,
        request_id: String,
        master_key: String,
        device_public_key: String
    ) -> Sealed {
        crypto::approve_device(&user_id, &request_id, &master_key, &device_public_key)
    }

    /// Open the master key a signed-in device sealed to this one.
    fn unlock_by_approval(
        user_id: String,
        request_id: String,
        approval: String,
        device_secret_key: String
    ) -> Opened {
        crypto::unlock_by_approval(&user_id, &request_id, &approval, &device_secret_key)
    }

    /// Make a new key for a space's rows, with its wrapped form for the service.
    fn new_space_key(space_id: String, master_key: String) -> NewSpaceKey {
        crypto::new_space_key(&space_id, &master_key)
    }

    /// Open a space's key with the master key.
    fn unwrap_space_key(space_id: String, key_id: String, master_key: String, wrapped: String) -> Opened {
        crypto::unwrap_space_key(&space_id, &key_id, &master_key, &wrapped)
    }

    /// Encrypt a row's contents, bound to its space, its id, and its version.
    fn encrypt_row(key: SpaceKey, space_id: String, row_id: String, version: u32, plaintext: String) -> Sealed {
        crypto::encrypt_row(&key, &space_id, &row_id, version, &plaintext)
    }

    /// Decrypt a row's contents with whichever of the space's keys it was written under.
    fn decrypt_row(
        keys: Vec<SpaceKey>,
        key_id: String,
        space_id: String,
        row_id: String,
        version: u32,
        ciphertext: String
    ) -> Opened {
        crypto::decrypt_row(&keys, &key_id, &space_id, &row_id, version, &ciphertext)
    }

    /// Open the scanner's saved cards in the local database at a path, making it when there
    /// is none and binding it to a space; finish any move of a copy that a crash cut short,
    /// at a moment; and give the lots and scans.
    fn scan_open(database: String, space_id: String, at: Moment) -> Saved {
        scan::open(&database, &space_id, &at)
    }

    /// The scanner's lots that hold a copy and every scan, oldest first.
    fn scan_saved(database: String) -> Saved {
        scan::read(&database)
    }

    /// Record what the scanner decided about one card, at a moment. An accepted card is
    /// saved; a card asked about or refused is saved only when a person places it.
    fn scan_record(database: String, scan: NewScan, at: Moment) -> Recorded {
        scan::record(&database, &scan, &at)
    }

    /// Save a scan's copy as a person says, moving it to the lot for a holding.
    fn scan_place(database: String, scan_id: String, holding: Holding, at: Moment) -> Recorded {
        scan::place(&database, &scan_id, &holding, &at)
    }

    /// Take a scan's copy out of the collection, leaving the scan in the trace.
    fn scan_remove(database: String, scan_id: String, at: Moment) -> Recorded {
        scan::remove(&database, &scan_id, &at)
    }

    /// The settings the local database keeps for a scan session, or the usual ones.
    fn scan_settings(database: String) -> KeptSettings {
        scan::settings(&database)
    }

    /// Keep a scan session's settings in the local database, never to be synced.
    fn scan_keep_settings(database: String, settings: SessionSettings) -> KeptSettings {
        scan::keep_settings(&database, &settings)
    }

    /// Write `collection.csv`: one row for each lot.
    fn collection_csv(lots: Vec<Lot>) -> FileText {
        scan::collection_csv(&lots)
    }

    /// Write `scan-trace.csv`: one row for each scan, with what the scanner decided.
    fn scan_trace_csv(scans: Vec<ScanRecord>) -> FileText {
        scan::scan_trace_csv(&scans)
    }

    /// What a person chooses from when saving a copy of a game's card by hand.
    fn printing_choices(game: String) -> PrintingChoices {
        scan::choices(&game)
    }

    /// Whether two printings are one: alike in every field that tells printings apart. A
    /// frame, border, or promo describes a printing and never tells two apart.
    fn is_same_printing(a: Printing, b: Printing) -> bool {
        a.is_same(&b)
    }

    /// Whether two holdings are one: the same printing, as `is_same_printing` judges it, in
    /// the same finish and condition.
    fn is_same_holding(a: Holding, b: Holding) -> bool {
        a.is_same(&b)
    }

    /// Read a printings file for a game's recognition index: each product's printing.
    fn read_printings(game: String, text: String) -> Printings {
        scan::read_printings(&game, &text)
    }

    /// Read a collection file, `collection.csv` or another app's collection export, into
    /// rows, in the layout that fits its header. The currency named is that of the purchase
    /// prices of an app whose file does not say; with none, those prices are not read.
    fn read_collection(text: String, currency: Option<String>) -> Collection {
        scan::read_collection(&text, currency.as_deref())
    }

    /// Match a collection's rows of a game against the names and products of a release, as
    /// a list's lines are matched: one entry for each of the game's rows, in order.
    fn match_collection(
        collection: Collection,
        game: String,
        names: Vec<NameRow>,
        products: Vec<ProductRow>,
        release: Option<String>
    ) -> ResolvedList {
        let resolver = lists::Resolver::new(names, products);
        scan::match_collection(&collection, &game, &resolver, release)
    }

    /// Import a collection file of a game into the local database at a path, at a moment:
    /// read it, its prices in the currency named where the file names none, as
    /// `read_collection` does, match it as `match_collection` does, and keep the import, each
    /// row's outcome, and the copies of the rows matched, at the cost the file states, as one
    /// transaction. A file imported for the game already, and not undone, is refused.
    #[allow(clippy::too_many_arguments)]
    fn import_collection(
        database: String,
        game: String,
        text: String,
        file_name: Option<String>,
        currency: Option<String>,
        names: Vec<NameRow>,
        products: Vec<ProductRow>,
        release: Option<String>,
        at: Moment
    ) -> Imported {
        let resolver = lists::Resolver::new(names, products);
        let currency = currency.as_deref();
        scan::import_collection(&database, &game, &text, file_name, currency, &resolver, release, &at)
    }

    /// Match an import's rows that matched no card, or more than one, again against a
    /// release, and add the copies of those that match now, as one transaction.
    fn rerun_import(
        database: String,
        import_id: String,
        names: Vec<NameRow>,
        products: Vec<ProductRow>,
        release: Option<String>,
        at: Moment
    ) -> Imported {
        let resolver = lists::Resolver::new(names, products);
        scan::rerun_import(&database, &import_id, &resolver, release, &at)
    }

    /// Settle one row of an import to the card the person chose: its item, and, if they
    /// chose a printing, the id of its product among the products given. A row waits for a
    /// choice when it fit several cards, or when its set and number fit several printings of
    /// its card, whose printing may be chosen again to correct it. Only that row changes, and
    /// its copies are added, or moved to the printing chosen, by a transaction that names the
    /// import, so undoing the import takes them back.
    fn settle_import_row(
        database: String,
        import_id: String,
        row: u32,
        item_id: String,
        product_id: Option<String>,
        products: Vec<ProductRow>,
        at: Moment
    ) -> Imported {
        let product_id = product_id.as_deref();
        scan::settle_import_row(&database, &import_id, row, &item_id, product_id, &products, &at)
    }

    /// Undo an import: take back every copy it added, as one transaction, and mark it
    /// undone. When the collection no longer holds them all, nothing is done.
    fn undo_import(database: String, import_id: String, at: Moment) -> Imported {
        scan::undo_import(&database, &import_id, &at)
    }

    /// Write a printings file: each product's item and printing, by its id.
    fn printings_file(printings: Vec<ProductPrinting>) -> FileText {
        scan::printings_file(&printings)
    }

    /// What importing a collection file of a game into the local database at a path would
    /// do, read and matched as `import_collection` reads and matches it, with nothing kept:
    /// the import's id, how its rows would be matched, how many copies it would add, and what
    /// the file said that would not be read; or the problem that would refuse it.
    fn preview_import(
        database: String,
        game: String,
        text: String,
        currency: Option<String>,
        names: Vec<NameRow>,
        products: Vec<ProductRow>,
        release: Option<String>
    ) -> Imported {
        let resolver = lists::Resolver::new(names, products);
        scan::preview_import(&database, &game, &text, currency.as_deref(), &resolver, release)
    }

    /// Add copies to a lot of the local database at a path, or take them from it when the
    /// quantity is below zero, at a moment and on a day, the moment's when none is given,
    /// with the money paid for them or got for them, as one ledger transaction balanced
    /// against the person's `cash`. A lot left with no copies is kept.
    fn count_copies(
        database: String,
        lot_id: String,
        quantity: i32,
        paid: Option<Money>,
        day: Option<String>,
        at: Moment
    ) -> Booked {
        scan::count_copies(&database, &lot_id, quantity, paid.as_ref(), day.as_deref(), &at)
    }

    /// Move copies from a lot of the local database at a path to the lot of a holding,
    /// opening one when none holds it, or, with no holding, out of the collection, at a
    /// moment, as a correction that states no money.
    fn move_copies(
        database: String,
        lot_id: String,
        copies: u32,
        holding: Option<Holding>,
        at: Moment
    ) -> Booked {
        scan::move_copies(&database, &lot_id, copies, holding.as_ref(), &at)
    }

    /// The gains and losses of every copy taken from the collection in the local database at
    /// a path, as `ledger_gains` gives them for its ledger, each with its lot's holding.
    fn collection_gains(database: String) -> Gains {
        scan::collection_gains(&database)
    }

    /// Read a Magic: The Gathering Arena log into the person's own games.
    fn parse_arena_log(log: Vec<u8>) -> GameLog {
        imports::mtg::arena::parse(&log)
    }

    /// What every client asks a passkey's pseudo-random function for: the one input, so that a
    /// passkey made on one client unlocks on every other.
    fn prf_input() -> String {
        crypto::PRF_INPUT.to_owned()
    }

    /// The version of the contract between a device and the service that this core speaks.
    fn sync_protocol() -> u32 {
        sync::PROTOCOL
    }

    /// Bind the local database at a path to the space it caches.
    fn sync_begin(database: String, space_id: String) -> Progress {
        sync::with(&database, |store| sync::begin(store, &space_id))
    }

    /// Where a device stands and what it should do next.
    fn sync_status(database: String) -> Progress {
        sync::with_existing(&database, sync::status)
    }

    /// Apply something a person did to the local rows, and queue it for the service.
    fn sync_apply(database: String, operation: Operation) -> Applied {
        sync::with_existing(&database, |store| sync::apply(store, &operation))
    }

    /// Apply operations together, as one transaction: all of them, or, when one cannot be
    /// applied, none.
    fn sync_apply_all(database: String, operations: Vec<Operation>) -> AppliedAll {
        sync::with_existing(&database, |store| sync::apply_all(store, &operations))
    }

    /// The changes to send to the service now, at most `limit` of them.
    fn sync_outgoing(database: String, keyring: Keyring, client_version: String, limit: u32) -> Outgoing {
        sync::with_existing(&database, |store| sync::outgoing(store, &keyring, &client_version, limit))
    }

    /// Take the service's answers to the changes that were sent.
    fn sync_settle(database: String, keyring: Keyring, answers: Vec<Answer>) -> Progress {
        sync::with_existing(&database, |store| sync::settle(store, &keyring, &answers))
    }

    /// Apply what the service holds up to a number, all of it or none.
    fn sync_checkpoint(database: String, keyring: Keyring, pulled: Pulled) -> Progress {
        sync::with_existing(&database, |store| sync::checkpoint(store, &keyring, &pulled))
    }

    /// A device's digests of its accepted rows.
    fn sync_digests(database: String) -> Verification {
        sync::with_existing(&database, sync::digests)
    }

    /// Hold a device's digests against the service's for the same checkpoint.
    fn sync_verify(database: String, theirs: Vec<EntityDigest>) -> Verification {
        sync::with_existing(&database, |store| sync::verify(store, &theirs))
    }

    /// The rows of an entity as the device shows them.
    fn sync_rows(database: String, entity: String) -> Rows {
        sync::with_existing(&database, |store| sync::rows(store, &entity))
    }

    /// Everything sync did that waits to be shown to the person.
    fn sync_notices(database: String) -> Rows {
        sync::with_existing(&database, sync::waiting_notices)
    }

    /// Queue the rows still sealed under an older space key to be sent again under the
    /// current one, and name the older keys rows are still under.
    fn sync_reseal(database: String, keyring: Keyring) -> Resealed {
        sync::with_existing(&database, |store| sync::reseal(store, &keyring))
    }

    /// Forget a notice the person has seen.
    fn sync_dismiss(database: String, notice: u32) -> Progress {
        sync::with_existing(&database, |store| sync::dismiss(store, notice))
    }

    /// Remove the local database at a path, as signing out does.
    fn sync_sign_out(database: String) -> Progress {
        sync::sign_out(&database)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    use super::listed;

    fn set<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
        names.into_iter().map(str::to_owned).collect()
    }

    /// The names of the types `riffle-core-api` defines with one of its macros, read from
    /// its source.
    fn defined(by: &str) -> BTreeSet<String> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/api/src");
        let keyword = if by == "record" {
            "pub struct "
        } else {
            "pub enum "
        };
        let mut names = BTreeSet::new();
        for file in fs::read_dir(folder).unwrap() {
            let source = fs::read_to_string(file.unwrap().path()).unwrap();
            for (at, found) in source.match_indices(&format!("{by}! {{")) {
                let rest = &source[at + found.len()..];
                let defined = &rest[rest.find(keyword).unwrap() + keyword.len()..];
                let name = defined
                    .split(|c: char| !c.is_alphanumeric())
                    .next()
                    .unwrap();
                names.insert(name.to_owned());
            }
        }
        names
    }

    #[test]
    fn every_record_and_choice_of_the_api_is_given_to_the_generators() {
        assert_eq!(set(listed::RECORDS.iter().copied()), defined("record"));
        assert_eq!(set(listed::CHOICES.iter().copied()), defined("choice"));
    }

    #[test]
    fn every_result_a_function_gives_has_a_writer() {
        let plain = set(["String", "bool", "u32"]);
        let returned = set(listed::RETURNS.iter().copied());
        let results: BTreeSet<String> = returned.difference(&plain).cloned().collect();
        assert_eq!(set(listed::RESULTS.iter().copied()), results);
    }
}

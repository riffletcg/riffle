//! The core as one library for every host language.
//!
//! Each function here is one call into a rule crate, with owned plain data in and out, and
//! is written once: the `python`, `uniffi`, and `wasm` features mark the same list for
//! PyO3, for UniFFI (Swift and Kotlin), and for `wasm-bindgen`. With no feature it is the
//! same list as plain Rust, which the contract tests run. No function holds logic.

use riffle_core_api::{
    Answer, Applied, AppliedAll, BuiltIndex, Calibration, CardGroup, Castability, Chance, Check,
    Cost, DeviceKeys, Distribution, EntityDigest, GameLog, IndexEntry, IndexInfo, IndexSpec,
    KdfParams, Keyring, ListText, Look, Matches, Mulligans, NameRow, NewAccount, NewSpaceKey, Odds,
    Opened, Operation, Outgoing, PassphraseWrap, PhotoReading, PlayedTable, Probe, ProductRow,
    Progress, Proportion, Pulled, QueryError, ResolvedList, Round, Row, Rows, Scan, ScanSettings,
    Sealed, SearchDataset, Shape, ShapeCard, Signals, Source, SpaceKey, StackCount, Standings,
    Swaps, TableRow, Verification, Zone, to_json,
};
use riffle_core_crypto as crypto;
use riffle_core_imports as imports;
use riffle_core_lists as lists;
use riffle_core_math as math;
use riffle_core_names as names;
use riffle_core_pairings as pairings;
use riffle_core_query as query;
use riffle_core_recognition as recognition;
use riffle_core_sync as sync;

#[cfg(feature = "python")]
mod python;
#[cfg(feature = "wasm")]
mod wasm;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

/// Defines each function once and hands the whole list to each generator's module.
macro_rules! exports {
    ( $( $(#[$meta:meta])* fn $name:ident( $( $arg:ident : $ty:ty ),* ) -> $ret:ty $body:block )* ) => {
        $(
            $(#[$meta])*
            #[cfg_attr(feature = "python", pyo3::pyfunction)]
            #[cfg_attr(feature = "uniffi", uniffi::export)]
            pub fn $name( $( $arg: $ty ),* ) -> $ret $body
        )*

        #[cfg(feature = "python")]
        python::module! { $( $name ),* }

        #[cfg(feature = "wasm")]
        wasm::functions! { $( $(#[$meta])* fn $name( $( $arg: $ty ),* ) -> $ret; )* }
    };
}

exports! {
    /// The version of the core, which every result also names.
    fn version() -> String {
        riffle_core_api::VERSION.to_owned()
    }

    /// Read list text for a game into entries and problems.
    fn parse_list(game: String, text: String) -> ListText {
        lists::parse(&game, &text)
    }

    /// Write a read list as the JSON its contract describes.
    fn list_text_to_json(list: ListText) -> String {
        to_json(&list)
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
    fn shape_distance(a: Vec<f64>, b: Vec<f64>) -> f64 {
        lists::shape_distance(&a, &b)
    }

    /// The places of an event's players after the tables played, best first.
    fn standings(players: Vec<String>, tables: Vec<PlayedTable>) -> Standings {
        pairings::standings(&players, &tables)
    }

    /// The tables of an event's next round, paired by the Swiss system after the tables
    /// played.
    fn pair_round(players: Vec<String>, tables: Vec<PlayedTable>) -> Round {
        pairings::pair_round(&players, &tables)
    }

    /// The errors in search text for a game; none when it can be read.
    fn check_query(game: String, text: String) -> Vec<QueryError> {
        query::check(&game, &text)
    }

    /// The rows a search matches, in the order given.
    fn search(game: String, text: String, rows: Vec<Row>, release: Option<String>) -> Matches {
        query::matching(&game, &text, &rows, release)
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
    fn fold_name(name: String) -> String {
        names::fold(&name)
    }

    /// Normalise a printed name for an identifier's seed.
    fn seed_name(name: String) -> String {
        names::seed(&name)
    }

    /// Normalise a player's handle.
    fn normalize_handle(handle: String) -> String {
        names::handle(&handle)
    }

    /// The cards a player has seen by a turn.
    fn cards_seen(hand: u32, turn: u32, on_the_play: bool) -> u32 {
        math::cards_seen(hand, turn, on_the_play)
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

    /// A share of successes out of a sample, with its 95 % Wilson score interval.
    fn wilson(successes: u64, n: u64) -> Proportion {
        math::wilson(successes, n)
    }

    /// Write a recognition index from its entries, as the bytes of its file.
    fn build_index(spec: IndexSpec, entries: Vec<IndexEntry>) -> BuiltIndex {
        recognition::build(&spec, &entries)
    }

    /// Keep a recognition index in memory under a name, in place of any index there.
    fn load_index(name: String, bytes: Vec<u8>) -> IndexInfo {
        recognition::load(&name, bytes)
    }

    /// Keep the recognition index in a file under a name, read where it lies.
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
    fn read_printed(game: String, lines: Vec<String>) -> Signals {
        recognition::read_printed(&game, &lines)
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

    /// Fingerprint a picture by a named method, with no text read.
    fn fingerprint_picture(method: String, picture: Vec<u8>) -> PhotoReading {
        recognition::fingerprint_picture(&method, &picture)
    }

    /// Read a photograph of a card for a scan against the index kept under a name: its
    /// fingerprint by the index's method, and what the lines of its text show.
    fn read_photo(name: String, photo: Vec<u8>, lines: Vec<String>) -> PhotoReading {
        recognition::read_photo(&name, &photo, &lines)
    }

    /// Write a scan as the JSON its contract describes.
    fn scan_to_json(scan: Scan) -> String {
        to_json(&scan)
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

    /// Read a Magic: The Gathering Arena log into the person's own games.
    fn parse_arena_log(log: Vec<u8>) -> GameLog {
        imports::mtg::arena::parse(&log)
    }

    /// Write a read log as the JSON its contract describes.
    fn game_log_to_json(log: GameLog) -> String {
        to_json(&log)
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
        sync::with(&database, sync::status)
    }

    /// Apply something a person did to the local rows, and queue it for the service.
    fn sync_apply(database: String, operation: Operation) -> Applied {
        sync::with(&database, |store| sync::apply(store, &operation))
    }

    /// Apply operations together, as one transaction: all of them, or, when one cannot be
    /// applied, none.
    fn sync_apply_all(database: String, operations: Vec<Operation>) -> AppliedAll {
        sync::with(&database, |store| sync::apply_all(store, &operations))
    }

    /// The changes to send to the service now, at most `limit` of them.
    fn sync_outgoing(database: String, keyring: Keyring, client_version: String, limit: u32) -> Outgoing {
        sync::with(&database, |store| sync::outgoing(store, &keyring, &client_version, limit))
    }

    /// Take the service's answers to the changes that were sent.
    fn sync_settle(database: String, keyring: Keyring, answers: Vec<Answer>) -> Progress {
        sync::with(&database, |store| sync::settle(store, &keyring, &answers))
    }

    /// Apply what the service holds up to a number, all of it or none.
    fn sync_checkpoint(database: String, keyring: Keyring, pulled: Pulled) -> Progress {
        sync::with(&database, |store| sync::checkpoint(store, &keyring, &pulled))
    }

    /// A device's digests of its accepted rows.
    fn sync_digests(database: String) -> Verification {
        sync::with(&database, sync::digests)
    }

    /// Hold a device's digests against the service's for the same checkpoint.
    fn sync_verify(database: String, theirs: Vec<EntityDigest>) -> Verification {
        sync::with(&database, |store| sync::verify(store, &theirs))
    }

    /// The rows of an entity as the device shows them.
    fn sync_rows(database: String, entity: String) -> Rows {
        sync::with(&database, |store| sync::rows(store, &entity))
    }

    /// Everything sync did that waits to be shown to the person.
    fn sync_notices(database: String) -> Rows {
        sync::with(&database, sync::waiting_notices)
    }

    /// Forget a notice the person has seen.
    fn sync_dismiss(database: String, notice: u32) -> Progress {
        sync::with(&database, |store| sync::dismiss(store, notice))
    }

    /// Remove the local database at a path, as signing out does.
    fn sync_sign_out(database: String) -> Progress {
        sync::sign_out(&database)
    }
}

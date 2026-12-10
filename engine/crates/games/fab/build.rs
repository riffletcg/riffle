//! Write Flesh and Blood's Living Legend points, as `curation/living_legend/fab.toml` holds
//! them, into the crate as a table: a build checks decks by the points it was made with and
//! reads no file as it runs.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::{env, fs};

use serde::Deserialize;

/// The file's table of heroes; its version, source, and each day read are for people.
#[derive(Deserialize)]
struct Legends {
    #[serde(default)]
    heroes: BTreeMap<String, Hero>,
}

#[derive(Deserialize)]
struct Hero {
    #[serde(default)]
    young: bool,
    points: u32,
    #[serde(default)]
    weapons: Vec<String>,
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo names the crate"));
    let path = manifest.join("../../../../curation/living_legend/fab.toml");
    println!("cargo::rerun-if-changed={}", path.display());
    let text = fs::read_to_string(&path).expect("the Living Legend points are in the curation");
    let legends: Legends = toml::from_str(&text).expect("the Living Legend points read");
    let rows: String = (legends.heroes.iter())
        .map(|(hero, held)| {
            let Hero {
                young,
                points,
                weapons,
            } = held;
            format!(
                "    Legend {{ hero: {hero:?}, young: {young}, points: {points}, weapons: &{weapons:?} }},\n"
            )
        })
        .collect();
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo gives an output folder"));
    fs::write(out.join("legends.rs"), format!("&[\n{rows}]\n")).expect("the table is written");
}

//! A cube and its pack recipe, read for the engine to deal by.
//!
//! The cube is the experiment's list: each card of its main section is one card of the
//! cube, and the cube's items are numbered in the order the list first names them. The
//! recipe is the `packs` part of a format document. A sheet holds the cube's cards whose
//! catalog rows its `where` expression matches, and the cards of the items it lists. A
//! card is on one sheet at most: a recipe that puts a card on two is refused, because a
//! single card cannot be dealt from both. A card on no sheet is never dealt.
//!
//! Only the `packs` part of the document is acted on. The list is not checked against the
//! format's sections, pool, or limits.

use riffle_core_lists::format;
use riffle_engine::Problem;
use riffle_engine::draft::{Recipe, Sheet, Slot, Voucher, Weighted};
use serde::Serialize;
use serde_json::json;

use crate::definition::Experiment;
use crate::record::sha256;
use crate::run::{CatalogFile, search};

/// The format document a recipe was read from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReadFormat {
    pub format: String,
    pub version: String,
    pub sha256: String,
}

pub(crate) struct Cube {
    /// The id of each item of the cube, by its number.
    pub items: Vec<String>,
    pub recipe: Recipe,
    pub format: ReadFormat,
}

/// Read the recipe of a format document for the cube whose cards `deck` lists.
pub(crate) fn read(
    experiment: &Experiment,
    document: &str,
    deck: &[(String, u32)],
    catalog: &CatalogFile,
) -> Result<Cube, Problem> {
    let read = format::read(document).map_err(|problem| {
        let path = Some(problem.path.as_str()).filter(|path| !path.is_empty());
        let params = [
            ("path", json!(path.unwrap_or("/"))),
            ("code", json!(problem.code)),
        ];
        Problem::new("run.format_invalid", &params)
    })?;
    let format = read.format;
    if format.game != experiment.game {
        let params = [
            ("format", json!(format.format)),
            ("game", json!(format.game)),
            ("plays", json!(experiment.game)),
        ];
        return Err(Problem::new("run.format_game", &params));
    }
    if experiment
        .format
        .as_ref()
        .is_some_and(|named| *named != format.format)
    {
        let params = [
            ("named", json!(experiment.format)),
            ("format", json!(format.format)),
        ];
        return Err(Problem::new("run.format_mismatch", &params));
    }
    let packs = format
        .packs
        .ok_or_else(|| Problem::new("run.recipe_missing", &[("format", json!(format.format))]))?;

    let mut cube: Vec<(&str, u32)> = Vec::new();
    for (item, count) in deck {
        match cube.iter_mut().find(|(known, _)| known == item) {
            Some((_, copies)) => *copies += count,
            None => cube.push((item, *count)),
        }
    }
    let number = |item: &str| (0..).zip(&cube).find(|(_, (known, _))| *known == item);
    let place = |sheet: &str| {
        let found = packs.sheets.iter().position(|known| known.name == sheet);
        found.ok_or_else(|| Problem::new("run.sheet_unknown", &[("sheet", json!(sheet))]))
    };

    let mut on: Vec<Option<&str>> = vec![None; cube.len()];
    let mut sheets = Vec::new();
    for (at, sheet) in packs.sheets.iter().enumerate() {
        let name = sheet.name.as_str();
        if packs.sheets[..at].iter().any(|other| other.name == name) {
            return Err(Problem::new("run.sheet_twice", &[("sheet", json!(name))]));
        }
        if let Some(stray) = sheet.items.iter().find(|id| number(id).is_none()) {
            let params = [("sheet", json!(name)), ("item_id", json!(stray))];
            return Err(Problem::new("run.item_outside_cube", &params));
        }
        let query = sheet.filter.as_deref();
        let query = query.map(|text| search(&format.game, text));
        let query = query.transpose()?;
        let mut cards = Vec::new();
        for ((number, (item, copies)), on) in (0..).zip(&cube).zip(&mut on) {
            let matched = match &query {
                Some(query) => query.matches(catalog.row(item)?),
                None => false,
            };
            if matched || sheet.items.iter().any(|id| id == item) {
                if let Some(other) = on.replace(name) {
                    let params = [("item_id", json!(item)), ("sheets", json!([other, name]))];
                    return Err(Problem::new("run.item_on_two_sheets", &params));
                }
                cards.extend(std::iter::repeat_n(number, *copies as usize));
            }
        }
        sheets.push(Sheet {
            name: name.to_owned(),
            cards,
        });
    }

    let slot = |slot: &format::Slot| {
        let sheets = slot.sheets.iter().map(|weighted| {
            Ok(Weighted {
                sheet: place(&weighted.sheet)?,
                weight: weighted.weight,
            })
        });
        Ok(Slot {
            count: slot.count,
            sheets: sheets.collect::<Result<_, Problem>>()?,
        })
    };
    let voucher = |voucher: &format::Voucher| {
        let item = voucher.item.as_str();
        let outside = || Problem::new("run.item_outside_cube", &[("item_id", json!(item))]);
        let (number, _) = number(item).ok_or_else(outside)?;
        Ok(Voucher {
            item: number,
            opens: place(&voucher.opens)?,
        })
    };
    let recipe = Recipe {
        sheets,
        slots: (packs.slots.iter().map(slot)).collect::<Result<_, Problem>>()?,
        vouchers: (packs.vouchers.iter().map(voucher)).collect::<Result<_, Problem>>()?,
    };
    Ok(Cube {
        items: cube.iter().map(|(item, _)| (*item).to_owned()).collect(),
        recipe,
        format: ReadFormat {
            format: format.format,
            version: format.version,
            sha256: sha256(document.as_bytes()),
        },
    })
}

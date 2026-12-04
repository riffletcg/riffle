//! A row's contents as fields, and the rule that merges two devices' edits to them.

use serde_json::{Map, Value};

/// A row's contents: a JSON object.
pub type Fields = Map<String, Value>;

pub fn read(text: &str) -> Option<Fields> {
    match serde_json::from_str(text) {
        Ok(Value::Object(fields)) => Some(fields),
        _ => None,
    }
}

pub fn write(fields: &Fields) -> String {
    Value::Object(fields.clone()).to_string()
}

/// A row with some fields changed. A field given as null is removed.
pub fn patched(record: &Fields, changes: &Fields) -> Fields {
    let mut patched = record.clone();
    for (field, value) in changes {
        if value.is_null() {
            patched.remove(field);
        } else {
            patched.insert(field.clone(), value.clone());
        }
    }
    patched
}

/// Merge this device's row with the row the service accepted from another, field by field,
/// against the row both started from.
///
/// A field only one side changed takes that side's value, so edits to different fields both
/// stand. Where both changed a field to different values the accepted value stands, and the
/// field is returned with this device's value and the accepted one, to show the person.
pub fn merge(base: &Fields, ours: &Fields, theirs: &Fields) -> (Fields, Fields) {
    let (mut merged, mut conflicts) = (Fields::new(), Fields::new());
    let fields = base.keys().chain(ours.keys()).chain(theirs.keys());
    for field in fields {
        let (was, mine, accepted) = (base.get(field), ours.get(field), theirs.get(field));
        let kept = if mine == was || mine == accepted {
            accepted
        } else if accepted == was {
            mine
        } else {
            let sides = [("mine", mine), ("theirs", accepted)];
            let shown =
                sides.map(|(side, value)| (side.to_owned(), value.cloned().unwrap_or_default()));
            conflicts.insert(field.clone(), Value::Object(shown.into_iter().collect()));
            accepted
        };
        if let Some(value) = kept {
            merged.insert(field.clone(), value.clone());
        }
    }
    (merged, conflicts)
}

/// What a ledger transaction adds to and takes from each lot, or nothing when its entries
/// are not a list of lots with whole quantities other than zero.
pub fn entries(record: &Fields) -> Option<Vec<(String, i64)>> {
    let entry = |entry: &Value| {
        let holding = entry.get("holding_id")?.as_str()?;
        let quantity = entry
            .get("qty")?
            .as_i64()
            .filter(|quantity| *quantity != 0)?;
        Some((holding.to_owned(), quantity))
    };
    record
        .get("entries")?
        .as_array()?
        .iter()
        .map(entry)
        .collect()
}

/// The lots a transaction takes from.
pub fn taken(entries: &[(String, i64)]) -> impl Iterator<Item = &str> {
    let taken = entries.iter().filter(|(_, quantity)| *quantity < 0);
    taken.map(|(holding, _)| holding.as_str())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn fields(value: Value) -> Fields {
        value.as_object().expect("an object").clone()
    }

    #[test]
    fn edits_to_different_fields_both_stand() {
        let base = fields(json!({"condition": "nm", "note": "old"}));
        let ours = fields(json!({"condition": "nm", "note": "mine"}));
        let theirs = fields(json!({"condition": "lp", "note": "old", "location": "box"}));
        let (merged, conflicts) = merge(&base, &ours, &theirs);
        assert_eq!(
            merged,
            fields(json!({"condition": "lp", "note": "mine", "location": "box"}))
        );
        assert!(conflicts.is_empty());
    }

    #[test]
    fn the_accepted_value_stands_where_both_changed_a_field() {
        let base = fields(json!({"condition": "nm"}));
        let ours = fields(json!({"condition": "mp"}));
        let theirs = fields(json!({"condition": "lp"}));
        let (merged, conflicts) = merge(&base, &ours, &theirs);
        assert_eq!(merged, theirs);
        assert_eq!(
            conflicts,
            fields(json!({"condition": {"mine": "mp", "theirs": "lp"}}))
        );
    }

    #[test]
    fn the_same_edit_on_both_sides_is_no_conflict() {
        let base = fields(json!({"note": "old"}));
        let both = fields(json!({"note": "new"}));
        let (merged, conflicts) = merge(&base, &both, &both);
        assert_eq!(merged, both);
        assert!(conflicts.is_empty());
    }

    #[test]
    fn a_field_removed_on_one_side_stays_removed() {
        let base = fields(json!({"note": "old", "flag": true}));
        let ours = fields(json!({"flag": true}));
        let theirs = fields(json!({"note": "old", "flag": false}));
        let (merged, conflicts) = merge(&base, &ours, &theirs);
        assert_eq!(merged, fields(json!({"flag": false})));
        assert!(conflicts.is_empty());
    }

    #[test]
    fn a_removal_against_an_edit_is_shown_with_nothing_for_the_removed_side() {
        let base = fields(json!({"note": "old"}));
        let ours = fields(json!({}));
        let theirs = fields(json!({"note": "new"}));
        let (merged, conflicts) = merge(&base, &ours, &theirs);
        assert_eq!(merged, theirs);
        assert_eq!(
            conflicts,
            fields(json!({"note": {"mine": null, "theirs": "new"}}))
        );
    }

    #[test]
    fn a_patch_sets_fields_and_removes_the_ones_given_as_null() {
        let record = fields(json!({"condition": "nm", "note": "old"}));
        let changes = fields(json!({"note": null, "location": "box"}));
        assert_eq!(
            patched(&record, &changes),
            fields(json!({"condition": "nm", "location": "box"}))
        );
    }

    #[test]
    fn entries_must_name_a_lot_and_a_whole_quantity_other_than_zero() {
        let read = |value: Value| entries(&fields(value));
        let good =
            json!({"entries": [{"holding_id": "a", "qty": 2}, {"holding_id": "b", "qty": -1}]});
        assert_eq!(
            read(good),
            Some(vec![("a".to_owned(), 2), ("b".to_owned(), -1)])
        );
        assert_eq!(
            read(json!({"entries": [{"holding_id": "a", "qty": 0}]})),
            None
        );
        assert_eq!(
            read(json!({"entries": [{"holding_id": "a", "qty": 1.5}]})),
            None
        );
        assert_eq!(read(json!({"entries": [{"qty": 1}]})), None);
        assert_eq!(read(json!({})), None);
    }
}

//! The name a search that matched nothing most likely meant: the rows' name nearest the name
//! it asks for, as players lean on a card search's fuzzy lookup for typing errors.
//!
//! Names are compared folded, by the optimal string alignment distance: the fewest letters
//! added, dropped, or changed, or two side by side swapped, that turn one into the other. A
//! name is offered only when it is from one to [`MOST`] edits away, and no more than one edit
//! for every [`LETTERS`] letters of the name asked for, so a short word is not read as a
//! different short word. Of names equally near, the first by folded name is offered.

use riffle_core_api::{Row, Value};
use riffle_core_names::fold;

/// The most edits a name offered may be from the name asked for.
pub const MOST: usize = 3;
/// The letters of the name asked for that allow one edit.
pub const LETTERS: usize = 4;

/// The rows' names, each once, folded and as written, in order of their folded form.
#[derive(Clone, Debug, Default)]
pub(crate) struct Names(Vec<(Vec<char>, String)>);

impl Names {
    /// The names of the rows' `name` column.
    pub(crate) fn new(rows: &[Row]) -> Self {
        let mut names: Vec<(Vec<char>, String)> = Vec::new();
        for row in rows {
            let written: &[String] = match row.fields.get("name") {
                Some(Value::Text(text)) => std::slice::from_ref(text),
                Some(Value::Texts(texts)) => texts,
                _ => &[],
            };
            names.extend(
                written
                    .iter()
                    .map(|name| (fold(name).chars().collect(), name.clone())),
            );
        }
        names.sort();
        names.dedup_by(|one, other| one.0 == other.0);
        Self(names)
    }

    /// The name nearest one asked for, folded, as written; none when no name is near enough,
    /// or when the name asked for is itself one of them.
    pub(crate) fn closest(&self, asked: &str) -> Option<String> {
        let asked: Vec<char> = asked.chars().collect();
        let most = (asked.len() / LETTERS).clamp(1, MOST);
        let mut best: Option<(usize, &String)> = None;
        for (folded, written) in &self.0 {
            let within = best.map_or(most, |(nearest, _)| nearest - 1);
            if let Some(edits) = distance(&asked, folded, within) {
                if edits == 0 {
                    return None;
                }
                best = Some((edits, written));
            }
        }
        best.map(|(_, written)| written.clone())
    }
}

/// The optimal string alignment distance between two names, or none when it is more than
/// `most`. Two names whose lengths differ by more than `most` are not compared at all.
fn distance(one: &[char], other: &[char], most: usize) -> Option<usize> {
    if one.len().abs_diff(other.len()) > most {
        return None;
    }
    let width = other.len() + 1;
    // Three rows of the table: two back, one back, and this one.
    let mut rows = vec![vec![0; width]; 3];
    for (at, cell) in rows[1].iter_mut().enumerate() {
        *cell = at;
    }
    for i in 1..=one.len() {
        let (two_back, rest) = rows.split_at_mut(1);
        let (back, here) = rest.split_at_mut(1);
        let (two_back, back, here) = (&two_back[0], &back[0], &mut here[0]);
        here[0] = i;
        for j in 1..width {
            let changed = usize::from(one[i - 1] != other[j - 1]);
            let mut edits = (back[j] + 1)
                .min(here[j - 1] + 1)
                .min(back[j - 1] + changed);
            if i > 1 && j > 1 && one[i - 1] == other[j - 2] && one[i - 2] == other[j - 1] {
                edits = edits.min(two_back[j - 2] + 1);
            }
            here[j] = edits;
        }
        if here.iter().min().is_some_and(|least| *least > most) {
            return None;
        }
        rows.rotate_left(1);
    }
    let edits = rows[1][width - 1];
    (edits <= most).then_some(edits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apart(one: &str, other: &str) -> Option<usize> {
        let chars = |text: &str| text.chars().collect::<Vec<char>>();
        distance(&chars(one), &chars(other), MOST)
    }

    #[test]
    fn an_edit_is_a_letter_added_dropped_changed_or_two_swapped() {
        assert_eq!(apart("bolt", "bolt"), Some(0));
        assert_eq!(apart("blot", "bolt"), Some(1));
        assert_eq!(apart("bot", "bolt"), Some(1));
        assert_eq!(apart("boltt", "bolt"), Some(1));
        assert_eq!(apart("belt", "bolt"), Some(1));
        assert_eq!(apart("counterspell", "cuonterspel"), Some(2));
        assert_eq!(apart("sol ring", "lightning bolt"), None);
    }

    #[test]
    fn the_nearest_name_is_offered_and_a_name_found_is_not() {
        let row = |name: &str| Row {
            id: name.to_owned(),
            fields: [("name".to_owned(), Value::Text(name.to_owned()))].into(),
        };
        let names = Names::new(&[
            row("Lightning Bolt"),
            row("Lightning Helix"),
            row("Sol Ring"),
        ]);
        assert_eq!(
            names.closest("lightnig bolt").as_deref(),
            Some("Lightning Bolt")
        );
        assert_eq!(names.closest("sol rnig").as_deref(), Some("Sol Ring"));
        assert_eq!(names.closest("sol ring"), None);
        // A short word allows one edit only.
        assert_eq!(names.closest("sl rnig"), None);
    }
}

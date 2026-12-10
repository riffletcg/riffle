//! The areas of the service and what each may call.

/// One area: its name, which is also its schema's and its path prefix's, and the areas whose
/// interfaces it may call. Reactions to another area's changes arrive through the outbox,
/// and export, erasure, hiding, and visibility through the traits, so neither is listed.
pub struct Area {
    pub name: &'static str,
    pub depends_on: &'static [&'static str],
}

/// Every area, in an order that builds: each depends only on areas above it.
pub const AREAS: &[Area] = &[
    area("accounts", &[]),
    area("catalog", &[]),
    area("notifications", &["accounts"]),
    area("moderation", &["accounts", "notifications"]),
    area("search", &["catalog", "moderation"]),
    area("social", &["accounts", "moderation", "notifications"]),
    area("market", &["catalog", "notifications"]),
    area("metagame", &["accounts", "catalog", "moderation", "social"]),
    area(
        "lists",
        &[
            "accounts",
            "catalog",
            "search",
            "social",
            "moderation",
            "notifications",
        ],
    ),
    area(
        "collection",
        &[
            "accounts",
            "catalog",
            "market",
            "lists",
            "moderation",
            "notifications",
        ],
    ),
    area(
        "store",
        &["accounts", "catalog", "market", "collection", "moderation"],
    ),
    area(
        "trading",
        &[
            "accounts",
            "catalog",
            "collection",
            "market",
            "social",
            "moderation",
            "notifications",
        ],
    ),
    area(
        "play",
        &[
            "accounts",
            "catalog",
            "lists",
            "social",
            "moderation",
            "notifications",
        ],
    ),
    area(
        "events",
        &[
            "accounts",
            "catalog",
            "lists",
            "metagame",
            "play",
            "search",
            "social",
            "store",
            "moderation",
            "notifications",
        ],
    ),
    area(
        "overlays",
        &["accounts", "catalog", "lists", "play", "moderation"],
    ),
    area(
        "models",
        &["accounts", "catalog", "lists", "collection", "metagame"],
    ),
];

const fn area(name: &'static str, depends_on: &'static [&'static str]) -> Area {
    Area { name, depends_on }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_area_depends_only_on_areas_listed_before_it() {
        for (position, area) in AREAS.iter().enumerate() {
            let earlier: Vec<_> = AREAS[..position].iter().map(|area| area.name).collect();
            for dependency in area.depends_on {
                assert!(
                    earlier.contains(dependency),
                    "{} depends on {dependency}, which is not listed before it",
                    area.name
                );
            }
        }
    }

    #[test]
    fn every_area_that_other_people_read_depends_on_moderation() {
        for name in [
            "social",
            "lists",
            "collection",
            "store",
            "trading",
            "play",
            "events",
            "overlays",
        ] {
            let area = AREAS.iter().find(|area| area.name == name).unwrap();
            assert!(
                area.depends_on.contains(&"moderation"),
                "{name} shows text to others"
            );
        }
    }
}

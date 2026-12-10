from riffle.releases import rights

REGISTER = {
    "scryfall": {"source": "scryfall", "redistribute": "yes"},
    "cardmarket": {"source": "cardmarket", "redistribute": "no", "show": "yes"},
    "mtgo.com": {
        "source": "mtgo.com",
        "redistribute": "no",
        "datasets": {"metagame": {"internal": True}},
    },
    "quiet": {"source": "quiet", "redistribute": "no"},
}


def test_a_register_row_decides_per_dataset_and_a_dataset_s_own_table_overrides_it():
    assert rights.permission(REGISTER, "scryfall", "catalog") == rights.RELEASE
    assert rights.permission(REGISTER, "cardmarket", "market") == rights.SHOW
    assert rights.permission(REGISTER, "mtgo.com", "metagame") == rights.INTERNAL
    assert rights.permission(REGISTER, "mtgo.com", "catalog") is None
    assert rights.permission(REGISTER, "unknown", "catalog") is None


def test_each_table_goes_where_its_most_restricted_source_lets_it():
    gate = rights.judge(
        REGISTER,
        "metagame",
        {
            "own": frozenset(),
            "open": frozenset({"scryfall"}),
            "shown": frozenset({"scryfall", "cardmarket"}),
            "internal": frozenset({"scryfall", "mtgo.com", "quiet"}),
            "closed": frozenset({"scryfall", "quiet"}),
        },
    )

    assert (
        gate.released == ("open", "own")
        and gate.shown == ("shown",)
        and gate.left_out == ("internal",)
    )
    assert gate.refused == {"closed": ("quiet",)}


def test_lineage_follows_dbt_s_parents_to_the_sources_and_leaves_out_riffle_s_own():
    dbt = {
        "nodes": {
            "model.r.cards": {
                "name": "cards",
                "resource_type": "model",
                "config": {"meta": {"dataset": "catalog"}},
            },
            "model.r.stg": {"name": "stg", "resource_type": "model", "config": {}},
        },
        "sources": {
            "source.r.scryfall.cards": {"source_name": "scryfall"},
            "source.r.curation.games": {"source_name": "curation"},
        },
        "parent_map": {
            "model.r.cards": ["model.r.stg", "source.r.curation.games"],
            "model.r.stg": ["source.r.scryfall.cards"],
        },
    }

    assert rights.lineage(dbt, "catalog", ["cards"], ["scryfall", "mtgjson"]) == {
        "cards": frozenset({"scryfall"})
    }
    assert rights.lineage(None, "catalog", ["cards"], ["scryfall", "mtgjson"]) == {
        "cards": frozenset({"scryfall", "mtgjson"})
    }

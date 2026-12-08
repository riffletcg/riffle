"""Shape: each list's curve and card types beside it, and how far apart the shapes are.

A list's shape is the share of its spells at each mana value, the last bucket holding
seven and up, and the share of its cards of each card type. Two lists can share no card
and still have one shape, as two aggressive decks of different colours do, or share most
cards and differ in shape, as a list that cuts its expensive spells does. How far apart
two shapes are is the straight line between them; how far a list is from its format's
usual shape is the line to the mean of its format's shapes.
"""

from riffle.analysis import charts, measures, running
from riffle.analysis.charts import Bar, Chart
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context


def run(context: Context) -> Report:
    """Shape every list, and measure how far apart the shapes of each format are."""
    grouped = measures.populations([measures.hold(each) for each in context.lists()])
    shapes, pairs, spread = [], [], []
    for (_game, format), members in grouped.items():
        shaped = [measures.shape(each.kept) for each in members]
        mean = [sum(column) / len(shaped) for column in zip(*shaped, strict=True)]
        for each, held in zip(members, shaped, strict=True):
            shapes.append((format, each.name, *held))
            spread.append((format, each.name, measures.shape_distance(held, mean)))
        pairs += [
            (
                format,
                members[i].name,
                members[j].name,
                measures.shape_distance(shaped[i], shaped[j]),
            )
            for i in range(len(members))
            for j in range(i + 1, len(members))
        ]
    tables = [
        Table(
            "shapes",
            "One row a list: the share of its spells at each mana value, then the "
            "share of its cards of each type. A card of two types counts toward each; "
            "a card the release lacks, other than a basic land, is left out.",
            ("format", "list", *measures.SHAPE),
            shapes,
        ),
        Table(
            "pairs",
            "One row a pair of lists of one format: the straight-line distance between "
            "their shapes.",
            ("format", "list", "other", "shape distance"),
            pairs,
        ),
        Table(
            "spread",
            "One row a list: the distance from its shape to the mean shape of its "
            "format's lists.",
            ("format", "list", "from the mean shape"),
            spread,
        ),
    ]
    bars = [
        Bar(f"{name} ({format or 'no format'})", value)
        for format, name, value in spread
    ]
    shown = (
        [
            Chart(
                "spread",
                "How far each list's shape is from its format's",
                "For each list, the distance from its shape to the mean shape of its "
                "format: "
                + "; ".join(f"{bar.label}: {bar.value:.2f}" for bar in bars)
                + ".",
                "Each bar is one list; a longer bar is a list shaped less like the "
                "rest of its format.",
                "One number a list reads best as a bar, in the order of the table.",
                "A mean shape is a shape no list need have; a format of one list puts "
                "it at zero.",
                charts.bars(
                    "How far each list's shape is from its format's",
                    "Distance from the mean shape.",
                    "distance",
                    bars,
                ),
                "spread",
            )
        ]
        if bars
        else []
    )
    return Report(
        "Shape",
        [
            f"The shapes of {len(shapes)} lists in {len(grouped)} formats, and how far "
            "apart they are."
        ],
        tables,
        shown,
        [
            Decision(
                "The top bucket",
                f"mana value {measures.TOP} and up",
                "few spells cost more, so higher buckets would each hold almost "
                "nothing",
                "A format whose lists play many spells above it.",
            ),
            Decision(
                "The card types",
                ", ".join(measures.TYPES),
                "the card types a constructed deck plays (Comprehensive Rules 300.1), "
                "kindred aside",
                "A game other than Magic, whose types differ.",
            ),
            Decision(
                "The distance",
                "the straight line between two shapes, each share weighed alike",
                "the plainest metric on shares; it is zero only for equal shapes",
                "A reason to weigh the curve and the types apart.",
            ),
            Decision(
                "A two-faced card",
                "its front face's types; a split card's mana value is both halves' "
                "together",
                "the catalog's mana value, which follows Comprehensive Rules 709.4",
                "Nothing within Magic's rules.",
            ),
        ],
        [
            Source(
                "Magic: The Gathering Comprehensive Rules, 300.1 and 709.4",
                "https://magic.wizards.com/en/rules",
            )
        ],
    )


ANALYSIS = Analysis(
    "shape",
    "Each list's curve and card types, and how far apart the shapes of a format's "
    "lists are.",
    running.LISTS,
    run,
)

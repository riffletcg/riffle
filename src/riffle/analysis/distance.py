"""Distance: how far apart every two lists of a format are, and how near by chance.

Every pair of lists of one game and format gets both numbers: the swaps between their
main decks and their rarity-weighted distance. Each format's lists are then shuffled
into lists no one built, each list keeping its size and each card its number of lists,
and the format's chance line is the swaps that a stated share of the shuffled pairs come
within. A pair's p-value is the share of draws in which the shuffled pair came as near
as it does, and the p-values of a format's pairs are adjusted together for the false
discovery rate.
"""

from riffle.analysis import charts, measures, running, statistics
from riffle.analysis.charts import Bar, Chart
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context


def run(context: Context) -> Report:
    """Measure each format's pairs of lists, and learn each format's chance line."""
    grouped = measures.populations([measures.hold(each) for each in context.lists()])
    learned = measures.chances(grouped, context)
    pairs, populations = [], []
    for key, members in grouped.items():
        found = learned[key]
        weights = measures.rarity([each.main for each in members])
        order = sorted(found.p)
        adjusted = dict(
            zip(
                order,
                statistics.benjamini_hochberg([found.p[pair] for pair in order]),
                strict=True,
            )
        )
        table = measures.swap_table([each.main for each in members])
        swapped = {(i, j): table[i][j] for i, j in order}
        pairs += [
            (
                key[1],
                members[i].name,
                members[j].name,
                swapped[i, j],
                measures.rarity_distance(members[i].main, members[j].main, weights),
                found.p[i, j],
                adjusted[i, j],
            )
            for i, j in order
        ]
        within = sum(
            found.line is not None and held <= found.line for held in swapped.values()
        )
        populations.append(
            (
                key[1],
                len(members),
                len(order),
                found.draws,
                found.quantile,
                found.line,
                within,
            )
        )
    shown = [
        (row[0] or "no format", row[5]) for row in populations if row[5] is not None
    ]
    return Report(
        "Distance",
        [
            f"Every pair of {sum(row[1] for row in populations)} lists in "
            f"{len(populations)} formats, by swaps and by rarity-weighted distance, "
            "and each format's chance line.",
        ],
        [
            Table(
                "pairs",
                "One row a pair of lists of one format: the swaps between their main "
                "decks, their rarity-weighted distance (0 for the same cards, 1 for "
                "none in common), the share of shuffled draws in which the pair came "
                "as near, and that p-value adjusted over the format's pairs for the "
                "false discovery rate.",
                (
                    "format",
                    "list",
                    "other",
                    "swaps",
                    "rarity distance",
                    "p",
                    "adjusted p",
                ),
                pairs,
            ),
            Table(
                "populations",
                "One row a format: its lists and pairs, the draws and quantile the "
                "chance line was learned with, the line, and how many of its pairs "
                "come within it. A format of one list has no line.",
                (
                    "format",
                    "lists",
                    "pairs",
                    "draws",
                    "quantile",
                    "chance line",
                    "pairs within the line",
                ),
                populations,
            ),
        ],
        [
            Chart(
                "chance",
                "The chance line of each format",
                "For each format with two lists or more, the swaps within which the "
                "stated share of shuffled pairs fall: "
                f"{'; '.join(f'{name}: {line}' for name, line in shown)}.",
                "Each bar is one format; two of its lists nearer than its bar are "
                "nearer than chance would bring them.",
                "One number a format reads best as a bar.",
                "A line learned from few lists rests on few shuffles; the populations "
                "table gives each one's lists.",
                charts.bars(
                    "The chance line of each format",
                    "Swaps within which the stated share of shuffled pairs fall.",
                    "swaps",
                    [Bar(name, float(line)) for name, line in shown],
                ),
                "populations",
            )
        ]
        if shown
        else [],
        [
            *measures.chance_decisions(context),
            Decision(
                "The rarity weight",
                "the logarithm of one plus the format's lists over the lists that play "
                "the element",
                "inverse document frequency (Spärck Jones 1972), with one added so a "
                "card every list plays still counts",
                "A use that should weigh every card alike, which the swaps already do.",
            ),
            Decision(
                "Adjusting p-values",
                "the Benjamini–Hochberg procedure over each format's pairs",
                "it controls the share of false calls among the pairs called near",
                "A use that needs no false call at all, which a family-wise correction "
                "gives.",
            ),
        ],
        [
            *measures.CHANCE_SOURCES,
            Source(
                "Spärck Jones, 'A statistical interpretation of term specificity and "
                "its application in retrieval', Journal of Documentation 28(1), 1972",
                "https://doi.org/10.1108/eb026526",
            ),
            Source(
                "Benjamini and Hochberg, 'Controlling the False Discovery Rate', "
                "Journal of the Royal Statistical Society B 57(1), 1995",
                "https://doi.org/10.1111/j.2517-6161.1995.tb02031.x",
            ),
        ],
        seed=context.seed,
        generator=statistics.GENERATOR,
    )


ANALYSIS = Analysis(
    "distance",
    "Every pair of lists by swaps and by rarity-weighted distance, and each format's "
    "chance line.",
    running.LISTS,
    run,
    (measures.QUANTILE, measures.DRAWS),
    seeded=True,
)

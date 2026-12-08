# Datasheets

One datasheet for each dataset Riffle releases, answering the questions of "Datasheets for Datasets" (Gebru et al., https://arxiv.org/abs/1803.09010) that apply to published game data. These pages hold the answers that stay the same from version to version. Each release's own `datasheet.md` adds what changes: the rows of each table, the period its captures cover, each feed's coverage, the notices of each source, the code and image that built it, and what changed since the version before. `riffle release stage` writes that file from the release's manifest and the dataset's description in `curation/datasets/`.

- [behaviours](behaviours.md)
- [catalog](catalog.md)
- [market](market.md)
- [metagame](metagame.md)
- [players](players.md)
- [search](search.md)

The players dataset is released to the private channel alone, for the service, and its sheet says why it may name a person. The private dataset, the owner's own data, has no datasheet: it is never released.

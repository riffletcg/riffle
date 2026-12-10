# Datasheet: search

## Motivation

- **Why was it made?** So that a device can search the catalog offline with the core's own search, from files small enough to download.
- **Who made it?** Brandon M. Keltz.
- **What does it not try to be?** A second catalog: every value is the catalog's or the market's, in the form the search reads.

## Composition

- **What do the rows represent?** An item with the fields searched on it; a printing with the fields searched on it, what a list names it by, a Magic printing's frame, border, and promo, and its newest lowest price; a name an item goes by, in one language, folded as the core compares names.
- **Is it a sample or the whole?** Every item and printing of the catalog that is neither retired nor folded into another.
- **What is missing, and why?** A price comes only from a source whose terms allow publishing.
- **Is it self-contained?** Each row points at the catalog by its item and product ids.
- **Restrictions from third parties.** As the catalog's and the market's.
- **Does it contain data about people?** None.

## Uses

- **What could go wrong?** A search is only as current as the release the device holds.

## Maintenance

- **How are errors reported and fixed?** Through the contact in the release.

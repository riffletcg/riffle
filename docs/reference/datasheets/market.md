# Datasheet: market

## Motivation

- **Why was it made?** So that a price can be read for any printing, from any vendor, on any day, with where it came from, for analyses and for valuing a collection.
- **Who made it?** Brandon M. Keltz.
- **What does it not try to be?** A vendor's own price, a currency converter, or advice on what to pay.

## Composition

- **What do the rows represent?** A price of one printing in one finish, language, and condition, from one vendor through one source, in one currency, of one kind (what the vendor sells at or pays), on one day.
- **Is it a sample or the whole?** Every price each source publishes for a printing the catalog knows. A source's id that matches no printing is counted in the build's manifest and left out.
- **What is missing, and why?** A day a source published nothing has no row; a price of zero is left out; a price is never converted between currencies. Exchange rates, graded prices, graders, grade populations, and crafting costs are published empty until a source fills them.
- **Is it self-contained?** Yes; each row points at the catalog by its product id.
- **Restrictions from third parties.** A price is the source's value and says so in its `origin`. A source whose terms do not allow publishing is left out of the release.
- **Does it contain data about people?** None.

## Collection process

- **How was each row obtained?** From each source's published price list on its own schedule, dated by the day on the source's own clock.

## Uses

- **What should it not be used for?** Buying or selling without the vendor's own current price.
- **What could go wrong?** Two sources can disagree about one vendor's price on one day; each keeps its own row, and the `source` column says which is which.

## Maintenance

- **How are errors reported and fixed?** Through the contact in the release.

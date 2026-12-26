# Datasheet: metagame

## Motivation

- **Why was it made?** So that what is played can be studied: the events, the deck lists, the cards in each, and the archetypes they fall into.
- **Who made it?** Brandon M. Keltz.
- **What does it not try to be?** A record of who played, or a ranking of players.

## Composition

- **What do the rows represent?** An event; a deck list in it and where it finished; a line of a list; the archetype a list was labelled with, by which method and version; and, from games people chose to share, how a card did in a format in a month, with its sample, its interval, and its method. Beside these are counts made from them, for each source, format, and span of days (the last 30, 90, or 365 days back from the day the build was made, in UTC, or every event): each archetype's lists, players, and best finish; its match wins, losses, and draws against each archetype, its mirror included; and how many of its lists play each card in each section, with how many copies. Each list's lines are also given with the type line and cost of their card, so a list reads as one file.
- **Is it a sample or the whole?** The events the organiser publishes lists for; an event publishes only some of its lists.
- **What is missing, and why?** A league publishes only its five and oh lists, so a league's lists have no rank. A card name the core's list reader cannot resolve keeps its name and has no item. Matches and their games, and the matchup counts made from them, are published empty until a source gives them. How a card did in shared games is published empty until a feed carries the cards seen in a shared game: the service shares a person's saved lists and recorded results apart, with nothing that joins them. No matchup count is made from a source whose definition sets `win_rates = false`, as Magic Online's does: in 2015 Wizards asked a site to take down the matchup win rates it made from Magic Online's results, and the large sites have shown only its shares since.
- **Is it self-contained?** Each list's line points at the catalog's items; each event keeps the address of its page.
- **Does it contain data about people?** Players appear only as a stable keyed pseudonym, never a name or a handle. The key is a secret kept outside any repository, so a pseudonym cannot be traced back without it.
- **Were the people concerned told?** The organiser publishes the lists under its own terms; the rows of a source whose terms do not allow publishing are left out of the release, row by row. A count is made from one source's rows and names that source, so it is published only where that source's rows are. A shared game comes only from a person who turned on sharing with Riffle's database, under a consent text that says its rows are published only as part of a cell.
- **Can a person be singled out in a cell of shared games?** A cell is published only when at least ten people's games make it up and no one person's make up more than half, and a cell whose change since the version before comes from too few people is left out. The release's manifest records both numbers and how many cells were left out.
- **How does a person ask to be removed?** Through the contact in the release; the pseudonym is dropped from the next version. A person who turns off sharing, or erases their account, needs to ask no one: the service deletes what they shared, and once the platform next reads the service's feed whole it deletes its own older copies of the feed, so the next build has none of it. Versions already released stay as published.

## Uses

- **What should it not be used for?** Identifying a player.
- **What could go wrong?** An archetype label is a method's answer, named with its version; a different method can label a list differently. The people who share their games are not a random sample of players, so a card's rate in shared games describes them and not every player.

## Maintenance

- **How are errors reported and fixed?** Through the contact in the release.

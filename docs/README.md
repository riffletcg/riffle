# Riffle's documentation

This folder holds the how-to guides and reference pages below, read here on GitHub, and the wordmark the repository's README opens with. The website at [riffle.gg](https://riffle.gg) is built from [`web/`](../web/README.md). Each part of Riffle also has a README in its own folder, which the [repository's README](../README.md#what-is-in-this-repository) lists, and [CONTRIBUTING.md](../CONTRIBUTING.md) gives every check.

## How-to guides

- [Add a game](how-to/add-a-game.md): the files a new game needs, step by step, and how a game is chosen.
- [Add a rules document](how-to/add-a-rules-document.md): how a publisher's rules documents come in, by hand, and how much of them a release holds.
- [Back up and restore](how-to/back-up-and-restore.md): copying the capture store off the machine, and proving a restore.
- [Install the timers](how-to/install-the-timers.md): the jobs that run by the clock, on Linux and on a Mac.
- [Publish a release](how-to/publish-a-release.md): staging, signing, and publishing a dataset.
- [Set up the second capture](how-to/set-up-the-second-capture.md): the collector on Cloudflare that catches what the main machine misses.
- [Verify a release](how-to/verify-a-release.md): what a release holds, and how a reader checks it.

## Reference

- [Decisions](reference/decisions.md): the decisions about game rules, product behaviour, publishers' rights, privacy, and money, with their reasons and sources, and what stays off until a person acts.
- [Datasheets](reference/datasheets/README.md): one for each dataset Riffle releases.
- [Imports between the platform's packages](reference/imports.md): what each package of the platform imports, written from the code.
- [Test map](reference/test-map.md): where each of the platform's earlier test files went when the platform was written again as packages.

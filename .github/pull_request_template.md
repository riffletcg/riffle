<!-- Changes come from invited contributors (CONTRIBUTING.md). Fill in every section. -->

## What changes

<!-- What this pull request changes and how it was proven. -->

**Roadmap row:** <!-- the row's id; never a link -->

## Merge danger

- [ ] A two-way door: reverting this pull request undoes it.
- [ ] A one-way door: a revert does not undo it (a schema change, a write to the capture store, a published release, a message sent).

How far a mistake reaches: <!-- one person's view, one product, every client, or published data -->

<!-- A change to a contract, a scheduled job, a secret, or the data layout on the machines that run the collectors names here the runbook step the owner runs after the release. -->

## Security and privacy

Tick each that this change touches, and say below how it stays safe.

- [ ] Parsing input from a person, a file, or a source
- [ ] Publishing: releases, images, or the stores
- [ ] Secrets or keys
- [ ] Sign-in or sessions
- [ ] Authorisation: who may read or change what
- [ ] Visibility of what a person shares
- [ ] Encryption of what a person keeps
- [ ] Moderation
- [ ] A new field a person can share, or a new place user data is stored: its default, its export, its deletion, and whether it is encrypted

## Checks

- [ ] `just check` passes, or the recipes this machine can run do, as listed here
- [ ] Every commit is signed off (`git commit -s`)

## CHANGELOG

<!-- The line added under Unreleased in CHANGELOG.md, or the product's own changelog; or why none is needed. -->

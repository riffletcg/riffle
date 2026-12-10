# riffle-core-names

Three normal forms of a string, each for one job, defined once:

- `fold`: the form names are compared in. Two names are the same name when their folded forms are equal: compatibility forms unified, case folded, accents removed, typographic quotes and dashes made plain, and space collapsed.
- `seed`: the form a printed name takes inside an identifier's seed. It is fixed for good by the first release that uses it.
- `handle`: the form a player's handle takes before it is made into a pseudonym.

Each depends only on the Unicode tables compiled into the crate, so every build gives the same string. The crate has no unsafe code. The vectors are in `core/contracts/names/`, and property tests check that each form is stable when applied twice and that `fold`'s shortcut for ASCII text gives the string the full Unicode fold gives.

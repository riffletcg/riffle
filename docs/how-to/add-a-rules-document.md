# Add a rules document

A game's rules documents (its comprehensive rules, its tournament rules, its penalty guide) come from the publisher's own site, one source per publisher: `wizards` for Magic and `legendstory` for Flesh and Blood. Each version of a document becomes a row of `catalog.documents`, its parts rows of `catalog.document_sections`, its glossary rows of `catalog.glossary_terms`, and each version of the comprehensive rules an edition in `catalog.rules_editions`. This page says how a document comes in, how to add a document to a publisher, how to add a publisher, and how a document's text comes to be released.

## How a document comes in

Neither publisher lets a program fetch its documents. Wizards' general terms forbid "agents, robots, scripts, or spiders" on its websites (section 2.2(i)), and Legend Story Studios' terms forbid copying its site's contents into another work. So both sources are `held`, their collectors never run, and a person downloads each new version by hand from the publisher's own page and hands it over:

```sh
riffle captures add <file> <source> --feed <feed> --url <address>
```

- `<source>` is `wizards` or `legendstory`.
- `<feed>` is the document's `feed` in `curation/sources/<source>.toml`, such as `documents/comprehensive-rules`.
- `<address>` is the address the file was downloaded from. It must be an `https` address at one of the source's `hosts`, or nothing is kept.

The file is kept in the capture store the source's definition names, with that address, and the same bytes are kept once. The build reads it as it reads any capture and names the address as the document's link. For Flesh and Blood's comprehensive rules, take the plain-text file from `rules.fabtcg.com`.

A publisher puts each version of a document at a new address and links to the newest from a page of its site. The source's definition still names that page as a feed, and the pattern the document's address matches, so whoever downloads the next version knows where to find it.

## How a document is read

The build reads each captured document in one of two forms, decided by its bytes:

- **A plain-text file**, as Magic's comprehensive rules come, is read whole. A line that starts with a number in the document's own numbering (`100.`, `100.1.`, `100.1a`, `1.0.1`) opens a section, and the lines after it are its text. A numbered line whose words end without a stop, such as `702.9. Flying`, is a heading. The body starts where the first numbered line is written for the last time, past the table of contents. The glossary is read from the line `Glossary` to the line `Credits`, a term a paragraph.
- **A PDF**, as the tournament documents come, is read for the headings of its outline only. Its text is laid out for a page and is not read, so a PDF's text is never in a build.

The day a document takes effect ("effective as of November 14, 2026") and its version ("Version 2.4.0") are read from its words before the body, or a PDF's first page. A document that says no version is named by the day it takes effect. A glossary term points at the rule its definition first cites ("See rule 101.2"), or else at the section its term heads.

A captured document that gives no section is reported by the `document_unread` gate, at warn: the publisher changed the file's shape, and the document is listed with its link alone until the reader in `src/riffle/sources/rulebook.py` is taught the new shape.

## Add a document to a publisher

1. Find the page of the publisher's site that links to the document, and the pattern its address keeps from one version to the next. If the page is not yet a feed of the source, add it under `[[feeds]]` with a name starting `index/`.
2. Add the document under `[[options.documents]]` in `curation/sources/<source>.toml`:

   ```toml
   [[options.documents]]
   feed = "documents/penalty-guide"
   index = "index/tournament"
   link = 'MTG_IPG[^/]*\.pdf$'
   max_bytes = 33554432
   game = "mtg"
   kind = "penalty_guide"
   title = "Magic Infraction Procedure Guide"
   ```

   `kind` is one of the kinds `catalog.documents` allows: `comprehensive_rules`, `tournament_rules`, `penalty_guide`, `points_document`, `mission_pack`, `policy`, or `release_notes`.
3. Add a case to the source's tests in `tests/providers/test_<source>.py` showing the document is found where its page links.

No model changes: every document of every publisher is read by the same models.

## Add a publisher

1. Write `curation/sources/<source>.toml` as above, with the publisher's terms pages under `[[terms]]`, and `held` set to the reason no collector may ask it. Where the terms forbid programs on the publisher's site, `held` stays, and each document is handed over by hand as above.
2. Write `src/riffle/sources/<source>.py`, a subclass of `Rules` that sets `name`, and register it in `PROVIDERS` and in `TURNED` in `src/riffle/build/payloads.py`.
3. Copy `models/staging/wizards/` to `models/staging/<source>/`, renamed, and add its staging model to `int_rules__documents`.
4. Add `rules` to the game's `capabilities`, and its four models under `models/games/<code>/rules/`, each one line that calls the shared macro in `macros/families/rules.sql`.
5. Add made-up documents of the publisher's to `tests/build/rules.py`, and run `python -m tests.build.rules` to write the store again.

## Releasing the text

A build holds a document's text wherever its file gives it. A release holds it only where the source's row in the rights register says so:

```toml
source = "wizards"
id = "wizards-2026-12-07"
redistribute = "yes"
text_released = false
```

With `text_released` false or absent, the release keeps every document with the publisher's address, every heading, and every glossary term, leaves the text out, says `text_released = false` in `documents`, and leaves out each section that had text and no heading of its own. The website then shows only each document's section numbers and headings, each linked to the publisher's own file. Neither publisher's terms allow more: Wizards' fan content policy excludes verbatim copies of its material, and Legend Story Studios' terms forbid copying its rules into another work. Both register rows say `text_released = false`. Set it to `true`, with a new `id`, only once the publisher agrees in writing; [Publish a release](publish-a-release.md) says how the register is kept.

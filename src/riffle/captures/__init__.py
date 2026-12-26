"""The capture store: everything a source served, kept as it came, and how it got there.

A capture is one answer from a source, kept whole as a WARC record with the request that
asked for it, and named by its source, feed, stamp, and SHA-256. Nothing kept is changed
or deleted by code, but for the one source whose older readings are pruned once a newer
whole one is kept. Beside the records are an index of them, a log of every attempt
whatever it came to, the exchange log of every answer no capture was made of, and each
source's collector state.

    collect(definition)
        ask a source's provider and record what comes
    add(path, source)
        keep a file a person hands over
    published(path, defined, feed, url)
        keep a file a person downloaded from a source
    captures(source, feed, since, until)
        list what is kept
    read(capture)
        a capture's bytes, checked against its SHA-256
    attempts(source, feed, since, until)
        list what was tried
    answer(attempt)
        the answer an attempt got and kept no capture of
    fsck()
        check every record, index line, and attempt line
    digests.write(day)
        write a day's digest of the index
    digests.check()
        check the digests against the index
    ingest(definition, recorded)
        keep another collector's recorded exchanges
    migrate(old, reader)
        bring the earlier collectors' data directory in
    standing(definition, covered)
        say how the feeds a second capture covers stand
    reconcile(definitions, folder)
        bring in what the second capture kept
    sizes()
        measure each source's bytes as kept, served, and decoded

Every write goes through ``Writer``, under the source's lock.
"""

from riffle.captures import digests
from riffle.captures.checking import Finding, Report, fsck
from riffle.captures.collecting import Collected, Skipped, collect
from riffle.captures.index import Capture
from riffle.captures.log import Attempt
from riffle.captures.migration import Listing, Migrated, Row, migrate
from riffle.captures.owner import Elsewhere, add, published
from riffle.captures.reading import answer, attempts, captures, load, read
from riffle.captures.second import Reconciled, Standing, reconcile, standing
from riffle.captures.shadow import Ingested, ingest
from riffle.captures.sizes import Size, sizes
from riffle.captures.writing import Writer, Written

__all__ = [
    "Attempt",
    "Capture",
    "Collected",
    "Elsewhere",
    "Finding",
    "Ingested",
    "Listing",
    "Migrated",
    "Reconciled",
    "Report",
    "Row",
    "Size",
    "Skipped",
    "Standing",
    "Writer",
    "Written",
    "add",
    "answer",
    "attempts",
    "captures",
    "collect",
    "digests",
    "fsck",
    "ingest",
    "load",
    "migrate",
    "published",
    "read",
    "reconcile",
    "sizes",
    "standing",
]

"""What every source of rules documents is tested for, beyond the shared outcomes."""

from riffle.sources import Outcome
from tests.build import rules
from tests.providers.support import Site, Store, build, feed, fetch

TEXT = rules.comprehensive(rules.FIRST)
PDF = rules.tournament()


def page(*links: str) -> bytes:
    """Write a page of a publisher's site that links to each address given."""
    anchors = "".join(f'<li><a href="{link}">A document</a></li>' for link in links)
    return f"<!DOCTYPE html><html><body><ul>{anchors}</ul></body></HTML>\n".encode()


def kept(pages: dict[str, bytes]) -> Store:
    """Return a store that holds each page given, by its feed."""
    store = Store()
    for name, body in pages.items():
        store.keep(name, body)
    return store


def is_a_list(name: str, document: str, index: str, pages: dict[str, bytes]) -> None:
    """A whole text file, PDF, or page linking to a document is a list."""
    for feeding, body in ((document, TEXT), (document, PDF), (index, pages[index])):
        fetched = fetch(name, feeding, body, store=kept(pages))

        assert fetched.outcome is Outcome.LIST, fetched.detail
        assert fetched.body == body
        assert fetched.stamp.basis == "fetched"


def empty(name: str, document: str, index: str, store: Store) -> None:
    """An empty file is empty, and so is a page that links to none of its documents."""
    fetched = fetch(name, document, b" \r\n", store=store)
    unlinked = fetch(
        name, index, page("https://elsewhere.example/news.html"), store=store
    )

    assert (fetched.outcome, fetched.detail) == (Outcome.EMPTY, "the file is empty")
    assert (unlinked.outcome, unlinked.detail) == (
        Outcome.EMPTY,
        "the page links to none of its documents",
    )


def partial(name: str, document: str, index: str, store: Store) -> None:
    """Truncated PDFs and pages, and web pages served for documents, are partial."""
    for body, why in (
        (PDF[: PDF.rindex(b"%%EOF")], "the PDF is cut short: it has no end marker"),
        (
            b"<!DOCTYPE html><html><body>Not found</body></html>",
            "it is a web page, not the document",
        ),
    ):
        fetched = fetch(name, document, body, store=store)

        assert (fetched.outcome, fetched.detail) == (Outcome.PARTIAL, why)
    cut = fetch(name, index, page()[:20], store=store)

    assert (cut.outcome, cut.detail) == (
        Outcome.PARTIAL,
        "the page is cut short: it has no end tag",
    )


def unlinked(name: str, document: str, index: str, pages: dict[str, bytes]) -> None:
    """A document the kept page no longer links to is not asked for, and says why."""
    site = Site()
    source = build(name, site, kept(pages | {index: page()}))

    fetched = source.fetch(feed(source, document))

    assert fetched.outcome is Outcome.PARTIAL
    assert (
        fetched.detail == f"not asked: {index} links to no address its pattern matches"
    )
    assert site.asked == []

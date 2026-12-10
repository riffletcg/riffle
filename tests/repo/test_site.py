"""The README opens with the wordmark and what Riffle is; the pictures are as drawn."""

import re
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DOCS = ROOT / "docs"
STATIC = ROOT / "web" / "static"


def test_the_readme_opens_with_the_wordmark_linked_to_the_website():
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    assert '<a href="https://riffle.gg"><img src="docs/wordmark.svg"' in readme
    # GitHub shows the README on a dark page too, so the lettering lightens there.
    assert "prefers-color-scheme:dark" in (DOCS / "wordmark.svg").read_text(
        encoding="utf-8"
    )


def test_the_readme_opens_with_what_riffle_is():
    opening = "Riffle is a free, open-source tool for trading card game data and math."
    readme = " ".join((ROOT / "README.md").read_text(encoding="utf-8").split())
    assert f"{opening} Riffle is in development. So far it:" in readme


def png_size(path: Path) -> tuple[int, int]:
    """Return the width and height a PNG file's header gives."""
    width, height = struct.unpack(">II", path.read_bytes()[16:24])
    return width, height


def test_the_link_previews_are_the_sizes_they_say():
    head = (ROOT / "web/src/lib/components/Head.svelte").read_text(encoding="utf-8")
    width, height = (
        int(re.findall(rf'<meta property="og:image:{side}" content="(\d+)"', head)[0])
        for side in ("width", "height")
    )
    assert png_size(STATIC / "link-preview.png") == (width, height)
    # GitHub fits a repository's preview to 2:1 and takes a file of at most 1 MB.
    github = ROOT / "scripts" / "art" / "github-preview.png"
    across, down = png_size(github)
    assert across == 2 * down and github.stat().st_size < 1_000_000


def test_the_tab_icon_stands_alone_and_the_phone_icon_is_opaque():
    # On a tab the logo stands alone; a phone fills a transparent icon with black, so
    # its icon has none.
    assert "<rect" not in (STATIC / "favicon.svg").read_text(encoding="utf-8")
    # A PNG's color type, byte 25 of the file, is 2 for color without transparency.
    assert (STATIC / "apple-touch-icon.png").read_bytes()[25] == 2

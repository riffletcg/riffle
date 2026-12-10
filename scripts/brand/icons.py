# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow==13.0.0", "resvg-py==0.5.0"]
# ///
"""Draw each app's icon and colour assets from the brand mark, web/static/favicon.svg.

The mark's geometry lives once, in the favicon: six round-ended arcs, purple on the left
and orange on the right. This script reads those arcs and places them on each platform's
canvas:

- the iPhone and iPad icon, at 1024 pixels, in the light, dark, and tinted appearances,
  and the colour sets the app names (AccentColor, Brand, and LaunchBackground);
- the Android adaptive icon's foreground, background, and monochrome layers, as vector
  drawables, and the launcher icon that joins them. The foreground is also the splash
  screen's icon: both keep their content inside the middle two-thirds of the canvas;
- the companion's pictures: the bare mark for Windows and Linux, and for macOS the mark
  on a rounded tile, as Apple's icon template draws one.

resvg draws the pictures, because it follows the SVG specification most closely of the
open renderers and draws the same pixels on every computer, and Pillow writes the PNG,
ICO, and ICNS files. Both are pinned above, so running the script again writes the same
bytes. Run it from anywhere:

    uv run scripts/brand/icons.py
"""

import io
import json
import math
import re
from dataclasses import dataclass, replace
from pathlib import Path
from xml.etree import ElementTree

import resvg_py
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
FAVICON = ROOT / "web/static/favicon.svg"
CATALOG = ROOT / "ios/App/Riffle/Assets.xcassets"
RES = ROOT / "android/app/src/main/res"
COMPANION = ROOT / "companion/crates/app/icons"

PAPER, INK, WHITE, BLACK = "#FBFAF8", "#3B0764", "#FFFFFF", "#000000"
# The share of a tile's width the mark takes, as on the website's home-screen icon. It
# keeps the mark clear of the corners iOS rounds and inside the circle Android's
# launchers keep.
MARK_WIDTH = 0.64
# The tile behind the macOS icon. Deep purple, INK, is the other colour the brand
# allows.
MACOS_TILE = PAPER

# The colour sets: the light value, then the dark one, or None where one value serves
# both.
COLOURS = {
    # Words and controls, as Style.swift's riffleText: each reads at more than 4.5 to 1.
    "AccentColor": (INK, "#C084FC"),
    # The brand's purple, for fills and outlines in light and dark alike.
    "Brand": ("#A855F7", None),
    # The system's background, so launching looks like the first screen.
    "LaunchBackground": (WHITE, BLACK),
}

NUMBER = r"(-?[\d.]+)"
ARC = re.compile(
    rf"M{NUMBER} {NUMBER}A{NUMBER} {NUMBER} 0 ([01]) ([01]) {NUMBER} {NUMBER}"
)
SVG = "{http://www.w3.org/2000/svg}"
XML = (
    '<?xml version="1.0" encoding="utf-8"?>\n'
    "<!-- Drawn by scripts/brand/icons.py; edit that, not this. -->\n"
)


def number(v: float) -> str:
    """Write a coordinate to two decimals, without trailing zeros or a negative zero."""
    text = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


@dataclass(frozen=True)
class Arc:
    """One stroke of the mark: a circular arc with round ends."""

    x0: float
    y0: float
    r: float
    large: int
    sweep: int
    x1: float
    y1: float
    colour: str
    width: float

    @property
    def d(self) -> str:
        """The arc as SVG path data, which Android's vector drawables read too."""
        r = number(self.r)
        start, end = (
            f"{number(self.x0)} {number(self.y0)}",
            f"{number(self.x1)} {number(self.y1)}",
        )
        return f"M{start}A{r} {r} 0 {self.large} {self.sweep} {end}"

    def box(self) -> tuple[float, float, float, float]:
        """Return the arc's ink as left, top, right, and bottom, round ends included."""
        half_x, half_y = (self.x1 - self.x0) / 2, (self.y1 - self.y0) / 2
        half = math.hypot(half_x, half_y)
        rise = math.sqrt(max(self.r**2 - half**2, 0)) * (
            1 if self.large == self.sweep else -1
        )
        cx, cy = (
            self.x0 + half_x + rise * half_y / half,
            self.y0 + half_y - rise * half_x / half,
        )
        start = math.atan2(self.y0 - cy, self.x0 - cx)
        end = math.atan2(self.y1 - cy, self.x1 - cx)
        # In SVG's downward y, a sweep of 1 turns with the angle; a sweep of 0 is the
        # same arc walked backwards.
        if not self.sweep:
            start, end = end, start
        extent = (end - start) % math.tau
        points = [(self.x0, self.y0), (self.x1, self.y1)]
        for quarter in range(4):
            angle = quarter * math.pi / 2
            if (angle - start) % math.tau <= extent:
                points.append(
                    (cx + self.r * math.cos(angle), cy + self.r * math.sin(angle))
                )
        xs, ys = [x for x, _v in points], [y for _v, y in points]
        w = self.width / 2
        return min(xs) - w, min(ys) - w, max(xs) + w, max(ys) + w

    def placed(self, scale: float, dx: float, dy: float) -> "Arc":
        """Return the arc scaled about the origin, then moved."""
        return replace(
            self,
            x0=self.x0 * scale + dx,
            y0=self.y0 * scale + dy,
            r=self.r * scale,
            x1=self.x1 * scale + dx,
            y1=self.y1 * scale + dy,
            width=self.width * scale,
        )


def read_mark(path: Path) -> list[Arc]:
    """Read the mark's arcs from the favicon, ignoring the tab-sizing transform."""
    arcs = []
    # The favicon is the repository's own drawing, not input from outside.
    for element in ElementTree.parse(path).iter(f"{SVG}path"):  # noqa: S314
        match = ARC.fullmatch(element.get("d", ""))
        if match is None:
            raise ValueError(
                f"{path} has a path that is not one arc: {element.get('d')}"
            )
        x0, y0, r, _ry, large, sweep, x1, y1 = (float(v) for v in match.groups(""))
        arcs.append(
            Arc(
                x0,
                y0,
                r,
                int(large),
                int(sweep),
                x1,
                y1,
                element.attrib["stroke"],
                float(element.attrib["stroke-width"]),
            )
        )
    return arcs


def place(
    mark: list[Arc], width: float, centre: float, colour: str | None = None
) -> list[Arc]:
    """Scale the mark to the given ink width and centre its ink on (centre, centre).

    Args:
        mark: The arcs as the favicon draws them.
        width: How wide the ink should be, round ends included.
        centre: Where the middle of the ink goes, on both axes.
        colour: One colour for every arc, or None to keep the brand's two.
    """
    boxes = [arc.box() for arc in mark]
    left, top = min(b[0] for b in boxes), min(b[1] for b in boxes)
    right, bottom = max(b[2] for b in boxes), max(b[3] for b in boxes)
    scale = width / (right - left)
    dx, dy = centre - scale * (left + right) / 2, centre - scale * (top + bottom) / 2
    return [
        replace(arc.placed(scale, dx, dy), colour=colour or arc.colour) for arc in mark
    ]


def svg(side: int, arcs: list[Arc], under: str = "") -> str:
    """Return a square SVG of the arcs drawn over `under`, its background."""
    paths = "".join(
        f'<path d="{a.d}" fill="none" stroke="{a.colour}" '
        f'stroke-width="{number(a.width)}" stroke-linecap="round"/>'
        for a in arcs
    )
    size = f'width="{side}" height="{side}" viewBox="0 0 {side} {side}"'
    return f'<svg xmlns="http://www.w3.org/2000/svg" {size}>{under}{paths}</svg>'


def full(colour: str) -> str:
    """Return a background that fills a 1024-pixel canvas."""
    return f'<rect width="1024" height="1024" fill="{colour}"/>'


def vector(paths: str) -> str:
    """Return an Android vector drawable the size of an adaptive icon layer, 108 dp."""
    return (
        f"{XML}"
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        '    android:width="108dp"\n    android:height="108dp"\n'
        '    android:viewportWidth="108"\n    android:viewportHeight="108">\n'
        f"{paths}</vector>\n"
    )


def vector_arcs(arcs: list[Arc]) -> str:
    """Write the arcs as an Android vector drawable's paths."""
    return "".join(
        f'    <path\n        android:pathData="{a.d}"\n        '
        f'android:strokeColor="{a.colour}"\n'
        f'        android:strokeWidth="{number(a.width)}"\n        '
        'android:strokeLineCap="round" />\n'
        for a in arcs
    )


def save(image: Image.Image, kind: str = "PNG", **options: object) -> bytes:
    """Return the picture as a file of the given kind; a PNG unless told otherwise."""
    out = io.BytesIO()
    image.save(out, kind, optimize=True, **options)
    return out.getvalue()


def picture(source: str, side: int) -> Image.Image:
    """Draw an SVG as a picture `side` pixels square."""
    return Image.open(
        io.BytesIO(
            bytes(resvg_py.svg_to_bytes(svg_string=source, width=side, height=side))
        )
    )


def catalog_json(images_or_colours: dict[str, object]) -> bytes:
    """Return a catalog's Contents.json, laid out as Xcode writes it."""
    body = images_or_colours | {"info": {"author": "xcode", "version": 1}}
    return (json.dumps(body, indent=2, separators=(",", " : ")) + "\n").encode()


def colour_set(light: str, dark: str | None) -> bytes:
    """Write an asset catalog's colour set, with a dark-appearance colour if given."""

    def entry(hex_colour: str) -> dict[str, object]:
        red, green, blue = (f"0x{hex_colour[i : i + 2].upper()}" for i in (1, 3, 5))
        components = {"alpha": "1.000", "blue": blue, "green": green, "red": red}
        return {
            "color": {"color-space": "srgb", "components": components},
            "idiom": "universal",
        }

    colours = [entry(light)]
    if dark:
        colours.append(
            {"appearances": [{"appearance": "luminosity", "value": "dark"}]}
            | entry(dark)
        )
    return catalog_json({"colors": colours})


def app_icon_set(names: dict[str | None, str]) -> bytes:
    """Write an asset catalog's app icon set from each appearance's file name."""
    images = []
    for appearance, filename in names.items():
        image: dict[str, object] = {
            "filename": filename,
            "idiom": "universal",
            "platform": "ios",
            "size": "1024x1024",
        }
        if appearance:
            image = {
                "appearances": [{"appearance": "luminosity", "value": appearance}]
            } | image
        images.append(image)
    return catalog_json({"images": images})


def files(mark: list[Arc]) -> dict[Path, bytes]:
    """Return every file this script writes, by path."""
    out: dict[Path, bytes] = {}

    # iOS: an opaque light icon, as the App Store asks; a dark one on transparency,
    # which the system fills with its own dark background; and an opaque grayscale one
    # that the system tints.
    phone = place(mark, MARK_WIDTH * 1024, 512)
    icons = CATALOG / "AppIcon.appiconset"
    out[icons / "icon.png"] = save(
        picture(svg(1024, phone, full(PAPER)), 1024).convert("RGB")
    )
    out[icons / "icon-dark.png"] = save(picture(svg(1024, phone), 1024))
    tinted = svg(1024, place(mark, MARK_WIDTH * 1024, 512, WHITE), full(BLACK))
    out[icons / "icon-tinted.png"] = save(picture(tinted, 1024).convert("L"))
    out[icons / "Contents.json"] = app_icon_set(
        {None: "icon.png", "dark": "icon-dark.png", "tinted": "icon-tinted.png"}
    )
    for name, (light, dark) in COLOURS.items():
        out[CATALOG / f"{name}.colorset/Contents.json"] = colour_set(light, dark)

    # Android: layers 108 dp square, of which a launcher shows the middle 72 dp.
    layer = MARK_WIDTH * 72
    drawable = RES / "drawable"
    out[drawable / "ic_launcher_foreground.xml"] = vector(
        vector_arcs(place(mark, layer, 54))
    ).encode()
    out[drawable / "ic_launcher_monochrome.xml"] = vector(
        vector_arcs(place(mark, layer, 54, WHITE))
    ).encode()
    background = (
        '    <path\n        android:pathData="M0,0h108v108h-108z"\n'
        f'        android:fillColor="{PAPER}" />\n'
    )
    out[drawable / "ic_launcher_background.xml"] = vector(background).encode()
    out[RES / "mipmap-anydpi/ic_launcher.xml"] = (
        f"{XML}"
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@drawable/ic_launcher_background" />\n'
        '    <foreground android:drawable="@drawable/ic_launcher_foreground" />\n'
        '    <monochrome android:drawable="@drawable/ic_launcher_monochrome" />\n'
        "</adaptive-icon>\n"
    ).encode()

    # The companion: the bare mark, as the favicon draws it, for Windows, Linux, and the
    # window.
    bare = FAVICON.read_text(encoding="utf-8")
    for name, side in {
        "32x32.png": 32,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 512,
    }.items():
        out[COMPANION / name] = save(picture(bare, side))
    ico_sizes = [16, 24, 32, 48, 64, 256]
    ico = [picture(bare, side) for side in ico_sizes]
    out[COMPANION / "icon.ico"] = save(
        ico[-1], "ICO", sizes=[(s, s) for s in ico_sizes], append_images=ico[:-1]
    )

    # macOS: Apple's template puts an 824-pixel tile with 185.4-pixel corners in the
    # middle of a 1024-pixel canvas, over a soft shadow.
    tile = (
        '<filter id="shadow"><feDropShadow dx="0" dy="10" stdDeviation="5" '
        'flood-opacity="0.3"/></filter><rect x="100" y="100" width="824" height="824" '
        f'rx="185.4" fill="{MACOS_TILE}" filter="url(#shadow)"/>'
    )
    desktop = svg(1024, place(mark, MARK_WIDTH * 824, 512), tile)
    icns = [picture(desktop, side) for side in (32, 64, 128, 256, 512, 1024)]
    out[COMPANION / "icon.icns"] = save(icns[-1], "ICNS", append_images=icns[:-1])
    return out


def main() -> None:
    """Write every icon file the apps take from the favicon's mark."""
    for path, data in files(read_mark(FAVICON)).items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        print(f"wrote {path.relative_to(ROOT)} ({len(data):,} bytes)", flush=True)


if __name__ == "__main__":
    main()

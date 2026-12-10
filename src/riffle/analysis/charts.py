"""Charts as SVG files that every reader can use.

One series is drawn in purple; more are drawn in the Okabe and Ito palette, unmodified
and in its own order, and every series is labelled on the chart itself, so no reader
needs to tell colours apart. An interval is drawn as a band about its line or a whisker
across its bar. Each chart carries its title and alt text inside the file, writes every
colour on its mark so a viewer that drops the style still shows it, and is written
beside a table of the same numbers. The background is white.
"""

import itertools
import math
from collections.abc import Sequence
from dataclasses import dataclass, field
from html import escape

PURPLE = "#A855F7"
# Okabe and Ito, "Color Universal Design" (2008). The first three pass contrast on
# white; the others are readable here because every series is labelled.
OKABE_ITO = (
    "#0072B2",
    "#D55E00",
    "#009E73",
    "#E69F00",
    "#56B4E9",
    "#CC79A7",
    "#F0E442",
    "#000000",
)
INK, MUTED, GRID, WHITE = "#222222", "#666666", "#DDDDDD", "#FFFFFF"
WIDTH, LEFT, RIGHT, TOP, BOTTOM = 760, 90, 190, 64, 60
FONT = "Helvetica, Arial, sans-serif"
LABEL_GAP = 14
BAR, BAR_GAP = 18, 8


@dataclass(frozen=True)
class Series:
    """A named series: its points, and for each an interval where one is known."""

    label: str
    points: Sequence[tuple[float, float]]
    intervals: Sequence[tuple[float, float] | None] = ()


@dataclass(frozen=True)
class Bar:
    """One bar: a label, a value, and its interval where one is known."""

    label: str
    value: float
    interval: tuple[float, float] | None = None


@dataclass(frozen=True)
class Chart:
    """A chart and what a reader needs to read it.

    Attributes:
        name: The file's name, without its suffix.
        title: What it shows, in a few words.
        alt: Its alt text: what a reader who cannot see it should know from it.
        how: How to read it.
        why: Why this kind of chart.
        caveats: What it does not show, or where it misleads.
        svg: The drawing.
        table: The name of the table that holds the same numbers.
    """

    name: str
    title: str
    alt: str
    how: str
    why: str
    caveats: str
    svg: str = field(repr=False)
    table: str


def colours(count: int) -> list[str]:
    """Return colours for so many series: purple for one, the palette in order for more.

    Raises:
        ValueError: More series than the palette has colours.
    """
    if count > len(OKABE_ITO):
        raise ValueError(f"a chart draws at most {len(OKABE_ITO)} series, not {count}")
    return [PURPLE] if count == 1 else list(OKABE_ITO[:count])


def ticks(low: float, high: float, count: int = 5) -> list[float]:
    """Return round ticks from below low to at least high.

    Each step is 1, 2, or 5 times a power of ten.
    """
    if high <= low:
        high = low + 1
    raw = (high - low) / count
    power = 10 ** math.floor(math.log10(raw))
    step = next(
        times * power for times in (1, 2, 5, 10) if times * power >= raw * (1 - 1e-9)
    )
    start = math.floor(low / step + 1e-9) * step
    return [
        start + step * n for n in range(math.ceil((high - start) / step - 1e-9) + 1)
    ]


def number(value: float) -> str:
    """Write a tick or value readably: whole numbers plain, others to two places."""
    return f"{value:,.0f}" if abs(value - round(value)) < 1e-9 else f"{value:,.2f}"


def spread(heights: Sequence[float], gap: float) -> list[float]:
    """Return label heights pushed apart so no two are closer than the gap.

    They come in the order of their heights.
    """
    order = sorted(range(len(heights)), key=lambda at: heights[at])
    found = list(heights)
    for before, after in itertools.pairwise(order):
        found[after] = max(found[after], found[before] + gap)
    return found


def _el(tag: str, text: str = "", **attributes: object) -> str:
    """Write one SVG element.

    An attribute's underscores become hyphens, and a number gets one place.
    """
    held = " ".join(
        f"{name.rstrip('_').replace('_', '-')}="
        f'"{f"{value:.1f}" if isinstance(value, float) else value}"'
        for name, value in attributes.items()
    )
    return f"<{tag} {held}>{escape(text)}</{tag}>" if text else f"<{tag} {held}/>"


def _head(title: str, alt: str, height: float) -> list[str]:
    return [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {height:.0f}" '
        f'width="{WIDTH}" height="{height:.0f}" role="img" aria-labelledby="title alt" '
        f'font-family="{FONT}">',
        f'<title id="title">{escape(title)}</title><desc id="alt">{escape(alt)}</desc>',
        _el("rect", width=WIDTH, height=f"{height:.0f}", fill=WHITE),
        _el("text", title, x=LEFT, y=30, font_size=17, font_weight="bold", fill=INK),
    ]


def _axis_label(x: float, y: float, text: str, turned: bool = False) -> str:
    turn = {"transform": f"rotate(-90 {x:.1f} {y:.1f})"} if turned else {}
    return _el(
        "text", text, x=x, y=y, font_size=13, text_anchor="middle", fill=INK, **turn
    )


def _tick(x: float, y: float, value: float, anchor: str) -> str:
    return _el(
        "text", number(value), x=x, y=y, font_size=12, text_anchor=anchor, fill=MUTED
    )


def line(
    title: str,
    alt: str,
    x_label: str,
    y_label: str,
    series: Sequence[Series],
    height: int = 440,
) -> str:
    """Draw series as lines, each labelled at its end, with its intervals as a band.

    Raises:
        ValueError: No series has a point, or there are more series than colours.
    """
    points = [point for each in series for point in each.points]
    if not points:
        raise ValueError("a line chart needs a point")
    bounds = [
        bound for each in series for held in each.intervals if held for bound in held
    ]
    xs = ticks(min(x for x, _y in points), max(x for x, _y in points), 6)
    ys = ticks(
        min([y for _x, y in points] + bounds), max([y for _x, y in points] + bounds)
    )
    width, tall = WIDTH - LEFT - RIGHT, height - TOP - BOTTOM

    def at_x(x: float) -> float:
        return LEFT + (x - xs[0]) / (xs[-1] - xs[0]) * width

    def at_y(y: float) -> float:
        return TOP + tall - (y - ys[0]) / (ys[-1] - ys[0]) * tall

    out = _head(title, alt, height)
    for value in ys:
        out.append(
            _el(
                "line",
                x1=LEFT,
                x2=LEFT + width,
                y1=at_y(value),
                y2=at_y(value),
                stroke=GRID,
            )
        )
        out.append(_tick(LEFT - 8, at_y(value) + 4, value, "end"))
    out += [_tick(at_x(value), TOP + tall + 18, value, "middle") for value in xs]
    out.append(
        _el("line", x1=LEFT, x2=LEFT + width, y1=TOP + tall, y2=TOP + tall, stroke=INK)
    )
    out += [
        _axis_label(LEFT + width / 2, height - 16, x_label),
        _axis_label(22, TOP + tall / 2, y_label, True),
    ]
    ends = spread([at_y(each.points[-1][1]) for each in series], LABEL_GAP)
    for each, hue, end in zip(series, colours(len(series)), ends, strict=True):
        band = [
            (x, held)
            for (x, _y), held in zip(each.points, each.intervals, strict=False)
            if held
        ]
        if band:
            upper = [f"{at_x(x):.1f},{at_y(high):.1f}" for x, (_low, high) in band]
            lower = [
                f"{at_x(x):.1f},{at_y(low):.1f}" for x, (low, _high) in reversed(band)
            ]
            out.append(
                _el(
                    "polygon",
                    points=" ".join(upper + lower),
                    fill=hue,
                    fill_opacity=0.18,
                )
            )
        path = " ".join(f"{at_x(x):.1f},{at_y(y):.1f}" for x, y in each.points)
        out.append(
            _el("polyline", points=path, fill="none", stroke=hue, stroke_width=2.5)
        )
        out.append(
            _el(
                "text",
                each.label,
                x=LEFT + width + 8,
                y=end + 4,
                font_size=13,
                font_weight="bold",
                fill=hue,
            )
        )
    return "\n".join([*out, "</svg>"]) + "\n"


def bars(title: str, alt: str, value_label: str, bars: Sequence[Bar]) -> str:
    """Draw one series of horizontal bars labelled with values, each interval a whisker.

    Raises:
        ValueError: There is no bar.
    """
    if not bars:
        raise ValueError("a bar chart needs a bar")
    values = [each.value for each in bars] + [
        bound for each in bars if each.interval for bound in each.interval
    ]
    scale = ticks(min([0.0, *values]), max(values))
    left, width = 230, WIDTH - 230 - 110
    bottom = TOP + len(bars) * (BAR + BAR_GAP)

    def at(value: float) -> float:
        return left + (value - scale[0]) / (scale[-1] - scale[0]) * width

    out = _head(title, alt, bottom + BOTTOM)
    for value in scale:
        out.append(
            _el("line", x1=at(value), x2=at(value), y1=TOP - 4, y2=bottom, stroke=GRID)
        )
        out.append(_tick(at(value), bottom + 16, value, "middle"))
    out.append(_axis_label(left + width / 2, bottom + BOTTOM - 14, value_label))
    for n, each in enumerate(bars):
        top = TOP + n * (BAR + BAR_GAP)
        start, end = sorted((at(max(scale[0], 0.0)), at(each.value)))
        out.append(
            _el(
                "text",
                each.label,
                x=left - 8,
                y=top + BAR - 5,
                font_size=12,
                text_anchor="end",
                fill=INK,
            )
        )
        out.append(
            _el(
                "rect",
                x=start,
                y=top,
                width=max(end - start, 1.0),
                height=BAR,
                fill=PURPLE,
            )
        )
        reach = end
        if each.interval:
            low, high = at(each.interval[0]), at(each.interval[1])
            middle = top + BAR / 2
            out.append(
                _el(
                    "line",
                    x1=low,
                    x2=high,
                    y1=middle,
                    y2=middle,
                    stroke=INK,
                    stroke_width=1.5,
                )
            )
            out += [
                _el(
                    "line",
                    x1=x,
                    x2=x,
                    y1=top + 3,
                    y2=top + BAR - 3,
                    stroke=INK,
                    stroke_width=1.5,
                )
                for x in (low, high)
            ]
            reach = max(end, high)
        out.append(
            _el(
                "text",
                number(each.value),
                x=reach + 6,
                y=top + BAR - 5,
                font_size=12,
                fill=INK,
            )
        )
    return "\n".join([*out, "</svg>"]) + "\n"

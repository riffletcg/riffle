"""Progress for work a person runs, said one step at a time.

Code that does the work opens a step, updates it as it goes, and ends it: ``ok`` with a
note, ``warn`` for something to look at that is not a failure, ``fail`` with the reason,
or ``drop`` when there is nothing worth a line. The tracker decides how that is shown.
On a terminal a running step redraws in place and an ended step is a coloured line.
Anywhere else, and always when ``CI`` is set, each ended step is one plain line that
starts with the UTC time, and nothing animates. Warnings and failures go to the error
stream.
"""

import os
import sys
import time
from typing import TextIO

from riffle.common import times

OK, WARN, FAIL = "ok", "warning", "failed"
_COLOUR = {OK: "32", WARN: "33", FAIL: "31"}
_MARK = {OK: "✔", WARN: "!", FAIL: "✘"}


def elapsed(seconds: float) -> str:
    """Say a duration briefly: 0.4s, 12s, 3m 05s, 2h 07m."""
    if seconds < 10:
        return f"{seconds:.1f}s"
    whole = round(seconds)
    if whole < 60:
        return f"{whole}s"
    if whole < 3600:
        return f"{whole // 60}m {whole % 60:02d}s"
    return f"{whole // 3600}h {whole % 3600 // 60:02d}m"


class Step:
    """One piece of work, from the moment it starts until it is ended once."""

    def __init__(
        self, tracker: "Tracker", label: str, total: int | None, unit: str
    ) -> None:
        """Start a step of a tracker's run.

        It has its total, when that is known, and the unit it counts.
        """
        self._tracker = tracker
        self.label = label
        self.total = total
        self.unit = unit
        self.done = 0
        self.result: str | None = None
        self._started = time.monotonic()

    def update(self, done: int, total: int | None = None) -> None:
        """Report how much is done, and the total once it is known."""
        self.done = done
        if total is not None:
            self.total = total
        self._tracker._progress(self)

    def ok(self, note: str = "") -> None:
        """End the step as done."""
        self._end(OK, note)

    def warn(self, note: str) -> None:
        """End the step as done, with something a person should look at."""
        self._end(WARN, note)

    def fail(self, why: str) -> None:
        """End the step as failed, saying why."""
        self._end(FAIL, why)

    def drop(self) -> None:
        """End the step without a line."""
        self._tracker._clear()
        self.result = "dropped"

    def _end(self, result: str, note: str) -> None:
        if self.result is not None:
            raise RuntimeError(f"the step {self.label!r} was ended twice")
        self.result = result
        self._tracker._ended(self, note, time.monotonic() - self._started)


class Tracker:
    """Shows each step of a run, and remembers which failed and which warned."""

    def __init__(
        self, out: TextIO | None = None, err: TextIO | None = None, quiet: bool = False
    ) -> None:
        """Show steps on the standard streams, or the ones given.

        A quiet tracker shows nothing.

        Args:
            out: Where steps that went well are shown.
            err: Where warnings and failures are shown when the output is not a
                terminal.
            quiet: Whether to show nothing and only remember which steps failed and
                warned.
        """
        self.out = out if out is not None else sys.stdout
        self.err = err if err is not None else sys.stderr
        self.quiet = quiet
        self.live = not quiet and self.out.isatty() and not os.environ.get("CI")
        self.failed: list[str] = []
        self.warned: list[str] = []
        self._drawn = False

    def step(self, label: str, total: int | None = None, unit: str = "") -> Step:
        """Start a step."""
        return Step(self, label, total, unit)

    def _clear(self) -> None:
        if self._drawn:
            self.out.write("\r\x1b[2K")
            self.out.flush()
            self._drawn = False

    def _progress(self, step: Step) -> None:
        if self.live:
            amount = f"{step.done:,}" + (f" of {step.total:,}" if step.total else "")
            self.out.write(f"\r\x1b[2K  {step.label}  {amount} {step.unit}".rstrip())
            self.out.flush()
            self._drawn = True

    def _ended(self, step: Step, note: str, seconds: float) -> None:
        self._clear()
        if step.result == FAIL:
            self.failed.append(step.label)
        elif step.result == WARN:
            self.warned.append(step.label)
        if self.quiet:
            return
        said = f"{step.label}: {note}" if note else step.label
        took = elapsed(seconds)
        result = str(step.result)
        if self.live:
            line = f"\x1b[{_COLOUR[result]}m{_MARK[result]}\x1b[0m {said} ({took})"
        else:
            line = (
                f"{times.stamp(times.now().replace(microsecond=0))} {result} {said} "
                f"({took})"
            )
        stream = self.out if step.result == OK or self.live else self.err
        stream.write(line + "\n")
        stream.flush()

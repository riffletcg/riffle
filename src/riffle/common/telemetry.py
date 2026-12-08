"""Logs and traces through the OpenTelemetry API.

A package asks here for its logger and its tracer, or opens a span, and emits through
them. Nothing is configured in this module: until the command line or the job runner
sets up the SDK, every call is a no-op, so a library that emits costs nothing to import.
Telemetry carries ids and counts, never a list's, a holding's, or a message's content,
and never a secret.
"""

import logging
from collections.abc import Iterator
from contextlib import contextmanager

from opentelemetry import trace

ROOT = "riffle"
Value = str | int | float | bool


def tracer(package: str) -> trace.Tracer:
    """Return the tracer for one package, named ``riffle.<package>``."""
    return trace.get_tracer(f"{ROOT}.{package}")


def logger(package: str) -> logging.Logger:
    """Return a package's logger; once set up, the SDK's handler exports its records."""
    return logging.getLogger(f"{ROOT}.{package}")


@contextmanager
def span(package: str, name: str, **ids: Value) -> Iterator[trace.Span]:
    """Run a block inside a span that carries the given ids as attributes.

    An exception that leaves the block is recorded on the span and marks it failed.
    """
    with tracer(package).start_as_current_span(name, attributes=dict(ids)) as current:
        yield current

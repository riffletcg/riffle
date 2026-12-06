"""Setting up telemetry for a run started by a timer or from the command line.

The packages emit through the OpenTelemetry API, which does nothing until an SDK is set
up. This sets one up: spans are batched and sent over OTLP to the collector the standard
``OTEL_EXPORTER_OTLP_*`` variables name, and to nowhere when none is named, so a machine
that was never told of a collector sends nothing anywhere.
"""

import os
from importlib.metadata import PackageNotFoundError, version

from opentelemetry import trace
from opentelemetry.sdk.resources import Resource
from opentelemetry.sdk.trace import TracerProvider
from opentelemetry.sdk.trace.export import BatchSpanProcessor, SimpleSpanProcessor, SpanExporter

SERVICE = "riffle"
NAMED = ("OTEL_EXPORTER_OTLP_ENDPOINT", "OTEL_EXPORTER_OTLP_TRACES_ENDPOINT")


def provider(exporter: SpanExporter | None = None) -> TracerProvider:
    """Build a tracer provider that names this installation and sends its spans to an exporter.

    Args:
        exporter: Where spans go, each as it ends. When not given they are batched and sent
            to the collector the environment names, if it names one.
    """
    try:
        installed = version(SERVICE)
    except PackageNotFoundError:
        installed = "0"
    made = TracerProvider(resource=Resource.create({"service.name": SERVICE, "service.version": installed}))
    if exporter is not None:
        made.add_span_processor(SimpleSpanProcessor(exporter))
    elif any(os.environ.get(name) for name in NAMED):
        from opentelemetry.exporter.otlp.proto.http.trace_exporter import OTLPSpanExporter

        made.add_span_processor(BatchSpanProcessor(OTLPSpanExporter()))
    return made


def setup() -> TracerProvider:
    """Set telemetry up for this process, once; the provider's ``shutdown`` sends what is left."""
    made = provider()
    trace.set_tracer_provider(made)
    return made

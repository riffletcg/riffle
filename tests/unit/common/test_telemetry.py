import logging

from opentelemetry import trace

from riffle.common import telemetry


def test_each_package_gets_a_tracer_a_meter_and_a_logger_under_its_name():
    assert telemetry.logger("sources").name == "riffle.sources"
    assert isinstance(telemetry.logger("sources"), logging.Logger)
    telemetry.meter("sources").create_counter("requests").add(1, {"source": "scryfall"})
    assert telemetry.tracer("sources") is not None


def test_a_span_costs_nothing_until_an_application_sets_up_the_sdk():
    with telemetry.span("sources", "fetch", source="scryfall", feed="default_cards") as span:
        assert isinstance(span, trace.Span)
        assert not span.is_recording()

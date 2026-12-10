import pytest

from riffle.common import files
from riffle.common.errors import Unreadable
from riffle.jobs import log
from riffle.jobs.log import Run
from tests.unit.jobs.support import MINUTE, NOW


def test_runs_read_back_a_month_at_a_time_and_newest_first_when_asked(tmp_path):
    first, second = (
        Run("backup", NOW, NOW + MINUTE, log.OK),
        Run("backup", NOW + MINUTE, None, log.FAILED, 1),
    )
    for run in (first, second):
        log.record(run, root=tmp_path)

    layout = files.layout(tmp_path)
    assert list(log.read(layout)) == [first, second]
    assert list(log.read(layout, newest_first=True)) == [second, first]


def test_a_line_that_is_not_a_run_is_an_error_naming_the_log():
    with pytest.raises(Unreadable, match="the job log: holds a line that is not a run"):
        log.parse('{"job": "backup"}')


def test_a_run_s_mark_says_when_it_started_and_a_damaged_mark_is_an_error(tmp_path):
    layout = files.layout(tmp_path)
    assert log.going(layout, "backup") is None
    log.started(layout, "backup", NOW)
    assert log.going(layout, "backup") == NOW
    files.write_json(log.mark(layout, "backup"), {"job": "backup"})
    with pytest.raises(Unreadable, match="is not the mark of a run"):
        log.going(layout, "backup")

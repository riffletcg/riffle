import shutil
from datetime import UTC, datetime, timedelta

import pytest

from riffle.releases import channels
from tests.unit.releases.support import Clock


def test_a_folder_bucket_keeps_its_lock_rules_and_never_changes_an_object(tmp_path):
    clock = Clock(datetime(2026, 12, 2, tzinfo=UTC))
    bucket = channels.Folder(tmp_path, channels.locks(["catalog"]), clock)
    bucket.put("latest/catalog/0.20261202.0/a.txt", b"one")
    bucket.put("latest/catalog/0.20261202.0/a.txt", b"one")

    with pytest.raises(channels.Refused, match="never changed"):
        bucket.put("latest/catalog/0.20261202.0/a.txt", b"two")
    with pytest.raises(channels.Refused, match="locked"):
        bucket.delete("latest/catalog/0.20261202.0/a.txt")
    clock.at += timedelta(days=7)
    bucket.delete("latest/catalog/0.20261202.0/a.txt")
    bucket.put("index.json", b"1")
    bucket.put("index.json", b"2")

    assert bucket.list("latest/") == [] and bucket.get("index.json") == b"2"


@pytest.mark.skipif(shutil.which("rclone") is None, reason="rclone is not installed")
def test_an_rclone_bucket_puts_gets_lists_and_removes_and_refuses_to_change_an_object(
    tmp_path,
):
    bucket = channels.Rclone(str(tmp_path / "bucket"))
    bucket.put("latest/catalog/0.20261202.0/a.txt", b"one")
    bucket.put("latest/catalog/0.20261202.0/a.txt", b"one")

    assert bucket.get("latest/catalog/0.20261202.0/a.txt") == b"one"
    assert bucket.get("latest/catalog/missing.txt") is None
    assert bucket.list("latest/") == ["latest/catalog/0.20261202.0/a.txt"]
    with pytest.raises(channels.Refused, match="never changed"):
        bucket.put("latest/catalog/0.20261202.0/a.txt", b"two")
    bucket.delete("latest/catalog/0.20261202.0/a.txt")
    assert bucket.get("latest/catalog/0.20261202.0/a.txt") is None

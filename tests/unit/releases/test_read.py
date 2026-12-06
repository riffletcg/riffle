import functools
import json
import subprocess
import sys
import threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

import pytest

from riffle.releases import publishing, reading
from tests.unit.releases.support import TRUST

READ = """
import json, sys
from datetime import datetime
from pathlib import Path
sys.modules.update(dict.fromkeys(("pyarrow", "duckdb", "dbt", "riffle.build"), None))
from riffle.releases import read
from riffle.releases.signing import StandIn, Identity, WORKFLOW
verifier = StandIn(Identity(WORKFLOW))
found = read(sys.argv[1], verifier=verifier, seen=Path(sys.argv[2]), now=datetime.fromisoformat(sys.argv[3]))
held = ("pyarrow", "duckdb", "riffle.build", "riffle.releases.staging")
loaded = sorted(name for name, module in sys.modules.items() if name.startswith(held) and module is not None)
print(json.dumps({"version": found.manifest["version"], "files": len(found.files), "loaded": loaded}))
"""


@pytest.fixture
def published(at):
    (staged,) = at.stage(at.first).staged
    return publishing.publish(staged, at.publisher)


def test_a_release_is_read_and_verified_with_pyarrow_kept_out(at, published):
    done = subprocess.run(
        [
            sys.executable,
            "-c",
            READ,
            str(at.public / published.path),
            str(at.root / "seen.json"),
            at.clock().isoformat(),
        ],
        capture_output=True,
        text=True,
        check=False,
    )

    assert done.returncode == 0, done.stderr
    said = json.loads(done.stdout)
    assert said["version"] == "0.20261201.0" and said["files"] > 100 and said["loaded"] == []


def test_a_release_is_read_and_verified_from_its_address(at, published):
    handler = functools.partial(SimpleHTTPRequestHandler, directory=str(at.public))
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        address = f"http://127.0.0.1:{server.server_port}/{published.path}"
        found = reading.read(
            address, verifier=at.publisher.verifier, trust=TRUST, seen=at.root / "seen.json", now=at.clock()
        )
    finally:
        server.shutdown()

    assert found.index["manifest_url"] == f"{published.path}manifest.json"


def test_an_address_that_is_not_a_release_s_place_in_a_bucket_is_refused(at, published, tmp_path):
    handler = functools.partial(SimpleHTTPRequestHandler, directory=str(at.public / published.path))
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        with pytest.raises(reading.Failed, match="index cannot be checked"):
            reading.read(
                f"http://127.0.0.1:{server.server_port}/",
                verifier=at.publisher.verifier,
                trust=TRUST,
                seen=tmp_path / "seen.json",
            )
    finally:
        server.shutdown()


def test_a_staged_release_that_is_not_yet_signed_does_not_verify(at):
    (staged,) = at.stage(at.first).staged

    with pytest.raises(reading.Failed, match="is not signed"):
        reading.read(staged.path, verifier=at.publisher.verifier, trust=TRUST)

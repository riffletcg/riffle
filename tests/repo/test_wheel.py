"""The wheel carries the contracts.

A copy installed from it finds them without the checkout.
"""

import shutil
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
READ = (
    "from riffle.common import files; from riffle.releases import validation; "
    "print(files.CONTRACTS); print(validation.contract(validation.MANIFEST)['title'])"
)


def uv(*words: str | Path) -> None:
    subprocess.run(["uv", *map(str, words)], check=True, capture_output=True, cwd=ROOT)


@pytest.mark.skipif(shutil.which("uv") is None, reason="building the wheel needs uv")
def test_a_wheel_installed_alone_reads_a_release_contract_from_the_folder_it_ships(
    tmp_path,
):
    uv("build", "--wheel", "--out-dir", tmp_path / "dist", ROOT)
    (wheel,) = (tmp_path / "dist").glob("riffle-*.whl")
    uv("venv", "--quiet", "--python", sys.executable, tmp_path / "venv")
    python = tmp_path / "venv" / "bin" / "python"
    # The release reader needs only the standard library, so nothing else is installed
    # beside it.
    uv("pip", "install", "--quiet", "--offline", "--no-deps", "--python", python, wheel)

    read = subprocess.run(
        [python, "-I", "-c", READ],
        capture_output=True,
        text=True,
        check=True,
        cwd=tmp_path,
    )

    folder, title = read.stdout.splitlines()
    assert Path(folder).is_relative_to(tmp_path / "venv")
    assert Path(folder).name == "contracts"
    assert title == "Riffle release manifest"

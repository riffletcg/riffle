#!/usr/bin/env python3
"""Say which of CI's jobs a change needs, from the files it changes.

Each job runs when a file it reads changes: its own folder, the crates and packages
it builds from, and the shared files they all build with. The Python platform's jobs
are the other way round, since its tests read files from much of the repository: they
run unless every file changed is in a folder they never read. A change to CI itself
runs every job, and so do every push to main and the weekly run, which ci.yml
decides.

    scripts/affected.py BASE        the jobs, as a JSON list, for the changes since BASE
    scripts/affected.py BASE JOB    exit 0 if JOB is among them, 1 if not
    scripts/affected.py --every     every job, as a JSON list
"""

import json
import subprocess
import sys

RUST = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml")
UV = ("pyproject.toml", "uv.lock", ".python-version")
# The Kotlin bindings' tests run with the Android project's Gradle wrapper.
GRADLE = ("android/gradle",)

JOBS: dict[str, tuple[str, ...]] = {
    "rust-lint": ("core/", "engine/", "service/", "companion/", *RUST),
    "licences": ("core/", "engine/", "deny.toml", *RUST),
    "core": ("core/", *RUST),
    "wasm": ("core/", "engine/", *RUST),
    "bindings": ("core/", *RUST, *UV, *GRADLE),
    "engine-bindings": ("engine/", "core/", *RUST, *GRADLE),
    "engine": ("engine/", "core/", *RUST, *UV),
    "service": ("service/", "engine/", "core/", *RUST),
    # The website shows the service's changelog beside its own.
    "web": ("web/", "core/", "engine/", "service/CHANGELOG.md"),
    "companion": ("companion/", "core/", *RUST),
    "workers": ("workers/",),
    "ios": ("ios/", "core/", *RUST),
    "android": ("android/", "core/", *RUST),
}
"""Each job and the paths it reads, by prefix."""

PLATFORM = ("lint", "test-linux", "test-macos")
"""The Python platform's jobs."""

UNREAD = (
    "web/",
    "workers/",
    "service/",
    "companion/",
    "ios/",
    "android/",
    "docs/",
    "CHANGELOG.md",
    ".devcontainer/",
    ".clusterfuzzlite/",
    "engine/",
)
"""The paths the platform's tests never read, by prefix, but for READ."""

READ = ("engine/behaviours/",)
"""The paths under UNREAD that the platform's tests read: the golden behaviours."""

EVERY = (".github/", "scripts/affected.py")
"""The paths whose change runs every job: CI itself."""

NEEDS = {"web": "wasm", "bindings": "wasm", "ios": "bindings"}
"""The jobs that use another's build, which then runs too."""


def platform_reads(path: str) -> bool:
    """Return whether the Python platform's tests may read a path."""
    return path.startswith(READ) or not path.startswith(UNREAD)


def needed(paths: list[str]) -> list[str]:
    """Return the jobs a change of these paths needs, in ci.yml's order.

    The repository's own checks (the repo job) run when the platform's tests, which
    include them, do not.
    """
    if any(path.startswith(EVERY) for path in paths):
        jobs = set(PLATFORM) | set(JOBS)
    else:
        jobs = {
            job for job, read in JOBS.items() if any(p.startswith(read) for p in paths)
        }
        if any(platform_reads(path) for path in paths):
            jobs |= set(PLATFORM)
        # The lint job's ruff reads every Python file in the repository.
        elif any(path.endswith(".py") for path in paths):
            jobs.add("lint")
    if "test-linux" not in jobs:
        jobs.add("repo")
    # A build may need another's: the iPhone app needs the bindings, and they wasm.
    while builds := {NEEDS[job] for job in jobs if job in NEEDS} - jobs:
        jobs |= builds
    order = ("repo", *PLATFORM, *JOBS)
    return [job for job in order if job in jobs]


def changed(base: str) -> list[str]:
    """Return the paths HEAD changes since it left BASE."""
    out = subprocess.run(
        ["git", "diff", "--name-only", f"{base}...HEAD"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    return out.splitlines()


def main(arguments: list[str]) -> int:
    """Print the jobs for the changes since a base, or answer for one job."""
    if len(arguments) not in (1, 2):
        print(__doc__, file=sys.stderr)
        return 2
    jobs = needed([EVERY[0]] if arguments[0] == "--every" else changed(arguments[0]))
    if len(arguments) == 2:
        return 0 if arguments[1] in jobs else 1
    print(json.dumps(jobs))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

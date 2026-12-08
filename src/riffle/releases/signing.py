"""Signing a release's files, and checking a signature, behind one seam.

No key signs a release. A signature is a Sigstore bundle beside the file it signs,
``<file>.sigstore.json``, made keylessly: the signer's identity is the certificate an
OpenID Connect issuer gave it, and the bundle carries the certificate and the
transparency log's record of when it signed. Checking one means checking that bundle
against the file and against the identity a release is expected to be signed by. A
release's provenance statement is attested rather than signed: its bundle holds the
in-toto statement itself, in a DSSE envelope signed by the same identity.

``Cosign`` does both with Sigstore's ``cosign`` command, which signs keylessly wherever
an identity token is at hand (in the protected release workflow, the workflow's own) and
checks offline against Sigstore's trusted root. ``Workflow`` is the build machine's
signer, which never signs anything itself: it has the release workflow sign an index,
and refuses when a release's signatures, which only the workflow's run on that release
makes, have not been taken back from it. ``StandIn`` is for tests and rehearsals on one
machine: its bundles are keyed by a secret the test holds, prove nothing to anyone else,
and say so in their media type.

``TRUST`` says who must have signed each channel's releases: the release workflow of
Riffle's public repository, run from ``main`` for ``latest``, ``private``, and the
indexes, and from a release tag for a deposit (record 0020).
``contracts/keys/README.md`` says the same for anyone checking a release without Riffle.
"""

import base64
import hashlib
import hmac
import json
import re
import subprocess
import tempfile
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from datetime import UTC, datetime
from pathlib import Path
from typing import Protocol

from riffle.common import hashing, times
from riffle.common.errors import RiffleError
from riffle.releases import index

BUNDLE = ".sigstore.json"
GITHUB = "https://token.actions.githubusercontent.com"
MAIN = "refs/heads/main"
RELEASE_TAG = r"refs/tags/v[0-9]+\.[0-9]+\.[0-9]+"
"""A release tag of the platform, as ``v0.4.0``: the refs a deposit is signed from.

A pre-release tag does not match."""
STAND_IN = "application/vnd.riffle.stand-in.bundle+json"
SAN_URI = rb"\x86(\x81[\x80-\xff]|[\x00-\x7f])"
"""The DER tag and length of a URI among a certificate's subject alternative names."""
RELEASE = "release.yml"
WAIT = 3600
"""Seconds an index's signing run may take, from its start to its end."""


class Unsigned(RiffleError):
    """A file's signature is missing, damaged, or not by the identity expected."""


class Unreturned(Unsigned):
    """The signature the release workflow's run made was not taken back from it.

    Only the workflow's run on a release makes that signature.
    """


@dataclass(frozen=True)
class Identity:
    """Who must sign: a workflow, the refs it may run from, and its vouching issuer.

    A certificate from GitHub's issuer names the workflow that signed and the ref it ran
    from, as ``<workflow>@<ref>``. ``refs`` is a regular expression the ref must match
    whole.
    """

    workflow: str
    refs: str = MAIN
    issuer: str = GITHUB

    @property
    def subject(self) -> str:
        """Return the pattern a certificate's subject must match whole.

        It is the workflow at an allowed ref.
        """
        return f"^{re.escape(self.workflow)}@(?:{self.refs})$"

    def options(self) -> tuple[str, ...]:
        """Return cosign's options that check a certificate is by this identity."""
        return (
            "--certificate-identity-regexp",
            self.subject,
            "--certificate-oidc-issuer",
            self.issuer,
        )


class Signer(Protocol):
    """What signs a file, and attests an in-toto statement."""

    def sign(self, path: Path) -> bytes:
        """Return the bundle that signs a file."""
        ...

    def attest(self, path: Path) -> bytes:
        """Return the bundle that attests the in-toto statement in a file."""
        ...


class Verifier(Protocol):
    """What checks a signature, and an attestation."""

    def verify(self, data: bytes, bundle: bytes, identity: Identity) -> str:
        """Check a bundle against a file's bytes and an identity.

        It returns when the bundle was signed.

        Raises:
            Unsigned: It does not hold.
        """
        ...

    def verify_attestation(
        self, statement: bytes, bundle: bytes, identity: Identity
    ) -> str:
        """Check that a bundle attests an in-toto statement as an identity.

        It returns when the bundle was signed.

        Raises:
            Unsigned: It does not hold.
        """
        ...


def bundle_name(name: str) -> str:
    """Return the name of the bundle that signs a file."""
    return name + BUNDLE


def checked(
    verifier: Verifier,
    data: bytes,
    bundle: bytes,
    identity: Identity,
    *,
    attested: bool,
) -> str:
    """Check a signature, or the attestation of an in-toto statement.

    It returns when the signature or attestation was made.

    Raises:
        Unsigned: It does not hold.
    """
    check = verifier.verify_attestation if attested else verifier.verify
    return check(data, bundle, identity)


def ref(bundle: bytes, workflow: str) -> str | None:
    """Return the git ref a bundle's certificate says a workflow ran from.

    There is none when the certificate holds no such name.

    GitHub's certificate names the workflow as ``<workflow>@<ref>`` among its subject
    alternative names. This reads that name only; whether the certificate holds is
    cosign's to check, so read it only from a bundle that verified.
    """
    try:
        material = json.loads(bundle)["verificationMaterial"]
        held = (
            material.get("certificate")
            or material["x509CertificateChain"]["certificates"][0]
        )
        der = base64.b64decode(held["rawBytes"])
    except (ValueError, KeyError, IndexError, TypeError, AttributeError):
        return None
    named = (workflow + "@").encode()
    found = re.search(SAN_URI + re.escape(named), der, re.DOTALL)
    if found is None:
        return None
    start = found.end(1)
    return der[start + len(named) : start + found.group(1)[-1]].decode()


def _run(command: str, words: tuple[str, ...], purpose: str, timeout: int = 300) -> str:
    """Run a command and return what it printed.

    Raises:
        Unsigned: It is not installed, refused, or did not end in time.
    """
    try:
        done = subprocess.run(
            [command, *words],
            capture_output=True,
            text=True,
            check=True,
            timeout=timeout,
        )
    except FileNotFoundError as e:
        raise Unsigned(f"{command} is not installed, so {purpose}") from e
    except subprocess.CalledProcessError as e:
        raise Unsigned(
            f"{command} refused: {e.stderr.strip() or e.stdout.strip()}"
        ) from e
    except subprocess.TimeoutExpired as e:
        raise Unsigned(f"{command} did not end within {timeout} seconds") from e
    return done.stdout


@dataclass(frozen=True)
class StandIn:
    """A signer and checker for tests that signs as an identity's workflow.

    It signs with a secret only the test holds.

    A stand-in runs from no git ref, so its bundles name the workflow and the issuer,
    and it checks those alone; only a real certificate names the ref, which ``Cosign``
    checks. Each bundle says whether it is a signature or an attestation, and is checked
    only as that.
    """

    identity: Identity
    secret: bytes = b"riffle stand-in signer"
    clock: Callable[[], datetime] = times.now

    def _mac(self, digest: str, identity: Identity, signed: str, kind: str) -> str:
        message = "\n".join(
            (digest, identity.workflow, identity.issuer, signed, kind)
        ).encode()
        return hmac.new(self.secret, message, hashlib.sha256).hexdigest()

    def _made(self, path: Path, kind: str) -> bytes:
        digest = hashing.sha256(path)
        signed = times.stamp(self.clock().replace(microsecond=0))
        held = {
            "mediaType": STAND_IN,
            "kind": kind,
            "workflow": self.identity.workflow,
            "issuer": self.identity.issuer,
            "signed": signed,
            "sha256": digest,
            "mac": self._mac(digest, self.identity, signed, kind),
        }
        return json.dumps(held, indent=1, sort_keys=True).encode() + b"\n"

    def _checked(
        self, data: bytes, bundle: bytes, identity: Identity, kind: str
    ) -> str:
        try:
            held = json.loads(bundle)
            digest, signed, mac = (
                str(held["sha256"]),
                str(held["signed"]),
                str(held["mac"]),
            )
        except (ValueError, KeyError, TypeError) as e:
            raise Unsigned("the bundle is not a stand-in bundle") from e
        if held.get("mediaType") != STAND_IN:
            raise Unsigned("the bundle is not a stand-in bundle")
        if held.get("kind") != kind:
            raise Unsigned(f"the bundle is not the {kind} asked for")
        if digest != hashing.sha256(data):
            raise Unsigned("the bundle signs other bytes")
        if (held.get("workflow"), held.get("issuer")) != (
            identity.workflow,
            identity.issuer,
        ):
            raise Unsigned(
                f"the bundle is by {held.get('workflow')}, not {identity.workflow}"
            )
        if not hmac.compare_digest(mac, self._mac(digest, identity, signed, kind)):
            raise Unsigned("the bundle's signature does not hold")
        return signed

    def sign(self, path: Path) -> bytes:
        """Return a stand-in bundle that signs a file as this identity, now."""
        return self._made(path, "signature")

    def attest(self, path: Path) -> bytes:
        """Return a stand-in bundle attesting a file's statement as this identity.

        The bundle is dated now.
        """
        return self._made(path, "attestation")

    def verify(self, data: bytes, bundle: bytes, identity: Identity) -> str:
        """Check a stand-in signature against a file's bytes and an identity.

        It returns when the signature was made.

        Raises:
            Unsigned: It is not a stand-in signature, signs other bytes, is by another
                workflow or issuer, or was not made with this secret.
        """
        return self._checked(data, bundle, identity, "signature")

    def verify_attestation(
        self, statement: bytes, bundle: bytes, identity: Identity
    ) -> str:
        """Check a stand-in attestation of a statement's bytes by an identity.

        It returns when the attestation was made.

        Raises:
            Unsigned: It is not a stand-in attestation, attests other bytes, is by
                another workflow or issuer, or was not made with this secret.
        """
        return self._checked(statement, bundle, identity, "attestation")


@dataclass(frozen=True)
class Cosign:
    """Sign, attest, and check with Sigstore's cosign, which must be installed.

    Signing is keyless: cosign takes the identity token of where it runs. Checking is
    offline, against Sigstore's trusted root, and names the identity a signature must be
    by.
    """

    command: str = "cosign"

    def _run(self, *words: str) -> None:
        _run(self.command, words, "no signature can be made or checked")

    def _made(self, path: Path, *words: str) -> bytes:
        with tempfile.TemporaryDirectory(prefix="riffle-sign-") as scratch:
            out = Path(scratch) / bundle_name(path.name)
            self._run(*words, "--yes", "--bundle", str(out))
            return out.read_bytes()

    def sign(self, path: Path) -> bytes:
        """Sign a file keylessly with cosign, as the identity of where it runs.

        It returns the bundle.

        Raises:
            Unsigned: cosign is not installed, or refused.
        """
        return self._made(path, "sign-blob", str(path))

    def attest(self, path: Path) -> bytes:
        """Attest the in-toto statement in a file keylessly with cosign.

        It returns the bundle.

        Raises:
            Unsigned: cosign is not installed, or refused.
        """
        return self._made(path, "attest-blob", "--statement", str(path))

    def verify(self, data: bytes, bundle: bytes, identity: Identity) -> str:
        """Check a bundle with cosign against a file's bytes and an identity.

        It returns when the bundle was logged.

        Raises:
            Unsigned: cosign is not installed, refused the bundle, or the bundle holds
                no log time.
        """
        with tempfile.TemporaryDirectory(prefix="riffle-verify-") as scratch:
            signed, held = Path(scratch) / "signed", Path(scratch) / "bundle"
            signed.write_bytes(data)
            held.write_bytes(bundle)
            self._run(
                "verify-blob", "--bundle", str(held), *identity.options(), str(signed)
            )
        return _logged(bundle)

    def verify_attestation(
        self, statement: bytes, bundle: bytes, identity: Identity
    ) -> str:
        """Check with cosign that a bundle attests a statement as an identity.

        It returns when the bundle was logged.

        cosign checks the envelope's signature and certificate; the statement's subjects
        name many files, so rather than one file's claims, this checks that the envelope
        holds this very statement.

        Raises:
            Unsigned: cosign is not installed or refused the bundle, the bundle attests
                another statement, or it holds no log time.
        """
        with tempfile.TemporaryDirectory(prefix="riffle-verify-") as scratch:
            held = Path(scratch) / "bundle"
            held.write_bytes(bundle)
            self._run(
                "verify-blob-attestation",
                "--bundle",
                str(held),
                "--check-claims=false",
                *identity.options(),
            )
        if _attested(bundle) != json.loads(statement):
            raise Unsigned("the bundle attests another statement")
        return _logged(bundle)


def _logged(bundle: bytes) -> str:
    """Return when the transparency log recorded a bundle's signature, as UTC."""
    try:
        entries = json.loads(bundle)["verificationMaterial"]["tlogEntries"]
        at = datetime.fromtimestamp(int(entries[0]["integratedTime"]), UTC)
    except (ValueError, KeyError, IndexError, TypeError) as e:
        raise Unsigned("the bundle holds no transparency-log time") from e
    return times.stamp(at)


def _attested(bundle: bytes) -> object:
    """Return the statement a bundle's DSSE envelope holds."""
    try:
        return json.loads(
            base64.b64decode(json.loads(bundle)["dsseEnvelope"]["payload"])
        )
    except (ValueError, KeyError, TypeError) as e:
        raise Unsigned("the bundle holds no attested statement") from e


class Staging(Protocol):
    """The bucket the build machine stages what the release workflow signs in."""

    def put(self, path: str, data: bytes) -> None:
        """Put an object, unless the same bytes are there already."""
        ...


@dataclass(frozen=True)
class Runs:
    """The release workflow's runs, through GitHub's ``gh``.

    ``gh`` must be installed and signed in.

    A run is found by its title, which the workflow sets to what it signs, as ``index
    <sha256>``: the run that ``gh workflow run`` starts is the one with that title that
    was not there before.
    """

    repository: str = "riffletcg/riffle"
    command: str = "gh"
    pause: Callable[[float], None] = time.sleep
    tries: int = 60
    """How many times the runs are listed, five seconds apart.

    A run that has not started by then is given up."""

    def _gh(self, *words: str, timeout: int = 300) -> str:
        return _run(
            self.command,
            (*words, "--repo", self.repository),
            "the release workflow cannot run",
            timeout,
        )

    def _titled(self, title: str) -> set[int]:
        words = (
            f"run list --workflow {RELEASE} --branch main --event workflow_dispatch "
            "--limit 100"
        )
        listed = self._gh(*words.split(), "--json", "databaseId,displayTitle")
        return {
            each["databaseId"]
            for each in json.loads(listed)
            if each["displayTitle"] == title
        }

    def _started(self, title: str, before: set[int]) -> int:
        for _v in range(self.tries):
            new = self._titled(title) - before
            if new:
                return max(new)
            self.pause(5)
        raise Unsigned(
            f"the release workflow's run {title!r} did not start; see its runs on "
            "GitHub"
        )

    def signed(self, digest: str) -> bytes:
        """Run the release workflow from main on the index staged under a digest.

        It returns the workflow's bundle.

        Raises:
            Unsigned: gh is not installed or refused, the run did not start or failed,
                or it returned no signature of the index.
        """
        title = f"index {digest}"
        before = self._titled(title)
        self._gh(
            "workflow",
            "run",
            RELEASE,
            "--ref",
            "main",
            "-f",
            "sign=index",
            "-f",
            f"name={digest}",
        )
        run = str(self._started(title, before))
        self._gh("run", "watch", run, "--exit-status", timeout=WAIT)
        with tempfile.TemporaryDirectory(prefix="riffle-signed-") as scratch:
            self._gh("run", "download", run, "--name", "signed", "--dir", scratch)
            found = Path(scratch) / bundle_name(index.NAME)
            if not found.is_file():
                raise Unsigned(f"run {run} returned no signature of the index")
            return found.read_bytes()


@dataclass(frozen=True)
class Workflow:
    """The build machine's signer, which signs nothing itself.

    The release workflow signs, and this signer fetches what it signed.

    An index is put in the staging bucket under its SHA-256, as
    ``indexes/<sha256>.json``, and signed by a run of the release workflow that this
    starts from ``main`` and waits for. A release is signed by the workflow's run on it,
    started by hand; this only refuses when its signatures have not been taken back into
    its folder.
    """

    staging: Staging
    runs: Runs = field(default_factory=Runs)

    def sign(self, path: Path) -> bytes:
        """Have the release workflow sign an index, and return the bundle it returned.

        Raises:
            Unreturned: The file is a release's, which only the workflow's run on the
                release signs.
            Unsigned: The run did not sign the index.
        """
        if path.name != index.NAME:
            raise _unreturned(path)
        digest = hashing.sha256(path)
        self.staging.put(f"indexes/{digest}.json", path.read_bytes())
        return self.runs.signed(digest)

    def attest(self, path: Path) -> bytes:
        """Refuse: only the release workflow's run on a release attests its provenance.

        Raises:
            Unreturned: Always.
        """
        raise _unreturned(path)


def _unreturned(path: Path) -> Unreturned:
    return Unreturned(
        f"{bundle_name(path.name)} is not in {path.parent}: only the release "
        "workflow's run on the release signs it; run the workflow on the release, and "
        f"download its artifact signed into {path.parent}"
    )


WORKFLOW = "https://github.com/riffletcg/riffle/.github/workflows/release.yml"
"""The release workflow of Riffle's public repository, sole signer of its releases."""
TRUST = {
    "latest": Identity(WORKFLOW),
    "private": Identity(WORKFLOW),
    "index": Identity(WORKFLOW),
    "deposit": Identity(WORKFLOW, RELEASE_TAG),
}
"""Who must have signed each channel's releases, and the indexes.
GitHub's certificate does not name the environment a job ran in, so the ref stands for
it. The workflow runs in the ``release-latest`` environment from ``main``, with no
reviewer, and in ``release-deposit`` from a release tag, which waits for the owner; each
environment admits only those refs, and only the owner may push a release tag. So a
deposit's signature, by the workflow at a release tag, shows that the owner approved
it."""

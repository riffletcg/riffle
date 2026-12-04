"""Signing a release's files, and checking a signature, behind one seam.

No key signs a release. A signature is a Sigstore bundle beside the file it signs,
``<file>.sigstore.json``, made keylessly: the signer's identity is the certificate an
OpenID Connect issuer gave it, and the bundle carries the certificate and the transparency
log's record of when it signed. Checking one means checking that bundle against the file
and against the identity a release is expected to be signed by.

``Cosign`` does both with Sigstore's ``cosign`` command, which signs keylessly wherever an
identity token is at hand (in the protected release workflow, the workflow's own) and
checks offline against Sigstore's trusted root. ``StandIn`` is for tests and rehearsals on
one machine: its bundles are keyed by a secret the test holds, prove nothing to anyone
else, and say so in their media type.
"""

import hashlib
import hmac
import json
import subprocess
import tempfile
from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Protocol

from riffle.common import hashing, times
from riffle.common.errors import RiffleError

BUNDLE = ".sigstore.json"
GITHUB = "https://token.actions.githubusercontent.com"
STAND_IN = "application/vnd.riffle.stand-in.bundle+json"


class Unsigned(RiffleError):
    """A file's signature is missing, damaged, or not by the identity expected."""


@dataclass(frozen=True)
class Identity:
    """Who a signature must be by: the certificate's subject and the issuer that vouched for it."""

    subject: str
    issuer: str = GITHUB


class Signer(Protocol):
    """What signs a file."""

    def sign(self, path: Path) -> bytes:
        """Return the bundle that signs a file."""
        ...


class Verifier(Protocol):
    """What checks a signature."""

    def verify(self, data: bytes, bundle: bytes, identity: Identity) -> str:
        """Check a bundle against a file's bytes and an identity, and return when it was signed.

        Raises:
            Unsigned: It does not hold.
        """
        ...


def bundle_name(name: str) -> str:
    """Return the name of the bundle that signs a file."""
    return name + BUNDLE


@dataclass(frozen=True)
class StandIn:
    """A signer and checker for tests: it signs as an identity with a secret only the test holds."""

    identity: Identity
    secret: bytes = b"riffle stand-in signer"
    clock: Callable[[], datetime] = times.now

    def _mac(self, digest: str, identity: Identity, signed: str) -> str:
        message = "\n".join((digest, identity.subject, identity.issuer, signed)).encode()
        return hmac.new(self.secret, message, hashlib.sha256).hexdigest()

    def sign(self, path: Path) -> bytes:
        digest = hashing.sha256(path)
        signed = self.clock().astimezone(UTC).isoformat(timespec="seconds").replace("+00:00", "Z")
        held = {
            "mediaType": STAND_IN,
            "subject": self.identity.subject,
            "issuer": self.identity.issuer,
            "signed": signed,
            "sha256": digest,
            "mac": self._mac(digest, self.identity, signed),
        }
        return json.dumps(held, indent=1, sort_keys=True).encode() + b"\n"

    def verify(self, data: bytes, bundle: bytes, identity: Identity) -> str:
        try:
            held = json.loads(bundle)
            digest, signed, mac = held["sha256"], held["signed"], held["mac"]
        except (ValueError, KeyError, TypeError) as e:
            raise Unsigned("the bundle is not a stand-in bundle") from e
        if held.get("mediaType") != STAND_IN:
            raise Unsigned("the bundle is not a stand-in bundle")
        if digest != hashing.sha256(data):
            raise Unsigned("the bundle signs other bytes")
        if (held.get("subject"), held.get("issuer")) != (identity.subject, identity.issuer):
            raise Unsigned(f"the bundle is by {held.get('subject')}, not {identity.subject}")
        if not hmac.compare_digest(mac, self._mac(digest, identity, signed)):
            raise Unsigned("the bundle's signature does not hold")
        return signed


@dataclass(frozen=True)
class Cosign:
    """Sign and check with Sigstore's cosign, which must be installed.

    Signing is keyless: cosign takes the identity token of where it runs. Checking is offline,
    against Sigstore's trusted root, and names the identity a signature must be by.
    """

    command: str = "cosign"

    def _run(self, *words: str) -> None:
        try:
            subprocess.run([self.command, *words], capture_output=True, text=True, check=True, timeout=300)
        except FileNotFoundError as e:
            raise Unsigned(f"{self.command} is not installed, so no signature can be made or checked") from e
        except subprocess.CalledProcessError as e:
            raise Unsigned(f"{self.command} refused: {e.stderr.strip() or e.stdout.strip()}") from e

    def sign(self, path: Path) -> bytes:
        with tempfile.TemporaryDirectory(prefix="riffle-sign-") as scratch:
            out = Path(scratch) / bundle_name(path.name)
            self._run("sign-blob", "--yes", "--bundle", str(out), str(path))
            return out.read_bytes()

    def verify(self, data: bytes, bundle: bytes, identity: Identity) -> str:
        with tempfile.TemporaryDirectory(prefix="riffle-verify-") as scratch:
            signed, held = Path(scratch) / "signed", Path(scratch) / "bundle"
            signed.write_bytes(data)
            held.write_bytes(bundle)
            self._run(
                "verify-blob",
                "--bundle",
                str(held),
                "--certificate-identity",
                identity.subject,
                "--certificate-oidc-issuer",
                identity.issuer,
                str(signed),
            )
        return _logged(bundle)


def _logged(bundle: bytes) -> str:
    """Return when the transparency log recorded a bundle's signature, as UTC."""
    try:
        entries = json.loads(bundle)["verificationMaterial"]["tlogEntries"]
        at = datetime.fromtimestamp(int(entries[0]["integratedTime"]), UTC)
    except (ValueError, KeyError, IndexError, TypeError) as e:
        raise Unsigned("the bundle holds no transparency-log time") from e
    return at.isoformat(timespec="seconds").replace("+00:00", "Z")


WORKFLOW = "https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main"
"""The identity that signs Riffle's releases: the release workflow of its public repository."""
TRUST = {name: Identity(WORKFLOW) for name in ("latest", "deposit", "private", "index")}
"""Who must have signed each channel's releases, and the index."""

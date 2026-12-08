"""Signing through cosign and the release workflow.

It is checked against stand-ins for cosign and gh.
"""

import json
import sys
from pathlib import Path

import pytest

from riffle.common import hashing
from riffle.releases import channels, signing
from tests.unit.releases.support import certified, workflow

COSIGN = """#!{python}
import base64, json, re, sys
words = sys.argv[1:]
if words[0] in ("sign-blob", "attest-blob"):
    entry = {{"integratedTime": "1796169600"}}
    bundle = {{"verificationMaterial": {{"tlogEntries": [entry]}}}}
    if words[0] == "attest-blob":
        statement = open(words[words.index("--statement") + 1], "rb").read()
        bundle["dsseEnvelope"] = {{"payload": base64.b64encode(statement).decode()}}
    open(words[words.index("--bundle") + 1], "w").write(json.dumps(bundle))
elif not re.fullmatch(
    words[words.index("--certificate-identity-regexp") + 1], {subject!r}
):
    sys.stderr.write("none of the expected identities matched\\n")
    sys.exit(1)
elif words[words.index("--certificate-oidc-issuer") + 1] != {issuer!r}:
    sys.stderr.write("the issuer does not match\\n")
    sys.exit(1)
"""
MAIN = signing.WORKFLOW + "@refs/heads/main"
TAG = signing.WORKFLOW + "@refs/tags/v0.4.0"
FORK = "https://github.com/someone/riffle/.github/workflows/release.yml"
SIGNED = {"verificationMaterial": {"tlogEntries": [{"integratedTime": "1796169600"}]}}


def cosign(
    tmp_path: Path, subject: str = MAIN, issuer: str = signing.GITHUB
) -> signing.Cosign:
    """Return a cosign whose certificates name a subject and an issuer.

    It checks them as cosign does.
    """
    command = tmp_path / "cosign"
    command.write_text(
        COSIGN.format(python=sys.executable, subject=subject, issuer=issuer)
    )
    command.chmod(0o755)
    return signing.Cosign(str(command))


def test_a_file_is_signed_and_checked_and_the_log_time_is_given_in_utc(tmp_path):
    target = tmp_path / "manifest.json"
    target.write_text("{}")
    signer = cosign(tmp_path)

    bundle = signer.sign(target)

    assert (
        signer.verify(target.read_bytes(), bundle, signing.TRUST["latest"])
        == "2026-12-02T00:00:00Z"
    )


@pytest.mark.parametrize(
    ("channel", "subject", "holds"),
    [
        ("latest", MAIN, True),
        ("private", MAIN, True),
        ("index", MAIN, True),
        ("deposit", TAG, True),
        ("latest", TAG, False),
        ("deposit", MAIN, False),
        ("deposit", signing.WORKFLOW + "@refs/tags/v0.4.0-rc.1", False),
        ("deposit", signing.WORKFLOW + "@refs/tags/core/v0.4.0", False),
        ("deposit", signing.WORKFLOW + "@refs/heads/v0.4.0", False),
        ("deposit", FORK + "@refs/tags/v0.4.0", False),
        ("latest", signing.WORKFLOW + "@refs/heads/main-copy", False),
    ],
)
def test_each_channel_admits_the_release_workflow_only_from_its_own_refs(
    tmp_path, channel, subject, holds
):
    checker = cosign(tmp_path, subject)

    if holds:
        checker.verify(b"{}", json.dumps(SIGNED).encode(), signing.TRUST[channel])
    else:
        with pytest.raises(
            signing.Unsigned, match="refused: none of the expected identities matched"
        ):
            checker.verify(b"{}", json.dumps(SIGNED).encode(), signing.TRUST[channel])


def test_a_certificate_from_another_issuer_is_refused(tmp_path):
    checker = cosign(tmp_path, issuer="https://accounts.example.org")

    with pytest.raises(signing.Unsigned, match="refused: the issuer does not match"):
        checker.verify(b"{}", json.dumps(SIGNED).encode(), signing.TRUST["latest"])


@pytest.mark.parametrize(
    "bundle", [b"not json", b"{}", json.dumps({"verificationMaterial": {}}).encode()]
)
def test_a_bundle_without_a_log_time_is_refused(tmp_path, bundle):
    with pytest.raises(signing.Unsigned, match="no transparency-log time"):
        cosign(tmp_path).verify(b"{}", bundle, signing.TRUST["latest"])


def test_without_cosign_nothing_is_signed_or_checked(tmp_path):
    missing = signing.Cosign(str(tmp_path / "no-cosign"))

    with pytest.raises(signing.Unsigned, match="is not installed"):
        missing.sign(Path(__file__))
    with pytest.raises(signing.Unsigned, match="is not installed"):
        missing.verify(b"{}", b"{}", signing.TRUST["latest"])
    with pytest.raises(signing.Unsigned, match="is not installed"):
        missing.verify_attestation(b"{}", b"{}", signing.TRUST["latest"])


def test_a_statement_is_attested_and_checked_as_that_very_statement(tmp_path):
    statement = tmp_path / "provenance.intoto.json"
    statement.write_text(
        json.dumps({"_type": "https://in-toto.io/Statement/v1", "subject": []})
    )
    attester = cosign(tmp_path)

    bundle = attester.attest(statement)

    assert attester.verify_attestation(
        statement.read_bytes(), bundle, signing.TRUST["latest"]
    )
    with pytest.raises(signing.Unsigned, match="attests another statement"):
        attester.verify_attestation(
            b'{"subject": ["another"]}', bundle, signing.TRUST["latest"]
        )
    with pytest.raises(signing.Unsigned, match="holds no attested statement"):
        attester.verify_attestation(
            b"{}", json.dumps(SIGNED).encode(), signing.TRUST["latest"]
        )
    with pytest.raises(
        signing.Unsigned, match="none of the expected identities matched"
    ):
        attester.verify_attestation(
            statement.read_bytes(), bundle, signing.TRUST["deposit"]
        )


@pytest.mark.parametrize(
    ("bundle", "said"),
    [
        (b"[]", "not a stand-in bundle"),
        (
            json.dumps(
                {"sha256": "", "signed": "", "mac": "", "mediaType": "other"}
            ).encode(),
            "not a stand-in",
        ),
    ],
)
def test_the_stand_in_refuses_a_bundle_it_did_not_make(bundle, said):
    identity = signing.TRUST["latest"]

    with pytest.raises(signing.Unsigned, match=said):
        signing.StandIn(identity).verify(b"{}", bundle, identity)


def test_the_stand_in_refuses_other_bytes_another_workflow_and_another_secret(tmp_path):
    target = tmp_path / "manifest.json"
    target.write_text("{}")
    identity = signing.TRUST["latest"]
    signer = signing.StandIn(identity)
    bundle = signer.sign(target)
    stranger = signing.Identity(
        "https://github.com/someone/else/.github/workflows/release.yml"
    )

    with pytest.raises(signing.Unsigned, match="signs other bytes"):
        signer.verify(b"[]", bundle, identity)
    with pytest.raises(signing.Unsigned, match="is by"):
        signer.verify(b"{}", bundle, stranger)
    with pytest.raises(signing.Unsigned, match="does not hold"):
        signing.StandIn(identity, secret=b"another").verify(b"{}", bundle, identity)


def test_the_stand_in_runs_from_no_ref_so_it_signs_for_every_channel_of_its_workflow(
    tmp_path,
):
    target = tmp_path / "manifest.json"
    target.write_text("{}")
    signer = signing.StandIn(signing.TRUST["latest"])

    bundle = signer.sign(target)

    assert {
        signer.verify(b"{}", bundle, identity) for identity in signing.TRUST.values()
    }


def test_the_stand_in_checks_a_signature_and_an_attestation_each_only_as_what_it_is(
    tmp_path,
):
    target = tmp_path / "provenance.intoto.json"
    target.write_text("{}")
    identity = signing.TRUST["latest"]
    signer = signing.StandIn(identity)

    assert signer.verify_attestation(b"{}", signer.attest(target), identity)
    with pytest.raises(signing.Unsigned, match="not the attestation asked for"):
        signer.verify_attestation(b"{}", signer.sign(target), identity)
    with pytest.raises(signing.Unsigned, match="not the signature asked for"):
        signer.verify(b"{}", signer.attest(target), identity)


@pytest.mark.parametrize("ref", ["refs/tags/v0.4.0", "refs/heads/" + "a" * 60])
def test_a_certificate_s_workflow_ref_is_read_from_its_subject_alternative_name(
    ref,
):
    other = (signing.WORKFLOW + "@refs/heads/elsewhere").encode()
    extension = b"\x0c" + bytes([len(other)]) + other

    assert (
        signing.ref(certified(f"{signing.WORKFLOW}@{ref}", extension), signing.WORKFLOW)
        == ref
    )


def test_a_bundle_with_no_certificate_or_none_naming_the_workflow_has_no_ref(tmp_path):
    target = tmp_path / "manifest.json"
    target.write_text("{}")

    assert (
        signing.ref(
            signing.StandIn(signing.TRUST["latest"]).sign(target), signing.WORKFLOW
        )
        is None
    )
    assert signing.ref(certified(FORK + "@refs/tags/v0.4.0"), signing.WORKFLOW) is None
    assert signing.ref(b"not json", signing.WORKFLOW) is None


def indexed(tmp_path: Path) -> Path:
    written = tmp_path / "out" / "index.json"
    written.parent.mkdir()
    written.write_text('{"serial": 2}')
    return written


def test_the_workflow_signs_from_main_an_index_staged_by_digest_and_awaits_the_run(
    tmp_path,
):
    written = indexed(tmp_path)
    digest = hashing.sha256(written)
    earlier = {"id": 7, "title": f"index {digest}", "name": digest, "hidden": 0}
    signer, held, paused = workflow(tmp_path, [earlier], delay=1)

    bundle = signer.sign(written)

    calls = json.loads(held.read_text())["calls"]
    assert (
        tmp_path / "staging" / "indexes" / f"{digest}.json"
    ).read_bytes() == written.read_bytes()
    assert signing.StandIn(signing.TRUST["index"]).verify(
        written.read_bytes(), bundle, signing.TRUST["index"]
    )
    assert (
        f"workflow run release.yml --ref main -f sign=index -f name={digest} --repo "
        "riffletcg/riffle" in calls
    )
    assert calls[-2] == "run watch 101 --exit-status --repo riffletcg/riffle"
    assert calls[-1].startswith("run download 101 --name signed --dir ")
    assert paused == [5]


@pytest.mark.parametrize(
    ("state", "said"),
    [
        ({"lost": True}, "did not start"),
        ({"fail": True}, "refused: the run failed"),
    ],
)
def test_a_signing_run_that_never_starts_or_fails_signs_nothing(tmp_path, state, said):
    signer, _held, paused = workflow(tmp_path, **state)

    with pytest.raises(signing.Unsigned, match=said):
        signer.sign(indexed(tmp_path))
    assert len(paused) == (3 if state.get("lost") else 0)


def test_the_build_machine_never_signs_a_release_and_says_where_signatures_come_from(
    tmp_path,
):
    signer, held, _paused = workflow(tmp_path)
    target = tmp_path / "manifest.json"
    target.write_text("{}")

    with pytest.raises(signing.Unreturned, match="download its artifact signed into"):
        signer.sign(target)
    with pytest.raises(
        signing.Unreturned, match=r"provenance\.intoto\.json\.sigstore\.json is not in"
    ):
        signer.attest(tmp_path / "provenance.intoto.json")
    assert (
        json.loads(held.read_text())["calls"] == []
        and not (tmp_path / "staging").exists()
    )


def test_without_gh_no_index_is_signed(tmp_path):
    signer = signing.Workflow(
        channels.Folder(tmp_path / "staging"),
        signing.Runs(command=str(tmp_path / "no-gh")),
    )

    with pytest.raises(
        signing.Unsigned,
        match="no-gh is not installed, so the release workflow cannot run",
    ):
        signer.sign(indexed(tmp_path))

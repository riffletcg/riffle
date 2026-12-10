# Who signs what Riffle publishes

There is no key here, because no key signs anything Riffle publishes. Every signature is made keylessly with [Sigstore](https://www.sigstore.dev/): GitHub's token issuer vouches for the workflow that ran, Sigstore's certificate authority writes that workflow and the git ref it ran from into a short-lived certificate, and the signature is recorded in Sigstore's public transparency log with the time it was made. What a reader trusts is therefore an identity, not a key, and this file is the copy of those identities to trust. Each dataset release's `README.md` prints the identity that release was signed by; if the two ever differ, this file is right.

Every identity below is issued by `https://token.actions.githubusercontent.com`.

## Dataset releases

`manifest.json`, `SHA256SUMS`, and the bucket's `index.json` are each signed by the release workflow of `riffletcg/riffle`, `https://github.com/riffletcg/riffle/.github/workflows/release.yml`, with a Sigstore bundle beside each file (`<file>.sigstore.json`). The ref the workflow ran from says which protected environment it ran in, since GitHub's certificate does not name the environment:

| What | Signed from | Environment | Certificate identity |
|---|---|---|---|
| a release on `latest` or the private channel | `main` | `release-latest`, no reviewer | `https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main` |
| a deposit | the release tag its build ran from, such as `v0.4.0` | `release-deposit`, which waits for the owner's approval | `https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/tags/v<major>.<minor>.<patch>` |
| each bucket's `index.json` | `main` | `release-latest` | `https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main` |

Each environment admits only its own refs, and only the owner may push a release tag, so a deposit's signature shows that the owner approved it. A signature by the workflow from any other ref, a pre-release tag such as `v0.4.0-rc.1` among them, is not a Riffle release's.

Check a file on `latest`, or an index:

```sh
cosign verify-blob --bundle SHA256SUMS.sigstore.json --certificate-identity https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS
```

Check a file of a deposit, from whichever release tag signed it:

```sh
cosign verify-blob --bundle SHA256SUMS.sigstore.json --certificate-identity-regexp '^https://github\.com/riffletcg/riffle/\.github/workflows/release\.yml@(?:refs/tags/v[0-9]+\.[0-9]+\.[0-9]+)$' --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS
```

`riffle release read` checks the same identities, from `TRUST` in `src/riffle/releases/signing.py`, and the service checks the release workflow's from `SIGNER` in `service/crates/releases/src/signing.rs`. A change here changes both.

A release's `provenance.intoto.json` is an in-toto statement with the SLSA provenance predicate. The same workflow attests it, as the same identity, with `cosign attest-blob`; the attestation, `provenance.intoto.json.sigstore.json`, is a Sigstore bundle that holds the statement itself. Check it with the same identity options, and check that it holds this statement:

```sh
cosign verify-blob-attestation --bundle provenance.intoto.json.sigstore.json --check-claims=false --certificate-identity https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main --certificate-oidc-issuer https://token.actions.githubusercontent.com && diff <(jq -r .dsseEnvelope.payload provenance.intoto.json.sigstore.json | base64 -d | jq -S .) <(jq -S . provenance.intoto.json)
```

## Software releases and images

Each product's release on GitHub (`v*` for the platform, and `core/v*`, `engine/v*`, `service/v*`, `web/v*`, `companion/v*`, and `workers/v*`) carries files attested with [GitHub's artifact attestations](https://docs.github.com/en/actions/security-for-github-actions/using-artifact-attestations) by `https://github.com/riffletcg/riffle/.github/workflows/tag-release.yml`, run from that release's tag. The platform's image, `ghcr.io/riffletcg/riffle`, and the service's, `ghcr.io/riffletcg/riffle-service`, are attested by `https://github.com/riffletcg/riffle/.github/workflows/image.yml`, which the tag workflow runs.

```sh
gh attestation verify riffle-0.4.0-py3-none-any.whl --repo riffletcg/riffle --signer-workflow riffletcg/riffle/.github/workflows/tag-release.yml --source-ref refs/tags/v0.4.0
gh attestation verify oci://ghcr.io/riffletcg/riffle:0.4.0 --repo riffletcg/riffle --signer-workflow riffletcg/riffle/.github/workflows/image.yml --source-ref refs/tags/v0.4.0
```

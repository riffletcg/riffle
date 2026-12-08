//! Checking a release's signatures, behind one seam.
//!
//! No key signs a release. Each signed file has a Sigstore bundle beside it,
//! `<file>.sigstore.json`, made keylessly by the release workflow of Riffle's public
//! repository: the bundle carries the certificate Sigstore gave the workflow and the
//! transparency log's record of the signing. Checking a bundle means checking it against the
//! file and against the identity that must have signed it, [`SIGNER`].
//!
//! [`Cosign`] checks with Sigstore's `cosign`, as the platform's `riffle release read` does.
//! [`StandIn`] is for tests and rehearsals on one machine: its bundles are made with a secret
//! the test holds, in the platform's stand-in format, and prove nothing to anyone else.

use std::path::PathBuf;

use async_trait::async_trait;
use hmac::{Hmac, KeyInit, Mac};
use riffle_service_kernel::secret;
use serde::Deserialize;
use serde_json::json;
use sha2::Sha256;

/// The suffix of the bundle that signs a file.
pub const BUNDLE: &str = ".sigstore.json";

/// Who must have signed a release: a workflow, the ref it ran from, and the issuer that
/// vouched for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Identity {
    /// The workflow, as GitHub's certificate names it.
    pub workflow: &'static str,
    /// The git ref it ran from.
    pub git_ref: &'static str,
    /// The issuer of the identity token Sigstore certified.
    pub issuer: &'static str,
}

impl Identity {
    /// The identity a certificate names: the workflow at its ref.
    pub fn subject(&self) -> String {
        format!("{}@{}", self.workflow, self.git_ref)
    }
}

/// Who signs each bucket's `index.json` and every release on the `latest` and private
/// channels: the release workflow of Riffle's public repository, run from `main`. The
/// platform keeps the same identities in `TRUST` (`src/riffle/releases/signing.py`), and
/// `contracts/keys/README.md` says them for anyone checking a release without Riffle.
pub const SIGNER: Identity = Identity {
    workflow: "https://github.com/riffletcg/riffle/.github/workflows/release.yml",
    git_ref: "refs/heads/main",
    issuer: "https://token.actions.githubusercontent.com",
};

/// What checks a file's signature.
#[async_trait]
pub trait Verifier: Send + Sync {
    /// Nothing when the bundle signs these bytes as the identity given; otherwise why not.
    async fn verify(&self, data: &[u8], bundle: &[u8], identity: &Identity) -> Result<(), String>;
}

/// Sigstore's `cosign`, which must be installed. It checks a bundle's certificate against
/// Sigstore's trusted root and the transparency log's record in the bundle.
pub struct Cosign {
    /// The program, found on the path unless a path is given.
    pub command: PathBuf,
}

impl Default for Cosign {
    fn default() -> Self {
        Self {
            command: PathBuf::from("cosign"),
        }
    }
}

#[async_trait]
impl Verifier for Cosign {
    async fn verify(&self, data: &[u8], bundle: &[u8], identity: &Identity) -> Result<(), String> {
        let scratch = tempfile::Builder::new()
            .prefix("riffle-verify-")
            .tempdir()
            .map_err(|error| format!("no scratch folder: {error}"))?;
        let (signed, held) = (scratch.path().join("signed"), scratch.path().join("bundle"));
        std::fs::write(&signed, data)
            .and_then(|()| std::fs::write(&held, bundle))
            .map_err(|error| format!("the files cannot be written to check: {error}"))?;
        let done = tokio::process::Command::new(&self.command)
            .arg("verify-blob")
            .arg("--bundle")
            .arg(&held)
            .args(["--certificate-identity", &identity.subject()])
            .args(["--certificate-oidc-issuer", identity.issuer])
            .arg(&signed)
            .output()
            .await
            .map_err(|error| format!("{} cannot be run: {error}", self.command.display()))?;
        if done.status.success() {
            Ok(())
        } else {
            let said = String::from_utf8_lossy(&done.stderr);
            Err(format!("cosign refused: {}", said.trim()))
        }
    }
}

/// The media type of a stand-in bundle, the platform's own.
const STAND_IN: &str = "application/vnd.riffle.stand-in.bundle+json";

/// A signer and checker for tests and rehearsals, keyed by a secret only they hold. Its
/// bundles are the platform's stand-in bundles, so a release a rehearsal signed with the
/// same secret loads here.
pub struct StandIn {
    secret: Vec<u8>,
}

impl Default for StandIn {
    /// The platform's default stand-in secret.
    fn default() -> Self {
        Self::new(b"riffle stand-in signer")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Held {
    media_type: String,
    kind: String,
    workflow: String,
    issuer: String,
    signed: String,
    sha256: String,
    mac: String,
}

impl StandIn {
    /// A stand-in keyed by a secret.
    pub fn new(secret: &[u8]) -> Self {
        Self {
            secret: secret.to_vec(),
        }
    }

    fn mac(&self, digest: &str, identity: &Identity, signed: &str) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.secret).expect("a key of any length");
        let message = [
            digest,
            identity.workflow,
            identity.issuer,
            signed,
            "signature",
        ]
        .join("\n");
        mac.update(message.as_bytes());
        mac
    }

    /// A bundle that signs the bytes as the identity, at the time given.
    pub fn sign(&self, data: &[u8], identity: &Identity, signed: &str) -> Vec<u8> {
        let digest = secret::digest_of(data);
        let mac = self.mac(&digest, identity, signed).finalize().into_bytes();
        let held = json!({
            "mediaType": STAND_IN,
            "kind": "signature",
            "workflow": identity.workflow,
            "issuer": identity.issuer,
            "signed": signed,
            "sha256": digest,
            "mac": secret::hex(&mac),
        });
        serde_json::to_vec_pretty(&held).expect("a bundle is JSON")
    }
}

#[async_trait]
impl Verifier for StandIn {
    async fn verify(&self, data: &[u8], bundle: &[u8], identity: &Identity) -> Result<(), String> {
        let held: Held = serde_json::from_slice(bundle)
            .ok()
            .filter(|held: &Held| held.media_type == STAND_IN && held.kind == "signature")
            .ok_or("the bundle is not a stand-in signature")?;
        if held.sha256 != secret::digest_of(data) {
            return Err("the bundle signs other bytes".to_owned());
        }
        if (held.workflow.as_str(), held.issuer.as_str()) != (identity.workflow, identity.issuer) {
            return Err(format!(
                "the bundle is by {}, not {}",
                held.workflow, identity.workflow
            ));
        }
        let given = unhex(&held.mac).ok_or("the bundle's signature does not hold")?;
        self.mac(&held.sha256, identity, &held.signed)
            .verify_slice(&given)
            .map_err(|_| "the bundle's signature does not hold".to_owned())
    }
}

/// Bytes from lowercase hexadecimal, or nothing when it is not.
fn unhex(text: &str) -> Option<Vec<u8>> {
    text.len()
        .is_multiple_of(2)
        .then(|| {
            (0..text.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
                .collect()
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_stand_in_signature_holds_for_its_bytes_and_signer_alone() {
        let signer = StandIn::default();
        let bundle = signer.sign(b"index", &SIGNER, "2026-12-08T06:00:00Z");
        assert_eq!(signer.verify(b"index", &bundle, &SIGNER).await, Ok(()));
        assert!(signer.verify(b"other", &bundle, &SIGNER).await.is_err());
        let elsewhere = Identity {
            workflow: "https://github.com/someone/else/.github/workflows/release.yml",
            ..SIGNER
        };
        assert!(signer.verify(b"index", &bundle, &elsewhere).await.is_err());
        let forger = StandIn::new(b"another secret");
        assert!(forger.verify(b"index", &bundle, &SIGNER).await.is_err());
        assert!(signer.verify(b"index", b"{}", &SIGNER).await.is_err());
    }

    #[test]
    fn a_cosign_check_names_the_workflow_at_main() {
        assert_eq!(
            SIGNER.subject(),
            "https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main"
        );
    }
}

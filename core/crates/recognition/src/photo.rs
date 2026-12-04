//! What a photograph of a card gives a scan: a fingerprint made by the method an index
//! names, and what the text read from it shows.
//!
//! A fingerprint is made by the method its index was built with, or not at all, since a
//! fingerprint by another method compares with nothing in the index. The one method here,
//! `exact-bytes-1`, is the SHA-256 of the picture's file: it recognises a picture an index
//! was made from, byte for byte, and no photograph of a card. It is what indexes are built
//! with until a method is proven on labelled photographs. A method that needs a platform's
//! own library, such as Apple's Vision, is made by that platform's app and not here, and a
//! photograph by such a method is refused with `recognition.method_unknown`.
//!
//! Neither finding the card in a photograph nor reading its text is done here: the host
//! gives the picture of the card and the lines its text reader found.

use riffle_core_api::{Code, PhotoReading, Problem, Signals, Stamp, bytes_to_text};
use sha2::{Digest, Sha256};

use crate::{read_printed, shelf};

/// The method that fingerprints a picture by the SHA-256 of its file.
pub const EXACT_BYTES: &str = "exact-bytes-1";

/// Fingerprint a picture by a named method, with no text read.
pub fn fingerprint_picture(method: &str, picture: &[u8]) -> PhotoReading {
    reading(method, picture, unread())
}

/// Read a photograph of a card for a scan against the index kept under a name: its
/// fingerprint by the index's method, and what the lines of its text show in the index's
/// game.
pub fn read_photo(name: &str, photo: &[u8], lines: &[String]) -> PhotoReading {
    let method = shelf::with_index(name, |index| {
        let metadata = index.metadata();
        (metadata.model_version.clone(), metadata.game.clone())
    });
    match method {
        Ok((method, game)) => reading(&method, photo, read_printed(&game, lines)),
        Err(problem) => PhotoReading {
            stamp: Stamp::new(None),
            fingerprint: None,
            signals: unread(),
            reader: None,
            problems: vec![problem],
        },
    }
}

fn unread() -> Signals {
    Signals {
        code: None,
        number: None,
        language: None,
    }
}

fn reading(method: &str, picture: &[u8], signals: Signals) -> PhotoReading {
    let fingerprint = match method {
        EXACT_BYTES => Ok(Sha256::digest(picture).to_vec()),
        _ => Err(Problem::new(
            Code::RecognitionMethodUnknown,
            "",
            &[("method", method.into())],
        )),
    };
    PhotoReading {
        stamp: Stamp::new(None),
        fingerprint: fingerprint.as_deref().ok().map(bytes_to_text),
        signals,
        reader: Some(method.to_owned()),
        problems: fingerprint.err().into_iter().collect(),
    }
}

//! What a photograph of a card gives a scan: a fingerprint made by the method an index
//! names, and what the text read from it shows.
//!
//! A fingerprint is made by the method its index was built with, or not at all, since a
//! fingerprint by another method compares with nothing in the index. Two methods are made
//! here, each from its own kind of picture:
//!
//! - `exact-bytes-1`, from a picture's file: the SHA-256 of the file. It recognises a picture
//!   an index was made from, byte for byte, and no photograph of a card.
//! - `card-dct256-1`, from a picture's pixels and the four corners of the card in it: a
//!   perceptual hash of the card seen straight on, described in `perceptual.rs`. It recognises
//!   a photograph, and every platform makes it the same way.
//!
//! A method that needs a platform's own library, such as Apple's Vision, is made by that
//! platform's app and not here, and a picture by such a method is refused with
//! `recognition.method_unknown`.
//!
//! Neither finding the card in a photograph nor reading its text is done here: the host
//! gives the picture, with the card's corners when the method reads them, and the lines its
//! text reader found.

use riffle_core_api::{CardPicture, Code, PhotoReading, Problem, Signals, Stamp, bytes_to_text};
use sha2::{Digest, Sha256};

use crate::perceptual::{self, CARD_DCT};
use crate::{read_printed, shelf};

/// The method that fingerprints a picture by the SHA-256 of its file.
pub const EXACT_BYTES: &str = "exact-bytes-1";

/// A picture as a host gives it: its file, or its pixels with the card's corners.
#[derive(Clone, Copy)]
enum Picture<'a> {
    File(&'a [u8]),
    Card(&'a CardPicture),
}

/// Fingerprint a picture's file by a named method, with no text read.
pub fn fingerprint_picture(method: &str, picture: &[u8]) -> PhotoReading {
    reading(method, Picture::File(picture), unread())
}

/// Fingerprint the card in a picture by a named method, with no text read.
pub fn fingerprint_card(method: &str, card: &CardPicture) -> PhotoReading {
    reading(method, Picture::Card(card), unread())
}

/// Read a photograph's file for a scan against the index kept under a name: its fingerprint
/// by the index's method, and what the lines of its text show in the index's game.
pub fn read_photo(name: &str, photo: &[u8], lines: &[String]) -> PhotoReading {
    read(name, Picture::File(photo), lines)
}

/// Read the card in a photograph for a scan against the index kept under a name, as
/// [`read_photo`] reads a file.
pub fn read_card(name: &str, card: &CardPicture, lines: &[String]) -> PhotoReading {
    read(name, Picture::Card(card), lines)
}

fn read(name: &str, picture: Picture, lines: &[String]) -> PhotoReading {
    let method = shelf::with_index(name, |index| {
        let metadata = index.metadata();
        (metadata.model_version.clone(), metadata.game.clone())
    });
    match method {
        Ok((method, game)) => reading(&method, picture, read_printed(&game, lines)),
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

fn reading(method: &str, picture: Picture, signals: Signals) -> PhotoReading {
    let needs = |needs: &str| {
        let params = [("method", method.into()), ("needs", needs.into())];
        Err(Problem::new(Code::RecognitionPictureKind, "", &params))
    };
    let fingerprint = match (method, picture) {
        (EXACT_BYTES, Picture::File(file)) => Ok(Sha256::digest(file).to_vec()),
        (EXACT_BYTES, Picture::Card(_)) => needs("file"),
        (CARD_DCT, Picture::Card(card)) => perceptual::fingerprint(card),
        (CARD_DCT, Picture::File(_)) => needs("pixels"),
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

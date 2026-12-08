//! The run record: one file that says what ran, on what, and what it made.
//!
//! The record is the platform's: an RO-Crate metadata file in the Process Run Crate
//! profile, written as canonical JSON (RFC 8785), so that the SHA-256 of the file is the
//! run's id and the platform can check a run folder against it. It holds one
//! `CreateAction` whose `instrument` is the software, whose `object` lists what the run
//! read (each input by its digest, each parameter, the seed, and the generator), and whose
//! `result` lists every file the run wrote with its SHA-256.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const RECORD: &str = "ro-crate-metadata.json";
/// The licence of every record the runner writes: CC BY 4.0, the datasets' licence, so a
/// record keeps its terms when it enters a release. It covers Riffle's own contribution;
/// the card names inside remain their publishers'.
pub const LICENSE: &str = "https://creativecommons.org/licenses/by/4.0/";
const RO_CRATE: &str = "https://w3id.org/ro/crate/1.3";
const PROFILE: &str = "https://w3id.org/ro/wfrun/process/0.6";
const TERMS: &str = "https://w3id.org/ro/terms/workflow-run/context";
const COMPLETED: &str = "http://schema.org/CompletedActionStatus";

/// The SHA-256 of bytes, as lowercase hex.
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Write a JSON value in its canonical form: object keys sorted by their UTF-16 code
/// units, no white space, and each number as ECMAScript writes it.
pub fn canonical(value: &Value) -> Result<String, String> {
    Ok(match value {
        Value::Null | Value::Bool(_) | Value::String(_) => value.to_string(),
        Value::Number(number) => ecmascript(number),
        Value::Array(items) => {
            let items: Result<Vec<String>, String> = items.iter().map(canonical).collect();
            format!("[{}]", items?.join(","))
        }
        Value::Object(fields) => {
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort_by_key(|key| key.encode_utf16().collect::<Vec<u16>>());
            let fields: Result<Vec<String>, String> = keys
                .into_iter()
                .map(|key| {
                    Ok(format!(
                        "{}:{}",
                        Value::from(key.as_str()),
                        canonical(&fields[key])?
                    ))
                })
                .collect();
            format!("{{{}}}", fields?.join(","))
        }
    })
}

/// A number as ECMAScript writes it, which RFC 8785 asks for: the fewest digits that read
/// back as the same double, written out from 1e-6 up to 1e21 and with an exponent outside
/// that range. A whole number JSON holds exactly is written as it is.
fn ecmascript(number: &serde_json::Number) -> String {
    let value = number.as_f64().unwrap_or_default();
    if number.is_i64() || number.is_u64() || value == 0.0 {
        return if value == 0.0 {
            "0".to_owned()
        } else {
            number.to_string()
        };
    }
    // Rust finds the same shortest digits; only where the point goes differs.
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits = mantissa.replace('.', "");
    let count = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    // The value is 0.digits times ten to the power of `point`.
    let point = exponent.parse::<i32>().unwrap_or_default() + 1;
    let zeros = |count: i32| "0".repeat(usize::try_from(count).unwrap_or_default());
    let written = if count <= point && point <= 21 {
        format!("{digits}{}", zeros(point - count))
    } else if 0 < point && point <= 21 {
        let (whole, fraction) = digits.split_at(usize::try_from(point).unwrap_or_default());
        format!("{whole}.{fraction}")
    } else if -6 < point && point <= 0 {
        format!("0.{}{digits}", zeros(-point))
    } else {
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        let sign = if point > 0 { "+" } else { "-" };
        format!("{first}{rest}e{sign}{}", (point - 1).abs())
    };
    let sign = if value < 0.0 { "-" } else { "" };
    format!("{sign}{written}")
}

/// A file of JSON for people to read: indented, and ending in a new line.
pub fn pretty<T: serde::Serialize>(value: &T) -> Result<String, String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    text.push('\n');
    Ok(text)
}

/// The SHA-256 of a value's canonical form.
pub fn digest(value: &Value) -> Result<String, String> {
    canonical(value).map(|text| sha256(text.as_bytes()))
}

/// Something a run read, named by a digest: a release by its manifest's, a file by its own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Input {
    pub name: String,
    pub version: String,
    pub sha256: String,
    /// Its schema.org type: `Dataset` for a release, `File` for a file.
    pub kind: &'static str,
}

/// One run, as its record tells it.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub name: String,
    pub description: String,
    pub software: String,
    pub software_version: String,
    pub commit: Option<String>,
    /// When the run started and ended, as ISO 8601 in UTC.
    pub started: String,
    pub ended: String,
    pub platform: String,
    pub threads: u64,
    pub inputs: Vec<Input>,
    /// Each parameter as text, a whole number, or true or false.
    pub parameters: BTreeMap<String, Value>,
    pub seed: u64,
    pub generator: String,
}

/// When and how a run was made: what a record holds that the results do not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    /// Seconds since 1970, in UTC.
    pub started: u64,
    pub ended: u64,
    pub threads: usize,
}

/// What a run was, as its definition or its caller states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named<'a> {
    pub name: &'a str,
    pub description: &'a str,
}

impl Run {
    /// A run of this runner, made on this platform as `made` says.
    pub fn here(
        named: &Named,
        made: &Made,
        inputs: Vec<Input>,
        parameters: BTreeMap<String, Value>,
        seed: u64,
    ) -> Self {
        Self {
            name: named.name.to_owned(),
            description: named.description.to_owned(),
            software: env!("CARGO_PKG_NAME").to_owned(),
            software_version: crate::VERSION.to_owned(),
            commit: option_env!("RIFFLE_COMMIT").map(str::to_owned),
            started: stamp(made.started),
            ended: stamp(made.ended),
            platform: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            threads: made.threads as u64,
            inputs,
            parameters,
            seed,
            generator: crate::about::generator(),
        }
    }
}

/// Write a time, in seconds since 1970, as ISO 8601 in UTC.
pub fn stamp(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // The civil date of a day number, counted in years that start in March so that the
    // leap day comes last.
    let shifted = days + 719_468;
    let (era, day_of_era) = (shifted / 146_097, shifted % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Escape text for use in an identifier, keeping letters, digits, and `_.-~`, and `/`
/// when the text is a path.
fn quote(text: &str, path: bool) -> String {
    let keep = |byte: u8| {
        byte.is_ascii_alphanumeric() || b"_.-~".contains(&byte) || (path && byte == b'/')
    };
    text.bytes()
        .map(|byte| {
            if keep(byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn property(name: &str, value: Value, prefix: &str) -> Value {
    json!({"@id": format!("#{prefix}{}", quote(name, false)), "@type": "PropertyValue", "name": name, "value": value})
}

fn refs(entities: &[Value]) -> Vec<Value> {
    entities
        .iter()
        .map(|entity| json!({"@id": entity["@id"]}))
        .collect()
}

/// A run's record: the crate's metadata, as a JSON value. `outputs` is the SHA-256 of each
/// file the run wrote, by its path inside the run's folder, with forward slashes.
pub fn record(run: &Run, outputs: &BTreeMap<String, String>) -> Value {
    let commit: Vec<Value> = run
        .commit
        .iter()
        .map(|commit| property("commit", json!(commit), ""))
        .collect();
    let mut software = json!({
        "@id": "#software",
        "@type": "SoftwareApplication",
        "name": run.software,
        "version": run.software_version,
    });
    if !commit.is_empty() {
        software["identifier"] = Value::Array(refs(&commit));
    }
    let mut inputs = run.inputs.clone();
    inputs.sort();
    let mut read: Vec<Value> = inputs
        .iter()
        .map(|input| {
            let mut entity = json!({
                "@id": format!("#sha256-{}", input.sha256),
                "@type": input.kind,
                "name": input.name,
                "sha256": input.sha256,
            });
            if !input.version.is_empty() {
                entity["version"] = json!(input.version);
            }
            entity
        })
        .collect();
    read.extend(
        run.parameters
            .iter()
            .map(|(name, value)| property(name, value.clone(), "parameter-")),
    );
    read.extend([
        property("seed", json!(run.seed), ""),
        property("generator", json!(run.generator), ""),
    ]);
    let wrote: Vec<Value> = outputs
        .iter()
        .map(|(path, sha256)| json!({"@id": quote(path, true), "@type": "File", "sha256": sha256}))
        .collect();
    let setting = [
        property("platform", json!(run.platform), ""),
        property("threads", json!(run.threads), ""),
    ];
    let action = json!({
        "@id": "#run",
        "@type": "CreateAction",
        "name": run.name,
        "description": run.description,
        "instrument": {"@id": "#software"},
        "object": refs(&read),
        "result": refs(&wrote),
        "startTime": run.started,
        "endTime": run.ended,
        "actionStatus": {"@id": COMPLETED},
        "environment": refs(&setting),
    });
    let descriptor = json!({
        "@id": RECORD,
        "@type": "CreativeWork",
        "conformsTo": {"@id": RO_CRATE},
        "about": {"@id": "./"},
    });
    let root = json!({
        "@id": "./",
        "@type": "Dataset",
        "name": run.name,
        "description": run.description,
        "datePublished": run.ended.get(..10).unwrap_or(&run.ended),
        "license": LICENSE,
        "conformsTo": {"@id": PROFILE},
        "hasPart": refs(&wrote),
        "mentions": {"@id": "#run"},
    });
    let profile = json!({"@id": PROFILE, "@type": "CreativeWork", "name": "Process Run Crate", "version": "0.6"});
    let mut graph = vec![descriptor, root, profile, software];
    graph.extend(commit);
    graph.push(action);
    graph.extend(read);
    graph.extend(wrote);
    graph.extend(setting);
    json!({"@context": [format!("{RO_CRATE}/context"), TERMS], "@graph": graph})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_json_sorts_keys_and_drops_white_space() {
        let value = json!({"b": [1, true, null], "a": {"é": "ü\n\"", "Z": -3}, "": "x"});
        assert_eq!(
            canonical(&value).unwrap(),
            r#"{"":"x","a":{"Z":-3,"é":"ü\n\""},"b":[1,true,null]}"#
        );
        // Keys sort by UTF-16 code units, which puts a character outside the basic plane
        // before one near its end.
        let value = json!({"\u{ff5e}": 1, "\u{1f600}": 2});
        assert_eq!(
            canonical(&value).unwrap(),
            "{\"\u{1f600}\":2,\"\u{ff5e}\":1}"
        );
        // Other numbers are written as ECMAScript writes them.
        let numbers = json!([0.5, -0.25, 2.0, 123.456, 0.000001, 1e-7, 1e21, 1.5e300, 0.0]);
        assert_eq!(
            canonical(&numbers).unwrap(),
            "[0.5,-0.25,2,123.456,0.000001,1e-7,1e+21,1.5e+300,0]"
        );
    }

    #[test]
    fn sha256_is_the_published_digest() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_time_is_written_in_utc() {
        assert_eq!(stamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(stamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(stamp(1_796_169_599), "2026-12-01T23:59:59Z");
    }

    #[test]
    fn a_record_names_what_was_read_and_written() {
        let run = Run {
            name: "a run".to_owned(),
            description: "what it was".to_owned(),
            software: "runner".to_owned(),
            software_version: "0.1.0".to_owned(),
            commit: Some("abc123".to_owned()),
            started: stamp(1_796_169_500),
            ended: stamp(1_796_169_599),
            platform: "macos aarch64".to_owned(),
            threads: 4,
            inputs: vec![Input {
                name: "list".to_owned(),
                version: String::new(),
                sha256: "22".to_owned(),
                kind: "File",
            }],
            parameters: BTreeMap::from([("turns in all".to_owned(), json!(6))]),
            seed: 7,
            generator: "chacha8/1".to_owned(),
        };
        let outputs = BTreeMap::from([("a table.parquet".to_owned(), "11".to_owned())]);
        let made = record(&run, &outputs);
        let graph = made["@graph"].as_array().unwrap();
        let entity = |id: &str| {
            graph
                .iter()
                .find(|entity| entity["@id"] == id)
                .unwrap_or_else(|| panic!("no {id}"))
        };
        let ids = |refs: &Value| -> Vec<String> {
            refs.as_array()
                .unwrap()
                .iter()
                .map(|r| r["@id"].as_str().unwrap().to_owned())
                .collect()
        };
        let action = entity("#run");
        assert_eq!(
            ids(&action["object"]),
            [
                "#sha256-22",
                "#parameter-turns%20in%20all",
                "#seed",
                "#generator"
            ]
        );
        assert_eq!(ids(&action["result"]), ["a%20table.parquet"]);
        assert_eq!(ids(&action["environment"]), ["#platform", "#threads"]);
        assert_eq!(entity("a%20table.parquet")["sha256"], "11");
        assert_eq!(entity("#seed")["value"], 7);
        assert_eq!(
            entity("#software")["identifier"],
            json!([{"@id": "#commit"}])
        );
        assert_eq!(entity("./")["datePublished"], "2026-12-01");
        assert_eq!(entity("./")["license"], LICENSE);
        assert_eq!(entity("./")["conformsTo"]["@id"], PROFILE);
        assert!(canonical(&made).is_ok());
    }
}

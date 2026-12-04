//! Reading an experiment's files and writing a run folder.
//!
//! A run folder holds one run's outputs and nothing else: `estimates.parquet`, the table
//! of estimates; `experiment.json`, what the run was; and `ro-crate-metadata.json`, the
//! run record, which names the other two by their SHA-256.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use arrow::array::{ArrayRef, BooleanArray, Float64Array, StringArray, UInt32Array, UInt64Array};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;

use crate::definition::{Experiment, Kind};
use crate::record::{RECORD, Run, canonical, record, sha256};
use crate::results::{COLUMNS, Row};
use crate::run::{Behaviours, Inputs, Results, Table, generator, parameters};

pub const ESTIMATES: &str = "estimates.parquet";
pub const EXPERIMENT: &str = "experiment.json";

fn text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Read a definition and everything it names. Paths in it are read from its own folder.
pub fn read(definition: &Path) -> Result<(Experiment, Inputs), String> {
    let experiment = Experiment::read(&text(definition)?).map_err(|problem| problem.to_string())?;
    let folder = definition.parent().unwrap_or(Path::new("."));
    // A release the platform published keeps its documents in `behaviours/` beside its
    // manifest; the repository's keeps them beside it.
    let behaviours = |named: &String| -> Result<Behaviours, String> {
        let release = folder.join(named);
        let published = release.join("behaviours").is_dir();
        let held = if published {
            release.join("behaviours")
        } else {
            release.clone()
        };
        let listed = fs::read_dir(&held).map_err(|error| format!("{}: {error}", held.display()))?;
        let mut documents = BTreeMap::new();
        for entry in listed {
            let path = entry.map_err(|error| error.to_string())?.path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            if path.is_file() && name.ends_with(".json") && name != "manifest.json" {
                let name = if published {
                    format!("behaviours/{name}")
                } else {
                    name
                };
                documents.insert(name, text(&path)?);
            }
        }
        Ok(Behaviours {
            manifest: text(&release.join("manifest.json"))?,
            documents,
            published,
        })
    };
    let (format, opponent) = match &experiment.run {
        Kind::Draft(draft) => (Some(text(&folder.join(&draft.recipe))?), None),
        Kind::Matchup(matchup) => (None, Some(text(&folder.join(&matchup.opponent))?)),
        Kind::Draws(_) | Kind::Goldfish(_) => (None, None),
    };
    let inputs = Inputs {
        format,
        opponent,
        list: text(&folder.join(&experiment.list))?,
        catalog: text(&folder.join(&experiment.releases.catalog.path))?,
        behaviours: experiment
            .releases
            .behaviours
            .as_ref()
            .map(behaviours)
            .transpose()?,
    };
    Ok((experiment, inputs))
}

/// The table of estimates as Parquet.
pub fn parquet(rows: &[Row]) -> Result<Vec<u8>, String> {
    fn column<'a, T: 'a, A: FromIterator<T> + arrow::array::Array + 'static>(
        rows: &'a [Row],
        of: impl Fn(&'a Row) -> T,
    ) -> ArrayRef {
        Arc::new(rows.iter().map(of).collect::<A>())
    }
    let columns: [(DataType, bool, ArrayRef); 16] = [
        (
            DataType::Utf8,
            false,
            column::<_, StringArray>(rows, |row| Some(row.statistic)),
        ),
        (
            DataType::Utf8,
            false,
            column::<_, StringArray>(rows, |row| Some(row.subject.as_str())),
        ),
        (
            DataType::UInt32,
            true,
            column::<_, UInt32Array>(rows, |row| row.turn),
        ),
        (
            DataType::UInt32,
            true,
            column::<_, UInt32Array>(rows, |row| row.count),
        ),
        (
            DataType::UInt64,
            true,
            column::<_, UInt64Array>(rows, |row| row.successes),
        ),
        (
            DataType::Float64,
            true,
            column::<_, Float64Array>(rows, |row| row.value),
        ),
        (
            DataType::UInt64,
            false,
            column::<_, UInt64Array>(rows, |row| Some(row.n)),
        ),
        (
            DataType::Utf8,
            false,
            column::<_, StringArray>(rows, |row| Some(row.unit)),
        ),
        (
            DataType::Float64,
            true,
            column::<_, Float64Array>(rows, |row| row.interval_low),
        ),
        (
            DataType::Float64,
            true,
            column::<_, Float64Array>(rows, |row| row.interval_high),
        ),
        (
            DataType::Utf8,
            false,
            column::<_, StringArray>(rows, |row| Some(row.method)),
        ),
        (
            DataType::Utf8,
            false,
            column::<_, StringArray>(rows, |row| Some(row.method_version)),
        ),
        (
            DataType::Utf8,
            true,
            column::<_, StringArray>(rows, |row| row.exact_numerator.as_deref()),
        ),
        (
            DataType::Utf8,
            true,
            column::<_, StringArray>(rows, |row| row.exact_denominator.as_deref()),
        ),
        (
            DataType::Float64,
            true,
            column::<_, Float64Array>(rows, |row| row.exact_value),
        ),
        (
            DataType::Boolean,
            true,
            column::<_, BooleanArray>(rows, |row| row.within),
        ),
    ];
    let fields: Vec<Field> = COLUMNS
        .iter()
        .zip(&columns)
        .map(|(name, (kind, nullable, _))| Field::new(*name, kind.clone(), *nullable))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let arrays = columns.into_iter().map(|(_, _, array)| array).collect();
    let batch =
        RecordBatch::try_new(Arc::clone(&schema), arrays).map_err(|error| error.to_string())?;
    let mut file = Vec::new();
    let mut writer =
        ArrowWriter::try_new(&mut file, schema, None).map_err(|error| error.to_string())?;
    writer.write(&batch).map_err(|error| error.to_string())?;
    writer.close().map_err(|error| error.to_string())?;
    Ok(file)
}

/// When and how a run was made: what a record holds that the results do not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    /// Seconds since 1970, in UTC.
    pub started: u64,
    pub ended: u64,
    pub threads: usize,
}

/// Write a run's folder and return the run's id. The folder must be empty or not there.
pub fn write(results: &Results, folder: &Path, made: &Made) -> Result<String, String> {
    let failed = |error: std::io::Error| format!("{}: {error}", folder.display());
    fs::create_dir_all(folder).map_err(failed)?;
    if fs::read_dir(folder).map_err(failed)?.next().is_some() {
        return Err(format!(
            "{} is not empty; a run's folder holds that run and nothing else",
            folder.display()
        ));
    }
    let estimates = parquet(&results.rows)?;
    let table = Table {
        path: ESTIMATES.to_owned(),
        sha256: sha256(&estimates),
        rows: results.rows.len() as u64,
    };
    let about = crate::run::About {
        results: vec![table],
        ..results.about.clone()
    };
    let mut experiment = serde_json::to_string_pretty(&about).map_err(|error| error.to_string())?;
    experiment.push('\n');
    let definition = &results.about.definition;
    let run = Run {
        name: definition.name.clone(),
        description: definition.description.clone(),
        license: definition.license.clone(),
        software: env!("CARGO_PKG_NAME").to_owned(),
        software_version: crate::VERSION.to_owned(),
        commit: option_env!("RIFFLE_COMMIT").map(str::to_owned),
        started: crate::record::stamp(made.started),
        ended: crate::record::stamp(made.ended),
        platform: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        threads: made.threads as u64,
        inputs: results.inputs.clone(),
        parameters: parameters(definition)?,
        seed: definition.seed,
        generator: generator(),
    };
    let outputs = BTreeMap::from([
        (ESTIMATES.to_owned(), sha256(&estimates)),
        (EXPERIMENT.to_owned(), sha256(experiment.as_bytes())),
    ]);
    let record = canonical(&record(&run, &outputs))?;
    fs::write(folder.join(ESTIMATES), &estimates).map_err(failed)?;
    fs::write(folder.join(EXPERIMENT), &experiment).map_err(failed)?;
    fs::write(folder.join(RECORD), &record).map_err(failed)?;
    Ok(sha256(record.as_bytes()))
}

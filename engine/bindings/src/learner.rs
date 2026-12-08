//! The learner's environment for Python: a game kept in memory between the decisions put
//! to the people at its table, as [`native::Environment`] keeps it, so a step costs the play
//! from one decision to the next instead of a replay of the game's log.
//!
//! Its methods take and give Python's own values, not JSON text, since a learner calls them
//! thousands of times a game. A refusal raises [`Refused`], which carries the same list of
//! problems the six functions answer with. The game plays on a thread of its own, and the
//! environment is locked while it plays, so the object may be shared between Python's
//! threads and is never touched by two at once.

use std::sync::{Mutex, MutexGuard, PoisonError};

use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use riffle_engine::environment::{Observed, PERSON, native};
use riffle_engine::{PlayerId, Problem};
use serde_json::json;

pyo3::create_exception!(
    riffle_engine,
    Refused,
    PyException,
    "A refusal by the engine: `problems` lists each problem as its code and the values its \
     message takes, as the functions' answers do."
);

/// What a seat has, as `last` gives it: its observation, its reward, and whether its game
/// has ended or stopped at the last turn.
type Last<'py> = (Bound<'py, PyDict>, i32, bool, bool);

/// A game of one of the engine's games, played one decision at a time by the seats a
/// person plays, each observed in its game's encoding.
#[pyclass(frozen, module = "riffle_engine")]
pub struct Environment {
    environment: Mutex<native::Environment>,
    people: Vec<PlayerId>,
    length: usize,
    actions: usize,
}

#[pymethods]
impl Environment {
    /// Deal a game from a seed and a table, as JSON text, and play it until a person must
    /// decide or it ends. The table's `game` names the game, Magic unless said; the seed
    /// and the table are refused as the function `reset` refuses them.
    #[staticmethod]
    fn reset(py: Python<'_>, seed: f64, setup: &str) -> PyResult<Self> {
        let (played, seed, table) =
            super::dealing(seed, setup).map_err(|problems| refused(py, problems))?;
        let unplayed = vec![Problem::new(
            "engine.setup_invalid",
            &[("game", json!(played.game()))],
        )];
        let encoding = played.encoding.ok_or_else(|| refused(py, unplayed))?;
        // After a table is seated, a seat that names the person's policy is a person's.
        let people = (table.seats.iter().enumerate())
            .filter(|(_, seat)| seat.plays.policy == PERSON.0)
            .map(|(seat, _)| seat)
            .collect();
        let environment = py
            .detach(|| native::Environment::reset(played, encoding, seed, table))
            .map_err(|problem| refused(py, vec![problem]))?;
        Ok(Self {
            environment: Mutex::new(environment),
            people,
            length: encoding.length(),
            actions: encoding.actions,
        })
    }

    /// The seats a person plays, which the learner answers for, in their order.
    #[getter]
    fn people(&self) -> Vec<PlayerId> {
        self.people.clone()
    }

    /// The length of an observation in the game's encoding.
    #[getter]
    fn length(&self) -> usize {
        self.length
    }

    /// The actions of the game's encoding: the length of an action mask.
    #[getter]
    fn actions(&self) -> usize {
        self.actions
    }

    /// The seat asked to decide; `None` once the game is over.
    fn agent_selection(&self) -> Option<PlayerId> {
        self.environment().agent_selection()
    }

    /// A seat's observation, as a dict of `observation` and `action_mask`, each a list of
    /// whole numbers, the mask's set when the seat is asked to decide; `None` for a seat not
    /// at the table.
    fn observe<'py>(
        &self,
        py: Python<'py>,
        seat: PlayerId,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        let observed = self.environment().observe(seat);
        observed.map(|observed| dict(py, observed)).transpose()
    }

    /// Answer the decision put to the seat asked with the option at `action`, which its
    /// mask must allow, and play on until a person must decide again or the game ends.
    fn step(&self, py: Python<'_>, action: usize) -> PyResult<()> {
        let stepped = py.detach(|| self.environment().step(action));
        stepped.map_err(|problem| refused(py, vec![problem]))
    }

    /// Each seat's reward so far: 1 for the winner, -1 for a seat that has lost or left,
    /// and 0 for the rest.
    fn rewards(&self) -> Vec<i32> {
        self.environment().rewards()
    }

    /// What a seat has now, as `(observed, reward, terminated, truncated)`, with `observed`
    /// as `observe` gives it; `None` for a seat not at the table.
    fn last<'py>(&self, py: Python<'py>, seat: PlayerId) -> PyResult<Option<Last<'py>>> {
        let last = self.environment().last(seat);
        let given = |last: native::Last| {
            let observed = dict(py, last.observed)?;
            Ok((observed, last.reward, last.terminated, last.truncated))
        };
        last.map(given).transpose()
    }
}

impl Environment {
    /// The game, locked for this thread. A panic while it was held came from the engine,
    /// whose game stands as it was, so the lock is taken all the same.
    fn environment(&self) -> MutexGuard<'_, native::Environment> {
        self.environment
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// An observation as Python's dict, its fields by their names.
fn dict(py: Python<'_>, observed: Observed) -> PyResult<Bound<'_, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item("observation", PyList::new(py, observed.observation)?)?;
    dict.set_item("action_mask", PyList::new(py, observed.action_mask)?)?;
    Ok(dict)
}

/// The exception that raises the problems given, as Python's values.
fn refused(py: Python<'_>, problems: Vec<Problem>) -> PyErr {
    let raised = || -> PyResult<PyErr> {
        let written = serde_json::to_string(&problems)
            .map_err(|error| PyException::new_err(error.to_string()))?;
        let problems = py.import("json")?.call_method1("loads", (written,))?;
        let error = Refused::new_err((problems.clone().unbind(),));
        error.value(py).setattr("problems", problems)?;
        Ok(error)
    };
    raised().unwrap_or_else(|failed| failed)
}

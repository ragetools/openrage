//! The builders, fixtures and drivers the tests of the state share, by what they stage.

use crate::state::AppState;
use std::time::{Duration, Instant};

pub(crate) mod animation;
pub(crate) mod archives;
pub(crate) mod audio;
pub(crate) mod compare;
pub(crate) mod convert;
pub(crate) mod corpus;
pub(crate) mod dressed_ped;
pub(crate) mod extraction;
pub(crate) mod files_view;
pub(crate) mod imports;
pub(crate) mod inspector;
pub(crate) mod jobs;
pub(crate) mod layout;
pub(crate) mod maps;
pub(crate) mod picking;
pub(crate) mod plugins;
pub(crate) mod project_history;
pub(crate) mod projects;
pub(crate) mod resources;
pub(crate) mod rpf9;
pub(crate) mod scratch;
pub(crate) mod shards;
pub(crate) mod ttpf;
pub(crate) mod uses;
pub(crate) mod viewer;
pub(crate) mod wardrobe;
pub(crate) mod world;
pub(crate) mod write_gate;

/// How long [`until`] polls before the test fails.
const UNTIL: Duration = Duration::from_secs(30);

/// Polls the workbench until `done`, which a worker's answer makes true.
pub(crate) fn until(state: &mut AppState, what: &str, done: impl Fn(&AppState) -> bool) {
    until_within(state, UNTIL, what, done);
}

/// As [`until`], failing after `limit`.
pub(crate) fn until_within(
    state: &mut AppState,
    limit: Duration,
    what: &str,
    done: impl Fn(&AppState) -> bool,
) {
    until_or_say(state, limit, done, |_| format!("{what} never happened"));
}

/// As [`until_within`], failing with what `say` makes of the state.
pub(crate) fn until_or_say(
    state: &mut AppState,
    limit: Duration,
    done: impl Fn(&AppState) -> bool,
    say: impl Fn(&AppState) -> String,
) {
    let deadline = Instant::now() + limit;
    loop {
        state.poll_workbench();
        if done(state) {
            return;
        }
        assert!(Instant::now() < deadline, "{}", say(state));
        std::thread::sleep(Duration::from_millis(5));
    }
}

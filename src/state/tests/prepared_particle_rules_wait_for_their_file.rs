//! The rules the loader copies of a particle file wait with that file for its first preview, whatever opens after it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::state::{AppState, LoadingState, Prefs, SelectionKey};

fn opened(state: &mut AppState, path: std::path::PathBuf) -> crate::state::DocumentId {
    state.load_file(path);
    let deadline = Instant::now() + Duration::from_secs(30);
    while state.io_queue.load_receiver.is_some() && Instant::now() < deadline {
        state.poll_load_result();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        matches!(state.loading, LoadingState::Idle),
        "the file did not open"
    );
    state
        .active_document
        .expect("the file opened as a document")
}

#[test]
fn a_second_particle_file_leaves_the_first_ones_rules_for_its_preview() {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let mut state = AppState::from_prefs(Prefs::default());
    let mut docs = Vec::new();
    for name in ["fx_one", "fx_two"] {
        let path = dir.path().join(format!("{name}.ypt"));
        std::fs::write(
            &path,
            or_particle_model::sample::list_of(name, &["fx_spark"]),
        )
        .expect("written");
        docs.push(opened(&mut state, path));
    }
    let first = docs[0];
    let copied = Arc::clone(
        state
            .sim
            .prepared
            .get(&first)
            .expect("the loader's copy of the first file's rules"),
    );

    state.set_active_document(first);
    state.selection.select(first, SelectionKey::YptEffect(0));
    state.tick_sim();
    let used = (state.sim.manager.asset_snapshot.as_ref()).expect("the effect previews");
    assert!(
        Arc::ptr_eq(used, &copied),
        "the preview copied the rules again"
    );
    assert!(
        !state.sim.prepared.contains_key(&first),
        "and the copy is taken"
    );
    state.close_document(docs[1]);
    assert!(
        state.sim.prepared.is_empty(),
        "a closed file's copy goes with it"
    );
}

//! What the GTA VI panels read from an open document and keep while it stays open, held by the
//! `AppState` that opened it, since another `AppState` numbers its documents from the same start.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use or_io::gta6::anim::CameraCut;
use or_io::gta6::anim_scene::AnimSceneBody;
use or_io::gta6::mission_other::OtherElement;
use or_io::gta6::names::Vocabulary;

use crate::state::DocumentId;

/// A clip dictionary's table at root 0x60, or why it does not read.
pub(crate) type Cuts = Arc<Result<Vec<CameraCut>, String>>;

/// The anim scene a document's tree was typed to, at the tree's revision.
pub(crate) type Typed = (u64, Result<Arc<AnimSceneBody>, String>);

/// A metadata document by its tree and text revisions, which name the form it writes.
pub(crate) type FormKey = (DocumentId, u64, u64);

/// The form `FormKey` names, `None` where that does not write.
pub(crate) type KeptForm = (FormKey, Option<Arc<[u8]>>);

/// A run of a state record of the form `FormKey` names: the record's key and its run.
pub(crate) type RunKey = (FormKey, u32, Option<(usize, usize)>);

/// An element not placed in the world, with its key label computed once, so the per-frame draw
/// neither decodes nor looks a name up.
pub(crate) struct OtherRow {
    pub(crate) key: String,
    pub(crate) element: OtherElement,
}

pub(crate) type Decoded = Arc<Result<Vec<OtherRow>, String>>;

/// A run decoded, with the vocabulary it was labelled from: held, so a vocabulary served since is
/// never mistaken for it at a reused address.
pub(crate) type DecodedRun = (RunKey, Arc<Vocabulary>, Decoded);

#[derive(Default)]
pub(crate) struct Gta6Reads {
    cuts: Mutex<BTreeMap<DocumentId, Cuts>>,
    typed: Mutex<BTreeMap<DocumentId, Typed>>,
    // ponytail: one form kept, so two edited outlines drawn by turns each encode every frame.
    form: Mutex<Option<KeptForm>>,
    // ponytail: one run kept; two runs open at once decode by turns, as the form does.
    decoded: Mutex<Option<DecodedRun>>,
}

fn held<T>(slot: &Mutex<T>) -> MutexGuard<'_, T> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Gta6Reads {
    /// Each clip dictionary's table, by document, read the first time it is opened.
    pub(crate) fn cuts(&self) -> MutexGuard<'_, BTreeMap<DocumentId, Cuts>> {
        held(&self.cuts)
    }

    /// Each anim scene document's tree as last typed.
    pub(crate) fn typed(&self) -> MutexGuard<'_, BTreeMap<DocumentId, Typed>> {
        held(&self.typed)
    }

    /// The edited metadata document last drawn and its current form, `None` where that does not write.
    pub(crate) fn form(&self) -> MutexGuard<'_, Option<KeptForm>> {
        held(&self.form)
    }

    /// The run last opened, decoded with its key labels.
    pub(crate) fn decoded(&self) -> MutexGuard<'_, Option<DecodedRun>> {
        held(&self.decoded)
    }

    /// Drop what was read of the document `id`, which has closed.
    pub(crate) fn forget(&self, id: DocumentId) {
        self.cuts().remove(&id);
        self.typed().remove(&id);
        let mut form = self.form();
        if form.as_ref().is_some_and(|((of, _, _), _)| *of == id) {
            *form = None;
        }
        let mut decoded = self.decoded();
        if decoded
            .as_ref()
            .is_some_and(|(((of, _, _), _, _), _, _)| *of == id)
        {
            *decoded = None;
        }
    }
}

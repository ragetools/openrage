//! What a check found: counts, and the first words of what went wrong, merged over the workers.

use super::*;

/// The places of what fails nothing that a report keeps the words of.
const NOTED: usize = 40;

impl Found {
    pub(super) fn count(&mut self, what: &'static str, n: u64) {
        *self.counts.entry(what).or_default() += n;
    }

    /// Counts what fails nothing at `at`, and keeps where, while few are kept.
    pub(super) fn note(&mut self, what: &'static str, at: &str) {
        self.count(what, 1);
        if self.noted.len() < NOTED {
            self.noted.push(format!("{what}: {at}"));
        }
    }

    /// Notes what went wrong at `at`, cut short: the rest of a failure is cells of the corpus.
    pub(super) fn wrong(&mut self, what: &'static str, at: &str, why: &str) {
        self.count(what, 1);
        let why: String = why.chars().take(160).collect();
        self.wrong.push(format!("{what}: {at}: {why}"));
    }

    /// Takes what the before/after check of the function at `at` came to; a difference is counted under the pass it names.
    pub(super) fn checked(&mut self, at: &str, checked: Option<Result<Checked, String>>) {
        match checked {
            Some(Ok(done)) if done.skipped => self.count("functions not run", 1),
            Some(Ok(done)) => {
                self.count("functions compared", 1);
                self.count("seeds run", done.seeds.into());
                self.count("blocks entered", done.reached.into());
                self.count("blocks", done.blocks.into());
                // What entered them, and what stands before those none did.
                for (by, entered) in Turned::ALL.into_iter().zip(done.entered) {
                    self.count(by.label(), entered.into());
                }
                for (before, left) in inputs::LEFT.into_iter().zip(done.left) {
                    self.count(before, left.into());
                }
                self.count("parameter cells stated 32 bits", done.stated_low.into());
                if done.read_high {
                    self.note(
                        "functions whose parameter stated 32 bits is read for more",
                        at,
                    );
                }
            }
            Some(Err(why)) => {
                let first = why.split(',').next().unwrap_or("");
                // A proof of the project the function's own code denies, by its kind.
                let proof = PROOFS.into_iter().find(|kind| *kind == first);
                let what = match (Pass::from_name(first), proof) {
                    (Some(pass), _) => pass.name(),
                    (None, Some(kind)) => kind,
                    (None, None) => "differs",
                };
                self.wrong(what, at, &why);
            }
            None => self.wrong("panics", at, "a pass or the oracle panicked"),
        }
    }

    /// Takes what reading the text of the function at `at` back came to: `None` for a panic, `Some(None)` for a function that does not lower.
    pub(super) fn read_back(&mut self, at: &str, read: Option<Option<Result<(), ReparseError>>>) {
        match read {
            Some(Some(Ok(()))) => self.count("functions that read back", 1),
            Some(Some(Err(ReparseError::Differs {
                text, held, form, ..
            }))) => {
                // By the form first, so that what a cut list of differences leaves out stays counted by what it is.
                let why = format!("{form}: the text says `{text}`, the function holds `{held}`");
                self.wrong("functions that read back as another", at, &why);
                *self
                    .causes
                    .entry(format!("read back as another: {form}"))
                    .or_default() += 1;
            }
            // ⚠ Counted and compared by nothing: the bound is what one function may take of memory.
            Some(Some(Err(ReparseError::TooLarge { .. }))) => {
                self.count("functions too large to read back", 1);
            }
            // ⚠ Counted by the form, and compared no further than it.
            Some(Some(Err(ReparseError::Unread { form, .. }))) => {
                self.count("functions with a form not read back yet", 1);
                *self
                    .causes
                    .entry(format!("a form not read back: {form}"))
                    .or_default() += 1;
            }
            Some(Some(Err(why))) => self.wrong("functions not read", at, &why.to_string()),
            Some(None) => self.wrong("functions not decompiled", at, "does not lower"),
            None => self.wrong("panics", at, "a pass, the printer or the reader panicked"),
        }
    }

    /// Keeps the words of the first `most` things that went wrong and counts the rest, which stay counted by what they are.
    pub(super) fn keep(&mut self, most: usize) {
        let more = self.wrong.len().saturating_sub(most);
        if more > 0 {
            self.wrong.truncate(most);
            self.count("differences counted and not shown", more as u64);
        }
    }

    pub(super) fn all(parts: impl IntoIterator<Item = Found>) -> Found {
        let mut all = Found::default();
        for part in parts {
            for (what, n) in part.counts {
                all.count(what, n);
            }
            for (cause, n) in part.causes {
                *all.causes.entry(cause).or_default() += n;
            }
            all.wrong.extend(part.wrong);
            let room = NOTED.saturating_sub(all.noted.len());
            all.noted.extend(part.noted.into_iter().take(room));
        }
        all
    }

    pub(super) fn report(&self, label: &str) {
        eprintln!("{label}: {:?}", self.counts);
        let mut causes: Vec<(&String, &u64)> = self.causes.iter().collect();
        causes.sort_by_key(|(cause, n)| (std::cmp::Reverse(**n), *cause));
        for (cause, n) in causes.into_iter().take(60) {
            eprintln!("{label}: parts at {cause}: {n}");
        }
        for wrong in self.wrong.iter().take(400) {
            eprintln!("{label}: {wrong}");
        }
        for noted in &self.noted {
            eprintln!("{label}: noted, failing nothing: {noted}");
        }
    }

    /// Whether what went wrong is what the file [`EXPECTED`] names says a run finds: nothing, where no file is named.
    // ⚠ A difference is known by what it is and where: `what: file: function`, never by the cells of the corpus that follow.
    pub(super) fn as_expected(&self, label: &str) -> bool {
        let place = |line: &str| -> String {
            let mut parts = line.splitn(4, ": ");
            let known: Vec<&str> = parts.by_ref().take(3).collect();
            known.join(": ")
        };
        let found: BTreeSet<String> = self.wrong.iter().map(|line| place(line)).collect();
        let expected: BTreeSet<String> = match std::env::var_os(EXPECTED) {
            Some(path) => {
                let text = std::fs::read_to_string(&path);
                let text = text.unwrap_or_else(|why| panic!("{EXPECTED}: {why}"));
                text.lines().map(place).filter(|l| !l.is_empty()).collect()
            }
            None => BTreeSet::new(),
        };
        for new in found.difference(&expected) {
            eprintln!("{label}: not expected: {new}");
        }
        for gone in expected.difference(&found) {
            eprintln!("{label}: expected and not found: {gone}");
        }
        eprintln!(
            "{label}: {} difference(s) found, {} expected",
            found.len(),
            expected.len()
        );
        found == expected
    }
}

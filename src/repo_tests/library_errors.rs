//! A public function of a library crate returns a typed error, never a `String`: a caller can
//! match the one and only print the other. Nor is a typed error turned into a variant's text.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use or_test_support::rust_files;

/// The crates under `crates/` that are not held to it, each with why; every other crate is.
const EXEMPT: &[(&str, &str)] = &[
    (
        "crates/tools/or-cli",
        "a command line, whose errors are the sentences it prints",
    ),
    (
        "crates/tools/or-shader-tool",
        "a developer tool, whose errors are the lines it prints",
    ),
    (
        "crates/tools/or-loader",
        "the loader injected into the game, whose errors are the lines its log writes",
    ),
    (
        "crates/tools/xtask",
        "the repository's own tasks, which print what failed",
    ),
    (
        "crates/foundation/or-test-support",
        "test support, whose errors are the messages a failing test prints",
    ),
    (
        "crates/io/or-gta6-script",
        "another session is changing it; it joins once that work lands",
    ),
];

/// The `src` of every crate under `crates/` that `EXEMPT` does not name.
fn roots() -> Vec<PathBuf> {
    let dirs = |dir: &Path| -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = (std::fs::read_dir(dir).into_iter().flatten().flatten())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        found.sort();
        found
    };
    let mut roots = Vec::new();
    for layer in dirs(&repo_root().join("crates")) {
        for krate in dirs(&layer) {
            let rel = (krate.strip_prefix(repo_root()).unwrap_or(&krate))
                .to_string_lossy()
                .replace('\\', "/");
            if krate.join("Cargo.toml").is_file() && !EXEMPT.iter().any(|(e, _)| *e == rel) {
                roots.push(krate.join("src"));
            }
        }
    }
    roots
}

/// The functions that still return a `String` error, by file and name, each with why.
const ALLOWED: &[(&str, &str, &str)] = &[
    (
        "crates/io/or-io/src/container/rpf/rpf9/gta6_query.rs",
        "parse_kind",
        "parses a command-line argument into the refusal its user reads",
    ),
    (
        "crates/io/or-io/src/gta5/script/printed.rs",
        "listing",
        "builds the text `script disasm` prints",
    ),
    (
        "crates/io/or-io/src/gta5/script/printed.rs",
        "source",
        "builds the text `script decompile` prints",
    ),
    (
        "crates/domain/or-world/src/kit.rs",
        "check",
        "a conformance kit's verdict: the `Err` is why a rule does not hold, which a test prints",
    ),
];

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn is_test_file(rel: &str) -> bool {
    rel.contains("/tests/") || rel.ends_with("/tests.rs") || rel.ends_with("_tests.rs")
}

/// The name of each `pub fn` in `text` whose return type is a `Result` with a `String` error.
fn string_error_fns(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices("pub fn ") {
        let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        if !text[line_start..at].trim().is_empty() {
            continue;
        }
        let rest = &text[at + "pub fn ".len()..];
        let name: String = (rest.chars())
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let mut depth = 0i32;
        let end = (rest.char_indices())
            .find(|&(_, c)| {
                match c {
                    '(' | '[' => depth += 1,
                    ')' | ']' => depth -= 1,
                    _ => {}
                }
                depth == 0 && matches!(c, '{' | ';')
            })
            .map_or(rest.len(), |(at, _)| at);
        let signature: String = rest[..end].split_whitespace().collect::<Vec<_>>().join(" ");
        let Some((_, returned)) = signature.rsplit_once("->") else {
            continue;
        };
        let returned = returned.split(" where ").next().unwrap_or("").trim();
        let returned = returned.replace(' ', "").replace(",>", ">");
        if returned.starts_with("Result<") && returned.ends_with(",String>") {
            found.push(name);
        }
    }
    found
}

#[test]
fn no_library_function_returns_a_string_error() {
    let mut seen = BTreeSet::new();
    let mut offenders = Vec::new();
    for root in roots() {
        for path in rust_files(&root) {
            let rel = (path.strip_prefix(repo_root()).unwrap_or(&path))
                .to_string_lossy()
                .replace('\\', "/");
            if is_test_file(&rel) {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a source file reads");
            for name in string_error_fns(&text) {
                match ALLOWED.iter().any(|(f, n, _)| *f == rel && *n == name) {
                    true => {
                        seen.insert((rel.clone(), name));
                    }
                    false => offenders.push(format!("{rel}: {name}")),
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these return `Result<_, String>` from a crate with its own error type; return that \
         error instead:\n{}",
        offenders.join("\n")
    );
    let stale: Vec<_> = (ALLOWED.iter())
        .filter(|(f, n, _)| !seen.contains(&(f.to_string(), n.to_string())))
        .map(|(f, n, _)| format!("{f}: {n}"))
        .collect();
    assert!(
        stale.is_empty(),
        "these no longer return a `String` error; take them off `ALLOWED`:\n{}",
        stale.join("\n")
    );
}

#[test]
fn the_scan_finds_a_string_error_across_lines() {
    let text = "/// pub fn doc() -> Result<(), String> {}\n\
                pub fn one() -> Result<(), String> {}\n\
                    pub fn two(\n        a: u8,\n    ) -> Result<\n        Vec<u8>,\n        String,\n    > {}\n\
                pub fn three(a: [u8; 2]) -> Result<(), String> {}\n\
                pub fn typed() -> Result<String, Error> {}\n\
                pub(crate) fn private() -> Result<(), String> {}\n";
    assert_eq!(string_error_fns(text), ["one", "two", "three"]);
}

#[test]
fn every_crate_but_the_exempt_is_held() {
    let held: Vec<String> = (roots().iter())
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .collect();
    for krate in [
        "crates/io/or-io/src",
        "crates/io/or-kraken/src",
        "crates/domain/or-world/src",
    ] {
        assert!(
            held.iter().any(|r| r.ends_with(krate)),
            "{krate} is not held"
        );
    }
    for (krate, _) in EXEMPT {
        assert!(
            repo_root().join(krate).join("Cargo.toml").is_file(),
            "{krate} is exempt and is no crate; take it off `EXEMPT`"
        );
        assert!(!held.iter().any(|r| r.ends_with(&format!("{krate}/src"))));
    }
}

/// Where a typed error is still turned into a variant's text, by file and variant, with how many
/// sites and why.
const TEXT_ALLOWED: &[(&str, &str, usize, &str)] = &[
    (
        "crates/domain/or-interchange/src/gltf/read/mod.rs",
        "InterchangeError::Model",
        2,
        "serde_json's error said with which part of the glTF it was reading; `Model` is the one refusal of a scene a caller shows",
    ),
    (
        "crates/domain/or-interchange/src/gltf/read/animation.rs",
        "InterchangeError::Model",
        1,
        "serde_json's error said with the animation it was in; `Model` is the one refusal of a scene a caller shows",
    ),
    (
        "crates/domain/or-maps/src/collision.rs",
        "Error::Write",
        1,
        "an io::Error said with the folder it could not list",
    ),
    (
        "crates/domain/or-maps/src/facts.rs",
        "Error::Document",
        1,
        "`facts::Error` derives `Clone`, `PartialEq` and `Eq`, which `MetaError` does not",
    ),
    (
        "crates/domain/or-maps/src/facts.rs",
        "Error::Source",
        3,
        "`facts::Error` derives `Clone`, `PartialEq` and `Eq`, which the causes, metadata and record errors, do not",
    ),
    (
        "crates/domain/or-maps/src/first_edit.rs",
        "Refusal::Io",
        2,
        "an io::Error said with the file it could not put back, and serde_json's error writing the record, in the variant every write of a first edit shares",
    ),
    (
        "crates/domain/or-maps/src/mapping.rs",
        "Error::Write",
        5,
        "causes of four types (io, the import's, the project's) each said with the path it was writing, in the variant every write of a mapping shares",
    ),
    (
        "crates/domain/or-maps/src/merge/files.rs",
        "Error::Invalid",
        1,
        "the declared writer's refusal of the merged file, in the variant every invalid merge shares, most of them sentences the merge writes",
    ),
    (
        "crates/domain/or-maps/src/merge/files.rs",
        "Error::Source",
        2,
        "the list of problems a cook gave, joined into one sentence",
    ),
    (
        "crates/domain/or-maps/src/merge/map.rs",
        "Error::Invalid",
        3,
        "the record or writer refusal said with which record it was, in the variant every invalid merge shares",
    ),
    (
        "crates/domain/or-maps/src/merge/types.rs",
        "Error::Invalid",
        2,
        "the record or writer refusal said with which record it was, in the variant every invalid merge shares",
    ),
    (
        "crates/domain/or-plugin/src/extension.rs",
        "HostError::Guest",
        3,
        "wasmi's errors, which `HostError`'s hand-written `Display` says as the plugin's failure; it has no `source`",
    ),
    (
        "crates/domain/or-plugin/src/extension.rs",
        "HostError::NotAModule",
        1,
        "wasmi's error, which `HostError`'s hand-written `Display` says as the module's refusal; it has no `source`",
    ),
    (
        "crates/domain/or-plugin/src/runtime.rs",
        "HostError::Guest",
        3,
        "wasmi's errors, which `HostError`'s hand-written `Display` says as the plugin's failure; it has no `source`",
    ),
    (
        "crates/domain/or-plugin/src/runtime.rs",
        "HostError::NotAModule",
        1,
        "wasmi's error, which `HostError`'s hand-written `Display` says as the module's refusal; it has no `source`",
    ),
    (
        "crates/domain/or-plugin/src/session.rs",
        "HostError::Guest",
        3,
        "wasmi's errors, which `HostError`'s hand-written `Display` says as the plugin's failure; it has no `source`",
    ),
    (
        "crates/domain/or-plugin/src/session.rs",
        "HostError::NotAModule",
        1,
        "wasmi's error, which `HostError`'s hand-written `Display` says as the module's refusal; it has no `source`",
    ),
    (
        "crates/domain/or-wardrobe/src/intake/gctproject.rs",
        "Error::Refused",
        2,
        "the zip's errors said with the entry they were reading",
    ),
    (
        "crates/domain/or-wardrobe/src/ops/slots.rs",
        "Error::Refused",
        1,
        "serde_json's error said with the rules file it was reading, which `Error::Json` would leave out",
    ),
    (
        "crates/domain/or-world-gta5/src/archetypes/world_collision.rs",
        "Unread::NotABound",
        1,
        "`Unread` derives `Clone` and `PartialEq`, which `or_io::Error` does not",
    ),
    (
        "crates/domain/or-world-gta5/src/authoring/execute.rs",
        "ExecError::Broken",
        1,
        "the prefab's refusal, said after `after the edit,` as every check that fails after an edit is",
    ),
    (
        "crates/domain/or-world-gta5/src/map/body.rs",
        "Unread::Unparsed",
        1,
        "`Unread` derives `Clone` and `PartialEq`, which a typed cause would also need",
    ),
    (
        "crates/domain/or-world-gta5/src/streaming/find/neutral.rs",
        "WorldError::Asked",
        1,
        "callers and tests match `Asked` whatever refused the question, and each title refuses it with its own type",
    ),
    (
        "crates/domain/or-world-gta5/src/streaming/world_forest/read.rs",
        "Unread::Unparsed",
        2,
        "`Unread` derives `Clone` and `PartialEq`, which a typed cause would also need",
    ),
    (
        "crates/domain/or-world-gta6/src/find.rs",
        "WorldError::Asked",
        1,
        "callers and tests match `Asked` whatever refused the question, and each title refuses it with its own type",
    ),
    (
        "crates/domain/or-world/src/fake.rs",
        "WorldError::Asked",
        1,
        "the fake world refuses a question as the titles do, as `Asked`",
    ),
    (
        "crates/foundation/or-update/src/lib.rs",
        "UpdateError::Unpack",
        1,
        "the zip's error said with the package it was unpacking",
    ),
    (
        "crates/io/or-gta6-shaders/src/dxil/mod.rs",
        "Refusal::Invalid",
        1,
        "`Refusal` derives `Clone`, `PartialEq` and `Eq`, which a typed cause would also need",
    ),
    (
        "crates/io/or-gta6-shaders/src/rdna/to_naga/driver.rs",
        "NotTranslated::Structure",
        1,
        "`NotTranslated` derives `Clone`, `PartialEq` and `Eq`, which a typed cause would also need",
    ),
    (
        "crates/io/or-gta6-shaders/src/rdna_bind/mod.rs",
        "Unbound::Invalid",
        1,
        "`Unbound` derives `Clone`, `PartialEq` and `Eq`, which a typed cause would also need",
    ),
    (
        "crates/io/or-io/src/asset.rs",
        "Error::NotAResource",
        1,
        "the cause is an `Error` of the same enum, which holding would make it recursive",
    ),
    (
        "crates/io/or-io/src/container/resource/compression.rs",
        "Error::CompressionFailed",
        2,
        "flate2's io::Error said as a compression failure, which `Error::Io` would say as a file's",
    ),
    (
        "crates/io/or-io/src/container/resource/compression.rs",
        "Error::DecompressionFailed",
        2,
        "flate2's io::Error said as a decompression failure, which `Error::Io` would say as a file's",
    ),
    (
        "crates/io/or-io/src/container/rpf/builder.rs",
        "Error::CompressionFailed",
        2,
        "flate2's io::Error said as a compression failure, which `Error::Io` would say as a file's",
    ),
    (
        "crates/io/or-io/src/container/rpf/crypto/cache.rs",
        "Error::KeysCacheInvalid",
        2,
        "bincode's error said with whether it was the encode or the decode",
    ),
    (
        "crates/io/or-io/src/container/rpf/crypto/extractor.rs",
        "Error::KeyExtractionFailed",
        2,
        "an io::Error reading the executable, said as the key extraction's failure",
    ),
    (
        "crates/io/or-io/src/container/rpf/crypto/magic.rs",
        "Error::KeyExtractionFailed",
        1,
        "an io::Error inflating the snapshot, said as the key extraction's failure",
    ),
    (
        "crates/io/or-io/src/container/rpf/oodle.rs",
        "Error::DecompressionFailed",
        1,
        "or-kraken's refusal said as Oodle's",
    ),
    (
        "crates/io/or-io/src/decl/file.rs",
        "Error::NotAResource",
        1,
        "the cause is an `Error` of the same enum, which holding would make it recursive",
    ),
    (
        "crates/io/or-io/src/gta5/formats.rs",
        "Error::NotAResource",
        1,
        "the cause is an `Error` of the same enum, which holding would make it recursive",
    ),
    (
        "crates/io/or-io/src/gta5/hdri.rs",
        "HdriError::BadHeader",
        2,
        "a ParseIntError said with which dimension it was",
    ),
    (
        "crates/io/or-io/src/gta5/retarget.rs",
        "Error::NotAResource",
        1,
        "the cause is an `Error` of the same enum, which holding would make it recursive",
    ),
    (
        "crates/io/or-io/src/gta6/headerless/write/navmesh_delete.rs",
        "NavDeleteError::ReadBack",
        2,
        "the reader's error as the reason the write does not read back, the same variant the comparisons after it fill with sentences",
    ),
    (
        "crates/io/or-io/src/gta6/map/grow/mod.rs",
        "MapGrowError::ReadBack",
        2,
        "the cause is a `MapGrowError` of the same enum, which holding would make it recursive",
    ),
    (
        "crates/io/or-io/src/gta6/map/grow/orphans.rs",
        "MapGrowError::ReadBack",
        1,
        "the cause is a `MapGrowError` of the same enum, which holding would make it recursive",
    ),
    (
        "crates/io/or-io/src/gta6/save/mod.rs",
        "SaveError::NotJson",
        3,
        "`SaveError` derives `Clone`, `PartialEq` and `Eq`, which serde_json's error does not",
    ),
    (
        "crates/io/or-io/src/gta6/slice_sources.rs",
        "TtpfError::Encode",
        1,
        "the slice reader's error said with the texture it was for",
    ),
    (
        "crates/io/or-io/src/meta/binary/pso/sections.rs",
        "MetaError::Other",
        2,
        "the reader's error said with the field it was reading, in the variant the binary readers share",
    ),
    (
        "crates/io/or-io/src/meta/binary/rbf/xml.rs",
        "MetaError::Other",
        1,
        "quick-xml's attribute error said as the RBF XML's, in the variant the binary readers share",
    ),
    (
        "crates/io/or-io/src/meta/binary/rbm/gta6.rs",
        "MetaError::Other",
        1,
        "the archive writer's `or_io::Error`, which `MetaError` holds no variant of",
    ),
    (
        "crates/io/or-io/src/meta/binary/rbm/gta6_grow_tree.rs",
        "MetaError::Other",
        1,
        "two refusals said as one sentence: why it was grown and why laying it out anew failed",
    ),
    (
        "crates/io/or-io/src/meta/binary/rbm/header.rs",
        "MetaError::Other",
        1,
        "the resource reader's error said with the header it was reading, in the variant the binary readers share",
    ),
    (
        "crates/io/or-io/src/meta/binary/rbm/reader.rs",
        "MetaError::Other",
        1,
        "the RSC7 reader's `or_io::Error` said with what it was reading, which `MetaError` holds no variant of",
    ),
    (
        "crates/io/or-io/src/meta/binary/rbm/schema.rs",
        "MetaError::Other",
        6,
        "the resource reader's error said with the schema record it was reading, in the variant the binary readers share",
    ),
    (
        "crates/io/or-io/src/meta/binary/rbm/writer.rs",
        "MetaError::Other",
        1,
        "the RSC7 writer's `or_io::Error` said as the reseal's, which `MetaError` holds no variant of",
    ),
    (
        "crates/io/or-io/src/meta/binary/synth/place.rs",
        "MetaError::Other",
        1,
        "a member's refusal said with the type and member it was placing",
    ),
    (
        "crates/io/or-io/src/meta/binary/synth/rbm_place.rs",
        "MetaError::Other",
        2,
        "a member's refusal said with the type and member it was placing, and the seal's `or_io::Error`, which `MetaError` holds no variant of",
    ),
    (
        "crates/io/or-io/src/meta/par_tree.rs",
        "MetaError::Other",
        1,
        "serde_json's error said as the parser dump's",
    ),
    (
        "crates/io/or-io/src/rdr2/texture.rs",
        "Error::NotAResource",
        1,
        "the cause is an `Error` of the same enum, which holding would make it recursive",
    ),
    (
        "crates/io/or-io/src/write/build.rs",
        "BuildError::Builder",
        1,
        "`BuildError` derives `Clone`, `PartialEq` and `Eq`, which the builder's error would also need",
    ),
    (
        "crates/io/or-media/src/awc.rs",
        "MediaError::Container",
        3,
        "`MediaError` derives `Clone`, `PartialEq` and `Eq`, which `or_io::Error` does not",
    ),
    (
        "crates/io/or-media/src/awc.rs",
        "MediaError::Decode",
        1,
        "`MediaError` derives `Clone`, `PartialEq` and `Eq`, which `or_io::Error` does not",
    ),
    (
        "crates/io/or-media/src/opus/blocks.rs",
        "MediaError::Encode",
        2,
        "`MediaError` derives `Clone`, `PartialEq` and `Eq`, which `or_io::Error` does not",
    ),
    (
        "crates/io/or-media/src/opus/mod.rs",
        "MediaError::Decode",
        3,
        "`MediaError` derives `Clone`, `PartialEq` and `Eq`, which a typed cause would also need",
    ),
    (
        "crates/io/or-media/src/opus/mod.rs",
        "MediaError::Encode",
        5,
        "`MediaError` derives `Clone`, `PartialEq` and `Eq`, which a typed cause would also need",
    ),
    (
        "crates/io/or-media/src/replace/from_xma.rs",
        "MediaError::Encode",
        1,
        "`MediaError` derives `Clone`, `PartialEq` and `Eq`, which `or_io::Error` does not",
    ),
    (
        "crates/io/or-media/src/replace/mod.rs",
        "MediaError::Encode",
        2,
        "`MediaError` derives `Clone`, `PartialEq` and `Eq`, which `or_io::Error` does not",
    ),
    (
        "crates/io/or-media/src/spectra.rs",
        "MediaError::Encode",
        2,
        "`MediaError` derives `Clone`, `PartialEq` and `Eq`, which `or_io::Error` does not",
    ),
    (
        "crates/runtime/or-renderer/src/context.rs",
        "RenderError::AdapterNotFound",
        1,
        "wgpu's error said as no adapter found, the one thing a caller does with it",
    ),
    (
        "crates/runtime/or-renderer/src/game_shaders/core/kept_dx12.rs",
        "Dx12CacheError::Hlsl",
        3,
        "naga's HLSL back end errors, in the variant that also says a written module had no entry point",
    ),
    (
        "crates/runtime/or-renderer/src/game_shaders/geometry/meshlets.rs",
        "MeshletError::Other",
        2,
        "`MeshletError` derives `Clone`, `PartialEq` and `Eq`, which io::Error does not",
    ),
    (
        "crates/runtime/or-renderer/src/game_shaders/trace/pass.rs",
        "PassError::ArenaRefit",
        1,
        "`PassError` derives `Clone`, `PartialEq` and `Eq`, which a typed cause would also need",
    ),
    (
        "crates/runtime/or-renderer/src/game_shaders/trace/pass.rs",
        "PassError::Worker",
        1,
        "`PassError` derives `Clone`, `PartialEq` and `Eq`, which a typed cause would also need",
    ),
];

/// Each `.map_err(|e| Variant(e.to_string()))` in `text`, and each `.map_err(|e| Variant(format!(…)))`
/// whose text holds `e`, by the variant it fills.
fn laundered(text: &str) -> Vec<String> {
    static START: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"\.map_err\(\s*\|\s*(\w+)\s*(?::[^|]*)?\|\s*((?:[A-Z]\w*::)*[A-Z]\w*)\(\s*",
        )
        .expect("the pattern compiles")
    });
    let mut found = Vec::new();
    if !text.contains(".map_err(") {
        return found;
    }
    for caught in START.captures_iter(text) {
        let (arg, variant) = (&caught[1], &caught[2]);
        let Some(whole) = caught.get(0).filter(|_| arg != "_") else {
            continue;
        };
        let rest = &text[whole.end()..];
        let closes = |after: &str| {
            let mut after = after.trim_start().chars();
            after.next() == Some(')') && after.as_str().trim_start().starts_with(')')
        };
        let text_of = rest
            .strip_prefix(arg)
            .and_then(|after| after.strip_prefix(".to_string()"))
            .is_some_and(closes);
        let formatted = rest.strip_prefix("format!(").is_some_and(|inner| {
            let end = closing(inner);
            end.is_some_and(|end| closes(&inner[end + 1..]) && names(&inner[..end], arg))
        });
        if text_of || formatted {
            found.push(variant.to_string());
        }
    }
    found
}

/// The byte at which the parenthesis open before `text` closes, past any string literal.
fn closing(text: &str) -> Option<usize> {
    let (mut depth, mut quoted, mut escaped) = (1usize, false, false);
    for (at, c) in text.char_indices() {
        match (quoted, c) {
            (true, _) if escaped => escaped = false,
            (true, '\\') => escaped = true,
            (true, '"') => quoted = false,
            (true, _) => {}
            (false, '"') => quoted = true,
            (false, '(') => depth += 1,
            (false, ')') => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether the arguments of a `format!` print `arg`: `{arg}` in its text, or `arg` given after it.
fn names(arguments: &str, arg: &str) -> bool {
    let word = |hay: &str| {
        (hay.match_indices(arg)).any(|(at, _)| {
            let before = hay[..at].chars().next_back();
            let after = hay[at + arg.len()..].chars().next();
            let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            !part(before) && before != Some('.') && !part(after)
        })
    };
    let Some((literal, given)) = arguments.strip_prefix('"').and_then(|a| {
        let end = closing_quote(a)?;
        Some((&a[..end], &a[end + 1..]))
    }) else {
        return false;
    };
    literal.contains(&format!("{{{arg}}}")) || literal.contains(&format!("{{{arg}:")) || word(given)
}

/// The byte of the quote that ends the string literal `text` is the inside of.
fn closing_quote(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(at),
            _ => {}
        }
    }
    None
}

#[test]
fn no_library_turns_a_typed_error_into_text() {
    let mut counts: std::collections::BTreeMap<(String, String), usize> = Default::default();
    for root in roots() {
        for path in rust_files(&root) {
            let rel = (path.strip_prefix(repo_root()).unwrap_or(&path))
                .to_string_lossy()
                .replace('\\', "/");
            if is_test_file(&rel) {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a source file reads");
            for variant in laundered(&text) {
                *counts.entry((rel.clone(), variant)).or_default() += 1;
            }
        }
    }
    let allowed = |file: &str, variant: &str| {
        (TEXT_ALLOWED.iter()).find(|(f, v, _, _)| *f == file && *v == variant)
    };
    let more: Vec<String> = (counts.iter())
        .filter(|((f, v), n)| allowed(f, v).is_none_or(|(_, _, most, _)| *n > most))
        .map(|((f, v), n)| format!("{f}: {v} ({n})"))
        .collect();
    assert!(
        more.is_empty(),
        "these turn a typed error into a variant's text; give the variant the error as its \
         `#[source]` or `#[from]` instead:\n{}",
        more.join("\n")
    );
    let fewer: Vec<String> = (TEXT_ALLOWED.iter())
        .filter(|(f, v, most, _)| counts.get(&(f.to_string(), v.to_string())) != Some(most))
        .map(|(f, v, most, _)| format!("{f}: {v} ({most} allowed)"))
        .collect();
    assert!(
        fewer.is_empty(),
        "these turn fewer typed errors into text than `TEXT_ALLOWED` says; lower or remove the \
         entry:\n{}",
        fewer.join("\n")
    );
}

#[test]
fn the_scan_finds_a_typed_error_turned_into_text() {
    let text = "a.map_err(|e| Error::Refused(e.to_string()))?;\n\
                b.map_err(|why: io::Error| Refused(why.to_string()));\n\
                c.map_err(|e| Error::Io(format!(\"{}: {e}\", path.display())))?;\n\
                d.map_err(|e| Error::Io(format!(\"{} (at {})\", e, at)))?;\n\
                e.map_err(|e| Error::Kept(format!(\"{name} is no {e:?}\")))?;\n\
                f.map_err(Error::Typed)?;\n\
                g.map_err(|_| Error::Said(\"no\".to_string()))?;\n\
                h.map_err(|e| Error::Said(format!(\"{name} names no set\")))?;\n\
                i.map_err(|e| Error::Said(format!(\"{}\", e.kind)))?;\n\
                j.map_err(|e| Error::Read { why: e.to_string() })?;\n\
                k.map_err(|e| e.to_string())?;\n";
    assert_eq!(
        laundered(text),
        [
            "Error::Refused",
            "Refused",
            "Error::Io",
            "Error::Io",
            "Error::Kept",
            "Error::Said"
        ]
    );
}

//! The files of a build read back by the path each has in the plan, whatever the build is: a folder, a pack or a package.
//!
//! A kind of content checks what only it knows of what a build wrote (the clothing engine reads
//! its metadata back) and must not care whether the file is loose, inside the archives of a
//! singleplayer DLC or inside the zip of an `.oiv`.

use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use or_io::container::rpf::RpfArchive;
use or_title::oiv::{OivError, PackageReader, CONTENT};

use crate::container::OutputKind;
use crate::dlc::{archive_of, PACK};
use crate::oiv::{pack_root, EXTENSION, PACKS};
use crate::plan::Plan;

/// Why a build, or a file of it, cannot be read back.
#[derive(Debug, thiserror::Error)]
pub enum BuiltError {
    /// The `dlc.rpf` does not open as an archive.
    #[error("{}: {source}", path.display())]
    Archive {
        path: PathBuf,
        #[source]
        source: or_io::Error,
    },
    /// The `.oiv` does not open as a package.
    #[error("{}: {source}", path.display())]
    Package {
        path: PathBuf,
        #[source]
        source: OivError,
    },
    #[error("{} holds no {PACK} and no .{EXTENSION} package", .0.display())]
    NoPack(PathBuf),
    #[error("{} is not a folder a build wrote: it holds no {}, no {PACK} and no .{EXTENSION} package", .0.display(), crate::plan::MANIFEST)]
    NotBuilt(PathBuf),
    #[error("`{0}` is not in the archive")]
    NotInArchive(String),
    #[error("`{path}`: {source}")]
    Entry {
        path: String,
        #[source]
        source: or_io::Error,
    },
    #[error("`{path}`: {source}")]
    PackageEntry {
        path: String,
        #[source]
        source: OivError,
    },
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// What the caller handed each file to refused it.
    #[error("{0}")]
    Each(String),
}

/// What a build wrote, read by the path a file has in its plan.
pub trait BuiltFiles {
    /// The bytes of the file at `path`, or why they cannot be read.
    fn read(&self, path: &str) -> Result<Vec<u8>, BuiltError>;
}

/// A resource written as a folder: `path` is below it.
pub struct Folder<'a>(pub &'a Path);

impl BuiltFiles for Folder<'_> {
    fn read(&self, path: &str) -> Result<Vec<u8>, BuiltError> {
        let path = self.0.join(path);
        std::fs::read(&path).map_err(|source| BuiltError::Io { path, source })
    }
}

/// The `dlc.rpf` of a build, with the archives inside it opened once each.
struct Pack {
    root: RpfArchive,
    inside: Mutex<HashMap<String, Arc<RpfArchive>>>,
}

impl Pack {
    fn read_in(&self, held: &str, archive: &RpfArchive, path: &str) -> Result<Vec<u8>, BuiltError> {
        if let Some(nested) = archive_of(path) {
            let whole = if held.is_empty() {
                nested.to_string()
            } else {
                format!("{held}/{nested}")
            };
            let opened = self.opened(&whole, archive, nested)?;
            return self.read_in(&whole, &opened, &path[nested.len() + 1..]);
        }
        read_node(archive, path)
    }

    fn opened(
        &self,
        whole: &str,
        archive: &RpfArchive,
        nested: &str,
    ) -> Result<Arc<RpfArchive>, BuiltError> {
        let mut held = self.inside.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(opened) = held.get(whole) {
            return Ok(opened.clone());
        }
        let bytes = read_node(archive, nested)?;
        let opened = RpfArchive::from_bytes(bytes).map_err(|source| BuiltError::Entry {
            path: whole.to_string(),
            source,
        })?;
        let opened = Arc::new(opened);
        held.insert(whole.to_string(), opened.clone());
        Ok(opened)
    }
}

impl BuiltFiles for Pack {
    fn read(&self, path: &str) -> Result<Vec<u8>, BuiltError> {
        self.read_in("", &self.root, path)
    }
}

/// The bytes of the file `path` of `archive`; the archive lower-cases every name it stores.
fn read_node(archive: &RpfArchive, path: &str) -> Result<Vec<u8>, BuiltError> {
    let wanted = path.to_lowercase();
    let node = (archive.nodes.iter())
        .filter(|node| !node.is_dir())
        .find(|node| {
            node.path()
                .replace('\\', "/")
                .trim_start_matches('/')
                .eq_ignore_ascii_case(&wanted)
        })
        .ok_or_else(|| BuiltError::NotInArchive(path.to_string()))?;
    archive
        .read_entry(node.entry_index())
        .map_err(|source| BuiltError::Entry {
            path: path.to_string(),
            source,
        })
}

/// The `.oiv` of a build.
struct Package {
    reader: Mutex<PackageReader<BufReader<std::fs::File>>>,
    /// Where it installs a pack it adds: the paths of that pack are read below it.
    root: Option<String>,
}

impl BuiltFiles for Package {
    fn read(&self, path: &str) -> Result<Vec<u8>, BuiltError> {
        let mut reader = self.reader.lock().unwrap_or_else(PoisonError::into_inner);
        let packed = self.root.as_ref().map(|root| format!("{root}/{path}"));
        match packed.map(|at| reader.read(&at)) {
            Some(Ok(bytes)) => Ok(bytes),
            _ => reader
                .read(path)
                .map_err(|source| BuiltError::PackageEntry {
                    path: path.to_string(),
                    source,
                }),
        }
    }
}

/// The files of the build of `plan` that is in `folder`, opened as the kind of build it is.
pub fn built_files(plan: &Plan, folder: &Path) -> Result<Box<dyn BuiltFiles>, BuiltError> {
    match plan.kind {
        OutputKind::SingleplayerDlc => {
            let path = folder.join(PACK);
            let root =
                RpfArchive::open(&path).map_err(|source| BuiltError::Archive { path, source })?;
            Ok(Box::new(Pack {
                root,
                inside: Mutex::default(),
            }))
        }
        OutputKind::OivPackage => {
            let path = folder.join(format!("{}.{EXTENSION}", plan.resource));
            let reader = open_package(&path)?;
            Ok(Box::new(Package {
                reader: Mutex::new(reader),
                root: plan
                    .dlclist_entry
                    .as_ref()
                    .map(|_| pack_root(&plan.resource)),
            }))
        }
        _ => Ok(Box::new(OwnedFolder(folder.to_path_buf()))),
    }
}

/// A resource folder that is held by the box rather than borrowed.
struct OwnedFolder(PathBuf);

impl BuiltFiles for OwnedFolder {
    fn read(&self, path: &str) -> Result<Vec<u8>, BuiltError> {
        Folder(&self.0).read(path)
    }
}

/// The `.oiv` at `path`, opened.
fn open_package(path: &Path) -> Result<PackageReader<BufReader<std::fs::File>>, BuiltError> {
    let file = std::fs::File::open(path).map_err(|source| BuiltError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    PackageReader::new(BufReader::new(file)).map_err(|source| BuiltError::Package {
        path: path.to_path_buf(),
        source,
    })
}

/// What a built pack or package is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltKind {
    /// A `dlc.rpf`.
    Dlc,
    /// An `.oiv`.
    Oiv,
}

/// What `unpack` hands each file to: its path, whether it is the pack's, and its bytes.
pub type Each<'a> = dyn FnMut(&str, bool, Vec<u8>) -> Result<(), BuiltError> + 'a;

/// Hand every file of the archive `archive` (held at `prefix` in the pack) to `each`, the archives inside it opened.
///
/// ⚠ An archive that does not open is handed over as the file it is, so nothing in it is lost without being named.
fn walk(archive: &RpfArchive, prefix: &str, each: &mut Each) -> Result<(), BuiltError> {
    for node in archive.nodes.iter().filter(|node| !node.is_dir()) {
        let name = node.path().replace('\\', "/");
        let name = name.trim_start_matches('/');
        let path = match prefix.is_empty() {
            true => name.to_string(),
            false => format!("{prefix}/{name}"),
        };
        let bytes = match archive.read_entry(node.entry_index()) {
            Ok(bytes) => bytes,
            Err(source) => return Err(BuiltError::Entry { path, source }),
        };
        if name.to_ascii_lowercase().ends_with(".rpf") {
            if let Ok(inner) = RpfArchive::from_bytes(bytes.clone()) {
                walk(&inner, &path, each)?;
                continue;
            }
        }
        each(&path, true, bytes)?;
    }
    Ok(())
}

/// The path of a file of a package inside the pack the package adds, none for a file that is not the pack's.
fn inside_pack(installed: &str) -> Option<&str> {
    let (_, rest) = installed
        .strip_prefix(PACKS)?
        .strip_prefix('/')?
        .split_once('/')?;
    rest.strip_prefix(&format!("{PACK}/"))
}

/// Hand every file of a built pack to `each`, one at a time: `built` is a `dlc.rpf`, an `.oiv`, or the folder that holds one.
///
/// A file of a `dlc.rpf` is the pack's, by the path it has in the pack with the archives it is in joined by `/`. A file of an
/// `.oiv` is the pack's when the package installs it inside the `dlc.rpf` it adds, and then its path is the pack's own;
/// any other file is told by the path it installs to. The manifest is no file.
pub fn unpack(built: &Path, each: &mut Each) -> Result<BuiltKind, BuiltError> {
    let file = if built.is_dir() {
        let found = |ext: &str| {
            let mut names: Vec<PathBuf> = std::fs::read_dir(built)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)))
                .collect();
            names.sort();
            names.into_iter().next()
        };
        let pack = built.join(PACK);
        match (pack.is_file(), found(EXTENSION)) {
            (true, _) => pack,
            (false, Some(package)) => package,
            (false, None) => return Err(BuiltError::NoPack(built.to_path_buf())),
        }
    } else {
        built.to_path_buf()
    };
    let is_package = file
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case(EXTENSION));
    if !is_package {
        let root = match RpfArchive::open(&file) {
            Ok(root) => root,
            Err(source) => return Err(BuiltError::Archive { path: file, source }),
        };
        walk(&root, "", each)?;
        return Ok(BuiltKind::Dlc);
    }
    let mut reader = open_package(&file)?;
    let prefix = format!("{CONTENT}/");
    for entry in reader.entries() {
        let Some(installed) = entry
            .strip_prefix(&prefix)
            .filter(|p| !p.is_empty() && !p.ends_with('/'))
        else {
            continue;
        };
        let bytes = reader
            .read(installed)
            .map_err(|source| BuiltError::PackageEntry {
                path: installed.to_string(),
                source,
            })?;
        match inside_pack(installed) {
            Some(path) => each(path, true, bytes)?,
            None => each(installed, false, bytes)?,
        }
    }
    Ok(BuiltKind::Oiv)
}

//! Why a GTA VI file did not go out to the interchange scene, a glTF did not come back in, or an export did not run.

use std::fmt::Display;
use std::path::PathBuf;

use or_interchange::gltf::read::ReadError;
use or_io::container::rpf::Rpf9ScanError;
use or_io::gta6::anim::AnimError;
use or_io::gta6::headerless::{GeometryReplaceError, GeometryWriteError, HeaderlessError};
use or_io::gta6::ttpf::TtpfError;

/// Why an export, a replace or a bulk run of GTA VI's files was refused or failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("read({}): {source}", path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("read_dir({}): {source}", path.display())]
    ReadDir {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to create {}: {source}", path.display())]
    CreateDir {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{0}")]
    Format(#[from] or_io::Error),
    #[error("{0}")]
    Scan(#[from] Rpf9ScanError),
    #[error("{0}")]
    Headerless(#[from] HeaderlessError),
    #[error("{0}")]
    GeometryWrite(#[from] GeometryWriteError),
    #[error("{0}")]
    GeometryReplace(#[from] GeometryReplaceError),
    #[error("{0}")]
    Anim(#[from] AnimError),
    #[error("{0}")]
    Pack(#[from] TtpfError),
    #[error("{0}")]
    Gltf(#[from] ReadError),
    /// What failed of one file, geometry or part, which `at` names.
    #[error("{at}: {source}")]
    At { at: String, source: Box<Error> },
    #[error("the dictionary holds no drawable under {0:#010X}")]
    NoDrawableUnder(u32),
    #[error("this is a dictionary: --entry <code> names the drawable")]
    EntryNeeded,
    #[error("--entry names a dictionary's drawable; this is none")]
    NotADictionary,
    #[error("this body is no drawable, fragment or dictionary")]
    NoDrawable,
    /// What the input states that this refuses, said as the sentence a person reads.
    #[error("{0}")]
    Refused(String),
}

impl Error {
    /// `source`, said of what `at` names.
    pub(crate) fn at(at: impl Display, source: impl Into<Error>) -> Self {
        Self::At {
            at: at.to_string(),
            source: Box::new(source.into()),
        }
    }
}

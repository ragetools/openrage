//! GTA VI's shader programs to naga IR: the DXIL front end, the native-code front end and its
//! binder, and the passes of a frame translated for a renderer.

pub mod dxil;
pub mod frame_pass;
pub mod program;
pub mod rdna;
pub mod rdna_bind;
pub mod rdna_cache;
pub mod rdna_corpus;
pub mod shading_pass;

use dxil::container::ContainerError;
use or_io::gta5::shaders::sgd5::Sgd5Error;
use rdna::link::LinkError;
use rdna_bind::shading::Unfed;
use rdna_bind::walk_file::{WalkError, NO_WGSL_OF_A_QUERY};
use rdna_bind::Unbound;

/// Why a GTA VI program, stage or pass is not translated, lowered or written.
#[derive(Debug, thiserror::Error)]
pub enum ShaderError {
    #[error("the container holds no effect {0}")]
    NoEffect(String),
    /// `pass` names the pass sought: `3 of TiledLighting`, `that bakes Falloff`.
    #[error("{effect} has no pass {pass}")]
    NoPass { effect: &'static str, pass: String },
    #[error("the container holds no program {0}")]
    NoProgram(String),
    #[error("it is no compute program")]
    NotCompute,
    #[error("program `{name}` states a {len}-byte stream, past the {max} bytes one is read to")]
    StreamTooLong {
        name: String,
        len: usize,
        max: usize,
    },
    #[error(transparent)]
    Inflate(#[from] Sgd5Error),
    #[error(transparent)]
    Container(#[from] ContainerError),
    #[error(transparent)]
    Unbound(#[from] Unbound),
    #[error(transparent)]
    Unfed(#[from] Unfed),
    #[error(transparent)]
    Link(#[from] LinkError),
    /// A refusal of one stage of a pass: `vertex`, `pixel`, `mesh`, `compute`, or `pass` for the two linked.
    #[error("{stage} program: {source}")]
    Stage {
        stage: &'static str,
        #[source]
        source: Box<ShaderError>,
    },
    /// A lowering the kept translations hold as refused; `name` is the word a census counts by.
    #[error("{message}")]
    Refused { name: String, message: String },
    /// Why a lighting stage is not held to the pixels of its kind.
    #[error("{0}")]
    Unguarded(&'static str),
    /// Why an array of textures is left an array.
    #[error("{0}")]
    Unplain(&'static str),
    #[error("the stage holds {found} loops where {judged} were judged")]
    Loops { found: usize, judged: usize },
    #[error("{}", NO_WGSL_OF_A_QUERY)]
    RayQuery,
    #[error(transparent)]
    Invalid(Box<naga::valid::ValidationError>),
    #[error(transparent)]
    Wgsl(#[from] naga::back::wgsl::Error),
    #[error(transparent)]
    Walk(#[from] WalkError),
}

impl ShaderError {
    /// `why`, as the refusal of the stage `stage` of a pass.
    pub fn stage(stage: &'static str, why: impl Into<ShaderError>) -> Self {
        Self::Stage {
            stage,
            source: Box::new(why.into()),
        }
    }

    /// What naga's validator said of a module.
    pub fn invalid(why: naga::WithSpan<naga::valid::ValidationError>) -> Self {
        Self::Invalid(Box::new(why.into_inner()))
    }
}

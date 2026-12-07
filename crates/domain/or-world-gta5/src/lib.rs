//! GTA V's world, for the Legacy and the Enhanced game: its model of what a `.ymap` places and a `.ytyp` declares, its index of an
//! install with the catalogue, the tables and the search over it, and the same world behind the world contract: its title, an
//! opened install over the mount, its index through the kept file every title shares, its map bodies and interiors with their
//! lights and occluders, and its models and textures by the name of their archetype.
//!
//! ⚠ **The model copies no tree**, [`scenario`](map::scenario) apart. `or_io::meta` reads a map and a type file into a value tree, and every
//! type of the model is a borrow over the `MetaInstance` the reader produced, so there is no second model that could disagree
//! with the file and nothing to lose on the way back out. The write path edits the tree itself and re-encodes it against the
//! layout the file arrived with.
//!
//! ⚠ **The model keys on no field's spelling**, which depends on whether a gitignored schema snapshot is staged: the same field
//! is `entities` on one machine and `0xCCAB9307` on another. [`field`](map::field) reads by the number both spellings stand for, and [`keys`](map::keys)
//! holds those numbers as compile-time hashes of their own names.
//!
//! ⚠ A map is keyed by its row of the linked index behind the contract, and by its name in the world index and the forest.

pub mod archetypes;
pub mod authoring;
pub mod map;
pub mod streaming;

#[cfg(any(test, feature = "made-up"))]
pub mod test_fixtures;

pub use archetypes::archetype_assets::{ArchetypeAssetIndex, ArchetypeAssets, DependencyReason};
pub use archetypes::catalogue::{Catalogue, Kind, Located};
pub use archetypes::contents::ModelContents;
pub use archetypes::map_types::{
    Archetype, ArchetypeKind, AssetType, Bounds, EntitySet, Interior, MapTypes, Portal, Room,
};
pub use archetypes::model_catalogue::ModelCatalogue;
pub use archetypes::models::{Bound, DrawnBy, Material, Materials, NoModel, Opened, Outcome, BOX};
pub use archetypes::tables::InstallTables;
pub use archetypes::textures::{NoTexture, EMBEDDED};
pub use archetypes::vehicles::VehicleCatalogue;
pub use archetypes::world_collision::WorldCollision;
pub use archetypes::ArchetypeIndex;
pub use authoring::plan::{Edit, Plan, PlanProblem};
pub use authoring::validate::Problem;
pub use map::beside::Beside;
pub use map::body::{Body, BOXED_UNDECLARED, BOXED_UNNAMED, WORDS};
pub use map::content_flags::{ContentFlags, Divergence};
pub use map::extension::{Extension, ExtensionKind};
pub use map::extents::Extents;
pub use map::group::{GroupProblem, MapGroup};
pub use map::map_data::{
    BoxOccluder, CarGenerator, DistantLodLight, DistantLodLights, Entity, GrassBatch, LodLight,
    LodLights, MapData, TimeCycleModifier,
};
pub use map::named::{entity_of_address, model_search, Addressed, EDIT_LABELS};
pub use map::transform::Placement;
pub use streaming::index::{linked, Holding, Linked, RULES};
pub use streaming::install::Gta5World;
pub use streaming::manifest::{Manifest, StatedDependencies};
pub use streaming::placement::{PlacementIndex, Watch};
pub use streaming::state::{Delta, Gate, StateGroup, StateGroups, WorldState};
pub use streaming::title::{Gta5Title, ENHANCED, LEGACY, LEVEL, MODE, MULTIPLAYER, STORY, TITLE};
pub use streaming::world_forest::WorldForest;
pub use streaming::world_index::{MountedWorld, WorldIndex, WorldSource};

/// Whether a value tree is one of the two world roots.
pub fn is_world_root(inst: &or_io::meta::MetaInstance) -> bool {
    map::field::is_type(inst, map::keys::types::C_MAP_DATA)
        || map::field::is_type(inst, map::keys::types::C_MAP_TYPES)
}

/// A map or archetype name, or the number it hashes to when the name is unrecoverable.
///
/// ⚠ Most map and archetype names in an install do not survive as strings, so
/// a tool that only took names could not address most of the world.
pub fn name_or_hash(text: &str) -> u32 {
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        if hex.len() == 8 {
            if let Ok(hash) = u32::from_str_radix(hex, 16) {
                return hash;
            }
        }
    }
    or_io::string_hash(text.as_bytes())
}

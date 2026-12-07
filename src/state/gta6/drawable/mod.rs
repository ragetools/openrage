pub(crate) mod constant_types;
pub(crate) mod edit;
pub(crate) mod effect_facts;
pub(crate) mod effects;
pub(crate) mod export;
pub(crate) mod filters;
pub(crate) mod fragment;
pub(crate) mod fragment_records;
pub(crate) mod gltf_import;
pub(crate) mod head;
pub(crate) mod material_declared;
pub(crate) mod material_layout;
pub(crate) mod meshes;
pub(crate) mod morph;
pub(crate) mod selected;
pub(crate) mod shaders;
pub(crate) mod shown;
pub(crate) mod summaries;
pub(crate) mod weapon_parts;

/// Per-instance drawable, shader, ped, and terrain caches owned by
/// [`crate::state::gta6::session::Gta6Session`].
#[derive(Clone, Default)]
pub(crate) struct DrawableSession {
    install_read: effects::InstallReadCache,
    heads: head::HeadsCache,
    weapon_parts: weapon_parts::WeaponPartsCache,
    gltf_imports: gltf_import::GltfImportsCache,
    shaders: shaders::ShadersCache,
    global_textures: shaders::global_textures::GlobalTexturesCache,
    layer_index: shaders::layer_index::LayerIndexCache,
    terrain_tile: shaders::terrain_tile::TerrainTileCache,
    timecycle: shaders::timecycle::TimecycleCache,
    ped_assets: shaders::ped_assets::PedAssetsCache,
    skin_tones: shaders::ped_assets::skin_tones::SkinTonesCache,
}

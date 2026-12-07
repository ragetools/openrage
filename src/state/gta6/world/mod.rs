pub(crate) mod map;
pub(crate) mod map_edit;
pub(crate) mod view;
pub(crate) mod world_edit;
pub(crate) mod world_fits;

/// Per-instance GTA VI world, map, and viewer state owned by
/// [`crate::state::gta6::session::Gta6Session`].
#[derive(Clone, Default)]
pub(crate) struct WorldSession {
    world: view::WorldCache,
    fill: view::fill::FillCache,
    viewer: view::worldview::ViewerCache,
    entity_job: map::entity::EntityJobCache,
    map: map::MapCache,
    links: map::links::LinksCache,
}

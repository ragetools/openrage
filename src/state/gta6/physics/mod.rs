pub(crate) mod bound;
pub(crate) mod bound_vertex;
pub(crate) mod collision_edit;
pub(crate) mod navmesh;
pub(crate) mod navmesh_delete;
pub(crate) mod navmesh_edit;
pub(crate) mod physics_edit;

/// Per-instance physics and navmesh caches owned by [`crate::state::gta6::session::Gta6Session`].
#[derive(Clone, Default)]
pub(crate) struct PhysicsSession {
    navmesh: navmesh::NavMeshCache,
    navmesh_delete: navmesh_delete::NavMeshDeleteCache,
    bound_reshape: physics_edit::bound_reshape::BoundReshapeCache,
}

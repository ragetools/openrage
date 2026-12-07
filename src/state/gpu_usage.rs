//! What the viewport holds on the GPU, as the render bridge publishes it each frame.

/// What the viewport holds on the GPU, published to the state for the Statistics panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuUsage {
    pub texture_bytes: usize,
    pub buffer_bytes: usize,
    pub target_bytes: usize,
    pub thumbnail_bytes: usize,
    pub line_buffer_bytes: usize,
    pub particle_instance_bytes: usize,
    pub uniform_buffer_bytes: usize,
    pub default_texture_bytes: usize,
    pub driver: DriverObjects,
}

/// What wgpu reports: a count for each kind of its own objects, which it gives no size, and what
/// its allocator holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DriverObjects {
    pub render_pipelines: usize,
    pub compute_pipelines: usize,
    pub shader_modules: usize,
    pub bind_groups: usize,
    pub bind_group_layouts: usize,
    pub pipeline_layouts: usize,
    pub samplers: usize,
    /// The bytes the backend's allocator handed out for buffers and textures and the memory it
    /// reserved for them, where the backend keeps a report.
    pub allocator: Option<(u64, u64)>,
}

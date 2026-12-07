//! A `wgpu` device with no window, for the self-check, the shots, the photo runs and the
//! Wardrobe catalogue.

/// A `RenderBridge` over a `wgpu` device with no surface behind it.
pub(crate) fn bridge() -> Result<super::RenderBridge, String> {
    let (device, queue) = gpu()?;
    let hardware = device.adapter_info().device_type != wgpu::DeviceType::Cpu;
    Ok(
        super::RenderBridge::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb)
            .with_hardware_adapter(hardware),
    )
}

/// A `wgpu` device and queue with no surface behind them.
pub(crate) fn gpu() -> Result<(std::sync::Arc<wgpu::Device>, std::sync::Arc<wgpu::Queue>), String> {
    use std::sync::Arc;

    // `WGPU_BACKEND` picks the backend, so the same frames are drawn through each one a machine has.
    let instance = wgpu::Instance::new(or_renderer::instance::with_dxc(wgpu::InstanceDescriptor {
        backends: or_renderer::instance::backends_from_env().map_err(|e| e.to_string())?,
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    }));
    let adapter = or_renderer::instance::headless_adapter(&instance).map_err(|e| e.to_string())?;
    tracing::info!(backend = ?adapter.get_info().backend, adapter = %adapter.get_info().name, "a headless device");

    let adapter_features = adapter.features();
    let mut required_features = wgpu::Features::empty();
    if adapter_features.contains(wgpu::Features::CLIP_DISTANCES) {
        required_features |= wgpu::Features::CLIP_DISTANCES;
    }
    for wanted in [
        wgpu::Features::TEXTURE_COMPRESSION_BC,
        wgpu::Features::INDIRECT_FIRST_INSTANCE,
        // The stages of a frame on the device, which a shots script's `world perf` reads.
        or_renderer::gpu_timer::FEATURES,
    ] {
        if adapter_features.contains(wanted) {
            required_features |= wanted;
        }
    }
    let mut required_limits = wgpu::Limits::default();
    required_limits.max_bind_groups = required_limits.max_bind_groups.max(5);
    // A GTA VI drawable's own programs bind arrays of textures and more buffers than a device gives unasked
    required_features |= or_renderer::game_shaders::meshlets::device_needs(
        adapter_features,
        &adapter.limits(),
        &mut required_limits,
    );
    // A world's materials are bound as one table where the device binds an array of textures
    required_features |=
        or_renderer::world::device_needs(adapter_features, &adapter.limits(), &mut required_limits);
    let (query_features, experimental_features) =
        or_renderer::game_shaders::trace::query::aided_device_needs(&adapter, &mut required_limits);
    required_features |= query_features;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("OpenRage headless device"),
        required_features,
        required_limits,
        experimental_features,
        memory_hints: wgpu::MemoryHints::Performance,
        trace: wgpu::Trace::Off,
    }))
    .map_err(|e| format!("could not create a headless device: {e}"))?;

    Ok((Arc::new(device), Arc::new(queue)))
}

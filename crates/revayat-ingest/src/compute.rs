//! Safe, bounded acceleration of RGBA operations. CPU mode never creates an instance.
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Duration;
use wgpu::{self as w, BufferUsages as U, util::DeviceExt};

static GPU: OnceLock<Result<Mutex<Gpu>, String>> = OnceLock::new();

pub fn enable_gpu() -> Result<(), &'static str> {
    GPU.set(
        std::panic::catch_unwind(Gpu::open)
            .unwrap_or_else(|_| Err("graphics driver failed to initialize".into()))
            .map(Mutex::new),
    )
    .map_err(|_| "device already selected")?;
    if let Some(Err(reason)) = GPU.get() {
        eprintln!("GPU unavailable, using CPU: {reason}");
    }
    Ok(())
}

struct Gpu {
    device: w::Device,
    queue: w::Queue,
    pipeline: w::ComputePipeline,
    failed: bool,
}

impl Gpu {
    fn open() -> Result<Self, String> {
        let instance = w::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions {
            power_preference: w::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        if !matches!(
            info.device_type,
            w::DeviceType::DiscreteGpu | w::DeviceType::IntegratedGpu | w::DeviceType::VirtualGpu
        ) {
            return Err("no hardware GPU".into());
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|e| e.to_string())?;
        let scope = device.push_error_scope(w::ErrorFilter::Validation);
        let module = device.create_shader_module(w::include_wgsl!("scan.wgsl"));
        let pipeline = device.create_compute_pipeline(&w::ComputePipelineDescriptor {
            label: Some("Revayat scan"),
            layout: None,
            module: &module,
            entry_point: Some("scan"),
            compilation_options: Default::default(),
            cache: None,
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(e.to_string());
        }
        eprintln!(
            "GPU for scan and render pixels: {} ({:?})",
            info.name, info.backend
        );
        Ok(Self {
            device,
            queue,
            pipeline,
            failed: false,
        })
    }

    fn execute(&self, rgba: &mut [u8], mode: u32) -> Option<usize> {
        let buffer = |contents: &[u8], usage| {
            self.device
                .create_buffer_init(&w::util::BufferInitDescriptor {
                    label: None,
                    contents,
                    usage,
                })
        };
        let pixels = buffer(rgba, U::STORAGE | U::COPY_SRC);
        let count = buffer(&[0; 4], U::STORAGE | U::COPY_SRC);
        let param = buffer(&mode.to_le_bytes(), U::UNIFORM);
        let entries = [&pixels, &count, &param]
            .into_iter()
            .enumerate()
            .map(|(i, b)| w::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect::<Vec<_>>();
        let group = self.device.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let size = if mode == 0 { 4 } else { 4 + rgba.len() as u64 };
        let read = self.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size,
            usage: U::COPY_DST | U::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((rgba.len() as u32).div_ceil(512), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&count, 0, &read, 0, 4);
        if mode != 0 {
            encoder.copy_buffer_to_buffer(&pixels, 0, &read, 4, size - 4);
        }
        let index = self.queue.submit([encoder.finish()])?;
        let (tx, rx) = mpsc::channel();
        read.map_async(w::MapMode::Read, .., move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(w::PollType::Wait {
                submission_index: Some(index),
                timeout: Some(Duration::from_secs(10)),
            })
            .ok()?;
        rx.try_recv().ok()?.ok()?;
        let view = read.slice(..).get_mapped_range().ok()?;
        let value = u32::from_le_bytes(view[..4].try_into().ok()?);
        if mode != 0 {
            rgba.copy_from_slice(&view[4..]);
        }
        Some(value as usize)
    }
}

// Commit each tile only after a successful readback. The CPU can repeat these operations.
pub(crate) fn run(rgba: &mut [u8], mode: u32) -> Option<usize> {
    let mut gpu = GPU.get()?.as_ref().ok()?.lock().ok()?;
    if gpu.failed {
        return None;
    }
    let result = run_tiles(rgba, 16 * 1024 * 1024, |tile| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gpu.execute(tile, mode)))
            .ok()
            .flatten()
    });
    if result.is_none() {
        gpu.failed = true;
        eprintln!("GPU dispatch or readback failed, using CPU");
    }
    result
}

pub(crate) fn run_tiles(
    rgba: &mut [u8],
    tile_bytes: usize,
    mut execute: impl FnMut(&mut [u8]) -> Option<usize>,
) -> Option<usize> {
    rgba.chunks_mut(tile_bytes)
        .try_fold(0, |total, tile| execute(tile).map(|count| total + count))
}

/// A false result can leave completed tiles composited. The CPU can safely replay all pixels.
pub fn composite_white(image: &mut image::RgbaImage) -> bool {
    run(image.as_mut(), 1).is_some()
}

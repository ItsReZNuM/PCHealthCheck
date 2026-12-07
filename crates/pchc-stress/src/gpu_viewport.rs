use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

#[cfg(target_os = "windows")]
use winit::platform::windows::EventLoopBuilderExtWindows;

/// Spawns a native `winit` + `wgpu` 3D animated shader viewport on a dedicated OS thread
/// for visual GPU stress verification without blocking the Tauri main event loop.
pub fn spawn_gpu_stress_viewport(
    duration_secs: u64,
    intensity: u32,
    paused: Arc<AtomicBool>,
    cancel: CancellationToken,
    frames_counter: Arc<AtomicU64>,
) -> std::thread::JoinHandle<Result<(), String>> {
    std::thread::spawn(move || {
        let mut builder = EventLoop::builder();
        #[cfg(target_os = "windows")]
        builder.with_any_thread(true);
        let event_loop = builder
            .build()
            .map_err(|e| format!("Failed to create winit event loop: {e}"))?;
        event_loop.set_control_flow(ControlFlow::Poll);

        let mut app = StressViewportApp {
            window: None,
            gpu: None,
            start: Instant::now(),
            duration: Duration::from_secs(duration_secs.max(1)),
            intensity: intensity.max(1),
            paused,
            cancel,
            frames_counter,
        };
        event_loop
            .run_app(&mut app)
            .map_err(|e| format!("winit event loop failed: {e}"))
    })
}

struct GpuViewportState {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

struct StressViewportApp {
    window: Option<Arc<Window>>,
    gpu: Option<GpuViewportState>,
    start: Instant,
    duration: Duration,
    intensity: u32,
    paused: Arc<AtomicBool>,
    cancel: CancellationToken,
    frames_counter: Arc<AtomicU64>,
}

impl ApplicationHandler for StressViewportApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("PCHC Native 3D GPU Stress Viewport (wgpu)")
            .with_inner_size(LogicalSize::new(960.0, 600.0));
        let Ok(win) = event_loop.create_window(attrs) else {
            event_loop.exit();
            return;
        };
        let win_arc = Arc::new(win);
        if let Ok(gpu_state) = init_wgpu_for_window(Arc::clone(&win_arc)) {
            self.gpu = Some(gpu_state);
            self.window = Some(win_arc);
        } else {
            event_loop.exit();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.cancel.cancel();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(gpu) = self.gpu.as_mut()
                    && size.width > 0
                    && size.height > 0
                {
                    gpu.config.width = size.width;
                    gpu.config.height = size.height;
                    gpu.surface.configure(&gpu.device, &gpu.config);
                }
            }
            WindowEvent::RedrawRequested => {
                if self.cancel.is_cancelled() || self.start.elapsed() >= self.duration {
                    event_loop.exit();
                    return;
                }
                if !self.paused.load(Ordering::Relaxed)
                    && let Some(gpu) = self.gpu.as_ref()
                {
                    render_stress_frame(gpu, self.start.elapsed().as_secs_f32(), self.intensity);
                    self.frames_counter.fetch_add(1, Ordering::Relaxed);
                }
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.cancel.is_cancelled() || self.start.elapsed() >= self.duration {
            event_loop.exit();
            return;
        }
        if let Some(w) = self.window.as_ref() {
            w.request_redraw();
        }
    }
}

fn init_wgpu_for_window(window: Arc<Window>) -> Result<GpuViewportState, String> {
    let instance = wgpu::Instance::default();
    let surface = instance
        .create_surface(Arc::clone(&window))
        .map_err(|e| format!("create_surface failed: {e}"))?;
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .ok_or_else(|| "No wgpu adapter available".to_string())?;

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("pchc_stress_viewport"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .map_err(|e| format!("request_device failed: {e}"))?;

    let size = window.inner_size();
    let caps = surface.get_capabilities(&adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .unwrap_or(caps.formats[0]);

    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: wgpu::PresentMode::AutoNoVsync,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &config);

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("stress_shader"),
        source: wgpu::ShaderSource::Wgsl(
            r#"
            struct Params {
                time: f32,
                iters: f32,
                _pad0: f32,
                _pad1: f32,
            };
            @group(0) @binding(0) var<uniform> params: Params;

            @vertex
            fn vs_main(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
                var pos = array<vec2<f32>, 3>(
                    vec2<f32>(-1.0, -1.0),
                    vec2<f32>(3.0, -1.0),
                    vec2<f32>(-1.0, 3.0)
                );
                return vec4<f32>(pos[vid], 0.0, 1.0);
            }

            @fragment
            fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
                var uv = frag.xy * 0.004;
                var acc = 0.0;
                let loops = i32(params.iters);
                for (var i = 0; i < loops; i = i + 1) {
                    let fi = f32(i) * 0.17 + params.time;
                    acc = acc + sin(uv.x * 6.28 + fi) * cos(uv.y * 6.28 - fi);
                    uv = vec2<f32>(uv.x * 1.01 - uv.y * 0.01, uv.y * 1.01 + uv.x * 0.01);
                }
                let r = 0.5 + 0.5 * sin(acc + params.time);
                let g = 0.5 + 0.5 * cos(acc * 0.7 - params.time);
                let b = 0.6 + 0.4 * sin(acc * 1.3);
                return vec4<f32>(r * 0.35, g * 0.75, b, 1.0);
            }
            "#
            .into(),
        ),
    });

    let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stress_uniform"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform_buf.as_entire_binding(),
        }],
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });

    Ok(GpuViewportState {
        surface,
        device,
        queue,
        config,
        pipeline,
        uniform_buf,
        bind_group,
    })
}

fn render_stress_frame(gpu: &GpuViewportState, time_s: f32, intensity: u32) {
    let iters = match intensity {
        1 => 16.0_f32,
        2 => 48.0_f32,
        _ => 96.0_f32,
    };
    let mut uniform_bytes = [0u8; 16];
    uniform_bytes[0..4].copy_from_slice(&time_s.to_le_bytes());
    uniform_bytes[4..8].copy_from_slice(&iters.to_le_bytes());
    gpu.queue.write_buffer(&gpu.uniform_buf, 0, &uniform_bytes);

    let Ok(frame) = gpu.surface.get_current_texture() else {
        return;
    };
    let view = frame
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let mut enc = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rpass.set_pipeline(&gpu.pipeline);
        rpass.set_bind_group(0, &gpu.bind_group, &[]);
        rpass.draw(0..3, 0..1);
    }
    gpu.queue.submit(Some(enc.finish()));
    frame.present();
}

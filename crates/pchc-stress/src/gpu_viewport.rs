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

pub(crate) const HEAVY_3D_STRESS_WGSL: &str = r#"
struct Params {
    time: f32,
    intensity: f32,
    width: f32,
    height: f32,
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

fn rot2d(a: f32) -> mat2x2<f32> {
    let c = cos(a);
    let s = sin(a);
    return mat2x2<f32>(vec2<f32>(c, -s), vec2<f32>(s, c));
}

fn sd_torus(p: vec3<f32>, t: vec2<f32>) -> f32 {
    let q = vec2<f32>(length(p.xz) - t.x, p.y);
    return length(q) - t.y;
}

fn sd_sphere(p: vec3<f32>, r: f32) -> f32 {
    return length(p) - r;
}

// Returns vec2(distance, material_id): 1.0=floor, 2.0=metallic core, 3.0=emissive orbs
fn map_scene(p: vec3<f32>) -> vec2<f32> {
    let t = params.time;
    var res = vec2<f32>(p.y + 1.45, 1.0);

    // Sculpted rotating metallic gyroid torus core
    var q = p - vec3<f32>(0.0, 0.25 + 0.15 * sin(t * 1.3), 0.0);
    let rxz = rot2d(t * 0.55) * q.xz;
    q = vec3<f32>(rxz.x, q.y, rxz.y);
    let rxy = rot2d(t * 0.37) * q.xy;
    q = vec3<f32>(rxy.x, rxy.y, q.z);

    let base_torus = sd_torus(q, vec2<f32>(1.15, 0.38));
    let gyroid = dot(sin(q * 5.2 + t * 0.8), cos(q.yzx * 5.2 - t * 0.6)) * 0.055;
    let d_core = max(base_torus, abs(gyroid) - 0.14) - 0.02 + gyroid * 0.45;
    if (d_core < res.x) {
        res = vec2<f32>(d_core, 2.0);
    }

    // Inner pulsing core sphere
    let inner = sd_sphere(q, 0.52 + 0.04 * sin(q.x * 10.0 + t * 3.0) * cos(q.y * 10.0));
    if (inner < res.x) {
        res = vec2<f32>(inner, 2.5);
    }

    // Orbiting high-intensity emissive spheres + pillars
    for (var i: i32 = 0; i < 4; i = i + 1) {
        let fi = f32(i);
        let ang = t * (0.9 + fi * 0.22) + fi * 1.5707963;
        let orb_pos = vec3<f32>(cos(ang) * 2.15, 0.15 + 0.55 * sin(t * 1.6 + fi * 1.9), sin(ang) * 2.15);
        let d_orb = sd_sphere(p - orb_pos, 0.24);
        if (d_orb < res.x) {
            res = vec2<f32>(d_orb, 3.0);
        }
    }

    // Repeating architectural columns in background
    let rp = vec3<f32>(p.x - 6.0 * round(p.x / 6.0), p.y, p.z - 6.0 * round(p.z / 6.0));
    let pillar = length(rp.xz - vec2<f32>(2.8, 2.8)) - 0.32;
    if (pillar < res.x && length(p.xz) > 3.2) {
        res = vec2<f32>(pillar, 4.0);
    }

    return res;
}

fn calc_normal(p: vec3<f32>) -> vec3<f32> {
    let e = 0.0018;
    let d = map_scene(p).x;
    return normalize(vec3<f32>(
        map_scene(p + vec3<f32>(e, 0.0, 0.0)).x - d,
        map_scene(p + vec3<f32>(0.0, e, 0.0)).x - d,
        map_scene(p + vec3<f32>(0.0, 0.0, e)).x - d
    ));
}

fn calc_soft_shadow(ro: vec3<f32>, rd: vec3<f32>, mint: f32, maxt: f32) -> f32 {
    var res = 1.0;
    var t = mint;
    for (var i: i32 = 0; i < 24; i = i + 1) {
        let h = map_scene(ro + rd * t).x;
        res = min(res, 10.0 * h / t);
        t = t + clamp(h, 0.03, 0.35);
        if (res < 0.005 || t > maxt) {
            break;
        }
    }
    return clamp(res, 0.0, 1.0);
}

fn calc_ao(pos: vec3<f32>, nor: vec3<f32>) -> f32 {
    var occ = 0.0;
    var sca = 1.0;
    for (var i: i32 = 0; i < 5; i = i + 1) {
        let h = 0.04 + 0.14 * f32(i);
        let d = map_scene(pos + h * nor).x;
        occ = occ + (h - d) * sca;
        sca = sca * 0.72;
    }
    return clamp(1.0 - 2.2 * occ, 0.0, 1.0);
}

fn shade_hit(pos: vec3<f32>, nor: vec3<f32>, rd: vec3<f32>, mat: f32) -> vec3<f32> {
    let light1 = normalize(vec3<f32>(0.65, 0.85, 0.45));
    let light2 = normalize(vec3<f32>(-0.7, 0.35, -0.6));
    let sh = calc_soft_shadow(pos + nor * 0.015, light1, 0.04, 10.0);
    let ao = calc_ao(pos, nor);

    var albedo = vec3<f32>(0.15, 0.22, 0.34);
    var spec_pow = 48.0;
    var emissive = vec3<f32>(0.0);

    if (mat < 1.5) {
        // Reflective procedural sci-fi grid floor
        let checker = (floor(pos.x * 1.25) + floor(pos.z * 1.25)) % 2.0;
        let grid_line = smoothstep(0.94, 0.99, max(abs(fract(pos.x * 1.25) * 2.0 - 1.0), abs(fract(pos.z * 1.25) * 2.0 - 1.0)));
        albedo = mix(vec3<f32>(0.05, 0.07, 0.12), vec3<f32>(0.10, 0.14, 0.22), abs(checker));
        emissive = vec3<f32>(0.04, 0.28, 0.48) * grid_line * 0.85;
        spec_pow = 64.0;
    } else if (mat < 2.2) {
        albedo = vec3<f32>(0.24, 0.52, 0.82);
        spec_pow = 96.0;
    } else if (mat < 2.8) {
        albedo = vec3<f32>(0.85, 0.42, 0.15);
        emissive = vec3<f32>(0.35, 0.12, 0.03);
        spec_pow = 128.0;
    } else if (mat < 3.5) {
        albedo = vec3<f32>(0.2, 0.9, 1.0);
        emissive = vec3<f32>(0.35, 1.35, 1.85);
        spec_pow = 64.0;
    } else {
        albedo = vec3<f32>(0.12, 0.15, 0.20);
        spec_pow = 32.0;
    }

    let diff1 = max(dot(nor, light1), 0.0) * sh;
    let diff2 = max(dot(nor, light2), 0.0);
    let hal = normalize(light1 - rd);
    let spec1 = pow(max(dot(nor, hal), 0.0), spec_pow) * sh;
    let fresnel = pow(clamp(1.0 + dot(nor, rd), 0.0, 1.0), 4.0);

    var col = albedo * (vec3<f32>(0.10, 0.14, 0.22) * ao + vec3<f32>(1.15, 1.05, 0.95) * diff1 + vec3<f32>(0.25, 0.55, 0.95) * diff2 * 0.65);
    col = col + vec3<f32>(0.85, 0.92, 1.0) * spec1 * 1.1;
    col = col + vec3<f32>(0.18, 0.65, 1.0) * fresnel * 0.45 * ao;
    col = col + emissive;
    return col;
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let res = vec2<f32>(max(params.width, 1.0), max(params.height, 1.0));
    var uv = (frag.xy - 0.5 * res) / res.y;
    uv.y = -uv.y;

    let t = params.time;
    let cam_ang = t * 0.34;
    let ro = vec3<f32>(sin(cam_ang) * 4.2, 1.35 + 0.35 * sin(t * 0.5), cos(cam_ang) * 4.2);
    let ta = vec3<f32>(0.0, 0.2, 0.0);

    let ww = normalize(ta - ro);
    let uu = normalize(cross(ww, vec3<f32>(0.0, 1.0, 0.0)));
    let vv = cross(uu, ww);
    let rd = normalize(uv.x * uu + uv.y * vv + 1.55 * ww);

    let max_steps = i32(clamp(params.intensity, 48.0, 128.0));
    var dist = 0.0;
    var mat = -1.0;
    var glow = 0.0;

    for (var i: i32 = 0; i < max_steps; i = i + 1) {
        let p = ro + rd * dist;
        let h = map_scene(p);
        glow = glow + 0.0085 / (0.04 + abs(h.x) * 3.5);
        if (h.x < 0.0016) {
            mat = h.y;
            break;
        }
        dist = dist + h.x * 0.85;
        if (dist > 28.0) {
            break;
        }
    }

    var col = vec3<f32>(0.02, 0.04, 0.08) + vec3<f32>(0.03, 0.07, 0.14) * clamp(1.0 - abs(uv.y), 0.0, 1.0);
    if (mat > 0.0) {
        let pos = ro + rd * dist;
        let nor = calc_normal(pos);
        col = shade_hit(pos, nor, rd, mat);

        // Secondary PBR reflection ray bounce for heavy realistic GPU load
        if (mat < 2.9) {
            let r_rd = reflect(rd, nor);
            var r_dist = 0.03;
            var r_mat = -1.0;
            let refl_steps = i32(clamp(params.intensity * 0.4, 20.0, 48.0));
            for (var j: i32 = 0; j < refl_steps; j = j + 1) {
                let rp = pos + r_rd * r_dist;
                let rh = map_scene(rp);
                if (rh.x < 0.003) {
                    r_mat = rh.y;
                    break;
                }
                r_dist = r_dist + rh.x * 0.9;
                if (r_dist > 14.0) {
                    break;
                }
            }
            if (r_mat > 0.0) {
                let r_pos = pos + r_rd * r_dist;
                let r_nor = calc_normal(r_pos);
                let r_col = shade_hit(r_pos, r_nor, r_rd, r_mat);
                let refl_strength = select(0.42, 0.28, mat < 1.5);
                col = mix(col, r_col, refl_strength);
            }
        }

        // Exponential distance fog
        let fog = exp(-0.012 * dist * dist);
        col = mix(vec3<f32>(0.02, 0.04, 0.08), col, fog);
    }

    // Add volumetric energy glow + ACES filmic tone mapping
    col = col + vec3<f32>(0.06, 0.22, 0.38) * glow * 0.35;
    col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
    col = pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(0.88));
    return vec4<f32>(col, 1.0);
}
"#;

/// Spawns a native `winit` + `wgpu` heavy 3D PBR ray-marched viewport on a dedicated OS thread
/// to stress modern GPUs at AAA-game shader intensity without blocking the main UI thread.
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
            .with_title("PC Health — Heavy 3D AAA GPU Stress Scene (wgpu)")
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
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
        label: Some("heavy_3d_pbr_stress_shader"),
        source: wgpu::ShaderSource::Wgsl(HEAVY_3D_STRESS_WGSL.into()),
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
    let steps = match intensity {
        1 => 56.0_f32,
        2 => 88.0_f32,
        _ => 124.0_f32,
    };
    let mut uniform_bytes = [0u8; 16];
    uniform_bytes[0..4].copy_from_slice(&time_s.to_le_bytes());
    uniform_bytes[4..8].copy_from_slice(&steps.to_le_bytes());
    uniform_bytes[8..12].copy_from_slice(&(gpu.config.width as f32).to_le_bytes());
    uniform_bytes[12..16].copy_from_slice(&(gpu.config.height as f32).to_le_bytes());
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

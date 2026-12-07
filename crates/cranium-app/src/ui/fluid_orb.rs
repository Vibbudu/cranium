use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::wgpu::{self, util::DeviceExt};
use egui::{Color32, Pos2, Rect, Ui};

#[derive(Clone, Copy)]
struct FluidOrbUniforms {
    time: f32,
    _pad0: f32,
    color: [f32; 3],
    _pad1: f32,
}

impl FluidOrbUniforms {
    fn as_bytes(&self) -> [u8; 32] {
        // Explicit 32-byte WGSL std140 layout:
        // vec4<f32> color_time (0..16), vec4<f32> extra (16..32)
        let mut out = [0u8; 32];
        out[0..4].copy_from_slice(&self.color[0].to_le_bytes());
        out[4..8].copy_from_slice(&self.color[1].to_le_bytes());
        out[8..12].copy_from_slice(&self.color[2].to_le_bytes());
        out[12..16].copy_from_slice(&self.time.to_le_bytes());
        out
    }
}

struct FluidOrbPipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

const FLUID_ORB_WGSL: &str = r#"
struct Uniforms {
    color_time: vec4<f32>,
    _extra: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    // Flip Y so uv=(0,0) matches GLSL bottom-left -> top-left smoothly
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453123);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash(i + vec2<f32>(0.0, 0.0));
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

fn fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var a = 0.6;
    for (var i = 0; i < 3; i = i + 1) {
        v = v + a * noise(p);
        p = p * 2.0;
        a = a * 0.5;
    }
    return v;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let t = u.color_time.w * 0.22;
    let base_col = u.color_time.xyz;

    let drift = vec2<f32>(
        sin(t) + 0.6 * sin(t * 1.7 + 1.3),
        cos(t * 0.8) + 0.6 * cos(t * 1.3 + 2.1)
    );

    let p = vec2<f32>(uv.x * 1.8, (1.0 - uv.y) * 1.0) + drift * 0.7;
    let q = vec2<f32>(fbm(p + drift), fbm(p + vec2<f32>(3.2, 1.5) - drift));
    let f = fbm(p + 1.2 * q);

    let g = clamp(uv.y, 0.0, 1.0);
    let anchor = smoothstep(0.0, 0.3, 1.0 - uv.y);
    let shade = clamp(g + (f - 0.5) * 0.8 * anchor, 0.0, 1.0);

    let white = vec3<f32>(0.99, 1.0, 1.0);
    let light = mix(white, base_col, 0.52);
    let dark = base_col;

    var col = white;
    col = mix(col, light, smoothstep(0.28, 0.52, shade));
    col = mix(col, dark, smoothstep(0.58, 0.88, shade));

    // Crisp derivative-aware anti-aliased sphere rim + subtle upper glass sheen
    let dist = distance(uv, vec2<f32>(0.5, 0.5));
    let aa = max(fwidth(dist), 0.004);
    let edge = 1.0 - smoothstep(0.495 - aa * 1.4, 0.495 + aa * 0.2, dist);
    let rim_glow = smoothstep(0.36, 0.485, dist) * (1.0 - uv.y) * 0.14;
    let final_col = clamp(col + vec3<f32>(rim_glow), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(final_col * edge, edge);
}
"#;

struct FluidOrbCallback {
    uniforms: FluidOrbUniforms,
    target_format: wgpu::TextureFormat,
}

impl CallbackTrait for FluidOrbCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if !callback_resources.contains::<FluidOrbPipeline>() {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("rare_ui_fluid_orb"),
                source: wgpu::ShaderSource::Wgsl(FLUID_ORB_WGSL.into()),
            });

            let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fluid_orb_uniforms"),
                contents: &self.uniforms.as_bytes(),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });

            let bind_group_layout =
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("fluid_orb_bgl"),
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
                label: Some("fluid_orb_bg"),
                layout: &bind_group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                }],
            });

            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("fluid_orb_layout"),
                bind_group_layouts: &[Some(&bind_group_layout)],
                immediate_size: 0,
            });

            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("fluid_orb_pipeline"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count: 4,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.target_format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                multiview_mask: None,
                cache: None,
            });

            callback_resources.insert(FluidOrbPipeline {
                pipeline,
                bind_group_layout,
                uniform_buffer,
                bind_group,
            });
        }

        if let Some(res) = callback_resources.get::<FluidOrbPipeline>() {
            let _ = &res.bind_group_layout;
            queue.write_buffer(&res.uniform_buffer, 0, &self.uniforms.as_bytes());
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        if let Some(res) = callback_resources.get::<FluidOrbPipeline>() {
            render_pass.set_pipeline(&res.pipeline);
            render_pass.set_bind_group(0, &res.bind_group, &[]);
            render_pass.draw(0..6, 0..1);
        }
    }
}

/// Renders the `swamimalode07/rare-ui/fluid-orb` animated domain-warped FBM shader natively
/// on DirectX 12 via `egui_wgpu::Callback`, with continuous repaint requests while visible.
pub fn draw_fluid_orb(
    ui: &mut Ui,
    rect: Rect,
    color: Color32,
    time_sec: f64,
    wgpu_format: Option<wgpu::TextureFormat>,
) {
    ui.ctx().request_repaint();

    if let Some(format) = wgpu_format {
        let cb = egui_wgpu::Callback::new_paint_callback(
            rect,
            FluidOrbCallback {
                uniforms: FluidOrbUniforms {
                    time: time_sec as f32,
                    _pad0: 0.0,
                    color: [
                        color.r() as f32 / 255.0,
                        color.g() as f32 / 255.0,
                        color.b() as f32 / 255.0,
                    ],
                    _pad1: 0.0,
                },
                target_format: format,
            },
        );
        ui.painter().add(egui::Shape::Callback(cb));
    } else {
        // Fallback when running outside wgpu render state
        let c: Pos2 = rect.center();
        let r = rect.width().min(rect.height()) * 0.5;
        ui.painter().circle_filled(c, r, color.gamma_multiply(0.85));
        ui.painter()
            .circle_filled(Pos2::new(c.x - r * 0.22, c.y - r * 0.24), r * 0.45, Color32::WHITE.gamma_multiply(0.35));
    }
}

//! The soft view on the GPU: one pass paints the ground from the sim's texels (soil and plant
//! colour, hill shading, water by depth, snow), then everything standing up is drawn as sprites
//! from the atlas, back to front, each with a soft shadow.

use super::ground::Ground;
use super::sprites::Atlas;

const SHADER: &str = r#"
struct U {
    cam: vec4<f32>,     // centre x, centre z (m), pixels per metre, tilt
    screen: vec4<f32>,  // width, height (px), time (s), texel size (m)
    sun: vec4<f32>,     // towards the sun (x east, y up, z south), its strength 0..1
    grade: vec4<f32>,   // colour the whole picture is multiplied by; side in texels
    light: vec4<f32>,   // warm sun colour; how strongly slopes shade
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var colour_tex: texture_2d<f32>;
@group(0) @binding(2) var field_tex: texture_2d<f32>;
@group(0) @binding(3) var atlas: texture_2d<f32>;
@group(0) @binding(4) var smooth_s: sampler;

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

fn side() -> i32 { return i32(u.grade.w); }

fn load_field(t: vec2<i32>) -> vec4<f32> {
    let n = side() - 1;
    return textureLoad(field_tex, clamp(t, vec2<i32>(0), vec2<i32>(n)), 0);
}
fn load_colour(t: vec2<i32>) -> vec4<f32> {
    let n = side() - 1;
    return textureLoad(colour_tex, clamp(t, vec2<i32>(0), vec2<i32>(n)), 0);
}

// Read between texel centres, `w` metres from the north-west corner.
fn field(w: vec2<f32>) -> vec4<f32> {
    let p = w / u.screen.w - 0.5;
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let a = mix(load_field(i), load_field(i + vec2<i32>(1, 0)), f.x);
    let b = mix(load_field(i + vec2<i32>(0, 1)), load_field(i + vec2<i32>(1, 1)), f.x);
    return mix(a, b, f.y);
}
fn colour(w: vec2<f32>) -> vec4<f32> {
    let p = w / u.screen.w - 0.5;
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let a = mix(load_colour(i), load_colour(i + vec2<i32>(1, 0)), f.x);
    let b = mix(load_colour(i + vec2<i32>(0, 1)), load_colour(i + vec2<i32>(1, 1)), f.x);
    return mix(a, b, f.y);
}

fn to_world(px: vec2<f32>) -> vec2<f32> {
    let d = px - u.screen.xy * 0.5;
    return u.cam.xy + vec2<f32>(d.x / u.cam.z, d.y / (u.cam.z * u.cam.w));
}

fn to_clip(world: vec2<f32>, lift_px: vec2<f32>) -> vec4<f32> {
    let px = (world - u.cam.xy) * vec2<f32>(u.cam.z, u.cam.z * u.cam.w) + lift_px;
    return vec4<f32>(px.x / u.screen.x * 2.0, -px.y / u.screen.y * 2.0, 0.0, 1.0);
}

struct GOut { @builtin(position) pos: vec4<f32> };

@vertex
fn ground_vs(@builtin(vertex_index) v: u32) -> GOut {
    let x = f32((v << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(v & 2u) * 2.0 - 1.0;
    var o: GOut;
    o.pos = vec4<f32>(x, y, 0.0, 1.0);
    return o;
}

@fragment
fn ground_fs(i: GOut) -> @location(0) vec4<f32> {
    let w = to_world(i.pos.xy);
    let land = f32(side()) * u.screen.w;
    let t = u.screen.z;
    let fl = field(w);
    // Read the colour a little off where it is, wobbling, so cell edges never show as squares.
    let warp = vec2<f32>(vnoise(w * 0.3 + 11.0), vnoise(w * 0.3 + 29.0)) - 0.5;
    var c = colour(w + warp * 3.5);
    var base = c.rgb;

    // Mottling: broad patches and fine grain, so a meadow reads as many plants.
    let n1 = vnoise(w * 0.22);
    let n2 = vnoise(w * 0.9 + 17.0);
    let grain = hash2(floor(w * 5.0));
    base = base * (0.88 + 0.2 * n1 + 0.1 * n2 + 0.05 * (grain - 0.5));
    // Darker clumps where the patches run high.
    base = base * (1.0 - 0.08 * smoothstep(0.55, 0.8, vnoise(w * 0.6 + 5.0)));
    // Close up, the grass shows as blades: a short upright stroke in most small squares,
    // lighter or darker than the ground, fading out as the camera pulls back.
    let blade_m = 0.42;
    let cellp = w / blade_m;
    let ci = floor(cellp);
    let jitter = vec2<f32>(hash2(ci + 3.1), hash2(ci + 7.7));
    let local = (fract(cellp) - jitter * 0.6 - 0.2);
    let tall = 0.55 + 0.4 * hash2(ci + 1.3);
    let lean = (hash2(ci + 9.1) - 0.5) * 0.5;
    let along = clamp(-local.y / tall, 0.0, 1.0);
    let across = abs(local.x - lean * along) - 0.11 * (1.0 - along * 0.85);
    let in_blade = step(across, 0.0) * step(-tall, local.y) * step(local.y, 0.0);
    let grassy = smoothstep(0.08, 0.3, c.g - c.b) * (1.0 - fl.z) * step(fl.y, -0.05);
    let show = smoothstep(10.0, 24.0, u.cam.z) * grassy;
    let bright = select(0.74, 1.22, hash2(ci + 5.5) > 0.5);
    base = mix(base, base * bright * vec3<f32>(0.97, 1.03, 0.92), in_blade * show);
    // Forest floor under the canopy: darker and mossier.
    base = mix(base, mix(base, vec3<f32>(0.34, 0.42, 0.2), 0.6) * 0.82, c.a * 0.9);
    // Wet ground: darker, olive.
    base = mix(base, base * vec3<f32>(0.78, 0.86, 0.7), fl.w * 0.5);

    // Hill shading from the height texels, slopes made a little steeper than they are.
    let e = u.screen.w;
    let hx = field(w + vec2<f32>(e, 0.0)).x - field(w - vec2<f32>(e, 0.0)).x;
    let hz = field(w + vec2<f32>(0.0, e)).x - field(w - vec2<f32>(0.0, e)).x;
    let steep = u.light.w;
    let nrm = normalize(vec3<f32>(-hx / (2.0 * e) * steep, 1.0, -hz / (2.0 * e) * steep));
    let s = u.sun.xyz;
    let flat_lit = max(s.y, 0.2);
    let rel = clamp(dot(nrm, s) / flat_lit, 0.62, 1.3);
    let sunk = mix(1.0, rel, u.sun.w);
    var lit = base * mix(vec3<f32>(0.72, 0.76, 0.9), u.light.rgb, clamp(sunk - 0.4, 0.0, 1.0)) * sunk;

    // Snow, with a broken edge.
    let snow = smoothstep(0.15, 0.6, fl.z + (n2 - 0.5) * 0.4);
    lit = mix(lit, vec3<f32>(0.93, 0.95, 0.98) * mix(0.82, 1.06, sunk - 0.5), snow);

    // Water by depth: see-through at the edge, dark in the deep.
    let depth = fl.y + (vnoise(w * 0.7 + 3.0) - 0.5) * 0.06;
    if (depth > 0.0) {
        let deep = smoothstep(0.0, 3.5, depth);
        var water = mix(vec3<f32>(0.33, 0.52, 0.5), vec3<f32>(0.08, 0.2, 0.27), deep);
        // The bed shows through the shallows.
        water = mix(lit * 0.75, water, smoothstep(0.0, 0.6, depth) * 0.85 + 0.15);
        // Ripples drifting with the wind, and glints on their crests.
        let rp = vnoise(vec2<f32>(w.x * 0.18 + t * 0.03, w.y * 0.9 - t * 0.07));
        let rq = vnoise(vec2<f32>(w.x * 0.6 - t * 0.05, w.y * 4.5 + t * 0.25));
        water = water * (0.95 + 0.1 * rp);
        // Thin bright dashes along the wave crests, more where the broad swell rises.
        let glint = smoothstep(0.86, 0.93, rq) * smoothstep(0.45, 0.8, rp) * u.sun.w;
        water = water + vec3<f32>(1.0, 0.93, 0.78) * glint * 0.22;
        // Foam and a light line where it meets the shore.
        let foam = 1.0 - smoothstep(0.0, 0.07 + 0.03 * sin(t * 1.3 + w.x * 0.3), depth);
        water = mix(water, vec3<f32>(0.86, 0.88, 0.82), foam * 0.65);
        // Ice, where there is snow on the water.
        water = mix(water, vec3<f32>(0.78, 0.86, 0.9), smoothstep(0.1, 0.4, fl.z) * 0.8);
        lit = water;
    } else if (depth > -0.25) {
        // Wet sand and mud just above the water line.
        lit = lit * mix(0.72, 1.0, smoothstep(-0.25, 0.0, -depth - 0.25 + 0.25));
    }

    // Off the edge of the land: the dark of the table it sits on.
    let inside = step(0.0, w.x) * step(0.0, w.y) * step(w.x, land) * step(w.y, land);
    lit = mix(vec3<f32>(0.07, 0.05, 0.035), lit, inside);

    // Time of day, then a gentle vignette.
    lit = lit * u.grade.rgb;
    let q = i.pos.xy / u.screen.xy - 0.5;
    lit = lit * (1.0 - 0.35 * dot(q, q));
    return vec4<f32>(lit, 1.0);
}

struct Sprite {
    @location(0) foot: vec4<f32>,  // x, z (m), lift (px), sway phase
    @location(1) size: vec4<f32>,  // width, height (m), mirror (0/1), shadow (0/1)
    @location(2) uv: vec4<f32>,    // atlas rect: u0, v0, u1, v1
    @location(3) tint: vec4<f32>,  // multiply, alpha
};

struct SOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
    @location(2) local: vec2<f32>,
    @location(3) shadow: f32,
};

@vertex
fn sprite_vs(@builtin(vertex_index) v: u32, s: Sprite) -> SOut {
    let corner = vec2<f32>(f32(v & 1u), f32((v >> 1u) & 1u));
    let ppm = u.cam.z;
    var o: SOut;
    o.shadow = s.size.w;
    if (s.size.w > 0.5) {
        // A soft oval on the ground, cast away from the sun.
        let away = -normalize(vec2<f32>(u.sun.x, u.sun.z) + vec2<f32>(1e-4, 0.0));
        let reach = s.size.y * clamp(0.35 / max(u.sun.y, 0.25), 0.3, 1.1);
        let centre = vec2<f32>(s.foot.x, s.foot.y) + away * reach * 0.5;
        let half = vec2<f32>(s.size.x * 0.55 + abs(away.x) * reach * 0.45, (s.size.x * 0.4 + abs(away.y) * reach * 0.45));
        let wpos = centre + (corner * 2.0 - 1.0) * half;
        o.pos = to_clip(wpos, vec2<f32>(0.0, 0.0));
        o.local = corner * 2.0 - 1.0;
        o.uv = vec2<f32>(0.0);
        o.tint = s.tint;
        return o;
    }
    // Upright: the foot at the bottom middle, swaying more towards the top.
    let up = 1.0 - corner.y;
    let sway = select(sin(u.screen.z * 1.1 + s.foot.w) * 0.03 * s.size.y * up * up, 0.0, s.foot.w < 0.0);
    let lift = vec2<f32>((corner.x - 0.5) * s.size.x * ppm + sway * ppm, -up * s.size.y * ppm + s.foot.z);
    o.pos = to_clip(vec2<f32>(s.foot.x, s.foot.y), lift);
    let cu = select(corner.x, 1.0 - corner.x, s.size.z > 0.5);
    o.uv = vec2<f32>(mix(s.uv.x, s.uv.z, cu), mix(s.uv.y, s.uv.w, corner.y));
    o.tint = s.tint;
    o.local = corner;
    return o;
}

@fragment
fn sprite_fs(i: SOut) -> @location(0) vec4<f32> {
    if (i.shadow > 0.5) {
        let d = dot(i.local, i.local);
        let a = (1.0 - smoothstep(0.35, 1.0, d)) * 0.32 * i.tint.a * u.sun.w;
        return vec4<f32>(vec3<f32>(0.08, 0.07, 0.12) * a, a);
    }
    let c = textureSample(atlas, smooth_s, i.uv);
    let rgb = c.rgb * i.tint.rgb * u.grade.rgb;
    return vec4<f32>(rgb, c.a) * i.tint.a;
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniform {
    pub cam: [f32; 4],
    pub screen: [f32; 4],
    pub sun: [f32; 4],
    pub grade: [f32; 4],
    pub light: [f32; 4],
}

/// One thing drawn from the atlas, or its shadow.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    pub foot: [f32; 4],
    pub size: [f32; 4],
    pub uv: [f32; 4],
    pub tint: [f32; 4],
}

pub struct Renderer {
    ground: wgpu::RenderPipeline,
    sprites: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    instances: wgpu::Buffer,
    capacity: u64,
    count: u32,
}

fn texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    w: u32,
    h: u32,
    format: wgpu::TextureFormat,
    levels: &[Vec<u8>],
    bytes_per_texel: u32,
) -> wgpu::Texture {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("soft"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (level, data) in levels.iter().enumerate() {
        let (lw, lh) = ((w >> level).max(1), (h >> level).max(1));
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &t,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(lw * bytes_per_texel),
                rows_per_image: Some(lh),
            },
            wgpu::Extent3d {
                width: lw,
                height: lh,
                depth_or_array_layers: 1,
            },
        );
    }
    t
}

/// The atlas and its smaller copies, each half the last (premultiplied, so a plain average).
fn mips(w: u32, h: u32, rgba: &[u8]) -> Vec<Vec<u8>> {
    let mut out = vec![rgba.to_vec()];
    let (mut w, mut h) = (w as usize, h as usize);
    while w > 1 && h > 1 && out.len() < 6 {
        let prev = out.last().expect("one level");
        let (nw, nh) = (w / 2, h / 2);
        let mut next = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at =
                        |dx: usize, dy: usize| prev[((y * 2 + dy) * w + x * 2 + dx) * 4 + c] as u32;
                    next[(y * nw + x) * 4 + c] =
                        ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8;
                }
            }
        }
        out.push(next);
        w = nw;
        h = nh;
    }
    out
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        ground: &Ground,
        atlas: &Atlas,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("soft"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("soft"),
            size: std::mem::size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let side = ground.side as u32;
        let colour_bytes: Vec<u8> = ground.colour.iter().flatten().copied().collect();
        let colour = texture(
            device,
            queue,
            side,
            side,
            wgpu::TextureFormat::Rgba8Unorm,
            &[colour_bytes],
            4,
        );
        let field_bytes: Vec<u8> = bytemuck::cast_slice(&ground.field).to_vec();
        let field = texture(
            device,
            queue,
            side,
            side,
            wgpu::TextureFormat::Rgba32Float,
            &[field_bytes],
            16,
        );
        let atlas_t = texture(
            device,
            queue,
            atlas.w,
            atlas.h,
            wgpu::TextureFormat::Rgba8Unorm,
            &mips(atlas.w, atlas.h, &atlas.rgba),
            4,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("soft"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let tex_entry = |binding: u32, filterable: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("soft"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex_entry(1, false),
                tex_entry(2, false),
                tex_entry(3, true),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let views = [
            colour.create_view(&Default::default()),
            field.create_view(&Default::default()),
            atlas_t.create_view(&Default::default()),
        ];
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("soft"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&views[2]),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("soft"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let ground_p = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("soft ground"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("ground_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("ground_fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4];
        let sprites = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("soft sprites"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("sprite_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attrs,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("sprite_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let capacity = 1024u64;
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("soft instances"),
            size: capacity * std::mem::size_of::<Instance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            ground: ground_p,
            sprites,
            uniform,
            bind,
            instances,
            capacity,
            count: 0,
        }
    }

    /// Hand over this frame's sprites, already in drawing order.
    pub fn set_instances(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, list: &[Instance]) {
        if list.len() as u64 > self.capacity {
            self.capacity = (list.len() as u64).next_power_of_two();
            self.instances = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("soft instances"),
                size: self.capacity * std::mem::size_of::<Instance>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(list));
        self.count = list.len() as u32;
    }

    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        u: &Uniform,
    ) {
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(u));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("soft"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_pipeline(&self.ground);
        pass.draw(0..3, 0..1);
        if self.count > 0 {
            pass.set_pipeline(&self.sprites);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..self.count);
        }
    }
}

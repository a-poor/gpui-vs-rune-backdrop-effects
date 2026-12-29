//! The compositor. Rune still does layout, text, input and its normal UI pass; at each
//! `El::effect` slot it (a) copies what has been drawn so far into a backdrop texture and
//! (b) calls us inside the open render pass.
//!
//! * `GLASS` slots → a rune-fx lens layer (built-in liquid glass: refract + frost + rim).
//! * `RIPPLE` slot → our own WGSL pipeline that samples `EffectSite::backdrop` directly. This is
//!   the "user shader with the rendered UI as an input" path.

use std::collections::HashMap;

use rune::compose::{Compositor, DeviceKey, Frame};
use rune::render::{EffectPhase, EffectSite, KIND_EFFECT};
use rune_fx::*;

use crate::{GLASS, RIPPLE, State};

/// Seconds a ripple lives.
pub const RIPPLE_SECONDS: f32 = 1.5;

const RIPPLE_WGSL: &str = r#"
struct U {
    // xy: ripple centre (px in the pass target), z: age 0..1, w: hue 0..1
    a: vec4<f32>,
    // xy: pass target size (px), z: device px per point, w: unused
    b: vec4<f32>,
}
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var backdrop: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the target; Rune's scissor is already the slot's clip.
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn hue(h: f32) -> vec3<f32> {
    return 0.5 + 0.5 * cos(6.28318 * (h + vec3<f32>(0.0, 0.33, 0.67)));
}

fn bd(px: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(backdrop, samp, px / u.b.xy, 0.0).rgb;
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let age = u.a.z;
    if (age <= 0.0 || age >= 1.0) { return vec4<f32>(0.0); }
    let s = u.b.z;
    let rel = pos.xy - u.a.xy;
    let r = length(rel);
    let dir = rel / max(r, 1e-3);
    let reach = length(u.b.xy) * 1.05;
    let fade = (1.0 - age) * (1.0 - age);
    let R = reach * (1.0 - pow(1.0 - age, 2.4));
    let w = (70.0 + 120.0 * age) * s;
    let x = (r - R) / w;
    // Ring profile: an odd wavelet pushes pixels out ahead of the front and in behind it.
    let f = x * exp(-x * x) * 2.33;
    let off = -dir * f * 34.0 * s * fade;
    let ca = 0.45 * abs(f) * fade;
    var c = vec3<f32>(bd(pos.xy + off * (1.0 + ca)).r, bd(pos.xy + off).g, bd(pos.xy + off * (1.0 - ca)).b);
    // Colour: a hue-shifting band on the ring and a wash behind it that drains as it expands.
    let band = exp(-x * x);
    let tint = hue(u.a.w + 0.25 * x + 0.35 * age);
    let wash = smoothstep(0.5, -2.5, x) * fade * 0.55;
    c = mix(c, tint, clamp(band * 0.6 * fade + wash * 0.6, 0.0, 0.85));
    c += tint * band * 0.25 * fade;
    // Inside the front we replace the pixel (alpha 1); ahead of it the UI is left alone.
    let m = 1.0 - smoothstep(2.0, 3.0, x);
    return vec4<f32>(c, 1.0) * m;
}
"#;

struct Ripple {
    module: rune_gpu::ShaderModule,
    layout: rune_gpu::BindGroupLayout,
    sampler: rune_gpu::Sampler,
    uniform: rune_gpu::Buffer,
    /// By the pass's format (the window's, or an isolated layer's).
    pipelines: HashMap<rune_gpu::TextureFormat, rune_gpu::RenderPipeline>,
}

impl Ripple {
    fn new(device: &rune_gpu::Device) -> Ripple {
        rune::gpu::register_wgsl_compiler();
        let module = device.create_shader_module(rune_gpu::ShaderModuleDescriptor { label: Some("ripple"), source: rune_gpu::ShaderSource::Wgsl(RIPPLE_WGSL.into()) });
        let entry = |binding, ty| rune_gpu::BindGroupLayoutEntry { binding, visibility: rune_gpu::ShaderStages::FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&rune_gpu::BindGroupLayoutDescriptor {
            label: Some("ripple"),
            entries: &[
                entry(0, rune_gpu::BindingType::Buffer { ty: rune_gpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, rune_gpu::BindingType::Texture { sample_type: rune_gpu::TextureSampleType::Float { filterable: true }, view_dimension: rune_gpu::TextureViewDimension::D2, multisampled: false }),
                entry(2, rune_gpu::BindingType::Sampler(rune_gpu::SamplerBindingType::Filtering)),
            ],
        });
        let sampler = device.create_sampler(&rune_gpu::SamplerDescriptor { mag_filter: rune_gpu::FilterMode::Linear, min_filter: rune_gpu::FilterMode::Linear, ..Default::default() });
        let uniform = device.create_buffer(&rune_gpu::BufferDescriptor { label: Some("ripple"), size: 32, usage: rune_gpu::BufferUsages::UNIFORM | rune_gpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Ripple { module, layout, sampler, uniform, pipelines: HashMap::new() }
    }

    fn draw(&mut self, device: &rune_gpu::Device, pass: &mut rune_gpu::RenderPass<'_>, site: &EffectSite<'_>) {
        let Some(backdrop) = site.backdrop else { return };
        let (module, layout) = (&self.module, &self.layout);
        let pipeline = self.pipelines.entry(site.format).or_insert_with(|| {
            let pl = device.create_pipeline_layout(&rune_gpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(layout)], immediate_size: 0 });
            device.create_render_pipeline(&rune_gpu::RenderPipelineDescriptor {
                label: Some("ripple"),
                layout: Some(&pl),
                vertex: rune_gpu::VertexState { module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(rune_gpu::FragmentState {
                    module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(rune_gpu::ColorTargetState { format: site.format, blend: Some(rune_gpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: rune_gpu::ColorWrites::ALL })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        });
        let group = device.create_bind_group(&rune_gpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                rune_gpu::BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() },
                rune_gpu::BindGroupEntry { binding: 1, resource: rune_gpu::BindingResource::TextureView(backdrop) },
                rune_gpu::BindGroupEntry { binding: 2, resource: rune_gpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

struct Res {
    device_key: DeviceKey,
    format: rune_gpu::TextureFormat,
    fx: FxRenderer,
    ripple: Ripple,
}

#[derive(Default)]
pub struct Gfx {
    res: Option<Res>,
}

impl Compositor<State> for Gfx {
    // The content animates from the clock, so keep frames coming.
    fn animating(&self) -> bool {
        true
    }

    fn release_gpu(&mut self) {
        self.res = None;
    }

    fn render(&mut self, f: &mut Frame<'_, State>) {
        let (device, queue, size) = (f.device, f.queue, f.size);
        let t = f.rt.t as f32;

        // ---- find this frame's effect slots (painter order).
        let mut glass_at: Vec<u32> = Vec::new();
        let mut layers: Vec<FxLayer> = Vec::new();
        let mut placements: Vec<FxSlot> = Vec::new();
        let mut ripple: Option<(u32, [f32; 8])> = None;
        {
            let paint = f.rt.paint_buffers_mut();
            for (n, i) in paint.instances.iter().enumerate() {
                if i.params[1] != KIND_EFFECT {
                    continue;
                }
                let k = i.params[3];
                let d = i.uv;
                match paint.marks.get(n).copied().unwrap_or(0) & 0xff {
                    GLASS => {
                        let [x, y, w, h] = i.rect.map(|v| v / k);
                        let r = i.radii.iter().fold(0.0f32, |a, v| a.max(v.abs())) / k;
                        let lens = LensParams {
                            frost: d[0],
                            frost_sigma: 14.0,
                            bevel: 22.0,
                            depth: 30.0,
                            dispersion: 0.22,
                            magnification: 1.08,
                            rim: 1.8,
                            shadow: 0.4,
                            tint: rgb(0xdfe8ff),
                            tint_amount: 0.08,
                            ..Default::default()
                        };
                        glass_at.push(n as u32);
                        layers.push(Fx::lens(lens).on(Shape::rounded(x, y, w, h, r)).at(t));
                        placements.push(FxSlot::default().scale(k).clip(i.clip, i.fade));
                    }
                    RIPPLE => {
                        let age = (t - d[2]) / RIPPLE_SECONDS;
                        if age > 0.0 && age < 1.0 {
                            ripple = Some((n as u32, [d[0] * k, d[1] * k, age, d[3], size.0 as f32, size.1 as f32, k, 0.0]));
                        }
                    }
                    _ => {}
                }
            }
        }

        // ---- GPU resources, per device and target format.
        let device_key = f.device_key();
        if self.res.as_ref().is_none_or(|r| r.device_key != device_key || r.format != f.format) {
            self.res = None;
            let cache = f.pipeline_cache();
            let fx = FxRenderer::with_pipeline_cache(device, f.format, FxOptions { dither: true }, cache.as_ref());
            self.res = Some(Res { device_key, format: f.format, fx, ripple: Ripple::new(device) });
        }
        let srgb_blend = f.srgb_blend();
        let layer_format = f.ui.layer_format();
        let res = self.res.as_mut().unwrap();
        if let Some((_, u)) = &ripple {
            queue.write_buffer(&res.ripple.uniform, 0, bytemuck::cast_slice(u));
        }
        let Res { fx, ripple: ripple_gpu, .. } = res;
        fx.add_format(device, layer_format);
        fx.set_srgb_blend(srgb_blend);
        fx.prepare_with_encoder(device, queue, f.encoder, &FxFrame { viewport: [size.0, size.1], scale: 1.0, layers: &layers, backdrop: None, sources: &[] }, &placements);

        // ---- Rune's UI pass, with our hook at every effect slot.
        let clear = f.rt.clear_color();
        f.prepare_ui();
        f.ui.draw_with_backdrop(f.encoder, f.target, clear, &mut |phase, s: &EffectSite<'_>| {
            if let Ok(k) = glass_at.binary_search(&s.index) {
                match phase {
                    // Pass is closed: build the frost blur pyramid from the backdrop copy.
                    EffectPhase::Backdrop(enc) => {
                        if let Some(bd) = s.backdrop {
                            fx.blur_backdrop(device, queue, enc, bd, k);
                        }
                    }
                    EffectPhase::Draw(pass) => fx.draw_layer_in(pass, s.format, s.origin, k),
                }
            } else if ripple.as_ref().is_some_and(|(at, _)| *at == s.index)
                && let EffectPhase::Draw(pass) = phase
            {
                ripple_gpu.draw(device, pass, s);
            }
        });
    }
}

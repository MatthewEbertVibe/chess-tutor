// Puts the finished picture into the window.

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0), uv);
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    return textureSample(picture, smooth_sampler, in.uv);
}

/// For a window that does the screen's encoding itself.
@fragment
fn fs_linear(in: Out) -> @location(0) vec4<f32> {
    let c = textureSample(picture, smooth_sampler, in.uv);
    return vec4(select(pow((c.rgb + 0.055) / 1.055, vec3(2.4)), c.rgb / 12.92, c.rgb < vec3(0.04045)), c.a);
}

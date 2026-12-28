// The 3D board: a lamp with soft shadows, turned wood, and a polished board on a dark table.
// Colours are worked out in linear light and written ready for the screen.

struct Globals {
    view_proj: mat4x4<f32>,
    light_proj: mat4x4<f32>,
    // Where the player looks from. `w` is the picture's size in pixels.
    eye: vec4<f32>,
    // Towards the lamp. `w` is how many feet are in use.
    lamp: vec4<f32>,
    light_square: vec4<f32>,
    dark_square: vec4<f32>,
    // A colour over each square, and how strongly.
    wash: array<vec4<f32>, 64>,
    // A dot, a ring and an outline on each square, from 0 to 1.
    marks: array<vec4<f32>, 64>,
    // Where the pieces stand: x, z, radius, and how firmly they touch the board.
    feet: array<vec4<f32>, 64>,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // x, y, z and the turn about the upright axis.
    @location(2) place: vec4<f32>,
    @location(3) color: vec4<f32>,
    // The material, a number that varies the grain, and the size.
    @location(4) look: vec4<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) own: vec3<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) look: vec4<f32>,
}

const PIECE = 0.0;
const BOARD = 1.0;
const TABLE = 2.0;
const ARROW = 3.0;

fn turned(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

@vertex
fn vs(in: In) -> Out {
    var out: Out;
    out.world = turned(in.pos * in.look.z, in.place.w) + in.place.xyz;
    out.normal = turned(in.normal, in.place.w);
    out.own = in.pos;
    out.color = in.color;
    out.look = in.look;
    out.clip = g.view_proj * vec4(out.world, 1.0);
    return out;
}

@vertex
fn vs_shadow(in: In) -> @builtin(position) vec4<f32> {
    return g.light_proj * vec4(turned(in.pos * in.look.z, in.place.w) + in.place.xyz, 1.0);
}

fn hash(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let e = vec2(0.0, 1.0);
    let low = mix(mix(hash(i), hash(i + e.yxx), u.x), mix(hash(i + e.xyx), hash(i + e.yyx), u.x), u.y);
    let high = mix(mix(hash(i + e.xxy), hash(i + e.yxy), u.x), mix(hash(i + e.xyy), hash(i + e.yyy), u.x), u.y);
    return mix(low, high, u.z);
}

/// Wood grain that runs along x, from about 0 to 1.
fn grain(p: vec3<f32>) -> f32 {
    let wave = noise(p * vec3(0.7, 3.0, 3.0));
    let rings = 0.5 + 0.5 * sin((p.z * 9.0 + p.y * 9.0 + wave * 7.0) * 2.2);
    let fibre = noise(p * vec3(3.0, 70.0, 70.0));
    return 0.65 * rings * noise(p * vec3(0.5, 2.0, 2.0) + 7.0) + 0.45 * fibre;
}

fn lit(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let at = g.light_proj * vec4(world + n * 0.03, 1.0);
    let uv = at.xy * vec2(0.5, -0.5) + 0.5;
    let texel = 1.0 / vec2<f32>(textureDimensions(shadow_map));
    var sum = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let off = vec2(f32(x), f32(y)) * texel * 1.4;
            sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + off, at.z - 0.0012);
        }
    }
    return sum / 25.0;
}

/// How open the board is to the room at a point, with pieces standing about.
fn open_at(p: vec2<f32>) -> f32 {
    var open = 1.0;
    for (var i = 0; i < i32(g.lamp.w); i++) {
        let foot = g.feet[i];
        let d = distance(p, foot.xy);
        open *= 1.0 - 0.62 * foot.w * (1.0 - smoothstep(foot.z * 0.75, foot.z * 2.1, d));
    }
    return open;
}

/// The room a polished surface reflects: a dim ceiling with one large, soft window.
fn room(r: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let sky = mix(vec3(0.05, 0.045, 0.04), vec3(0.30, 0.29, 0.28), smoothstep(-0.2, 1.0, r.y));
    let window = smoothstep(0.72, 0.93, dot(r, normalize(l * vec3(-0.8, 1.0, 0.7) + vec3(0.0, 0.25, 0.0))));
    return sky + window * vec3(0.75, 0.82, 0.92);
}

struct Surface {
    color: vec3<f32>,
    rough: f32,
    polish: f32,
    open: f32,
}

fn shade(s: Surface, world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let v = normalize(g.eye.xyz - world);
    let l = g.lamp.xyz;
    let h = normalize(v + l);
    let nl = dot(n, l);
    let nv = max(dot(n, v), 0.001);
    let nh = max(dot(n, h), 0.0);
    let shadow = lit(world, n);
    let sun = vec3(1.0, 0.93, 0.82) * 1.45;
    let above = vec3(0.27, 0.28, 0.31);
    let below = vec3(0.19, 0.14, 0.10);
    var color = s.color * mix(below, above, n.y * 0.5 + 0.5) * s.open;
    color += s.color * sun * max((nl + 0.12) / 1.12, 0.0) * mix(0.04, 1.0, shadow);
    // A gentle light from behind the player, so that dark pieces keep their shape.
    let fill = normalize(vec3(g.eye.x, 2.0, g.eye.z));
    color += s.color * vec3(0.22, 0.22, 0.24) * max(dot(n, fill), 0.0) * s.open;
    let a = s.rough * s.rough;
    let d = nh * nh * (a * a - 1.0) + 1.0;
    let gloss = a * a / (3.1416 * d * d) * 0.25 / max(mix(nv * max(nl, 0.0), 1.0, a), 0.05);
    let fresnel = 0.04 + 0.96 * pow(1.0 - max(dot(h, v), 0.0), 5.0);
    color += sun * gloss * fresnel * max(nl, 0.0) * shadow;
    let edge = 0.04 + 0.5 * pow(1.0 - nv, 5.0);
    color += room(reflect(-v, n), l) * edge * s.polish * s.open;
    return color;
}

/// A filmic curve, then the screen's own encoding.
fn develop(x: vec3<f32>) -> vec3<f32> {
    let y = clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0));
    return select(1.055 * pow(y, vec3(1.0 / 2.4)) - 0.055, y * 12.92, y < vec3(0.0031308));
}

/// Coverage of a shape whose edge is at 0, softened over a pixel.
fn inside(d: f32, w: f32) -> f32 {
    return 1.0 - smoothstep(-w, w, d);
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    let kind = in.look.x;
    // How much of the board one pixel covers, taken here since it may not be inside a branch.
    let w = max(length(fwidth(in.world.xz)) * 0.6, 0.0005);
    var s = Surface(in.color.rgb, 0.36, 1.0, 1.0);
    if kind == TABLE {
        let d = length(in.world.xz);
        let box_d = length(max(abs(in.world.xz) - 4.2, vec2(0.0)));
        s.open = mix(0.25, 1.0, smoothstep(0.0, 1.3, box_d));
        s.color *= 0.75 + 0.5 * grain(in.world * vec3(0.35, 1.0, 0.35));
        s.rough = 0.6;
        s.polish = 0.25;
        // Fades out before the picture ends.
        let side = 0.5 - abs(in.clip.xy / g.eye.w - 0.5);
        let alpha = (1.0 - smoothstep(4.8, 8.6, d)) * smoothstep(0.0, 0.07, min(side.x, side.y));
        return vec4(develop(shade(s, in.world, n) * 0.55) * alpha, alpha);
    }
    if kind == ARROW {
        let v = normalize(g.eye.xyz - in.world);
        let light = 0.72 + 0.35 * max(dot(n, g.lamp.xyz), 0.0) + 0.25 * pow(1.0 - max(dot(n, v), 0.0), 3.0);
        return vec4(develop(in.color.rgb * light), 1.0);
    }
    if kind == PIECE {
        let p = in.own.yzx + in.look.y * vec3(3.1, 5.7, 9.2);
        s.color *= 0.80 + 0.36 * grain(p * vec3(1.0, 0.8, 0.8));
        s.open = mix(0.45, 1.0, smoothstep(0.0, 0.45, in.world.y)) * mix(0.85, 1.0, n.y * 0.5 + 0.5);
        s.rough = 0.33;
        return vec4(develop(shade(s, in.world, n)), 1.0);
    }
    let at = in.world.xz;
    let edge = max(abs(at.x), abs(at.y));
    if edge > 4.0 || n.y < 0.5 {
        // The frame's grain follows its sides.
        let along = select(in.world.zyx, in.world, abs(at.y) > abs(at.x));
        s.color *= 0.70 + 0.6 * grain(along + 11.0);
        s.open = open_at(at) * mix(0.55, 1.0, smoothstep(-0.35, 0.0, in.world.y));
        let line = abs(edge - 4.06);
        s.color = mix(s.color, g.light_square.rgb * 0.7, inside(line - 0.012, w) * step(0.9, n.y));
    } else {
        let cell = clamp(vec2<i32>(i32(floor(at.x + 4.0)), i32(floor(4.0 - at.y))), vec2(0), vec2(7));
        let i = cell.y * 8 + cell.x;
        let local = fract(at + 4.0) - 0.5;
        // Along each way the squares alternate between -1 and 1; softening that keeps their edges smooth.
        let near = abs(fract(at * 0.5 + 0.25) - 0.5) * 4.0 - 1.0;
        let turn = clamp(near * 0.5 / w, vec2(-1.0), vec2(1.0));
        let dark = 0.5 - 0.5 * turn.x * turn.y;
        let shift = hash(vec3(vec2<f32>(cell), 3.0)) * 40.0;
        let g1 = grain(in.world * 1.2 + vec3(shift, 0.0, shift * 0.37));
        let wood = mix(g.light_square.rgb, g.dark_square.rgb, dark);
        // Deeper than on the flat board, so that white pieces stand out from the light squares.
        s.color = pow(wood, vec3(1.3)) * (0.56 + 0.34 * g1);
        let wash = g.wash[i];
        s.color = mix(s.color, wash.rgb, wash.a);
        let mark = g.marks[i];
        let r = length(local);
        let green = vec3(0.028, 0.147, 0.078);
        let shape = mark.x * inside(r - 0.15, w) + mark.y * inside(abs(r - 0.435) - 0.04, w);
        s.color = mix(s.color, green, 0.85 * clamp(shape, 0.0, 1.0));
        let rim = 0.5 - max(abs(local.x), abs(local.y));
        s.color = mix(s.color, vec3(0.95), 0.8 * mark.z * inside(rim - 0.045, w));
        s.color *= 1.0 - 0.35 * inside(rim - 0.006, w * 1.5);
        s.open = open_at(at);
        s.rough = 0.42;
    }
    return vec4(develop(shade(s, in.world, n)), 1.0);
}

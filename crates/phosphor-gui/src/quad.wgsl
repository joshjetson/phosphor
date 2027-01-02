// One rectangle per instance: a cell's background, a picture from the
// atlas in the text's colour, or one of a picture's shapes — a box, a line,
// part of a ring — covered smoothly from its exact outline. Positions are
// device pixels.

struct Globals {
    screen: vec2<f32>,
    // 1 when the window's surface wants linear colour, so the theme's
    // sRGB values are converted on the way out and land unchanged.
    linear: u32,
    // 1 on a light ground: the glow is the ink's darkness.
    light: u32,
    // The screen's ground, as the theme writes it.
    ground: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;

struct Instance {
    @builtin(vertex_index) corner: u32,
    @location(0) pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv: vec2<f32>,
    // Red in the lowest byte, then green, blue and alpha.
    @location(3) colour: u32,
    @location(4) mode: u32,
    @location(5) shape: vec4<f32>,
    // A gradient's colour at the bottom, packed as `colour` is.
    @location(6) colour2: u32,
    // How much light it gives off, against its colour (`scene`).
    @location(7) emit: f32,
};

struct Fragment {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) @interpolate(flat) mode: u32,
    @location(3) @interpolate(flat) shape: vec4<f32>,
    @location(4) @interpolate(flat) params: vec2<f32>,
    @location(5) @interpolate(flat) colour2: vec4<f32>,
    @location(6) @interpolate(flat) emit: f32,
};

const TAU: f32 = 6.2831853;

@vertex
fn vs(i: Instance) -> Fragment {
    // A strip of four corners: top left, top right, bottom left, bottom right.
    let corner = vec2<f32>(f32(i.corner & 1u), f32((i.corner >> 1u) & 1u));
    let px = i.pos + corner * i.size;
    var out: Fragment;
    out.clip = vec4<f32>(px.x / g.screen.x * 2.0 - 1.0, 1.0 - px.y / g.screen.y * 2.0, 0.0, 1.0);
    out.uv = i.uv + corner * i.size;
    out.colour = unpack4x8unorm(i.colour);
    out.mode = i.mode;
    out.shape = i.shape;
    out.params = i.uv;
    out.colour2 = unpack4x8unorm(i.colour2);
    out.emit = i.emit;
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

// How far `p` is outside a box (negative inside), its corners rounded by
// `r`: exact at straight edges, so a box on whole pixels is crisp.
fn box_distance(p: vec2<f32>, lo: vec2<f32>, hi: vec2<f32>, r: f32) -> f32 {
    let half = (hi - lo) * 0.5;
    let round = min(r, min(half.x, half.y));
    let q = abs(p - (lo + hi) * 0.5) - half + vec2<f32>(round);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - round;
}

fn segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ba = b - a;
    let h = clamp(dot(p - a, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(p - a - ba * h);
}

// A ring's middle line through `c`, radius `r`, run clockwise from the
// angle `start` to `stop` (anticlockwise from three o'clock, y up), with
// round ends: how far `p` is from it.
fn arc_distance(p: vec2<f32>, c: vec2<f32>, r: f32, start: f32, stop: f32) -> f32 {
    let v = p - c;
    let span = start - stop;
    var t = start - atan2(-v.y, v.x);
    t = t - floor(t / TAU) * TAU;
    if (span >= TAU || t <= span) {
        return abs(length(v) - r);
    }
    let a = c + r * vec2<f32>(cos(start), -sin(start));
    let b = c + r * vec2<f32>(cos(stop), -sin(stop));
    return min(length(p - a), length(p - b));
}

struct Out {
    @location(0) colour: vec4<f32>,
    // The light this pixel gives off, for the glow (`bloom.wgsl`).
    @location(1) light: vec4<f32>,
};

// The pixel, and the light it gives off: its colour by the quad's own
// weight, past a knee in how bright it is against the ground — the ground
// itself, the panels a shade off it, the grid's lines and the quiet greys
// give off nothing, so the background stays deep and only the bright and
// coloured things glow, in their own colour. On a light ground it is the
// ink's darkness that spreads.
@fragment
fn fs(f: Fragment) -> Out {
    let c = shade(f);
    var ground = g.ground.rgb;
    if (g.linear == 1u) {
        ground = to_linear(ground);
    }
    var light = c.rgb;
    var over = max(c.r, max(c.g, c.b)) - max(ground.r, max(ground.g, ground.b));
    if (g.light == 1u) {
        light = max(ground - c.rgb, vec3<f32>(0.0));
        over = max(light.r, max(light.g, light.b));
    }
    let stands = smoothstep(0.3, 0.72, over);
    var out: Out;
    out.colour = c;
    out.light = vec4<f32>(light * stands * f.emit, c.a);
    return out;
}

fn shade(f: Fragment) -> vec4<f32> {
    var c = f.colour;
    if (g.linear == 1u) {
        c = vec4<f32>(to_linear(c.rgb), c.a);
    }
    if (f.mode == 1u) {
        // The texel under this pixel exactly: pictures are drawn at the
        // screen's own size, so there is nothing to filter.
        let coverage = textureLoad(atlas, vec2<i32>(floor(f.uv)), 0).r;
        return vec4<f32>(c.rgb, c.a * coverage);
    }
    if (f.mode == 0u) {
        return c;
    }
    let p = f.clip.xy;
    if (f.mode == 5u) {
        // Shaded from the top edge to the bottom one — or, with the second
        // number set, the left edge to the right one — mixed as the theme's
        // own colours are written, then made linear where the screen is.
        var t = clamp((p.y - f.shape.y) / max(f.shape.w - f.shape.y, 1.0), 0.0, 1.0);
        if (f.params.y > 0.5) {
            t = clamp((p.x - f.shape.x) / max(f.shape.z - f.shape.x, 1.0), 0.0, 1.0);
        }
        var m = mix(f.colour, f.colour2, t);
        if (g.linear == 1u) {
            m = vec4<f32>(to_linear(m.rgb), m.a);
        }
        let d = box_distance(p, f.shape.xy, f.shape.zw, f.params.x);
        return vec4<f32>(m.rgb, m.a * clamp(0.5 - d, 0.0, 1.0));
    }
    if (f.mode == 7u || f.mode == 8u) {
        // Slanting sides between a flat top and bottom (`params` their
        // heights; `shape` the top's left and right, the bottom's), shaded
        // top to bottom — or, as a rod, from the middle out to the sides
        // along a curve that stays bright across the middle and falls
        // away at the edges. Each side's distance is measured square to
        // it, so a slanted edge is as smooth as a straight one.
        let y0 = f.params.x;
        let y1 = f.params.y;
        let h = max(y1 - y0, 1e-3);
        let t = clamp((p.y - y0) / h, 0.0, 1.0);
        let left = mix(f.shape.x, f.shape.z, t);
        let right = mix(f.shape.y, f.shape.w, t);
        let dl = (left - p.x) * h / length(vec2<f32>(h, f.shape.z - f.shape.x));
        let dr = (p.x - right) * h / length(vec2<f32>(h, f.shape.w - f.shape.y));
        let d = max(max(y0 - p.y, p.y - y1), max(dl, dr));
        var k = t;
        if (f.mode == 8u) {
            let s = clamp((p.x - left) / max(right - left, 1e-3) * 2.0 - 1.0, -1.0, 1.0);
            k = s * s;
        }
        var m = mix(f.colour, f.colour2, k);
        if (g.linear == 1u) {
            m = vec4<f32>(to_linear(m.rgb), m.a);
        }
        return vec4<f32>(m.rgb, m.a * clamp(0.5 - d, 0.0, 1.0));
    }
    if (f.mode == 6u) {
        // A light: full over the box, falling away smoothly past it, the
        // fall squared so its edge is never seen.
        let d = max(box_distance(p, f.shape.xy, f.shape.zw, 0.0), 0.0);
        let k = 1.0 - smoothstep(0.0, max(f.params.x, 1.0), d);
        return vec4<f32>(c.rgb, c.a * k * k);
    }
    // A shape: covered by how far inside it this pixel's middle is.
    var d = 0.0;
    if (f.mode == 2u) {
        d = box_distance(p, f.shape.xy, f.shape.zw, f.params.x);
        if (f.params.y > 0.0) {
            d = abs(d + f.params.y * 0.5) - f.params.y * 0.5;
        }
    } else if (f.mode == 3u) {
        d = segment_distance(p, f.shape.xy, f.shape.zw) - f.params.x * 0.5;
    } else {
        d = arc_distance(p, f.shape.xy, f.shape.z, f.params.x, f.params.y) - f.shape.w * 0.5;
    }
    return vec4<f32>(c.rgb, c.a * clamp(0.5 - d, 0.0, 1.0));
}

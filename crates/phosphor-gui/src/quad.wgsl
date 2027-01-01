// One rectangle per instance: a cell's background, or a picture from the
// atlas in the text's colour. Positions are device pixels.

struct Globals {
    screen: vec2<f32>,
    // 1 when the window's surface wants linear colour, so the theme's
    // sRGB values are converted on the way out and land unchanged.
    linear: u32,
    pad: u32,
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
};

struct Fragment {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) @interpolate(flat) mode: u32,
};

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
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(f: Fragment) -> @location(0) vec4<f32> {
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
    return c;
}

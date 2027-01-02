// The phosphor glow. The quads' pass leaves, beside the frame, how much
// light each pixel gives off (`quad.wgsl`'s second target). That light is
// halved in size a few times, softened on the way down, and brought back
// up with each size added in — a tight glow round a line and a wide one
// round it together, as a neon tube or a phosphor screen has — then laid
// over the frame behind its sharp shapes.

struct Params {
    // One texel of the texture read, as a fraction of it.
    texel: vec2<f32>,
    // How far apart the taps are, in those texels.
    spread: f32,
    // Coming up: how much of this size's own light is added in.
    // Laid over the frame: how strong the glow is.
    weight: f32,
    // Coming up: how much of the wider glow below is kept, so the tight
    // glow round a line is stronger than the halo far out.
    // Laid over the frame: how much less glow lands on the lit pixels
    // themselves, so letters stay sharp with their glow behind them.
    mask: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var soft: sampler;
// Coming up, this size's own light on the way down; laid over the frame,
// the full-size light, for the mask.
@group(0) @binding(3) var own: texture_2d<f32>;

struct Pixel {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// One triangle over the whole target.
@vertex
fn vs(@builtin(vertex_index) i: u32) -> Pixel {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Pixel;
    out.clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

fn tap(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(src, soft, uv, 0.0);
}

// Half the size: the middle and four corners round it.
@fragment
fn down(f: Pixel) -> @location(0) vec4<f32> {
    let h = p.texel * p.spread;
    var sum = tap(f.uv) * 4.0;
    sum += tap(f.uv - h);
    sum += tap(f.uv + h);
    sum += tap(f.uv + vec2<f32>(h.x, -h.y));
    sum += tap(f.uv - vec2<f32>(h.x, -h.y));
    return sum / 8.0;
}

// Twice the size: a ring of eight taps round the pixel, and this size's
// own light added in.
@fragment
fn up(f: Pixel) -> @location(0) vec4<f32> {
    let h = p.texel * p.spread;
    var sum = tap(f.uv + vec2<f32>(-h.x * 2.0, 0.0));
    sum += tap(f.uv + vec2<f32>(-h.x, h.y)) * 2.0;
    sum += tap(f.uv + vec2<f32>(0.0, h.y * 2.0));
    sum += tap(f.uv + vec2<f32>(h.x, h.y)) * 2.0;
    sum += tap(f.uv + vec2<f32>(h.x * 2.0, 0.0));
    sum += tap(f.uv + vec2<f32>(h.x, -h.y)) * 2.0;
    sum += tap(f.uv + vec2<f32>(0.0, -h.y * 2.0));
    sum += tap(f.uv + vec2<f32>(-h.x, -h.y)) * 2.0;
    return sum / 12.0 * p.mask + textureSampleLevel(own, soft, f.uv, 0.0) * p.weight;
}

// The glow, ready to lay over the frame: eased so a crowd of light never
// clips to a flat white, and kept off the lit pixels themselves. The
// blend does the rest — over a dark ground it lightens as a screen does,
// over a light one it darkens as ink soaks into paper.
@fragment
fn lay(f: Pixel) -> @location(0) vec4<f32> {
    let glow = tap(f.uv).rgb * p.weight;
    let eased = vec3<f32>(1.0) - exp(-glow);
    let lit = textureLoad(own, vec2<i32>(floor(f.clip.xy)), 0).rgb;
    let behind = 1.0 - p.mask * clamp(max(lit.r, max(lit.g, lit.b)) * 2.0, 0.0, 1.0);
    return vec4<f32>(eased * behind, 1.0);
}

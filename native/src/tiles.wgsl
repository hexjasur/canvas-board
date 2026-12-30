struct Scene {
    // rows of the world -> camera rotation
    rx: vec4f, ry: vec4f, rz: vec4f,
    // x, y projection scale; grid spacing in world units; 1 = sRGB target
    proj: vec4f,
};
@group(0) @binding(0) var<uniform> scene: Scene;
@group(0) @binding(1) var tiny: texture_2d_array<f32>;
@group(0) @binding(2) var mid: texture_2d_array<f32>;
@group(0) @binding(3) var high: texture_2d_array<f32>;
@group(0) @binding(4) var samp: sampler;

struct Tile {
    // relative to the eye, so big worlds keep their precision
    @location(0) center: vec3f,
    @location(1) right: vec3f,
    @location(2) down: vec3f,
    @location(3) uv: vec4f,
    @location(4) color: vec4f,
    // fade-in of the picture, selection border in px, blur, 1 = background grid
    @location(5) look: vec4f,
    // layer, level (3 = no picture yet)
    @location(6) tex: vec2u,
};

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) half: vec2f,
    @location(2) @interpolate(flat) uv: vec4f,
    @location(3) @interpolate(flat) color: vec4f,
    @location(4) @interpolate(flat) look: vec4f,
    @location(5) @interpolate(flat) tex: vec2u,
};

@vertex
fn vs(@builtin(vertex_index) i: u32, t: Tile) -> Out {
    let q = vec2f(f32((0x32u >> i) & 1u), f32((0x2cu >> i) & 1u)) * 2.0 - 1.0;
    let p = t.center + t.right * q.x + t.down * q.y;
    let v = vec3f(dot(scene.rx.xyz, p), dot(scene.ry.xyz, p), dot(scene.rz.xyz, p));
    var o: Out;
    o.clip = vec4f(v.x * scene.proj.x, -v.y * scene.proj.y, 0.5 * v.z, v.z);
    o.half = vec2f(length(t.right), length(t.down));
    o.at = q * o.half;
    o.uv = t.uv;
    o.color = t.color;
    o.look = t.look;
    o.tex = t.tex;
    return o;
}

fn pick(level: u32, layer: u32, uv: vec2f) -> vec3f {
    switch level {
        case 0u: { return textureSampleLevel(tiny, samp, uv, layer, 0.0).rgb; }
        case 1u: { return textureSampleLevel(mid, samp, uv, layer, 0.0).rgb; }
        default: { return textureSampleLevel(high, samp, uv, layer, 0.0).rgb; }
    }
}

@fragment
fn fs(o: Out) -> @location(0) vec4f {
    let px = max(length(vec2f(dpdx(o.at.x), dpdy(o.at.x))), 1e-6);
    let dx = dpdx(o.at) / (2.0 * o.half);
    let dy = dpdy(o.at) / (2.0 * o.half);
    var rgb: vec3f;
    var a = o.color.a;

    if o.look.w > 0.5 {
        let g = scene.proj.z;
        let world = o.at + o.uv.xy;
        let d = length((fract(world / g + 0.5) - 0.5) * g) / px;
        a *= clamp(1.6 - d, 0.0, 1.0);
        rgb = o.color.rgb;
    } else {
        let radius = min(5.0, min(o.half.x, o.half.y) * 0.2);
        let c = abs(o.at) - o.half + radius;
        let dist = length(max(c, vec2f(0.0))) + min(max(c.x, c.y), 0.0) - radius;
        a *= clamp(0.5 - dist / px, 0.0, 1.0);

        rgb = o.color.rgb;
        if o.tex.y < 3u {
            let span = o.uv.zw - o.uv.xy;
            let q = o.at / (2.0 * o.half) + 0.5;
            var sum = vec3f(0.0);
            if o.look.z > 0.0 {
                var total = 0.0;
                for (var i = 0; i < 49; i++) {
                    let g = vec2f(f32(i % 7) - 3.0, f32(i / 7) - 3.0);
                    let weight = exp(-dot(g, g) * 0.13);
                    total += weight;
                    sum += weight * pick(o.tex.y, o.tex.x, o.uv.xy + span * clamp(q + g * 0.055, vec2f(0.0), vec2f(1.0)));
                }
                sum /= total;
            } else {
                // four taps inside the pixel keep small tiles from shimmering
                for (var i = 0; i < 4; i++) {
                    let k = vec2f(f32(i & 1) - 0.5, f32(i >> 1) - 0.5) * 0.5;
                    sum += pick(o.tex.y, o.tex.x, o.uv.xy + span * clamp(q + dx * k.x + dy * k.y, vec2f(0.0), vec2f(1.0)));
                }
                sum *= 0.25;
            }
            rgb = mix(rgb, sum, o.look.x);
        }
        if o.look.y > 0.0 {
            rgb = mix(rgb, vec3f(0.831, 1.0, 0.227), clamp(dist / px + o.look.y + 0.5, 0.0, 1.0));
        }
    }
    if scene.proj.w > 0.5 {
        rgb = pow(rgb, vec3f(2.2));
    }
    return vec4f(rgb * a, a);
}

@group(0) @binding(0) var<storage,read_write> pixels: array<u32>;
@group(0) @binding(1) var<storage,read_write> count: atomic<u32>;
@group(0) @binding(2) var<uniform> mode: u32;

@compute @workgroup_size(128)
fn scan(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&pixels) { return; }
    let p = pixels[id.x];
    let a = p >> 24u;
    let c = (vec3<u32>(p) >> vec3<u32>(0u, 8u, 16u)) & vec3<u32>(255u);
    if mode == 1u {
        let rgb = (c * a + vec3<u32>(255u * (255u - a))) / 255u;
        pixels[id.x] = 0xff000000u | rgb.r | (rgb.g << 8u) | (rgb.b << 16u);
        return;
    }
    if a == 0u { return; }
    let hi = max(max(c.r,c.g),c.b);
    let lo = min(min(c.r,c.g),c.b);
    let colored = (hi-lo)*255u > 16u*hi;
    if mode == 0u {
        if colored { atomicAdd(&count,1u); }
        return;
    }
    let brightness = (299u*c.r + 587u*c.g + 114u*c.b + 500u) / 1000u;
    if (colored || brightness >= mode) && lo != 255u {
        pixels[id.x] = p | 0xffffffu;
        atomicStore(&count,1u);
    }
}

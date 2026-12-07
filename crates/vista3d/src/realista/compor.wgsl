// Composição da luz indireta (B2): troca o ambiente da fase A pelo céu visível e pelo rebatimento
// do compute, ANTES da curva de tom (o vidro é desenhado depois, por cima).
//
//   cache A = a fase A completa (com o ambiente), antes do vidro
//   cache B = a fase A sem os dois termos de ambiente (sol, luzes, emissão), antes do vidro
//   C       = B + exposição * (ceu_visivel + indireta) * albedo
//   saída   = mistura(A, C, peso)            peso = min(1, amostras / 8)
//
// Céu e espelhos planares ficam com a fase A (o compute não os calcula). O compute grava os dois
// canais divididos pelo albedo do ponto (demodulação); aqui o albedo volta.

struct Params {
    // x: largura; y: altura; z: fator de exposição; w: peso da mistura (0 = só a fase A).
    a: vec4<f32>,
    // x: 1 / amostras; y: 1 = multiplica pelo albedo (acúmulo demodulado).
    b: vec4<f32>,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var cache_a: texture_2d<f32>;
@group(0) @binding(2) var cache_b: texture_2d<f32>;
@group(0) @binding(3) var profundidade: texture_2d<f32>;
@group(0) @binding(4) var base_metalico: texture_2d<f32>;
@group(0) @binding(5) var<storage, read> acc: array<f32>;

@vertex
fn vs_tela(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_compor(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(pos.xy);
    let a = textureLoad(cache_a, px, 0);
    let gb = textureLoad(base_metalico, px, 0);
    if (textureLoad(profundidade, px, 0).x >= 1.0 || gb.w < -0.5 || p.a.w <= 0.0) {
        return a;
    }
    let largura = u32(p.a.x);
    let i = (u32(px.y) * largura + u32(px.x)) * 6u;
    let k = p.b.x;
    let ind = vec3<f32>(acc[i], acc[i + 1u], acc[i + 2u]) * k;
    let ceu = vec3<f32>(acc[i + 3u], acc[i + 4u], acc[i + 5u]) * k;
    var albedo = vec3<f32>(1.0);
    if (p.b.y > 0.5) {
        albedo = max(gb.xyz, vec3<f32>(1e-3));
    }
    let b = textureLoad(cache_b, px, 0);
    let c = b.rgb + min((ind + ceu) * albedo * p.a.z, vec3<f32>(1000.0));
    return vec4<f32>(mix(a.rgb, c, p.a.w), 1.0);
}

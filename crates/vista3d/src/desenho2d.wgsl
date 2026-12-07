// Shaders do desenho 2D (planta, elevação, corte, detalhe). Segmentos com espessura em pixels,
// suavizados pela distância ao segmento (cantos redondos), e triângulos cheios. Os vértices vêm
// em `f32` relativos a uma origem; o deslocamento até o centro da janela vem no uniforme.

struct Globais {
    // Largura e altura do alvo, em pixels.
    tamanho: vec2<f32>,
    // Pixels por unidade do desenho (o inverso das unidades por pixel).
    pixels_por_unidade: f32,
    sobra: f32,
    // (origem - centro da janela) em pixels, com o Y do desenho (para cima).
    deslocamento: vec2<f32>,
    sobra2: vec2<f32>,
};

@group(0) @binding(0) var<uniform> g: Globais;

// Do ponto relativo (unidades do desenho) ao pixel do alvo (Y para baixo).
fn para_pixel(p: vec2<f32>) -> vec2<f32> {
    let q = p * g.pixels_por_unidade + g.deslocamento;
    return vec2<f32>(g.tamanho.x * 0.5 + q.x, g.tamanho.y * 0.5 - q.y);
}

fn para_clip(px: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(px.x / g.tamanho.x * 2.0 - 1.0, 1.0 - px.y / g.tamanho.y * 2.0, 0.0, 1.0);
}

// ---------------------------------------------------------------- segmentos (instanciados)

struct EntradaSegmento {
    @location(0) a: vec2<f32>,
    @location(1) b: vec2<f32>,
    @location(2) cor: vec4<f32>,
    @location(3) largura: f32,
};

struct SaidaSegmento {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) a: vec2<f32>,
    @location(1) @interpolate(flat) b: vec2<f32>,
    @location(2) @interpolate(flat) meia: f32,
    @location(3) @interpolate(flat) cor: vec4<f32>,
};

@vertex
fn vs_segmento(@builtin(vertex_index) vi: u32, s: EntradaSegmento) -> SaidaSegmento {
    let a = para_pixel(s.a);
    let b = para_pixel(s.b);
    let meia = max(s.largura, 0.0) * 0.5;
    // Meia espessura mais a franja da suavização (1 pixel).
    let ext = meia + 1.0;
    let d0 = b - a;
    let c = length(d0);
    var d = vec2<f32>(1.0, 0.0);
    if (c > 1e-6) {
        d = d0 / c;
    }
    let n = vec2<f32>(-d.y, d.x);
    // Dois triângulos: (0,1,2) e (2,1,3), com u ao longo e v no través.
    var us = array<f32, 6>(-1.0, 1.0, -1.0, -1.0, 1.0, 1.0);
    var vs = array<f32, 6>(-1.0, -1.0, 1.0, 1.0, -1.0, 1.0);
    let u = us[vi];
    let v = vs[vi];
    var base = a - d * ext;
    if (u > 0.0) {
        base = b + d * ext;
    }
    let p = base + n * (v * ext);
    var o: SaidaSegmento;
    o.pos = para_clip(p);
    o.a = a;
    o.b = b;
    o.meia = meia;
    o.cor = s.cor;
    return o;
}

@fragment
fn fs_segmento(e: SaidaSegmento) -> @location(0) vec4<f32> {
    let p = e.pos.xy;
    let ba = e.b - e.a;
    let pa = p - e.a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-12), 0.0, 1.0);
    let dist = length(pa - ba * h);
    let cobertura = clamp(e.meia + 0.5 - dist, 0.0, 1.0);
    if (cobertura <= 0.0) {
        discard;
    }
    return vec4<f32>(e.cor.rgb, e.cor.a * cobertura);
}

// ---------------------------------------------------------------- triângulos

struct EntradaVertice {
    @location(0) pos: vec2<f32>,
    @location(1) cor: vec4<f32>,
};

struct SaidaVertice {
    @builtin(position) pos: vec4<f32>,
    @location(0) cor: vec4<f32>,
};

@vertex
fn vs_triangulo(v: EntradaVertice) -> SaidaVertice {
    var o: SaidaVertice;
    o.pos = para_clip(para_pixel(v.pos));
    o.cor = v.cor;
    return o;
}

@fragment
fn fs_triangulo(e: SaidaVertice) -> @location(0) vec4<f32> {
    return e.cor;
}

// Gerador das texturas procedurais NA GPU: só passes de fragmento (sem compute e sem buffers de
// armazenamento, como pede o dispositivo do Slint). É a mesma receita do gerador de referência em
// Rust (`geradas.rs`/`ruido.rs`): hash de inteiros `u32` e as quatro operações, ruído de valor
// periódico (a textura repete sem emenda), um padrão por tipo.
//
// Passes (ver `gpu.rs`):
//   fs_gerar       cor sRGB + rugosidade (alfa) no nível 0 da camada de cor e a altura em ponto fixo
//                  de 24 bits (num alvo auxiliar RGBA8);
//   fs_normal      o mapa de normais do nível 0 a partir das alturas (diferenças centrais com volta);
//   fs_mip_cor     um nível de mipmap da cor (média 2x2 em luz linear: amostrar sRGB e gravar em
//                  sRGB faz a conversão sozinho; a rugosidade, no alfa, é média simples);
//   fs_mip_normal  um nível de mipmap das normais (média dos vetores, renormalizada; a plana, (0, 0, 1),
//                  quando a média se anula).

struct Parametros {
    // x: tipo; y: lado; z: semente; w: reservado.
    a: vec4<u32>,
    // xy: tamanho físico coberto (mm); zw: tamanho do texel (mm).
    tam: vec4<f32>,
    cor0: vec4<f32>,
    cor1: vec4<f32>,
    cor2: vec4<f32>,
    p0: vec4<f32>,
    p1: vec4<f32>,
    p2: vec4<f32>,
};

@group(0) @binding(0) var<uniform> par: Parametros;
// Alturas em ponto fixo (passe de normais).
@group(0) @binding(1) var alturas: texture_2d<f32>;
// Passes de mipmap: o array INTEIRO (todas as camadas) do nível anterior, e a camada que está sendo
// reduzida num uniforme. A vista de uma camada só de um array não funciona no backend GL/WebGL2
// do wgpu; com o array inteiro (só o nível `n - 1`) e `textureLoad(..., camada, 0)` funciona nele
// e nos backends de vista de camada de verdade.
@group(0) @binding(2) var anterior: texture_2d_array<f32>;
struct CamadaDoMip {
    // x: a camada; yzw: reservados.
    v: vec4<u32>,
};
@group(0) @binding(3) var<uniform> alvo_mip: CamadaDoMip;

struct SaidaTela {
    @builtin(position) posicao: vec4<f32>,
};

@vertex
fn vs_tela(@builtin(vertex_index) i: u32) -> SaidaTela {
    var s: SaidaTela;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    s.posicao = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    return s;
}

// ---------------------------------------------------------------------------------------------
// Ruído periódico
// ---------------------------------------------------------------------------------------------

fn mistura32(entrada: u32) -> u32 {
    var x = entrada;
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return x;
}

// O hash de um ponto do reticulado e `mistura32(ix * K ^ mistura32(iy + K2) ^ mistura32(semente + K3))`:
// os dois termos de dentro dependem so da linha e da semente, entao quem amostra varios pontos
// calcula cada um uma vez (a semente por oitava, a linha uma vez para os dois cantos) e so refaz
// o ultimo `mistura32` por canto. A conta e a mesma de `hash2` (bytes iguais).
fn hash_da_semente(semente: u32) -> u32 {
    return mistura32(semente + 0xc2b2ae35u);
}

fn hash_da_linha(iy: u32) -> u32 {
    return mistura32(iy + 0x85ebca6bu);
}

fn hash2_com(ix: u32, hash_linha: u32, hash_semente: u32) -> f32 {
    let h = mistura32((ix * 0x9e3779b1u) ^ hash_linha ^ hash_semente);
    return f32(h >> 8u) / 16777216.0;
}

fn hash2(ix: u32, iy: u32, semente: u32) -> f32 {
    return hash2_com(ix, hash_da_linha(iy), hash_da_semente(semente));
}

fn suave(t: f32) -> f32 {
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

fn valor_periodico(x: f32, y: f32, periodo_x: u32, periodo_y: u32, semente: u32) -> f32 {
    let px = max(periodo_x, 1u);
    let py = max(periodo_y, 1u);
    let fx = floor(x);
    let fy = floor(y);
    let tx = suave(x - fx);
    let ty = suave(y - fy);
    let ix = u32(fx);
    let iy = u32(fy);
    let hs = hash_da_semente(semente);
    let jx0 = ix % px;
    let jx1 = (ix + 1u) % px;
    let hl0 = hash_da_linha(iy % py);
    let hl1 = hash_da_linha((iy + 1u) % py);
    let v00 = hash2_com(jx0, hl0, hs);
    let v10 = hash2_com(jx1, hl0, hs);
    let v01 = hash2_com(jx0, hl1, hs);
    let v11 = hash2_com(jx1, hl1, hs);
    let em_cima = v00 + (v10 - v00) * tx;
    let embaixo = v01 + (v11 - v01) * tx;
    return em_cima + (embaixo - em_cima) * ty;
}

fn fbm_periodico(u: f32, v: f32, celulas_x: u32, celulas_y: u32, oitavas: u32, semente: u32) -> f32 {
    var soma = 0.0;
    var peso = 1.0;
    var total = 0.0;
    var cx = max(celulas_x, 1u);
    var cy = max(celulas_y, 1u);
    for (var o = 0u; o < max(oitavas, 1u); o = o + 1u) {
        soma = soma + peso * valor_periodico(u * f32(cx), v * f32(cy), cx, cy, semente + o * 0x01000193u);
        total = total + peso;
        peso = peso * 0.5;
        cx = min(cx * 2u, 65536u);
        cy = min(cy * 2u, 65536u);
    }
    return soma / total;
}

// ---------------------------------------------------------------------------------------------
// Padrões
// ---------------------------------------------------------------------------------------------

struct Ponto {
    // Cor sRGB, 0..1.
    cor: vec3<f32>,
    // Altura (mm).
    altura: f32,
    // Fator de rugosidade (1 = a do material).
    rugosidade: f32,
};

fn passo(a: f32, b: f32, x: f32) -> f32 {
    if (abs(b - a) < 1.0e-9) {
        return select(0.0, 1.0, x >= a);
    }
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn volta(d: f32) -> f32 {
    return d - floor(d + 0.5);
}

fn mistura_cor(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
    return a + (b - a) * clamp(t, 0.0, 1.0);
}

// p0: x = anéis, y = células das fibras finas, z = células dos poros.
fn madeira(u: f32, v: f32) -> Ponto {
    let semente = par.a.z;
    let tam = par.tam.xy;
    let aneis = par.p0.x;
    let fibras_v = u32(par.p0.y);
    let poros_v = u32(par.p0.z);
    let desvio = fbm_periodico(u, v, 2u, 5u, 3u, semente ^ 0x11u) - 0.5;
    let largo = fbm_periodico(u, v, 1u, 3u, 2u, semente ^ 0x13u) - 0.5;
    var r = v * aneis + desvio * 9.0 + largo * 14.0;
    var escurece = 0.0;
    let hs = hash_da_semente(semente);
    for (var k = 0u; k < 2u; k = k + 1u) {
        let ku = 0.12 + 0.76 * hash2_com(k, hash_da_linha(11u), hs);
        let kv = 0.12 + 0.76 * hash2_com(k, hash_da_linha(23u), hs);
        let raio = min(22.0 + 26.0 * hash2_com(k, hash_da_linha(37u), hs), tam.y * 0.2);
        let du = volta(u - ku) * tam.x / (raio * 2.2);
        let dv = volta(v - kv) * tam.y / raio;
        let d2 = du * du + dv * dv;
        let w = max(1.0 - d2 * 0.35, 0.0);
        r = r + w * w * 4.0 * select(-1.0, 1.0, dv >= 0.0);
        escurece = escurece + passo(0.9, 0.0, d2) * 0.5;
    }
    let tri = abs((r - floor(r)) - 0.5) * 2.0;
    let anel = passo(0.2, 0.95, tri);
    let fibra = fbm_periodico(u, v, 5u, fibras_v, 2u, semente ^ 0x22u);
    let poro = valor_periodico(u * 24.0, v * f32(poros_v), 24u, poros_v, semente ^ 0x33u);
    let tom = clamp(0.34 * anel + 0.42 * fibra + 0.14 * poro + 0.1 * (largo + 0.5) + escurece * 0.5, 0.0, 1.0);
    var cor = mistura_cor(par.cor0.rgb, par.cor1.rgb, tom);
    cor = cor * (1.0 + (poro - 0.5) * 0.10);
    var p: Ponto;
    p.cor = cor;
    p.altura = (poro - 0.5) * 0.08 + anel * 0.03;
    p.rugosidade = 1.0 + (poro - 0.5) * 0.5;
    return p;
}

// cor0 = base, cor1 = clara, cor2 = escura; p0: x = células, y = células finas.
fn pedra(u: f32, v: f32) -> Ponto {
    let semente = par.a.z;
    let celulas = u32(par.p0.x);
    let finas = u32(par.p0.y);
    let g = fbm_periodico(u, v, celulas, celulas, 2u, semente ^ 0x41u);
    let f = valor_periodico(u * f32(finas), v * f32(finas), finas, finas, semente ^ 0x42u);
    let n = 0.65 * g + 0.35 * f;
    var cor = par.cor0.rgb;
    cor = mistura_cor(cor, par.cor1.rgb, passo(0.56, 0.68, n));
    cor = mistura_cor(cor, par.cor2.rgb, passo(0.44, 0.32, n));
    let veio = fbm_periodico(u, v, 2u, 3u, 3u, semente ^ 0x43u);
    cor = cor * (1.0 + (veio - 0.5) * 0.12);
    var p: Ponto;
    p.cor = cor;
    p.altura = (f - 0.5) * 0.02;
    p.rugosidade = 0.55 + 0.25 * f;
    return p;
}

// cor0 = peça, cor1 = junta; p0: x,y = peças em x e y, z,w = passo (mm); p1: x = junta (mm),
// y = texel (mm), z = variação entre peças, w = manchas; p2: x = rugosidade da peça.
fn ladrilho(u: f32, v: f32) -> Ponto {
    let semente = par.a.z;
    let tam = par.tam.xy;
    let nx = i32(par.p0.x);
    let ny = i32(par.p0.y);
    let passo_mm = par.p0.zw;
    let junta = par.p1.x;
    let texel = par.p1.y;
    let x = u * tam.x;
    let y = v * tam.y;
    let ix = floor(x / passo_mm.x);
    let iy = floor(y / passo_mm.y);
    let lx = x - ix * passo_mm.x;
    let ly = y - iy * passo_mm.y;
    let d = min(min(lx, passo_mm.x - lx), min(ly, passo_mm.y - ly));
    var cobertura = 1.0;
    if (junta >= 0.01) {
        cobertura = passo(-0.5 * texel, 0.5 * texel, d - junta * 0.5);
    }
    let pi = u32(((i32(ix) % nx) + nx) % nx);
    let pj = u32(((i32(iy) % ny) + ny) % ny);
    let variacao = (hash2(pi, pj, semente ^ 0x51u) - 0.5) * 2.0 * par.p1.z;
    let manchas = (fbm_periodico(u, v, 4u * u32(nx), 4u * u32(ny), 3u, semente ^ 0x52u) - 0.5) * par.p1.w * 2.0;
    let peca = par.cor0.rgb * (1.0 + variacao + manchas);
    let ruido_junta = (valor_periodico(u * 200.0, v * 200.0, 200u, 200u, semente ^ 0x53u) - 0.5) * 0.12;
    let junta_cor = par.cor1.rgb * (1.0 + ruido_junta);
    var borda = 0.0;
    if (junta >= 0.01) {
        borda = 1.0 - passo(0.0, 1.5, d - junta * 0.5);
    }
    var p: Ponto;
    p.cor = mistura_cor(junta_cor, peca, cobertura);
    p.altura = -0.6 * (1.0 - cobertura) - 0.12 * borda * cobertura;
    p.rugosidade = 1.6 + (par.p2.x - 1.6) * cobertura;
    return p;
}

// cor0 = base; p0: x = células dos poros.
fn concreto(u: f32, v: f32) -> Ponto {
    let semente = par.a.z;
    let poros = u32(par.p0.x);
    let nuvem = fbm_periodico(u, v, 4u, 4u, 4u, semente ^ 0x61u);
    let pv = valor_periodico(u * f32(poros), v * f32(poros), poros, poros, semente ^ 0x62u);
    let furo = passo(0.9, 0.97, pv);
    var p: Ponto;
    p.cor = par.cor0.rgb * (1.0 + (nuvem - 0.5) * 0.24 - furo * 0.18);
    p.altura = (nuvem - 0.5) * 0.3 - furo * 0.25;
    p.rugosidade = 1.15 + (nuvem - 0.5) * 0.3;
    return p;
}

// cor0 = base; p0: x = células finas, y = células médias.
fn metal_escovado(u: f32, v: f32) -> Ponto {
    let semente = par.a.z;
    let fino = u32(par.p0.x);
    let medio = u32(par.p0.y);
    let a = valor_periodico(u * 3.0, v * f32(fino), 3u, fino, semente ^ 0x71u);
    let b = valor_periodico(u * 7.0, v * f32(medio), 7u, medio, semente ^ 0x72u);
    let s = 0.6 * a + 0.4 * b;
    var p: Ponto;
    p.cor = par.cor0.rgb * (1.0 + (s - 0.5) * 0.16);
    p.altura = (s - 0.5) * 0.02;
    p.rugosidade = 0.9 + (s - 0.5) * 0.5;
    return p;
}

fn laminado(x: u32, y: u32, u: f32, v: f32) -> Ponto {
    let semente = par.a.z;
    let micro = hash2(x, y, semente ^ 0x81u);
    let mancha = fbm_periodico(u, v, 3u, 3u, 2u, semente ^ 0x82u);
    var p: Ponto;
    p.cor = par.cor0.rgb * (1.0 + (micro - 0.5) * 0.02 + (mancha - 0.5) * 0.015);
    p.altura = (micro - 0.5) * 0.004;
    p.rugosidade = 1.0;
    return p;
}

fn srgb_para_linear(c: vec3<f32>) -> vec3<f32> {
    let k = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((k + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), k / 12.92, k <= vec3<f32>(0.04045));
}

struct SaidaGerar {
    // Cor (sRGB gravada em alvo sRGB: o shader entrega a cor em luz linear) e rugosidade no alfa.
    @location(0) cor: vec4<f32>,
    // Altura em ponto fixo de 24 bits nos canais r, g, b de um alvo RGBA8.
    @location(1) altura: vec4<f32>,
};

@fragment
fn fs_gerar(@builtin(position) pos: vec4<f32>) -> SaidaGerar {
    let lado = f32(par.a.y);
    let x = u32(pos.x);
    let y = u32(pos.y);
    let u = pos.x / lado;
    let v = pos.y / lado;
    var p: Ponto;
    switch par.a.x {
        case 0u: { p = madeira(u, v); }
        case 1u: { p = pedra(u, v); }
        case 2u: { p = ladrilho(u, v); }
        case 3u: { p = concreto(u, v); }
        case 4u: { p = metal_escovado(u, v); }
        default: { p = laminado(x, y, u, v); }
    }
    var s: SaidaGerar;
    s.cor = vec4<f32>(srgb_para_linear(p.cor), clamp(p.rugosidade * 128.0 / 255.0, 0.0, 1.0));
    // Alturas em [-1, 1] mm viram [0, 1] em 24 bits.
    let q = u32(clamp((p.altura + 1.0) * 0.5, 0.0, 1.0) * 16777215.0 + 0.5);
    s.altura = vec4<f32>(f32((q >> 16u) & 255u), f32((q >> 8u) & 255u), f32(q & 255u), 255.0) / 255.0;
    return s;
}

fn altura_em(p: vec2<i32>) -> f32 {
    let l = i32(par.a.y);
    let q = vec2<i32>(((p.x % l) + l) % l, ((p.y % l) + l) % l);
    let t = textureLoad(alturas, q, 0);
    let b = vec3<u32>(round(t.rgb * 255.0));
    return f32((b.x << 16u) | (b.y << 8u) | b.z) / 16777215.0 * 2.0 - 1.0;
}

@fragment
fn fs_normal(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(pos.xy);
    let dhdu = (altura_em(p + vec2<i32>(1, 0)) - altura_em(p - vec2<i32>(1, 0))) / (2.0 * par.tam.z);
    let dhdv = (altura_em(p + vec2<i32>(0, 1)) - altura_em(p - vec2<i32>(0, 1))) / (2.0 * par.tam.w);
    let comp = sqrt(dhdu * dhdu + dhdv * dhdv + 1.0);
    let n = vec3<f32>(-dhdu / comp, -dhdv / comp, 1.0 / comp);
    return vec4<f32>(n * 0.5 + vec3<f32>(0.5), 1.0);
}

// Mipmaps: o binding 2 é o nível anterior (cor sRGB ou normal) de todas as camadas.
@fragment
fn fs_mip_cor(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let b = vec2<i32>(pos.xy) * 2;
    let l = i32(alvo_mip.v.x);
    let a = textureLoad(anterior, b, l, 0);
    let c = textureLoad(anterior, b + vec2<i32>(1, 0), l, 0);
    let d = textureLoad(anterior, b + vec2<i32>(0, 1), l, 0);
    let e = textureLoad(anterior, b + vec2<i32>(1, 1), l, 0);
    return (a + c + d + e) * 0.25;
}

@fragment
fn fs_mip_normal(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let b = vec2<i32>(pos.xy) * 2;
    let l = i32(alvo_mip.v.x);
    let a = textureLoad(anterior, b, l, 0).rgb * 2.0 - vec3<f32>(1.0);
    let c = textureLoad(anterior, b + vec2<i32>(1, 0), l, 0).rgb * 2.0 - vec3<f32>(1.0);
    let d = textureLoad(anterior, b + vec2<i32>(0, 1), l, 0).rgb * 2.0 - vec3<f32>(1.0);
    let e = textureLoad(anterior, b + vec2<i32>(1, 1), l, 0).rgb * 2.0 - vec3<f32>(1.0);
    let soma = a + c + d + e;
    // Normais que se anulam: a média é ruído de arredondamento (abaixo de dois degraus de 8 bits).
    // Então a normal plana, e não uma inclinada escolhida pelo ruído. O mesmo limiar de
    // `mips::MEDIA_NULA_DE_NORMAL`.
    let comp = length(soma);
    if (comp * 0.25 < 0.02) {
        return vec4<f32>(0.5, 0.5, 1.0, 1.0);
    }
    return vec4<f32>(soma / comp * 0.5 + vec3<f32>(0.5), 1.0);
}

// Shaders da vista 3D. Tudo em coordenadas relativas à origem da malha (ver `matematica`).

struct Globais {
    vp: mat4x4<f32>,
    // xyz: posição do olho (relativa); w: 1 = perspectiva, 0 = paralela.
    olho: vec4<f32>,
    // xyz: direção do ponto da cena para o olho, usada na projeção paralela.
    para_olho: vec4<f32>,
    // xyz: direção PARA a luz.
    luz: vec4<f32>,
    fundo: vec4<f32>,
    cor_contorno: vec4<f32>,
    // x: modo (0 sombreado, 1 sombreado com arestas, 2 raio X, 3 só arestas).
    modo: vec4<u32>,
};

@group(0) @binding(0) var<uniform> g: Globais;

struct EntradaMalha {
    @location(0) posicao: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) cor: vec4<f32>,
    @location(3) id: u32,
};

struct SaidaMalha {
    @builtin(position) @invariant posicao: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) cor: vec4<f32>,
    @location(2) @interpolate(flat) id: u32,
    @location(3) rel: vec3<f32>,
};

@vertex
fn vs_malha(e: EntradaMalha) -> SaidaMalha {
    var s: SaidaMalha;
    s.posicao = g.vp * vec4<f32>(e.posicao, 1.0);
    s.normal = e.normal;
    s.cor = e.cor;
    s.id = e.id;
    s.rel = e.posicao;
    return s;
}

@fragment
fn fs_id(s: SaidaMalha) -> @location(0) u32 {
    return s.id;
}

fn srgb_para_linear(c: vec3<f32>) -> vec3<f32> {
    let baixo = c / 12.92;
    let alto = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(alto, baixo, c <= vec3<f32>(0.04045));
}

fn linear_para_srgb(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let baixo = x * 12.92;
    let alto = 1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(alto, baixo, x <= vec3<f32>(0.0031308));
}

@fragment
fn fs_cor(s: SaidaMalha) -> @location(0) vec4<f32> {
    if (g.modo.x == 3u) {
        return vec4<f32>(g.fundo.rgb, 1.0);
    }
    var n = normalize(s.normal);
    var para_olho = g.para_olho.xyz;
    if (g.olho.w > 0.5) {
        para_olho = normalize(g.olho.xyz - s.rel);
    }
    // Duas faces: a normal sempre olha para a câmera.
    if (dot(n, para_olho) < 0.0) {
        n = -n;
    }
    let difusa = max(dot(n, normalize(g.luz.xyz)), 0.0);
    let ceu = 0.5 + 0.5 * n.z;
    let brilho = 0.30 + 0.20 * ceu + 0.50 * difusa;
    let base = srgb_para_linear(s.cor.rgb);
    let alfa = select(1.0, 0.18, g.modo.x == 2u);
    // A textura é gravada já codificada em sRGB (formato Rgba8Unorm).
    return vec4<f32>(linear_para_srgb(base * brilho), alfa);
}

struct EntradaLinha {
    @location(0) posicao: vec3<f32>,
    @location(1) cor: vec4<f32>,
};

struct SaidaLinha {
    @builtin(position) posicao: vec4<f32>,
    @location(0) cor: vec4<f32>,
};

@vertex
fn vs_linha(e: EntradaLinha) -> SaidaLinha {
    var s: SaidaLinha;
    var p = g.vp * vec4<f32>(e.posicao, 1.0);
    // Puxa a linha um pouco para a câmera, para não brigar em profundidade com as faces.
    p.z = p.z - 4.0e-6 * p.w;
    s.posicao = p;
    s.cor = e.cor;
    return s;
}

@fragment
fn fs_linha(s: SaidaLinha) -> @location(0) vec4<f32> {
    return vec4<f32>(s.cor.rgb, s.cor.a);
}

// ---- Contorno de seleção, sobre a imagem de id ----

@group(1) @binding(0) var imagem_id: texture_2d<u32>;
// Marcas de seleção: um texel por id (id % 1024, id / 1024). Textura, e não buffer de
// armazenamento, porque o Slint pede limites "downlevel" (sem buffers de armazenamento).
@group(1) @binding(1) var marcas: texture_2d<u32>;

@vertex
fn vs_tela(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

fn marcado(c: vec2<i32>) -> bool {
    let dim = vec2<i32>(textureDimensions(imagem_id));
    if (c.x < 0 || c.y < 0 || c.x >= dim.x || c.y >= dim.y) {
        return false;
    }
    let id = textureLoad(imagem_id, c, 0).x;
    let tam = textureDimensions(marcas);
    let cel = vec2<u32>(id % 1024u, id / 1024u);
    if (cel.x >= tam.x || cel.y >= tam.y) {
        return false;
    }
    return (textureLoad(marcas, vec2<i32>(cel), 0).x & 1u) != 0u;
}

@fragment
fn fs_contorno(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(p.xy);
    let eu = marcado(c);
    var diferente = false;
    for (var r = 1; r <= 2; r = r + 1) {
        for (var dy = -1; dy <= 1; dy = dy + 1) {
            for (var dx = -1; dx <= 1; dx = dx + 1) {
                if (dx == 0 && dy == 0) {
                    continue;
                }
                if (marcado(c + vec2<i32>(dx * r, dy * r)) != eu) {
                    diferente = true;
                }
            }
        }
    }
    if (!diferente) {
        discard;
    }
    return vec4<f32>(g.cor_contorno.rgb, 1.0);
}

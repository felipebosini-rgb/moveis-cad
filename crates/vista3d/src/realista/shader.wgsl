// Shaders do modo Realista. Mundo relativo à origem da malha (ver `montagem.rs`), unidades em
// milímetros; radiância em cd/m², iluminância em lux; a exposição é aplicada na saída do
// sombreamento (o buffer HDR guarda valores perto de 0..10).

const PI: f32 = 3.14159265;
// Nits por unidade guardada nas texturas f16 do ambiente (ver `ibl::ESCALA_AMBIENTE`).
const ESCALA_AMBIENTE: f32 = 4096.0;
// Ângulo sólido do disco do sol (raio de 0,2666 graus), em esterradianos.
const ANGULO_SOLIDO_SOL: f32 = 6.8e-5;

struct GR {
    // Mundo relativo -> recorte (com o deslocamento subpixel do quadro, se houver).
    vp: mat4x4<f32>,
    // Recorte -> mundo relativo (do `vp` acima), para o céu.
    vp_inv: mat4x4<f32>,
    // Recorte (sem deslocamento) -> espaço da câmera, para o GTAO.
    proj_inv: mat4x4<f32>,
    cascata: array<mat4x4<f32>, 4>,
    // Fim de cada cascata, em profundidade de visão (mm).
    divisoes: vec4<f32>,
    // Lado do texel de cada cascata (mm).
    texel_sombra: vec4<f32>,
    // xyz: posição do olho (relativa); w: 1 perspectiva, 0 paralela.
    olho: vec4<f32>,
    // xyz: direção do ponto da cena para o olho (projeção paralela).
    para_olho: vec4<f32>,
    // xyz: direção de visão.
    frente: vec4<f32>,
    // xyz: direção PARA o sol; w: 1 = há luz direta do sol neste quadro.
    sol_dir: vec4<f32>,
    // rgb: iluminância do sol (lux, plano perpendicular); w: cosseno do raio do disco.
    sol_cor: vec4<f32>,
    // Harmônicos esféricos do céu (cd/m², já com a convolução do cosseno / pi).
    sh: array<vec4<f32>, 9>,
    // x: fator de exposição; y: intensidade do céu; z: número de cascatas; w: último nível do cubo.
    p0: vec4<f32>,
    // x: largura; y: altura; z: 1/largura; w: 1/altura.
    p1: vec4<f32>,
    // x: raio do GTAO (mm); y: intensidade; z: fatias; w: passos.
    p2: vec4<f32>,
    // x: peso do quadro no acúmulo; y: raio do PCF; z: FXAA (1/0); w: GTAO ligado (1/0).
    p3: vec4<f32>,
    // x: proj[0][0]; y: proj[1][1]; z: tamanho do mapa de sombra (texels); w: giro do céu (voltas).
    p4: vec4<f32>,
    // x: cosseno do raio do disco do sol; y: 1 = desenha o disco (céu procedural); z: 1 = alvos de
    // cor de 8 bits (modo de compatibilidade: a curva de tom é aplicada já no sombreamento, no
    // céu e na soma do vidro, e o passe de tom só copia); w: teto do raio do GTAO em pixels (0 = o
    // normal, 0,3 da altura da imagem).
    p5: vec4<f32>,
    // Matriz (mundo relativo -> recorte) de cada spot com sombra.
    luz_sombra: array<mat4x4<f32>, 4>,
    // x: regioes na horizontal; y: quantidade de luzes; z: lado da regiao (px); w: lado do mapa de sombra dos spots.
    p6: vec4<f32>,
    // Plano (normal, d) de cada espelho planar do quadro (mundo relativo).
    espelho_plano: array<vec4<f32>, 2>,
    // x: quantos espelhos planares ha neste quadro (0 na passada que desenha o reflexo);
    // y: 1 = sem os dois termos de ambiente (luz indireta: o cache "B" da composicao).
    p7: vec4<f32>,
    // Direcoes da imagem (para a direita e para cima), no mundo relativo (passes da IA).
    cam_direita: vec4<f32>,
    cam_cima: vec4<f32>,
    // Janela do bloco: xy = canto do alvo na imagem inteira (px); zw = tamanho da imagem inteira
    // (px); w = 0: sem janela.
    janela: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: GR;
// Matriz da cascata que está sendo desenhada (deslocamento dinâmico), só no passe de sombra.
@group(0) @binding(1) var<uniform> cascata_atual: mat4x4<f32>;

// ---- Recursos do grupo 1 (cada passe usa o seu subconjunto) ----
@group(1) @binding(0) var sombras: texture_depth_2d_array;
@group(1) @binding(1) var cmp: sampler_comparison;
@group(1) @binding(2) var oclusao: texture_2d<f32>;
@group(1) @binding(3) var tabela_brdf: texture_2d<f32>;
@group(1) @binding(4) var cubo: texture_cube<f32>;
@group(1) @binding(5) var amostrador: sampler;
@group(1) @binding(6) var materiais: texture_2d<f32>;
@group(1) @binding(7) var equirret: texture_2d<f32>;
@group(1) @binding(8) var amostrador_eq: sampler;
// A profundidade da cena como `texture_2d<f32>` (não filtrável) e não `texture_depth_2d`: o GLSL
// (backend GL/WebGL2) não tem `textureLoad` em textura de profundidade; um `Depth32Float` liga-se
// como float não filtrável nos dois casos e o valor lido é o mesmo.
@group(1) @binding(9) var profundidade: texture_2d<f32>;
@group(1) @binding(10) var hdr: texture_2d<f32>;
@group(1) @binding(11) var acumulado: texture_2d<f32>;
// Texturas dos materiais: cor sRGB + rugosidade (alfa), e normais (só as que têm relevo).
@group(1) @binding(12) var tex_cor: texture_2d_array<f32>;
@group(1) @binding(13) var tex_normal: texture_2d_array<f32>;
@group(1) @binding(14) var amostrador_tex: sampler;
// Luzes: tabela (4 texels por luz), grade de regioes (deslocamento << 8 | quantidade), lista de
// indices e mapas de sombra dos spots.
@group(1) @binding(15) var luz_tabela: texture_2d<f32>;
@group(1) @binding(16) var luz_grade: texture_2d<u32>;
@group(1) @binding(17) var luz_lista: texture_2d<u32>;
@group(1) @binding(18) var luz_sombras: texture_depth_2d_array;
// O reflexo dos espelhos planares: a cena vista pela camera refletida, uma camada por espelho.
@group(1) @binding(19) var reflexo_espelho: texture_2d_array<f32>;

// ---- Vértices da malha ----

struct EntradaMalha {
    @location(0) posicao: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) cor: vec4<f32>,
    @location(4) aparencia: u32,
    @location(5) uv: vec2<f32>,
};

struct SaidaMalha {
    @builtin(position) @invariant posicao: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) cor: vec4<f32>,
    @location(2) @interpolate(flat) aparencia: u32,
    @location(3) rel: vec3<f32>,
    @location(4) uv: vec2<f32>,
};

struct EntradaInstanciaPos {
    @location(6) modelo_0: vec4<f32>,
    @location(7) modelo_1: vec4<f32>,
    @location(8) modelo_2: vec4<f32>,
};

struct EntradaInstancia {
    @location(6) modelo_0: vec4<f32>,
    @location(7) modelo_1: vec4<f32>,
    @location(8) modelo_2: vec4<f32>,
    @location(9) normal_0: vec3<f32>,
    @location(10) normal_1: vec3<f32>,
    @location(11) normal_2: vec3<f32>,
};

struct EntradaInstanciaComId {
    @location(6) modelo_0: vec4<f32>,
    @location(7) modelo_1: vec4<f32>,
    @location(8) modelo_2: vec4<f32>,
    @location(9) normal_0: vec3<f32>,
    @location(10) normal_1: vec3<f32>,
    @location(11) normal_2: vec3<f32>,
    @location(12) id: u32,
};

fn aplicar_modelo_instancia(p: vec3<f32>, m0: vec4<f32>, m1: vec4<f32>, m2: vec4<f32>) -> vec3<f32> {
    let h = vec4<f32>(p, 1.0);
    return vec3<f32>(dot(m0, h), dot(m1, h), dot(m2, h));
}

fn aplicar_normal_instancia(n: vec3<f32>, n0: vec3<f32>, n1: vec3<f32>, n2: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(n0, n), dot(n1, n), dot(n2, n));
}

@vertex
fn vs_pre(@location(0) posicao: vec3<f32>) -> @builtin(position) @invariant vec4<f32> {
    return g.vp * vec4<f32>(posicao, 1.0);
}

@vertex
fn vs_pre_instanciado(
    @location(0) posicao: vec3<f32>,
    inst: EntradaInstanciaPos,
) -> @builtin(position) @invariant vec4<f32> {
    let p = aplicar_modelo_instancia(posicao, inst.modelo_0, inst.modelo_1, inst.modelo_2);
    return g.vp * vec4<f32>(p, 1.0);
}

@vertex
fn vs_sombra(@location(0) posicao: vec3<f32>) -> @builtin(position) vec4<f32> {
    return cascata_atual * vec4<f32>(posicao, 1.0);
}

@vertex
fn vs_sombra_instanciado(
    @location(0) posicao: vec3<f32>,
    inst: EntradaInstanciaPos,
) -> @builtin(position) vec4<f32> {
    let p = aplicar_modelo_instancia(posicao, inst.modelo_0, inst.modelo_1, inst.modelo_2);
    return cascata_atual * vec4<f32>(p, 1.0);
}

@vertex
fn vs_principal(e: EntradaMalha) -> SaidaMalha {
    var s: SaidaMalha;
    s.posicao = g.vp * vec4<f32>(e.posicao, 1.0);
    s.normal = e.normal;
    s.cor = e.cor;
    s.aparencia = e.aparencia;
    s.rel = e.posicao;
    s.uv = e.uv;
    return s;
}

@vertex
fn vs_principal_instanciado(e: EntradaMalha, inst: EntradaInstancia) -> SaidaMalha {
    var s: SaidaMalha;
    let p = aplicar_modelo_instancia(e.posicao, inst.modelo_0, inst.modelo_1, inst.modelo_2);
    s.posicao = g.vp * vec4<f32>(p, 1.0);
    s.normal = aplicar_normal_instancia(e.normal, inst.normal_0, inst.normal_1, inst.normal_2);
    s.cor = e.cor;
    s.aparencia = e.aparencia;
    s.rel = p;
    s.uv = e.uv;
    return s;
}

// ---- Utilidades ----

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

// Ruído de gradiente intercalado: fixo por pixel (não depende de quadro nem de relógio).
fn ruido_ign(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

// ---- Sombras do sol ----

fn sombra_na_cascata(i: i32, p: vec3<f32>) -> f32 {
    let c = g.cascata[i] * vec4<f32>(p, 1.0);
    let uv = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || c.z > 1.0) {
        return 1.0;
    }
    let passo = 1.0 / g.p4.z;
    let r = i32(g.p3.y);
    var soma = 0.0;
    var n = 0.0;
    for (var dy = -r; dy <= r; dy = dy + 1) {
        for (var dx = -r; dx <= r; dx = dx + 1) {
            let o = vec2<f32>(f32(dx), f32(dy)) * passo;
            soma = soma + textureSampleCompareLevel(sombras, cmp, uv + o, i, c.z);
            n = n + 1.0;
        }
    }
    return soma / n;
}

fn sombra_do_sol(pos: vec3<f32>, n: vec3<f32>, n_l: f32) -> f32 {
    let profundidade_visao = dot(pos - g.olho.xyz, g.frente.xyz);
    let total = i32(g.p0.z);
    if (total < 1) {
        return 1.0;
    }
    var i = 0;
    for (var k = 0; k < total - 1; k = k + 1) {
        if (profundidade_visao > g.divisoes[k]) {
            i = k + 1;
        }
    }
    let l = g.sol_dir.xyz;
    let desloca = desloca_receptor(g.texel_sombra[i], n, l, n_l);
    var s = sombra_na_cascata(i, pos + desloca);
    // Mistura com a cascata seguinte nos últimos 8% da cascata.
    if (i < total - 1) {
        let fim = g.divisoes[i];
        let inicio = select(0.0, g.divisoes[max(i - 1, 0)], i > 0);
        let t = clamp((profundidade_visao - (fim - 0.08 * (fim - inicio))) / (0.08 * (fim - inicio)), 0.0, 1.0);
        if (t > 0.0) {
            let desloca2 = desloca_receptor(g.texel_sombra[i + 1], n, l, n_l);
            s = mix(s, sombra_na_cascata(i + 1, pos + desloca2), t);
        }
    }
    return s;
}

// Viés do receptor: desloca o ponto ao longo da normal e em direção ao sol, em múltiplos do texel.
fn desloca_receptor(texel: f32, n: vec3<f32>, l: vec3<f32>, n_l: f32) -> vec3<f32> {
    return n * texel * (1.0 + 1.5 * (1.0 - clamp(n_l, 0.0, 1.0))) + l * texel;
}

// ---- Materiais ----

struct Material {
    base: vec3<f32>,
    rugosidade: f32,
    metalico: f32,
    emissao: vec3<f32>,
    // Normal da textura no espaço tangente (0,0,1 = sem relevo).
    normal_tex: vec3<f32>,
    tem_normal: bool,
    // Derivadas do UV no espaço da textura (já girado e dividido pelo tamanho), para o referencial.
    duv1: vec2<f32>,
    duv2: vec2<f32>,
    // 0 opaco .. 1 transparente (vidro); reflexo > 0,5 = espelho plano.
    transparencia: f32,
    reflexo: f32,
};

// Gradientes (em mm) do UV da superfície, calculados em fluxo uniforme (fora de qualquer `if`).
struct GradUv {
    uv: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
};

fn gira(v: vec2<f32>, c: f32, s: f32) -> vec2<f32> {
    return vec2<f32>(c * v.x - s * v.y, s * v.x + c * v.y);
}

fn carrega_material(id: u32, cor_vertice: vec3<f32>, gu: GradUv) -> Material {
    var m: Material;
    m.normal_tex = vec3<f32>(0.0, 0.0, 1.0);
    m.tem_normal = false;
    m.duv1 = gu.dx;
    m.duv2 = gu.dy;
    m.transparencia = 0.0;
    m.reflexo = 0.0;
    if (id == 0u) {
        m.base = srgb_para_linear(cor_vertice);
        m.rugosidade = 0.6;
        m.metalico = 0.0;
        m.emissao = vec3<f32>(0.0);
        return m;
    }
    let k = id - 1u;
    let x = i32((k % 256u) * 4u);
    let y = i32(k / 256u);
    let t0 = textureLoad(materiais, vec2<i32>(x, y), 0);
    let t1 = textureLoad(materiais, vec2<i32>(x + 1, y), 0);
    let t2 = textureLoad(materiais, vec2<i32>(x + 2, y), 0);
    let t3 = textureLoad(materiais, vec2<i32>(x + 3, y), 0);
    m.base = t0.rgb;
    m.rugosidade = t1.x;
    m.metalico = t1.y;
    m.reflexo = t1.z;
    m.transparencia = t1.w;
    m.emissao = t2.rgb;
    if (abs(t3.x) > 0.5) {
        // Textura: o UV em mm gira (rotação extra do veio) e divide pelo tamanho físico.
        let c = cos(t2.w);
        let sn = sin(t2.w);
        let tam = max(t3.yz, vec2<f32>(1.0));
        let uv = gira(gu.uv, c, sn) / tam;
        let dx = gira(gu.dx, c, sn) / tam;
        let dy = gira(gu.dy, c, sn) / tam;
        m.duv1 = dx;
        m.duv2 = dy;
        // t3.x negativo: a camada é a de `abs(t3.x)` e o alfa é a rugosidade absoluta do mapa.
        let camada = i32(abs(t3.x) + 0.5) - 1;
        let amostra = textureSampleGrad(tex_cor, amostrador_tex, uv, camada, dx, dy);
        m.base = amostra.rgb;
        if (t3.x < 0.0) {
            m.rugosidade = amostra.a;
        } else {
            // Sem mapa, o alfa é o fator de rugosidade (128/255 = a rugosidade do material).
            m.rugosidade = clamp(m.rugosidade * amostra.a * (255.0 / 128.0), 0.0, 1.0);
        }
        if (t3.w > 0.5) {
            let cn = i32(t3.w + 0.5) - 1;
            let nm = textureSampleGrad(tex_normal, amostrador_tex, uv, cn, dx, dy).xyz * 2.0 - vec3<f32>(1.0);
            m.normal_tex = normalize(nm);
            m.tem_normal = true;
        }
    }
    return m;
}

// Normal perturbada pelo mapa de normais, com o referencial tangente tirado das derivadas do UV
// (sem tangentes por vértice). `dp1`, `dp2`: derivadas da posição; `uv1`, `uv2`: do UV (em mm, o
// escalonamento comum não importa porque o resultado é normalizado, mas o sinal sim).
fn perturba_normal(n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, uv1: vec2<f32>, uv2: vec2<f32>, nt: vec3<f32>) -> vec3<f32> {
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * uv1.x + dp1perp * uv2.x;
    let b = dp2perp * uv1.y + dp1perp * uv2.y;
    // Cada eixo é normalizado sozinho: o UV tem escalas diferentes em U e V (tamanho em mm).
    let tn = t * inverseSqrt(max(dot(t, t), 1e-20));
    let bn = b * inverseSqrt(max(dot(b, b), 1e-20));
    return normalize(tn * nt.x + bn * nt.y + n * nt.z);
}

// ---- BRDF ----

fn d_ggx(n_h: f32, alfa: f32) -> f32 {
    let a2 = alfa * alfa;
    let d = n_h * n_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn v_smith_correlacionada(n_v: f32, n_l: f32, alfa: f32) -> f32 {
    let a2 = alfa * alfa;
    let gv = n_l * sqrt(n_v * n_v * (1.0 - a2) + a2);
    let gl = n_v * sqrt(n_l * n_l * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

fn f_schlick(f0: vec3<f32>, v_h: f32) -> vec3<f32> {
    let f = pow(1.0 - v_h, 5.0);
    return f0 + (vec3<f32>(1.0) - f0) * f;
}

fn irradiancia_sh(n: vec3<f32>) -> vec3<f32> {
    let x = n.x;
    let y = n.y;
    let z = n.z;
    var r = g.sh[0].rgb * 0.282095;
    r = r + g.sh[1].rgb * (0.488603 * y);
    r = r + g.sh[2].rgb * (0.488603 * z);
    r = r + g.sh[3].rgb * (0.488603 * x);
    r = r + g.sh[4].rgb * (1.092548 * x * y);
    r = r + g.sh[5].rgb * (1.092548 * y * z);
    r = r + g.sh[6].rgb * (0.315392 * (3.0 * z * z - 1.0));
    r = r + g.sh[7].rgb * (1.092548 * x * z);
    r = r + g.sh[8].rgb * (0.546274 * (x * x - y * y));
    return max(r, vec3<f32>(0.0));
}

fn ao_multibounce(ao: f32, albedo: vec3<f32>) -> vec3<f32> {
    let a = 2.0404 * albedo - vec3<f32>(0.3324);
    let b = -4.7951 * albedo + vec3<f32>(0.6417);
    let c = 2.7552 * albedo + vec3<f32>(0.6903);
    return max(vec3<f32>(ao), ((vec3<f32>(ao) * a + b) * ao + c) * ao);
}

fn oclusao_especular(n_v: f32, ao: f32, rugosidade: f32) -> f32 {
    return clamp(pow(n_v + ao, exp2(-16.0 * rugosidade - 1.0)) - 1.0 + ao, 0.0, 1.0);
}

// ---- Luzes artificiais (pontual, spot e fita de LED) ----

const LARGURA_LISTA: u32 = 2048u;
const LUZES_POR_LINHA: u32 = 256u;
// Piso do afastamento ate a reta da fita (mm): evita a singularidade em cima dela.
const B_MINIMO_FITA: f32 = 8.0;

// Sombra de um spot: PCF 3x3 no mapa da camada `camada`. `l` aponta do ponto para a luz.
fn sombra_spot(camada: i32, pos: vec3<f32>, ng: vec3<f32>, l: vec3<f32>, n_l: f32, texel_mm: f32) -> f32 {
    // Viés do spot: o deslocamento pela NORMAL encurta a sombra em luz rasante (a sombra de um
    // puxador de 28 mm numa porta, a 9 graus, vai a 194 mm e um deslocamento de 6 mm pela normal a
    // corta ~40 mm). Por isso a normal desloca pouco (1 a 1,5 texel) e o que protege contra a
    // acne em rasante e o deslocamento ao longo do RAIO ate a luz (que nao muda a sombra, so o
    // ponto de partida), de 1 texel e mais ate 6 texels conforme a tangente do angulo rasante.
    let c_geo = max(n_l, 0.05);
    let rasante = min(sqrt(max(1.0 - c_geo * c_geo, 0.0)) / c_geo, 6.0);
    let desloca = ng * texel_mm * 0.3 + l * texel_mm * (1.0 + rasante);
    let c = g.luz_sombra[camada] * vec4<f32>(pos + desloca, 1.0);
    if (c.w <= 0.0) {
        return 1.0;
    }
    let ndc = c.xyz / c.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let passo = 1.0 / g.p6.w;
    var soma = 0.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let o = vec2<f32>(f32(dx), f32(dy)) * passo;
            soma = soma + textureSampleCompareLevel(luz_sombras, cmp, uv + o, camada, ndc.z);
        }
    }
    return soma / 9.0;
}

// Contribuicao de uma direcao de luz: BRDF (difusa + GGX) * iluminancia (lux) * cos.
fn brdf_direta(l: vec3<f32>, v: vec3<f32>, n: vec3<f32>, n_v: f32, alfa: f32, f0: vec3<f32>, difusa: vec3<f32>, lux: vec3<f32>) -> vec3<f32> {
    let n_l = dot(n, l);
    if (n_l <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = normalize(l + v);
    let n_h = clamp(dot(n, h), 0.0, 1.0);
    let v_h = clamp(dot(v, h), 0.0, 1.0);
    let especular = d_ggx(n_h, alfa) * v_smith_correlacionada(n_v, n_l, alfa) * f_schlick(f0, v_h);
    return (difusa / PI + especular) * lux * n_l;
}

// So o termo especular (GGX) de uma direcao de luz, ja com o cosseno: o chamador multiplica pela
// iluminancia perpendicular (lux).
fn brdf_especular(l: vec3<f32>, v: vec3<f32>, n: vec3<f32>, n_v: f32, alfa: f32, f0: vec3<f32>) -> vec3<f32> {
    let n_l = dot(n, l);
    if (n_l <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = normalize(l + v);
    let n_h = clamp(dot(n, h), 0.0, 1.0);
    let v_h = clamp(dot(v, h), 0.0, 1.0);
    return d_ggx(n_h, alfa) * v_smith_correlacionada(n_v, n_l, alfa) * f_schlick(f0, v_h) * n_l;
}

// Atenuacao suave nos ultimos 20% do alcance (o alcance e onde a luz cai a 0,5 lux).
fn janela_de_alcance(d: f32, alcance: f32) -> f32 {
    return smoothstep(0.0, 1.0, clamp((1.0 - d / max(alcance, 1.0)) / 0.2, 0.0, 1.0));
}

// Primitivas de s^k / (s^2 + b^2)^2, k = 0, 1, 2 (f0, f1, f2).
fn primitivas_da_linha(s: f32, b: f32) -> vec3<f32> {
    let q = s * s + b * b;
    let at = atan(s / b);
    let f0 = s / (2.0 * b * b * q) + at / (2.0 * b * b * b);
    let f1 = -1.0 / (2.0 * q);
    let f2 = -s / (2.0 * q) + at / (2.0 * b);
    return vec3<f32>(f0, f1, f2);
}

// Restringe o intervalo [x, y] de s ao trecho onde c0 + c1 * s > 0 (vazio: y <= x).
fn corta_semi_reta(lim: vec2<f32>, c0: f32, c1: f32) -> vec2<f32> {
    var r = lim;
    if (abs(c1) < 1.0e-6) {
        if (c0 <= 0.0) {
            r.y = r.x - 1.0;
        }
    } else {
        let limite = -c0 / c1;
        if (c1 > 0.0) {
            r.x = max(r.x, limite);
        } else {
            r.y = min(r.y, limite);
        }
    }
    return r;
}

// Integral EXATA, ao longo de um segmento, de (e . -d)(n . d) / r^4 ds (1/mm), com d = Q - P o
// vetor do ponto P ate o ponto Q do segmento e r = |d|: o termo de uma linha que emite com cosseno
// em torno do eixo `e` (Lambert) e ilumina uma superficie de normal `n`. Com `s' = s + aa` (aa =
// (A - P) . u), d = wp + s' u, com wp perpendicular ao segmento, e o numerador e um polinomio de
// grau 2 em s'; o intervalo fica so onde os dois cossenos sao positivos (cada um e linear em s').
// `ee` e `nn` sao (termo constante, coeficiente de s') de -e.d e de n.d.
fn linha_integral(aa: f32, b: f32, comp: f32, ee: vec2<f32>, nn: vec2<f32>) -> f32 {
    var lim = vec2<f32>(aa, aa + comp);
    lim = corta_semi_reta(lim, nn.x, nn.y);
    lim = corta_semi_reta(lim, ee.x, ee.y);
    if (lim.y <= lim.x) {
        return 0.0;
    }
    let c0 = ee.x * nn.x;
    let c1 = ee.x * nn.y + ee.y * nn.x;
    let c2 = ee.y * nn.y;
    let p = primitivas_da_linha(lim.y, b) - primitivas_da_linha(lim.x, b);
    return max(c0 * p.x + c1 * p.y + c2 * p.z, 0.0);
}

// Fita de LED: luz em linha com emissao de Lambert em torno de `t2.xyz`, `t1.rgb` a intensidade
// por metro de fita (J0 = fluxo por metro / pi). O termo DIFUSO e a integral exata da linha
// (sem amostras, entao sem "bolinhas" em qualquer distancia); o ESPECULAR usa o ponto da fita mais
// perto do raio refletido (ponto representativo), com o lobo alargado pelo comprimento visto.
fn luz_da_fita(t0: vec4<f32>, t1: vec4<f32>, t2: vec4<f32>, t3: vec4<f32>, pos: vec3<f32>, n: vec3<f32>, v: vec3<f32>, n_v: f32, alfa: f32, f0: vec3<f32>, difusa: vec3<f32>) -> vec3<f32> {
    let comp = t2.w;
    let u = t3.xyz;
    let e = t2.xyz;
    let w = t0.xyz - pos;
    let aa = dot(w, u);
    let wp = w - aa * u;
    let b = max(length(wp), B_MINIMO_FITA);
    // Distancia ao ponto mais perto do segmento: para a janela do alcance.
    let s_perto = clamp(-aa, 0.0, comp);
    let d_perto = sqrt(b * b + s_perto * s_perto);
    let janela = janela_de_alcance(d_perto, t1.w + 0.5 * comp);
    if (janela <= 0.0) {
        return vec3<f32>(0.0);
    }
    // mm -> m: dE = J0 * cos * cos * dl_m / r_m^2 = J0 * 1000 * (integral em 1/mm).
    let ee = vec2<f32>(-dot(e, wp), -dot(e, u));
    let nn = vec2<f32>(dot(n, wp), dot(n, u));
    let e_dif = linha_integral(aa, b, comp, ee, nn) * 1000.0 * janela;
    // Para o especular a normal e a que aponta do ponto para a reta (perpendicular a ela): n . d = b,
    // um COMPRIMENTO em mm (e nao 1, que dividiria o termo por ~r em mm).
    let e_perp = linha_integral(aa, b, comp, ee, vec2<f32>(b, 0.0)) * 1000.0 * janela;
    var total = difusa / PI * t1.rgb * e_dif;
    // Especular: ponto representativo (Karis) no segmento.
    let r = reflect(-v, n);
    let l0 = w;
    let ld = u * comp;
    let rl0 = dot(r, l0);
    let rld = dot(r, ld);
    let l0ld = dot(l0, ld);
    let ld2 = comp * comp;
    let den = ld2 - rld * rld;
    var t = 0.5;
    if (abs(den) > 1.0e-4 * ld2) {
        t = (rl0 * rld - l0ld) / den;
    }
    let ponto = l0 + ld * clamp(t, 0.0, 1.0);
    let d_s = max(length(ponto), B_MINIMO_FITA);
    let l_s = ponto / d_s;
    // A fonte alarga o lobo (e a energia se conserva): o comprimento visto de d_s, de 0 a 1.
    let alfa2 = clamp(alfa + 0.5 * min(comp / (2.0 * d_s), 1.0), alfa, 1.0);
    let normaliza = alfa / alfa2;
    if (e_perp > 0.0 && dot(e, -l_s) > 0.0) {
        total = total + brdf_especular(l_s, v, n, n_v, alfa2, f0) * t1.rgb * e_perp * normaliza;
    }
    return total;
}

fn luz_da_tabela(k: u32, pos: vec3<f32>, ng: vec3<f32>, n: vec3<f32>, v: vec3<f32>, n_v: f32, alfa: f32, f0: vec3<f32>, difusa: vec3<f32>) -> vec3<f32> {
    let x = i32((k % LUZES_POR_LINHA) * 4u);
    let y = i32(k / LUZES_POR_LINHA);
    let t0 = textureLoad(luz_tabela, vec2<i32>(x, y), 0);
    let t1 = textureLoad(luz_tabela, vec2<i32>(x + 1, y), 0);
    let t2 = textureLoad(luz_tabela, vec2<i32>(x + 2, y), 0);
    let t3 = textureLoad(luz_tabela, vec2<i32>(x + 3, y), 0);
    let alcance = t1.w;
    let tipo = i32(t0.w + 0.5);
    if (tipo == 2) {
        return luz_da_fita(t0, t1, t2, t3, pos, n, v, n_v, alfa, f0, difusa);
    }
    let para_luz = t0.xyz - pos;
    let d = max(length(para_luz), 8.0);
    let l = para_luz / d;
    let n_l_geo = dot(ng, l);
    if (n_l_geo <= 0.0 && dot(n, l) <= 0.0) {
        return vec3<f32>(0.0);
    }
    var cone = 1.0;
    var sombra = 1.0;
    if (tipo == 1) {
        let c = dot(-l, t2.xyz);
        let meio = t2.w;
        if (c <= meio) {
            return vec3<f32>(0.0);
        }
        let t = clamp((c - meio) / max(t3.x - meio, 1.0e-4), 0.0, 1.0);
        cone = t * t * (3.0 - 2.0 * t);
        let camada = i32(t3.y + 0.5);
        if (t3.y > -0.5) {
            sombra = sombra_spot(camada, pos, ng, l, max(n_l_geo, 0.0), t3.z * d);
        }
    }
    let lux = t1.rgb * (cone * sombra * janela_de_alcance(d, alcance) / (d * d * 1.0e-6));
    return brdf_direta(l, v, n, n_v, alfa, f0, difusa, lux);
}

// Soma das luzes artificiais que a regiao da tela do pixel enxerga.
fn luzes_diretas(px: vec2<f32>, pos: vec3<f32>, ng: vec3<f32>, n: vec3<f32>, v: vec3<f32>, n_v: f32, alfa: f32, f0: vec3<f32>, difusa: vec3<f32>) -> vec3<f32> {
    if (g.p6.y < 0.5) {
        return vec3<f32>(0.0);
    }
    let regiao = vec2<i32>(px / g.p6.z);
    let celula = textureLoad(luz_grade, regiao, 0).r;
    let quantidade = celula & 255u;
    let inicio = celula >> 8u;
    var total = vec3<f32>(0.0);
    for (var j = 0u; j < quantidade; j = j + 1u) {
        let i = inicio + j;
        let k = textureLoad(luz_lista, vec2<i32>(i32(i % LARGURA_LISTA), i32(i / LARGURA_LISTA)), 0).r;
        total = total + luz_da_tabela(k, pos, ng, n, v, n_v, alfa, f0, difusa);
    }
    return total;
}

@fragment
fn fs_principal(s: SaidaMalha) -> @location(0) vec4<f32> {
    // Derivadas em fluxo uniforme (a amostragem das texturas fica dentro de `if`).
    var gu: GradUv;
    gu.uv = s.uv;
    gu.dx = dpdx(s.uv);
    gu.dy = dpdy(s.uv);
    let dp1 = dpdx(s.rel);
    let dp2 = dpdy(s.rel);
    let mat = carrega_material(s.aparencia, s.cor.rgb, gu);
    var n = normalize(s.normal);
    var v = g.para_olho.xyz;
    if (g.olho.w > 0.5) {
        v = normalize(g.olho.xyz - s.rel);
    }
    // Duas faces: a normal sempre olha para a câmera.
    if (dot(n, v) < 0.0) {
        n = -n;
    }
    // Normal geométrica (para o viés da sombra) e normal com relevo (para a luz).
    let ng = n;
    if (mat.tem_normal) {
        n = perturba_normal(n, dp1, dp2, mat.duv1, mat.duv2, mat.normal_tex);
    }
    let n_v = max(dot(n, v), 1e-4);

    // Espelho plano: o pixel que cai num dos planos do quadro mostra o reflexo desenhado a parte.
    var camada_espelho = -1;
    if (mat.reflexo > 0.5) {
        let ns = normalize(s.normal);
        let n_espelhos = i32(g.p7.x + 0.5);
        for (var i = 0; i < 2; i = i + 1) {
            let plano = g.espelho_plano[i];
            if (i < n_espelhos && abs(dot(plano.xyz, s.rel) + plano.w) < 1.5 && abs(dot(ns, plano.xyz)) > 0.99) {
                camada_espelho = i;
            }
        }
    }
    if (camada_espelho >= 0) {
        let refletido = textureLoad(reflexo_espelho, vec2<i32>(s.posicao.xy), camada_espelho, 0).rgb;
        return vec4<f32>(min(refletido * clamp(mat.base, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1000.0)), 1.0);
    }
    // Espelho sem reflexo planar (fora do quadro, acima do limite ou na passada do reflexo):
    // metal liso, que reflete o ambiente (IBL).
    var metalico = mat.metalico;
    var rugosidade = mat.rugosidade;
    if (mat.reflexo > 0.5) {
        metalico = 1.0;
        rugosidade = min(rugosidade, 0.08);
    }
    let rug = clamp(rugosidade, 0.045, 1.0);
    let alfa = rug * rug;
    let f0 = mix(vec3<f32>(0.04), mat.base, metalico);
    let difusa = mat.base * (1.0 - metalico);

    var luz = vec3<f32>(0.0);

    // Luz direta do sol (com sombra).
    if (g.sol_dir.w > 0.5) {
        let l = g.sol_dir.xyz;
        let n_l = dot(n, l);
        if (n_l > 0.0) {
            let sombra = sombra_do_sol(s.rel, ng, max(dot(ng, l), 0.0));
            if (sombra > 0.0) {
                let h = normalize(l + v);
                let n_h = clamp(dot(n, h), 0.0, 1.0);
                let v_h = clamp(dot(v, h), 0.0, 1.0);
                let especular = d_ggx(n_h, alfa) * v_smith_correlacionada(n_v, n_l, alfa) * f_schlick(f0, v_h);
                luz = luz + (difusa / PI + especular) * g.sol_cor.rgb * (n_l * sombra);
            }
        }
    }

    // Luzes artificiais.
    luz = luz + luzes_diretas(s.posicao.xy, s.rel, ng, n, v, n_v, alfa, f0, difusa);

    // Luz de ambiente do céu: difusa (harmônicos esféricos) e especular (cubemap pré-filtrada).
    var ao = 1.0;
    if (g.p3.w > 0.5) {
        ao = textureLoad(oclusao, vec2<i32>(s.posicao.xy), 0).r;
    }
    let ceu = select(g.p0.y, 0.0, g.p7.y > 0.5);
    luz = luz + difusa * irradiancia_sh(n) * ceu * ao_multibounce(ao, difusa);
    let r = reflect(-v, n);
    let pref = textureSampleLevel(cubo, amostrador, r, rug * g.p0.w).rgb * ESCALA_AMBIENTE;
    let brdf = textureSampleLevel(tabela_brdf, amostrador, vec2<f32>(n_v, rug), 0.0).rg;
    luz = luz + pref * (f0 * brdf.x + vec3<f32>(brdf.y)) * (ceu * oclusao_especular(n_v, ao, rug));

    luz = luz + mat.emissao;
    // Exposição aplicada aqui; o limite evita o infinito do f16.
    let saida = min(luz * g.p0.x, vec3<f32>(1000.0));
    if (g.p5.z > 0.5) {
        return vec4<f32>(agx(select(vec3<f32>(0.0), saida, saida == saida)), 1.0);
    }
    return vec4<f32>(saida, 1.0);
}

// ---- G-buffer da luz indireta ----
//
// O que o compute precisa do ponto visivel, com o MESMO material do `fs_principal` (cor com
// textura, rugosidade, metalico e normal com relevo): (normal, rugosidade) e (base, metalico).
// Espelho com reflexo planar neste quadro sai com metalico -1 (a fase A fica com o pixel).
//
// B3b (M6): o terceiro alvo é a normal GEOMÉTRICA (a do triângulo, `cross(dpdx, dpdy)` da posição,
// virada para o olho) em octaedro (`Rg16Float`, 4 bytes por pixel). O compute da luz indireta a usa
// para o lado e o viés da origem dos raios; a do relevo, em `normal_rugosidade`, fica só para o
// sombreamento. Não muda nada da fase A (o `fs_principal` não a lê).
struct SaidaGBuffer {
    @location(0) normal_rugosidade: vec4<f32>,
    @location(1) base_metalico: vec4<f32>,
    @location(2) normal_geometrica: vec2<f32>,
};

// A normal unitária `n` em octaedro, em [-1, 1]² (a `decodifica_octaedro` do caminho.wgsl).
fn codifica_octaedro(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    if (n.z < 0.0) {
        let sx = select(-1.0, 1.0, p.x >= 0.0);
        let sy = select(-1.0, 1.0, p.y >= 0.0);
        return vec2<f32>((1.0 - abs(p.y)) * sx, (1.0 - abs(p.x)) * sy);
    }
    return p;
}

@fragment
fn fs_gbuffer(s: SaidaMalha) -> SaidaGBuffer {
    var gu: GradUv;
    gu.uv = s.uv;
    gu.dx = dpdx(s.uv);
    gu.dy = dpdy(s.uv);
    let dp1 = dpdx(s.rel);
    let dp2 = dpdy(s.rel);
    let mat = carrega_material(s.aparencia, s.cor.rgb, gu);
    var n = normalize(s.normal);
    var v = g.para_olho.xyz;
    if (g.olho.w > 0.5) {
        v = normalize(g.olho.xyz - s.rel);
    }
    if (dot(n, v) < 0.0) {
        n = -n;
    }
    // A geométrica: a do triângulo (plana), do lado de quem olha.
    var ng = normalize(cross(dp1, dp2));
    if (!(dot(ng, ng) > 0.5)) {
        ng = n;
    }
    if (dot(ng, v) < 0.0) {
        ng = -ng;
    }
    if (mat.tem_normal) {
        n = perturba_normal(n, dp1, dp2, mat.duv1, mat.duv2, mat.normal_tex);
    }
    var planar = false;
    if (mat.reflexo > 0.5) {
        let ns = normalize(s.normal);
        let n_espelhos = i32(g.p7.x + 0.5);
        for (var i = 0; i < 2; i = i + 1) {
            let plano = g.espelho_plano[i];
            if (i < n_espelhos && abs(dot(plano.xyz, s.rel) + plano.w) < 1.5 && abs(dot(ns, plano.xyz)) > 0.99) {
                planar = true;
            }
        }
    }
    var metalico = mat.metalico;
    var rugosidade = mat.rugosidade;
    if (mat.reflexo > 0.5) {
        metalico = 1.0;
        rugosidade = min(rugosidade, 0.08);
    }
    if (planar) {
        metalico = -1.0;
    }
    var o: SaidaGBuffer;
    o.normal_rugosidade = vec4<f32>(n, clamp(rugosidade, 0.045, 1.0));
    o.base_metalico = vec4<f32>(mat.base, metalico);
    o.normal_geometrica = codifica_octaedro(ng);
    return o;
}

// ---- Vidro (passe transparente, sem refracao) ----
//
// Duas subpassadas sobre o HDR ja sombreado: o filtro multiplica o fundo pela transmissao
// (1 - Fresnel) * transparencia * cor, e a soma acrescenta o reflexo (Fresnel * ambiente + brilho
// do sol e das luzes). Multiplicar e somar nao dependem da ordem entre as vidracas.

struct DadosVidro {
    reflexo: vec3<f32>,
    transmissao: vec3<f32>,
};

fn avalia_vidro(s: SaidaMalha) -> DadosVidro {
    var gu: GradUv;
    gu.uv = s.uv;
    gu.dx = dpdx(s.uv);
    gu.dy = dpdy(s.uv);
    let mat = carrega_material(s.aparencia, s.cor.rgb, gu);
    var n = normalize(s.normal);
    var v = g.para_olho.xyz;
    if (g.olho.w > 0.5) {
        v = normalize(g.olho.xyz - s.rel);
    }
    if (dot(n, v) < 0.0) {
        n = -n;
    }
    let n_v = max(dot(n, v), 1e-4);
    let rug = clamp(mat.rugosidade, 0.045, 1.0);
    let alfa = rug * rug;
    let f0 = vec3<f32>(0.04);
    let brdf = textureSampleLevel(tabela_brdf, amostrador, vec2<f32>(n_v, rug), 0.0).rg;
    let fresnel = f0.x * brdf.x + brdf.y;
    // Reflexo do ambiente.
    let r = reflect(-v, n);
    let pref = textureSampleLevel(cubo, amostrador, r, rug * g.p0.w).rgb * ESCALA_AMBIENTE * g.p0.y;
    var refl = pref * fresnel;
    // Brilho do sol e das luzes (sem sombra: o vidro reflete para fora do que a sombra cobre).
    if (g.sol_dir.w > 0.5) {
        refl = refl + brdf_direta(g.sol_dir.xyz, v, n, n_v, alfa, f0, vec3<f32>(0.0), g.sol_cor.rgb);
    }
    refl = refl + luzes_diretas(s.posicao.xy, s.rel, n, n, v, n_v, alfa, f0, vec3<f32>(0.0));
    var d: DadosVidro;
    d.reflexo = min(refl * g.p0.x, vec3<f32>(1000.0));
    d.transmissao = (1.0 - fresnel) * mat.transparencia * clamp(mat.base, vec3<f32>(0.0), vec3<f32>(1.0));
    return d;
}

@fragment
fn fs_vidro_filtro(s: SaidaMalha) -> @location(0) vec4<f32> {
    return vec4<f32>(avalia_vidro(s).transmissao, 1.0);
}

@fragment
fn fs_vidro_soma(s: SaidaMalha) -> @location(0) vec4<f32> {
    let reflexo = avalia_vidro(s).reflexo;
    if (g.p5.z > 0.5) {
        return vec4<f32>(agx(select(vec3<f32>(0.0), reflexo, reflexo == reflexo)), 0.0);
    }
    return vec4<f32>(reflexo, 0.0);
}

// ---- Tela cheia ----

struct SaidaTela {
    @builtin(position) posicao: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

fn triangulo_de_tela(i: u32, z: f32) -> SaidaTela {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    var s: SaidaTela;
    s.posicao = vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, z, 1.0);
    s.ndc = vec2<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0);
    return s;
}

@vertex
fn vs_tela(@builtin(vertex_index) i: u32) -> SaidaTela {
    return triangulo_de_tela(i, 0.0);
}

// Mesma tela cheia, mas no plano distante (o céu só aparece onde não há geometria).
@vertex
fn vs_ceu(@builtin(vertex_index) i: u32) -> SaidaTela {
    return triangulo_de_tela(i, 1.0);
}

@fragment
fn fs_ceu(e: SaidaTela) -> @location(0) vec4<f32> {
    let a = g.vp_inv * vec4<f32>(e.ndc, 0.0, 1.0);
    let b = g.vp_inv * vec4<f32>(e.ndc, 1.0, 1.0);
    let d = normalize(b.xyz / b.w - a.xyz / a.w);
    let u = fract(0.5 + atan2(d.x, d.y) / (2.0 * PI) - g.p4.w);
    let v = 0.5 - asin(clamp(d.z, -1.0, 1.0)) / PI;
    var cor = textureSampleLevel(equirret, amostrador_eq, vec2<f32>(u, v), 0.0).rgb * ESCALA_AMBIENTE * g.p0.x;
    // Disco do sol (só no céu procedural; o HDR já traz o dele).
    if (g.sol_dir.w > 0.5 && g.p5.y > 0.5) {
        let c = dot(d, g.sol_dir.xyz);
        let corte = g.p5.x;
        if (c > corte) {
            let t = smoothstep(corte, corte + (1.0 - corte) * 0.35, c);
            let tinta = g.sol_cor.rgb / max(max(g.sol_cor.r, g.sol_cor.g), max(g.sol_cor.b, 1.0));
            cor = mix(cor, 40.0 * tinta, t);
        }
    }
    if (g.p5.z > 0.5) {
        return vec4<f32>(agx(select(vec3<f32>(0.0), cor, cor == cor)), 1.0);
    }
    return vec4<f32>(min(cor, vec3<f32>(1000.0)), 1.0);
}

// ---- GTAO (oclusão de ambiente na tela, Jimenez et al. 2016) ----

fn pos_vista(px: vec2<i32>) -> vec3<f32> {
    let dim = vec2<i32>(textureDimensions(profundidade));
    let c = clamp(px, vec2<i32>(0), dim - vec2<i32>(1));
    let d = textureLoad(profundidade, c, 0).x;
    let ndc = vec2<f32>((f32(c.x) + 0.5) * g.p1.z * 2.0 - 1.0, 1.0 - (f32(c.y) + 0.5) * g.p1.w * 2.0);
    let h = g.proj_inv * vec4<f32>(ndc, d, 1.0);
    return h.xyz / h.w;
}

fn profundidade_em(px: vec2<i32>) -> f32 {
    let dim = vec2<i32>(textureDimensions(profundidade));
    return textureLoad(profundidade, clamp(px, vec2<i32>(0), dim - vec2<i32>(1)), 0).x;
}

@fragment
fn fs_ao(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(p.xy);
    if (profundidade_em(px) >= 1.0) {
        return vec4<f32>(1.0);
    }
    let pc = pos_vista(px);
    let pl = pos_vista(px + vec2<i32>(-1, 0));
    let pr = pos_vista(px + vec2<i32>(1, 0));
    let pu = pos_vista(px + vec2<i32>(0, -1));
    let pd = pos_vista(px + vec2<i32>(0, 1));
    // Diferença para o vizinho mais próximo em profundidade (não atravessa bordas de objetos).
    let h = select(pr - pc, pc - pl, abs(pl.z - pc.z) < abs(pr.z - pc.z));
    let vb = select(pd - pc, pc - pu, abs(pu.z - pc.z) < abs(pd.z - pc.z));
    var nv = normalize(cross(vb, h));
    var vista = vec3<f32>(0.0, 0.0, 1.0);
    if (g.olho.w > 0.5) {
        vista = normalize(-pc);
    }
    if (dot(nv, vista) < 0.0) {
        nv = -nv;
    }

    let raio_mm = g.p2.x;
    let fatias = i32(g.p2.z);
    let passos = i32(g.p2.w);
    // Raio na tela, em pixels: o do mundo projetado na profundidade do pixel.
    var escala_px = g.p4.y * 0.5 * g.p1.y;
    if (g.olho.w > 0.5) {
        escala_px = escala_px / max(-pc.z, 1.0);
    }
    // O teto do raio acompanha a altura da imagem INTEIRA (num bloco, `janela.w`).
    let altura_total = select(g.p1.y, g.janela.w, g.janela.w > 0.5);
    var teto_px = 0.3 * altura_total;
    if (g.p5.w > 0.5) {
        teto_px = min(teto_px, g.p5.w);
    }
    let raio_px = clamp(raio_mm * escala_px, 4.0, max(teto_px, 4.0));

    // Ruído fixo por pixel DA IMAGEM INTEIRA: num bloco, o deslocamento (`janela.xy`) o faz igual.
    let pixel_global = p.xy + g.janela.xy;
    let ruido1 = ruido_ign(pixel_global);
    let ruido2 = ruido_ign(pixel_global + vec2<f32>(37.0, 17.0));
    var visibilidade = 0.0;
    for (var f = 0; f < fatias; f = f + 1) {
        let ang = (f32(f) + ruido1) / f32(fatias) * PI;
        let dir2 = vec2<f32>(cos(ang), sin(ang));
        let dirv = vec3<f32>(dir2, 0.0);
        let ortogonal = dirv - dot(dirv, vista) * vista;
        let eixo = normalize(cross(dirv, vista));
        let n_proj = nv - eixo * dot(nv, eixo);
        let comp = length(n_proj);
        if (comp < 1e-4) {
            visibilidade = visibilidade + 0.0;
            continue;
        }
        let sinal = select(-1.0, 1.0, dot(ortogonal, n_proj) >= 0.0);
        let cos_n = clamp(dot(n_proj, vista) / comp, 0.0, 1.0);
        let nn = sinal * acos(cos_n);
        var hc_mais = -sin(nn);
        var hc_menos = sin(nn);
        for (var lado = 0; lado < 2; lado = lado + 1) {
            let sg = select(-1.0, 1.0, lado == 0);
            var hc = select(hc_menos, hc_mais, lado == 0);
            let inicial = hc;
            for (var i = 0; i < passos; i = i + 1) {
                let t = (f32(i) + ruido2) / f32(passos);
                let desloc = max(t * t * raio_px, 1.5 + f32(i) * 0.5);
                let alvo = px + vec2<i32>(round(vec2<f32>(dir2.x, -dir2.y) * (sg * desloc)));
                if (profundidade_em(alvo) >= 1.0) {
                    continue;
                }
                let delta = pos_vista(alvo) - pc;
                let comprimento = length(delta);
                if (comprimento < 1e-3) {
                    continue;
                }
                let shc = dot(delta, vista) / comprimento;
                let peso = clamp((raio_mm - comprimento) / (0.4 * raio_mm), 0.0, 1.0);
                hc = max(hc, mix(inicial, shc, peso));
            }
            if (lado == 0) {
                hc_mais = hc;
            } else {
                hc_menos = hc;
            }
        }
        let h2 = nn + min(acos(clamp(hc_mais, -1.0, 1.0)) - nn, PI * 0.5);
        let h1 = nn + max(-acos(clamp(hc_menos, -1.0, 1.0)) - nn, -PI * 0.5);
        let arco1 = (cos_n + 2.0 * h1 * sin(nn) - cos(2.0 * h1 - nn)) * 0.25;
        let arco2 = (cos_n + 2.0 * h2 * sin(nn) - cos(2.0 * h2 - nn)) * 0.25;
        visibilidade = visibilidade + comp * (arco1 + arco2);
    }
    visibilidade = clamp(visibilidade / f32(fatias), 0.0, 1.0);
    return vec4<f32>(pow(visibilidade, g.p2.y), 0.0, 0.0, 1.0);
}

// Desfoque bilateral (depende da profundidade) em 9 pontos, em uma direção por vez.
fn desfoque(px: vec2<i32>, passo: vec2<i32>) -> f32 {
    let dc = profundidade_em(px);
    if (dc >= 1.0) {
        return 1.0;
    }
    let zc = pos_vista(px).z;
    var soma = 0.0;
    var pesos = 0.0;
    let dim = vec2<i32>(textureDimensions(oclusao));
    for (var i = -4; i <= 4; i = i + 1) {
        let q = clamp(px + passo * i, vec2<i32>(0), dim - vec2<i32>(1));
        if (profundidade_em(q) >= 1.0) {
            continue;
        }
        let z = pos_vista(q).z;
        let gauss = exp(-f32(i * i) / 18.0);
        let dz = abs(z - zc) / max(abs(zc), 1.0);
        let w = gauss * exp(-dz * 300.0);
        soma = soma + textureLoad(oclusao, q, 0).r * w;
        pesos = pesos + w;
    }
    return select(textureLoad(oclusao, px, 0).r, soma / pesos, pesos > 0.0);
}

@fragment
fn fs_desfoque_h(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(desfoque(vec2<i32>(p.xy), vec2<i32>(1, 0)), 0.0, 0.0, 1.0);
}

@fragment
fn fs_desfoque_v(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(desfoque(vec2<i32>(p.xy), vec2<i32>(0, 1)), 0.0, 0.0, 1.0);
}

// ---- Curva de tom AgX (espelho de `tom.rs`) ----

fn agx(cor: vec3<f32>) -> vec3<f32> {
    // Matrizes em WGSL são por coluna: as de `tom.rs` estão por linha, então aqui as colunas são
    // as linhas transpostas.
    let inset = mat3x3<f32>(
        vec3<f32>(0.84247906, 0.04232824, 0.04237565),
        vec3<f32>(0.0784336, 0.87846864, 0.0784336),
        vec3<f32>(0.07922375, 0.07916613, 0.87914297),
    );
    let outset = mat3x3<f32>(
        vec3<f32>(1.196879, -0.05289685, -0.05297163),
        vec3<f32>(-0.09802088, 1.1519031, -0.09804345),
        vec3<f32>(-0.09902974, -0.09896118, 1.1510737),
    );
    let v = inset * max(cor, vec3<f32>(0.0));
    let ev_min = -12.47393;
    let ev_max = 4.026069;
    let x = clamp(log2(max(v, vec3<f32>(1e-10))), vec3<f32>(ev_min), vec3<f32>(ev_max));
    let t = (x - vec3<f32>(ev_min)) / (ev_max - ev_min);
    let t2 = t * t;
    let t4 = t2 * t2;
    let c = 15.5 * t4 * t2 - 40.14 * t4 * t + 31.96 * t4 - 6.868 * t2 * t + 0.4298 * t2 + 0.1191 * t - vec3<f32>(0.00232);
    let o = outset * c;
    return min(pow(max(o, vec3<f32>(0.0)), vec3<f32>(2.2)), vec3<f32>(1.0));
}

// Curva de tom, somada (com o peso do quadro) ao buffer acumulado. A soma é em **linear** (a saída
// do AgX é linear, 0..1): a média dos quadros do antisserrilhado tem de ser feita em luz, não em
// valores já codificados em sRGB, que escureceriam as bordas. A codificação sRGB é feita em
// `fs_final`, depois da soma.
@fragment
fn fs_tom(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    var c = textureLoad(hdr, vec2<i32>(p.xy), 0).rgb;
    // Proteção contra NaN e infinito.
    c = select(vec3<f32>(0.0), c, c == c);
    // Com alvos de 8 bits o buffer já traz a luz depois da curva de tom.
    var exibicao = c;
    if (g.p5.z < 0.5) {
        exibicao = agx(c);
    }
    return vec4<f32>(exibicao * g.p3.x, g.p3.x);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

// O acumulado (linear) codificado em sRGB, amostrado com filtro bilinear em `uv`.
fn acumulado_srgb(uv: vec2<f32>) -> vec3<f32> {
    return linear_para_srgb(textureSampleLevel(acumulado, amostrador, uv, 0.0).rgb);
}

// Passe final: codifica o acumulado (linear) em sRGB, aplica o FXAA (opcional) já no espaço
// codificado e soma um dither fixo de 1/255.
//
// O FXAA é a ideia de Timothy Lottes (NVIDIA, "FXAA", 2009-2011): detectar a borda pelo contraste
// de luma dos vizinhos, achar a direção dela e misturar amostras ao longo dessa direção. A forma
// usada é a simplificada, de 4 amostras de luma nos cantos e 4 ao longo da direção, difundida
// como "glsl-fxaa" (as constantes de redução 1/8 e 1/128 e o alcance de 8 texels vêm dessa
// variante; o limiar de contraste é o de relativo 1/8 e absoluto 1/32 do FXAA 3.11). O código é
// escrito aqui em WGSL a partir da descrição do algoritmo, sem copiar o de nenhum projeto.
@fragment
fn fs_final(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(p.xy);
    var cor = linear_para_srgb(textureLoad(acumulado, px, 0).rgb);
    if (g.p3.z > 0.5) {
        let uv = p.xy * g.p1.zw;
        let o = g.p1.zw;
        let nw = acumulado_srgb(uv + vec2<f32>(-1.0, -1.0) * o);
        let ne = acumulado_srgb(uv + vec2<f32>(1.0, -1.0) * o);
        let sw = acumulado_srgb(uv + vec2<f32>(-1.0, 1.0) * o);
        let se = acumulado_srgb(uv + vec2<f32>(1.0, 1.0) * o);
        let lnw = luma(nw);
        let lne = luma(ne);
        let lsw = luma(sw);
        let lse = luma(se);
        let lm = luma(cor);
        let lmin = min(lm, min(min(lnw, lne), min(lsw, lse)));
        let lmax = max(lm, max(max(lnw, lne), max(lsw, lse)));
        if (lmax - lmin >= max(0.0312, lmax * 0.125)) {
            var dir = vec2<f32>(-((lnw + lne) - (lsw + lse)), (lnw + lsw) - (lne + lse));
            let reducao = max((lnw + lne + lsw + lse) * 0.25 * 0.125, 1.0 / 128.0);
            let rcp = 1.0 / (min(abs(dir.x), abs(dir.y)) + reducao);
            dir = clamp(dir * rcp, vec2<f32>(-8.0), vec2<f32>(8.0)) * o;
            let a = 0.5 * (acumulado_srgb(uv + dir * (1.0 / 3.0 - 0.5))
                + acumulado_srgb(uv + dir * (2.0 / 3.0 - 0.5)));
            let b = a * 0.5 + 0.25 * (acumulado_srgb(uv + dir * -0.5) + acumulado_srgb(uv + dir * 0.5));
            let lb = luma(b);
            cor = select(b, a, lb < lmin || lb > lmax);
        }
    }
    let ruido = (ruido_ign(p.xy + g.janela.xy) - 0.5) / 255.0;
    return vec4<f32>(clamp(cor + vec3<f32>(ruido), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

// ---- Passes para a IA (um desenho só, sem luz) ----
//
// Quatro alvos `Rgba8Unorm`:
//   0: albedo (cor do material sem luz, com a textura, codificada em sRGB);
//   1: id do objeto em 24 bits (R = byte menos significativo);
//   2: normal geometrica no espaco da camera, (n + 1) / 2;
//   3: R, G = profundidade (mm, 16 bits: alto e baixo), B, A = aparencia (16 bits: alto e baixo).
// Os bytes sao exatos: `k / 255` num alvo Unorm de 8 bits volta `k`.

struct EntradaPasse {
    @location(0) posicao: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) cor: vec4<f32>,
    @location(3) id: u32,
    @location(4) aparencia: u32,
    @location(5) uv: vec2<f32>,
};

struct SaidaPasse {
    @builtin(position) posicao: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) cor: vec4<f32>,
    @location(2) @interpolate(flat) aparencia: u32,
    @location(3) rel: vec3<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) @interpolate(flat) id: u32,
};

@vertex
fn vs_passes(e: EntradaPasse) -> SaidaPasse {
    var s: SaidaPasse;
    s.posicao = g.vp * vec4<f32>(e.posicao, 1.0);
    s.normal = e.normal;
    s.cor = e.cor;
    s.aparencia = e.aparencia;
    s.rel = e.posicao;
    s.uv = e.uv;
    s.id = e.id;
    return s;
}

@vertex
fn vs_passes_instanciado(e: EntradaPasse, inst: EntradaInstanciaComId) -> SaidaPasse {
    var s: SaidaPasse;
    let p = aplicar_modelo_instancia(e.posicao, inst.modelo_0, inst.modelo_1, inst.modelo_2);
    s.posicao = g.vp * vec4<f32>(p, 1.0);
    s.normal = aplicar_normal_instancia(e.normal, inst.normal_0, inst.normal_1, inst.normal_2);
    s.cor = e.cor;
    s.aparencia = e.aparencia;
    s.rel = p;
    s.uv = e.uv;
    s.id = inst.id;
    return s;
}

struct SaidaPasses {
    @location(0) albedo: vec4<f32>,
    @location(1) id: vec4<f32>,
    @location(2) normal: vec4<f32>,
    @location(3) extra: vec4<f32>,
};

fn byte_unorm(k: u32) -> f32 {
    return f32(k & 255u) / 255.0;
}

@fragment
fn fs_passes(s: SaidaPasse) -> SaidaPasses {
    var gu: GradUv;
    gu.uv = s.uv;
    gu.dx = dpdx(s.uv);
    gu.dy = dpdy(s.uv);
    let mat = carrega_material(s.aparencia, s.cor.rgb, gu);

    // Normal geometrica virada para a camera, no espaco da imagem (x direita, y cima, z camera).
    var n = normalize(s.normal);
    var v = g.para_olho.xyz;
    if (g.olho.w > 0.5) {
        v = normalize(g.olho.xyz - s.rel);
    }
    if (dot(n, v) < 0.0) {
        n = -n;
    }
    let n_camera = vec3<f32>(dot(n, g.cam_direita.xyz), dot(n, g.cam_cima.xyz), dot(n, -g.frente.xyz));

    // Distancia ao plano da camera (mm), arredondada, de 1 a 65534.
    let z = dot(s.rel - g.olho.xyz, g.frente.xyz);
    let profundidade = u32(clamp(round(z), 1.0, 65534.0));
    let aparencia = min(s.aparencia, 65535u);

    var o: SaidaPasses;
    o.albedo = vec4<f32>(linear_para_srgb(mat.base), 1.0);
    o.id = vec4<f32>(byte_unorm(s.id), byte_unorm(s.id >> 8u), byte_unorm(s.id >> 16u), 1.0);
    o.normal = vec4<f32>(clamp(n_camera, vec3<f32>(-1.0), vec3<f32>(1.0)) * 0.5 + vec3<f32>(0.5), 1.0);
    o.extra = vec4<f32>(
        byte_unorm(profundidade >> 8u),
        byte_unorm(profundidade),
        byte_unorm(aparencia >> 8u),
        byte_unorm(aparencia),
    );
    return o;
}

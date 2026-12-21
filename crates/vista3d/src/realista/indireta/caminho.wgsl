// O caminho de luz em compute (B2): porte fiel de `caminho.rs`, `bvh.rs` (travessia), `amostragem.rs`
// e `ambiente.rs`. A CPU é a referência; cada função abaixo diz de qual função da CPU ela vem.
//
// Unidades: milímetros, eixo Z para cima, radiância em cd/m² (sem exposição). As coordenadas são
// relativas à origem da BVH (`BvhPlana::origem`).
//
// Os pontos que a CPU e a GPU NÃO repetem bit a bit: sin, cos, pow, atan2, asin, sqrt e a contração
// em FMA do compilador (a comparação é estatística, ver a especificação). O hash é idêntico.

const PI: f32 = 3.14159265358979;
const TAU: f32 = 6.28318530717959;
const FRAC_1_PI: f32 = 0.31830988618379;
const LONGE: f32 = 1.0e30;
const SEM_ACERTO: u32 = 0xffffffffu;
const RUGOSIDADE_MINIMA: f32 = 0.045;
const DISTANCIA_MINIMA_DA_LUZ_MM: f32 = 8.0;
const B_MINIMO_FITA: f32 = 8.0;
// 1 + 4 · f32::EPSILON (a folga de arredondamento da saída da caixa).
const FOLGA_DA_CAIXA: f32 = 1.0000004768371582;

// Dimensões do sorteio (as `DIM_*` de `amostragem.rs`).
const DIM_LOBO: u32 = 0u;
const DIM_DIRECAO_U: u32 = 1u;
const DIM_DIRECAO_V: u32 = 2u;
const DIM_ROLETA: u32 = 3u;
const DIM_SOL_U: u32 = 4u;
const DIM_SOL_V: u32 = 5u;
const DIM_LUZ: u32 = 6u;
const DIM_LUZ_U: u32 = 7u;
const DIM_LUZ_V: u32 = 8u;
const DIM_PIXEL_X: u32 = 9u;
const DIM_PIXEL_Y: u32 = 10u;
// A luz `k` usa a dimensão `DIM_LUZ_ESCOLHA + k` na escolha por reservatório (B3).
const DIM_LUZ_ESCOLHA: u32 = 16u;
// B3b (reservatório com visibilidade): o candidato `c` da escolha usa um bloco de 1024 dimensões
// adiante (`dim_da_escolha`) e, a partir do 1, a dimensão 10 + c para o ponto na luz.
const LUZES_MAXIMAS_DA_ESCOLHA: u32 = 1024u;
const DIM_LUZ_U_DOS_CANDIDATOS: u32 = 11u;
const CANDIDATOS_DE_LUZ_MAXIMOS: u32 = 4u;
// `escolher_a_luz` escreve os 4 candidatos um a um (ver lá): subir este número pede mais um bloco.
const_assert CANDIDATOS_DE_LUZ_MAXIMOS == 4u;

fn dim_da_escolha(c: u32, k: u32) -> u32 {
    return DIM_LUZ_ESCOLHA + c * LUZES_MAXIMAS_DA_ESCOLHA + k;
}

fn dim_do_ponto_da_luz(c: u32) -> u32 {
    if (c == 0u) {
        return DIM_LUZ_U;
    }
    return DIM_LUZ_U_DOS_CANDIDATOS + c - 1u;
}

// Constantes de pipeline (o Rust as passa ao criar o pipeline; ver `gpu.rs`). O grupo de trabalho é
// `LADO_X x LADO_Y` (medido no B3: 8 x 8, 8 x 4 e 16 x 8). `DOIS_BINDINGS` não é usada no shader
// (ver `tri_em`); fica declarada porque o Rust a passa nos pipelines da passada, e sem ela o naga
// recusa a constante (`NotFound`).
override LADO_X: u32 = 8;
override LADO_Y: u32 = 8;
override DOIS_BINDINGS: bool = true;
override INVOCACOES: u32 = LADO_X * LADO_Y;
// A pilha (I4 da revisão do PR 51; a GPU de verdade escolhe, ver `PilhaDaIndireta` em `gpu.rs`):
// `PILHA_NIVEIS` níveis (64 ou 32) em memória de grupo (`PILHA_PRIVADA` falso, o padrão) ou em
// `var<private>` (`PILHA_PRIVADA` verdadeiro; `PILHA_GRUPO` vale 1 e a memória de grupo some).
// A profundidade da BVH que a GPU aceita é a de `PILHA_NIVEIS` (conferida na montagem e no envio; a do
// apartamento de 2,8 M de triângulos tem 46).
override PILHA_NIVEIS: u32 = 64;
override PILHA_PRIVADA: bool = false;
override PILHA_GRUPO: u32 = PILHA_NIVEIS * INVOCACOES;

// A pilha da travessia, **por invocação**, na memória de grupo: o WGSL manda zerar todo `var` local e
// o naga emite `uint pilha[96] = (uint[96])0` a cada travessia (10 por pixel), 384 B de escrita cada.
// Na memória de grupo a pilha é zerada no máximo uma vez por grupo (e nem isso: o pipeline de
// produção desliga `zero_initialize_workgroup_memory`; a travessia só lê o que escreveu). A entrada
// da invocação `i` no nível `n` fica em `pilha[n * INVOCACOES + i]` (as invocações vizinhas em bancos
// vizinhos). Com 64 invocações e 64 níveis são 16 KiB, o mínimo que as APIs garantem.
var<workgroup> pilha: array<u32, PILHA_GRUPO>;
// A variante privada: 64 entradas por invocação, zeradas **uma vez por invocação** (não a cada
// travessia) e fora da memória de grupo (não limita a ocupação). O tamanho de um `var<private>` é
// constante: com `PILHA_NIVEIS` 32 só os 32 primeiros níveis são usados.
var<private> pilha_privada: array<u32, 64>;
// O índice da invocação no grupo (a coluna da pilha), posto no começo de cada entrada.
var<private> coluna: u32;

fn pilha_escrever(nivel: u32, no: u32) {
    if (PILHA_PRIVADA) {
        pilha_privada[nivel] = no;
    } else {
        pilha[nivel * INVOCACOES + coluna] = no;
    }
}

fn pilha_ler(nivel: u32) -> u32 {
    if (PILHA_PRIVADA) {
        return pilha_privada[nivel];
    }
    return pilha[nivel * INVOCACOES + coluna];
}

struct NoBvh {
    minimo: vec3<f32>,
    contagem: u32,
    maximo: vec3<f32>,
    primeiro: u32,
};

struct Tri {
    v0: vec3<f32>,
    aparencia: u32,
    e1: vec3<f32>,
    cor: u32,
    e2: vec3<f32>,
    objeto: u32,
};

struct Material {
    base: vec3<f32>,
    rugosidade: f32,
    emissao: vec3<f32>,
    metalico: f32,
    // Vidro (B3b): transparência x cor (sem o Fresnel) e 1 = vidro (a luz o atravessa).
    transmissao: vec3<f32>,
    vidro: f32,
};

// Uma passada. Os campos que mudam de uma passada para outra (só `dims.z`, a amostra) vão num
// uniforme de deslocamento dinâmico: várias passadas num comando só.
struct Params {
    // Recorte (NDC) -> sistema da BVH (modo da câmera).
    inv_vp: mat4x4<f32>,
    // Recorte -> mundo relativo à origem da vista (modo do G-buffer, para a profundidade).
    inv_vp_vista: mat4x4<f32>,
    // xyz: olho no sistema da BVH; w: 1 perspectiva, 0 paralela.
    olho: vec4<f32>,
    // xyz: direção do ponto para o olho (projeção paralela).
    para_olho: vec4<f32>,
    // xyz: origem da vista menos origem da BVH; w: viés dos raios (mm).
    desloc: vec4<f32>,
    // xyz: direção PARA o sol; w: 1 = há sol.
    sol_dir: vec4<f32>,
    // rgb: iluminância do sol (lux); w: cosseno do raio do disco.
    sol_lux: vec4<f32>,
    // x: largura; y: altura; z: amostra; w: número de luzes.
    dims: vec4<u32>,
    // x: rebatimentos; y: roleta a partir de; z: bit 0 = só difuso, bit 1 = modo do G-buffer,
    // bit 2 = demodular pelo albedo; w: triângulos no primeiro binding.
    cfg: vec4<u32>,
    // x: largura do céu; y: altura do céu; z: deslocamento das luzes em `fontes` (em vec4);
    // w: número de nós.
    ceu: vec4<u32>,
    // x: teto de brilho (luminância; f32::MAX = sem teto); y: viés extra do ponto do G-buffer, relativo
    // à distância ao olho; z: o teto vale a partir deste raio de rebatimento k.
    limites: vec4<f32>,
    // Uma faixa de linhas da passada: x: primeira linha; y: fim (exclusivo); z: invocações por linha
    // de grupos da fusão.
    faixa: vec4<u32>,
    // Meia resolução (B3 desempenho 2): x: largura e y: altura do G-buffer CHEIO; z: o lado do bloco
    // de pixels cheios de cada pixel do acumulador (1 = um caminho por pixel, 2 = por bloco 2 x 2).
    meia: vec4<u32>,
};

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read> nos: array<NoBvh>;
@group(0) @binding(2) var<storage, read> tris_a: array<Tri>;
@group(0) @binding(3) var<storage, read> tris_b: array<Tri>;
@group(0) @binding(4) var<storage, read> materiais: array<Material>;
// A tabela do céu (largura x altura vec4) e, depois dela, as luzes (4 vec4 por luz).
@group(0) @binding(5) var<storage, read> fontes: array<vec4<f32>>;
// Seis floats por pixel: indireta (rgb) e ceu_visivel (rgb), somados.
@group(0) @binding(6) var<storage, read_write> acc: array<f32>;
// Fusível do render (Q7): 3 u32 por objeto (posição `id` = `ObjetoVista::id`, posição 0 = sem objeto/primário):
//   [slot * 3 + 0]: amostras inválidas (NaN/infinito) atribuídas ao último objeto atingido antes do erro;
//   [slot * 3 + 1]: ocorrências de brilho anômalo (> 10x o teto de brilho) cortadas num acerto daquele objeto;
//   [slot * 3 + 2]: caminhos cujo **primeiro contato** foi aquele objeto (para a regra de >= 1%). Conta-se
//                   no máximo uma vez por caminho (o primeiro objeto que ele toca, ver `caminho`).
@group(0) @binding(7) var<storage, read_write> invalidas_por_objeto: array<atomic<u32>>;
// O G-buffer da fase A: profundidade, (normal, rugosidade) e (base, metálico; -1 = espelho planar).
@group(0) @binding(8) var gb_prof: texture_2d<f32>;
@group(0) @binding(9) var gb_a: texture_2d<f32>;
@group(0) @binding(10) var gb_b: texture_2d<f32>;
// A normal geométrica do G-buffer (B3b, M6), em octaedro (`Rg16Float`).
@group(0) @binding(15) var gb_g: texture_2d<f32>;
// Só os pontos de entrada de teste.
@group(0) @binding(11) var<storage, read_write> t_saida: array<vec4<u32>>;
@group(0) @binding(12) var<storage, read> t_in_u: array<vec4<u32>>;
@group(0) @binding(13) var<storage, read> t_in_f: array<vec4<f32>>;
// A soma da amostra em curso (faixas): só a fusão a lê.
@group(0) @binding(14) var<storage, read_write> parcial: array<f32>;

// ---- Vetores ----

fn comprimento(a: vec3<f32>) -> f32 {
    return sqrt(dot(a, a));
}

// `vetor::normalizar`: o vetor nulo volta como está.
fn normalizar(a: vec3<f32>) -> vec3<f32> {
    let c = comprimento(a);
    if (c > 1e-30) {
        return a * (1.0 / c);
    }
    return a;
}

fn maximo3(a: vec3<f32>) -> f32 {
    return max(max(a.x, a.y), a.z);
}

fn luminancia(a: vec3<f32>) -> f32 {
    return 0.2126 * a.x + 0.7152 * a.y + 0.0722 * a.z;
}

// Os bits do expoente todos em 1: infinito ou NaN (o WGSL não tem `isNan`/`isInf`).
fn nao_finito(x: f32) -> bool {
    return (bitcast<u32>(x) & 0x7f800000u) == 0x7f800000u;
}

fn finito3(a: vec3<f32>) -> bool {
    return !(nao_finito(a.x) || nao_finito(a.y) || nao_finito(a.z));
}

// `vetor::base_ortonormal`: `n.z >= 0` (e não `sign`/`copysign`): -0.0 conta como positivo.
fn do_espaco_tangente(v: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let sinal = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (sinal + n.z);
    let b = n.x * n.y * a;
    let t = vec3<f32>(1.0 + sinal * n.x * n.x * a, sinal * b, -sinal * n.x);
    let bb = vec3<f32>(b, sinal + n.y * n.y * a, -n.y);
    return t * v.x + bb * v.y + n * v.z;
}

// ---- Hash (amostragem.rs): pcg4d, bit a bit igual ao da CPU ----

fn pcg4d(entrada: vec4<u32>) -> vec4<u32> {
    var v = entrada * 1664525u + vec4<u32>(1013904223u);
    v.x = v.x + v.y * v.w;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    v.w = v.w + v.y * v.z;
    v = v ^ (v >> vec4<u32>(16u));
    v.x = v.x + v.y * v.w;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    v.w = v.w + v.y * v.z;
    return v;
}

fn aleatorio(pixel: u32, amostra: u32, rebatimento: u32, dimensao: u32) -> f32 {
    let h = pcg4d(vec4<u32>(pixel, amostra, rebatimento, dimensao)).x;
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

// ---- Sorteio de direções (amostragem.rs, ibl.rs) ----

fn cosseno_no_hemisferio(u1: f32, u2: f32) -> vec3<f32> {
    let r = sqrt(u1);
    let fi = TAU * u2;
    return vec3<f32>(r * cos(fi), r * sin(fi), sqrt(max(1.0 - u1, 0.0)));
}

fn dentro_do_cone(centro: vec3<f32>, cos_raio: f32, u1: f32, u2: f32) -> vec3<f32> {
    let c = 1.0 - u1 * (1.0 - cos_raio);
    let s = sqrt(max(1.0 - c * c, 0.0));
    let fi = TAU * u2;
    return do_espaco_tangente(vec3<f32>(s * cos(fi), s * sin(fi), c), centro);
}

// `ibl::amostra_ggx` + `do_espaco_tangente`.
fn meio_vetor_ggx(n: vec3<f32>, alfa: f32, u1: f32, u2: f32) -> vec3<f32> {
    let fi = 2.0 * PI * u1;
    let cos_t = sqrt((1.0 - u2) / (1.0 + (alfa * alfa - 1.0) * u2));
    let sen_t = sqrt(max(1.0 - cos_t * cos_t, 0.0));
    return do_espaco_tangente(vec3<f32>(sen_t * cos(fi), sen_t * sin(fi), cos_t), n);
}

fn d_ggx(n_h: f32, alfa: f32) -> f32 {
    let a2 = alfa * alfa;
    let d = n_h * n_h * (a2 - 1.0) + 1.0;
    return a2 / max(PI * d * d, 1e-12);
}

fn densidade_da_ggx(n_h: f32, v_h: f32, alfa: f32) -> f32 {
    return d_ggx(n_h, alfa) * n_h / max(4.0 * v_h, 1e-8);
}

fn densidade_do_cosseno(n_l: f32) -> f32 {
    return max(n_l, 0.0) / PI;
}

// ---- Travessia da BVH (bvh.rs) ----

// Uma comparação só, sem a constante `DOIS_BINDINGS`: com a BVH num binding só, `P.cfg.w` é o
// total de triângulos e o desvio vai sempre para `tris_a`. A constante ficava aqui para tirar a
// comparação nesse caso, mas no DX12 do Windows (visto no WARP), com ela verdadeira, a imagem da
// BVH em dois bindings saía zerada, tanto com `!DOIS_BINDINGS || i < w` quanto com dois `if`
// aninhados; sem ela, a imagem bate com a da BVH inteira.
fn tri_em(i: u32) -> Tri {
    if (i < P.cfg.w) {
        return tris_a[i];
    }
    return tris_b[i - P.cfg.w];
}

// `seguro`: componente nulo vira um número minúsculo (com o sinal, inclusive -0.0).
fn seguro(c: f32) -> f32 {
    if (abs(c) < 1e-12) {
        return select(1e-12, -1e-12, (bitcast<u32>(c) >> 31u) == 1u);
    }
    return c;
}

// `entrada_na_caixa`: a distância de entrada, ou -1 se erra a caixa ou ela começa depois de `t_max`.
fn entrada_na_caixa(n: NoBvh, o: vec3<f32>, inv: vec3<f32>, t_max: f32) -> f32 {
    let t0 = (n.minimo - o) * inv;
    let t1 = (n.maximo - o) * inv;
    let menor = min(t0, t1);
    let maior = max(t0, t1);
    let entra = max(max(max(menor.x, menor.y), menor.z), 0.0);
    let sai = min(min(maior.x, maior.y), maior.z) * FOLGA_DA_CAIXA;
    if (entra <= sai && entra <= t_max) {
        return entra;
    }
    return -1.0;
}

struct Acerto {
    t: f32,
    triangulo: u32,
    u: f32,
    v: f32,
    // Só no raio de sombra (`percorrer` com `qualquer` e `transparente`): o produto da transmissão das
    // vidraças que ele cruzou. [1, 1, 1] nos outros.
    trans: vec3<f32>,
};

// A quantas faces de vidro (triângulos acertados; um vidro com espessura tem 2 por vidraça) um raio
// de rebatimento atravessa (`FACES_DE_VIDRO_MAXIMAS` da CPU).
const FACES_DE_VIDRO_MAXIMAS: u32 = 16u;
const F0_DO_VIDRO: f32 = 0.04;

// `BvhPlana::transmissao_do_vidro`: a transmissão do material vezes `1 - F(cos θ)` (Schlick, F0 0,04).
fn transmissao_do_vidro(tri: Tri, m: Material, d: vec3<f32>) -> vec3<f32> {
    let n = normalizar(cross(tri.e1, tri.e2));
    let c = clamp(abs(dot(n, normalizar(d))), 0.0, 1.0);
    let f = F0_DO_VIDRO + (1.0 - F0_DO_VIDRO) * pow(1.0 - c, 5.0);
    return m.transmissao * (1.0 - f);
}

// `interseccao_com_triangulo` (Möller-Trumbore, as duas faces). `t < 0` = não acertou.
fn interseccao_com_triangulo(tri: Tri, o: vec3<f32>, d: vec3<f32>, t_max: f32) -> vec4<f32> {
    let folga = 1e-6;
    let p = cross(d, tri.e2);
    let det = dot(tri.e1, p);
    if (abs(det) < 1e-12) {
        return vec4<f32>(-1.0, 0.0, 0.0, 0.0);
    }
    let inv_det = 1.0 / det;
    let s = o - tri.v0;
    let u = dot(s, p) * inv_det;
    if (!(u >= -folga && u <= 1.0 + folga)) {
        return vec4<f32>(-1.0, 0.0, 0.0, 0.0);
    }
    let q = cross(s, tri.e1);
    let v = dot(d, q) * inv_det;
    if (v < -folga || u + v > 1.0 + folga) {
        return vec4<f32>(-1.0, 0.0, 0.0, 0.0);
    }
    let t = dot(tri.e2, q) * inv_det;
    if (t > 0.0 && t < t_max) {
        return vec4<f32>(t, u, v, 0.0);
    }
    return vec4<f32>(-1.0, 0.0, 0.0, 0.0);
}

// `BvhPlana::percorrer`. A pilha guarda só o índice do nó (`u32`): a distância de entrada do nó
// que sai da pilha se recalcula (é uma função pura do nó e do raio, então o resultado é o mesmo
// que o da pilha com `f32` da CPU). O nó corrente fica **numa variável**: ao descer, o filho que
// ganhou já foi lido para o teste da caixa e não é lido de novo; ao desempilhar, o nó é lido uma
// vez só (o teste da caixa e o processamento usam a mesma leitura).
//
// `transparente` (B3b): com `qualquer` (o raio de sombra), o vidro não pára a travessia: multiplica
// `trans` pela transmissão dele e segue (`Modo::Sombra` da CPU); só um triângulo opaco encerra. Sem
// `transparente`, o vidro é um triângulo como outro qualquer (os testes de geometria).
fn percorrer(o: vec3<f32>, d: vec3<f32>, t_max: f32, qualquer: bool, transparente: bool) -> Acerto {
    var r: Acerto;
    r.t = t_max;
    r.triangulo = SEM_ACERTO;
    r.u = 0.0;
    r.v = 0.0;
    r.trans = vec3<f32>(1.0);
    if (P.ceu.w == 0u) {
        return r;
    }
    let inv = vec3<f32>(1.0 / seguro(d.x), 1.0 / seguro(d.y), 1.0 / seguro(d.z));
    var n = nos[0];
    let t_raiz = entrada_na_caixa(n, o, inv, r.t);
    if (t_raiz < 0.0) {
        return r;
    }
    var sp = 0u;
    var t_no = t_raiz;
    loop {
        if (t_no <= r.t) {
            if (n.contagem > 0u) {
                for (var k = n.primeiro; k < n.primeiro + n.contagem; k = k + 1u) {
                    let tri = tri_em(k);
                    let h = interseccao_com_triangulo(tri, o, d, r.t);
                    if (h.x >= 0.0) {
                        if (qualquer && transparente) {
                            let m = materiais[tri.aparencia];
                            if (m.vidro > 0.5) {
                                r.trans = r.trans * transmissao_do_vidro(tri, m, d);
                                continue;
                            }
                        }
                        r.t = h.x;
                        r.triangulo = k;
                        r.u = h.y;
                        r.v = h.z;
                        if (qualquer) {
                            return r;
                        }
                    }
                }
            } else {
                let a = n.primeiro;
                let b = n.primeiro + 1u;
                let na = nos[a];
                let nb = nos[b];
                let ta = entrada_na_caixa(na, o, inv, r.t);
                let tb = entrada_na_caixa(nb, o, inv, r.t);
                let acerta_a = ta >= 0.0;
                let acerta_b = tb >= 0.0;
                if (acerta_a && acerta_b) {
                    // Desce pelo filho mais perto e empilha o outro.
                    if (ta <= tb) {
                        pilha_escrever(sp, b);
                        n = na;
                        t_no = ta;
                    } else {
                        pilha_escrever(sp, a);
                        n = nb;
                        t_no = tb;
                    }
                    sp = min(sp + 1u, PILHA_NIVEIS - 1u);
                    continue;
                }
                if (acerta_a) {
                    n = na;
                    t_no = ta;
                    continue;
                }
                if (acerta_b) {
                    n = nb;
                    t_no = tb;
                    continue;
                }
            }
        }
        if (sp == 0u) {
            break;
        }
        sp = sp - 1u;
        n = nos[pilha_ler(sp)];
        let te = entrada_na_caixa(n, o, inv, r.t);
        t_no = select(3.0e38, te, te >= 0.0);
    }
    if (r.triangulo == SEM_ACERTO) {
        r.t = t_max;
    }
    return r;
}

// ---- Céu e luzes (ambiente.rs) ----

// `TabelaDoCeu::amostrar`: bilinear, com a volta em `u` e a borda em `v`.
fn ceu_na_direcao(d: vec3<f32>) -> vec3<f32> {
    let largura = P.ceu.x;
    let altura = P.ceu.y;
    let az = atan2(d.x, d.y);
    var u = 0.5 + az / TAU;
    u = u - floor(u);
    let v = 0.5 - asin(clamp(d.z, -1.0, 1.0)) / PI;
    let fx = u * f32(largura) - 0.5;
    let fy = clamp(v * f32(altura) - 0.5, 0.0, f32(altura - 1u));
    let x0 = floor(fx);
    let y0 = floor(fy);
    let tx = fx - x0;
    let ty = fy - y0;
    let l = i32(largura);
    let xi = i32(x0);
    let xa = u32(((xi % l) + l) % l);
    let xb = u32((((xi + 1) % l) + l) % l);
    let ya = u32(y0);
    let yb = min(ya + 1u, altura - 1u);
    let c00 = fontes[ya * largura + xa].xyz;
    let c10 = fontes[ya * largura + xb].xyz;
    let c01 = fontes[yb * largura + xa].xyz;
    let c11 = fontes[yb * largura + xb].xyz;
    let a = c00 * (1.0 - tx) + c10 * tx;
    let b = c01 * (1.0 - tx) + c11 * tx;
    return a * (1.0 - ty) + b * ty;
}

fn luz_t(k: u32, j: u32) -> vec4<f32> {
    return fontes[P.ceu.z + 4u * k + j];
}

fn janela_de_alcance(d: f32, alcance: f32) -> f32 {
    let t = clamp((1.0 - d / max(alcance, 1.0)) / 0.2, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn rampa_do_cone(c: f32, corte: f32, interno: f32) -> f32 {
    let t = clamp((c - corte) / max(interno - corte, 1e-4), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// `peso_da_luz`: a iluminância sem sombra vezes o cosseno do receptor (normal `n`); luz atrás do plano
// do receptor pesa 0.
fn peso_da_luz(k: u32, p: vec3<f32>, n: vec3<f32>) -> f32 {
    let t0 = luz_t(k, 0u);
    let t1 = luz_t(k, 1u);
    let t2 = luz_t(k, 2u);
    let t3 = luz_t(k, 3u);
    let pos = t0.xyz;
    let intensidade = luminancia(t1.xyz);
    let tipo = i32(t0.w + 0.5);
    if (tipo == 2) {
        let comp = t2.w;
        let u = t3.xyz;
        let w = pos - p;
        let s = clamp(-dot(w, u), 0.0, comp);
        let perto = w + u * s;
        let d = max(comprimento(perto), B_MINIMO_FITA);
        let janela = janela_de_alcance(d, t1.w + 0.5 * comp);
        // O maior cosseno do receptor entre as pontas e o meio do segmento.
        var cos_r = 0.0;
        for (var i = 0u; i < 3u; i = i + 1u) {
            let q = (pos + u * (0.5 * f32(i) * comp)) - p;
            cos_r = max(cos_r, dot(n, q) / max(comprimento(q), 1e-3));
        }
        if (cos_r <= 0.0) {
            return 0.0;
        }
        return cos_r * intensidade * (comp / 1000.0) * janela / (d * d * 1e-6);
    }
    let para_luz = pos - p;
    let d = max(comprimento(para_luz), DISTANCIA_MINIMA_DA_LUZ_MM);
    let cos_r = dot(n, para_luz) / max(comprimento(para_luz), 1e-3);
    if (cos_r <= 0.0) {
        return 0.0;
    }
    var cone = 1.0;
    if (tipo == 1) {
        let c = dot(-(para_luz * (1.0 / d)), t2.xyz);
        if (c <= t2.w) {
            return 0.0;
        }
        cone = rampa_do_cone(c, t2.w, t3.x);
    }
    return cos_r * intensidade * cone * janela_de_alcance(d, t1.w) / (d * d * 1e-6);
}

struct AmostraDeLuz {
    ok: bool,
    l: vec3<f32>,
    distancia: f32,
    lux: vec3<f32>,
};

// `amostrar_luz`.
fn amostrar_luz(k: u32, p: vec3<f32>, u1: f32) -> AmostraDeLuz {
    var r: AmostraDeLuz;
    r.ok = false;
    r.l = vec3<f32>(0.0);
    r.distancia = 0.0;
    r.lux = vec3<f32>(0.0);
    let t0 = luz_t(k, 0u);
    let t1 = luz_t(k, 1u);
    let t2 = luz_t(k, 2u);
    let t3 = luz_t(k, 3u);
    let pos = t0.xyz;
    let cor = t1.xyz;
    let tipo = i32(t0.w + 0.5);
    if (tipo == 2) {
        let comp = t2.w;
        let u = t3.xyz;
        let e = t2.xyz;
        let w = pos - p;
        let s_perto = clamp(-dot(w, u), 0.0, comp);
        let d_perto = max(comprimento(w + u * s_perto), B_MINIMO_FITA);
        let janela = janela_de_alcance(d_perto, t1.w + 0.5 * comp);
        if (janela <= 0.0) {
            return r;
        }
        let ponto = pos + u * (u1 * comp);
        let delta = ponto - p;
        let dist = comprimento(delta);
        if (dist < 1e-3) {
            return r;
        }
        let l_dir = delta * (1.0 / dist);
        let cos_e = dot(e, -l_dir);
        if (cos_e <= 0.0) {
            return r;
        }
        let rr = max(dist, B_MINIMO_FITA);
        let kk = cos_e * comp * 1000.0 * janela / (rr * rr);
        r.ok = true;
        r.l = l_dir;
        r.distancia = dist;
        r.lux = cor * kk;
        return r;
    }
    let para_luz = pos - p;
    let dist = comprimento(para_luz);
    if (dist < 1e-3) {
        return r;
    }
    let d = max(dist, DISTANCIA_MINIMA_DA_LUZ_MM);
    let l_dir = para_luz * (1.0 / dist);
    var cone = 1.0;
    if (tipo == 1) {
        let c = dot(-l_dir, t2.xyz);
        if (c <= t2.w) {
            return r;
        }
        cone = rampa_do_cone(c, t2.w, t3.x);
    }
    let kk = cone * janela_de_alcance(d, t1.w) / (d * d * 1e-6);
    if (kk > 0.0) {
        r.ok = true;
        r.l = l_dir;
        r.distancia = dist;
        r.lux = cor * kk;
    }
    return r;
}

// ---- BRDF (caminho.rs) ----

struct Sup {
    p: vec3<f32>,
    // A normal de sombreamento (com o relevo, no G-buffer) e a **geométrica** (a do triângulo, virada
    // para o lado de quem olha): só a geométrica dá o lado e o viés da origem dos raios (B3b, M6).
    n: vec3<f32>,
    ng: vec3<f32>,
    base: vec3<f32>,
    rugosidade: f32,
    metalico: f32,
    emissao: vec3<f32>,
};

struct Lobos {
    alfa: f32,
    f0: vec3<f32>,
    difusa: vec3<f32>,
    n_v: f32,
};

fn so_difuso() -> bool {
    return (P.cfg.z & 1u) != 0u;
}

fn lobos_de(s: Sup, wo: vec3<f32>) -> Lobos {
    let rug = clamp(s.rugosidade, RUGOSIDADE_MINIMA, 1.0);
    let metalico = clamp(s.metalico, 0.0, 1.0);
    var lb: Lobos;
    lb.alfa = rug * rug;
    lb.f0 = vec3<f32>(0.04) + (s.base - vec3<f32>(0.04)) * metalico;
    lb.n_v = max(dot(s.n, wo), 1e-4);
    lb.difusa = s.base * (1.0 - metalico);
    if (!so_difuso()) {
        // Conservação de energia (B3b, `Lobos` da CPU): o difuso leva `1 - F(n·v)`.
        lb.difusa = lb.difusa * (vec3<f32>(1.0) - schlick(lb.f0, lb.n_v));
    }
    return lb;
}

fn v_smith(n_v: f32, n_l: f32, alfa: f32) -> f32 {
    let a2 = alfa * alfa;
    let gv = n_l * sqrt(n_v * n_v * (1.0 - a2) + a2);
    let gl = n_v * sqrt(n_l * n_l * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

fn schlick(f0: vec3<f32>, v_h: f32) -> vec3<f32> {
    let f = pow(1.0 - v_h, 5.0);
    return f0 + (vec3<f32>(1.0) - f0) * f;
}

fn brdf(l: vec3<f32>, wo: vec3<f32>, n: vec3<f32>, lb: Lobos) -> vec3<f32> {
    let n_l = dot(n, l);
    let difusa = lb.difusa * FRAC_1_PI;
    if (so_difuso() || n_l <= 0.0) {
        return difusa;
    }
    let h = normalizar(l + wo);
    let n_h = clamp(dot(n, h), 0.0, 1.0);
    let v_h = clamp(dot(wo, h), 0.0, 1.0);
    let k = d_ggx(n_h, lb.alfa) * v_smith(lb.n_v, n_l, lb.alfa);
    return difusa + schlick(lb.f0, v_h) * k;
}

// A superfície atingida por `a`, vista por quem vem na direção `d` (`ContextoDoCaminho::superficie`).
fn superficie_de(a: Acerto, d: vec3<f32>) -> Sup {
    let tri = tri_em(a.triangulo);
    var n = normalizar(cross(tri.e1, tri.e2));
    if (dot(n, d) > 0.0) {
        n = -n;
    }
    var s: Sup;
    s.p = tri.v0 + tri.e1 * a.u + tri.e2 * a.v;
    s.n = n;
    s.ng = n;
    let m = materiais[tri.aparencia];
    if (tri.aparencia == 0u) {
        let c = vec3<f32>(
            f32(tri.cor & 255u),
            f32((tri.cor >> 8u) & 255u),
            f32((tri.cor >> 16u) & 255u),
        ) / 255.0;
        let baixo = c / 12.92;
        let alto = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
        s.base = select(alto, baixo, c <= vec3<f32>(0.04045));
    } else {
        s.base = m.base;
    }
    s.rugosidade = m.rugosidade;
    s.metalico = m.metalico;
    s.emissao = m.emissao;
    return s;
}

struct Direcao {
    ok: bool,
    wi: vec3<f32>,
    w: vec3<f32>,
};

// `sortear_direcao`: a mistura difuso + GGX.
fn sortear_direcao(s: Sup, lb: Lobos, wo: vec3<f32>, pixel: u32, amostra: u32, j: u32) -> Direcao {
    var r: Direcao;
    r.ok = false;
    r.wi = vec3<f32>(0.0);
    r.w = vec3<f32>(0.0);
    var peso_do_especular = 0.0;
    if (!so_difuso()) {
        peso_do_especular = luminancia(schlick(lb.f0, lb.n_v));
    }
    let peso_do_difuso = luminancia(lb.difusa);
    var ps = 0.0;
    if (peso_do_especular <= 0.0) {
        ps = 0.0;
    } else if (peso_do_difuso <= 1e-6) {
        ps = 1.0;
    } else {
        ps = clamp(peso_do_especular / (peso_do_especular + peso_do_difuso), 0.05, 0.95);
    }
    if (ps == 0.0 && peso_do_difuso <= 1e-6) {
        return r;
    }
    let u1 = aleatorio(pixel, amostra, j, DIM_DIRECAO_U);
    let u2 = aleatorio(pixel, amostra, j, DIM_DIRECAO_V);
    var wi: vec3<f32>;
    if (aleatorio(pixel, amostra, j, DIM_LOBO) < ps) {
        let h = meio_vetor_ggx(s.n, lb.alfa, u1, u2);
        let v_h = dot(wo, h);
        if (v_h <= 0.0) {
            return r;
        }
        wi = -wo + h * (2.0 * v_h);
    } else {
        wi = do_espaco_tangente(cosseno_no_hemisferio(u1, u2), s.n);
    }
    let n_l = dot(s.n, wi);
    if (n_l <= 1e-6) {
        return r;
    }
    let h = normalizar(wi + wo);
    let pdf_especular = densidade_da_ggx(clamp(dot(s.n, h), 0.0, 1.0), max(dot(wo, h), 1e-6), lb.alfa);
    let pdf = ps * pdf_especular + (1.0 - ps) * densidade_do_cosseno(n_l);
    if (pdf <= 1e-12) {
        return r;
    }
    let f = brdf(wi, wo, s.n, lb);
    let w = f * (n_l / pdf);
    if (!finito3(w)) {
        return r;
    }
    r.ok = true;
    r.wi = wi;
    r.w = w;
    return r;
}

// O raio de sombra de um ponto de luz: o que ele vale se não houver oclusão (`contribuicao`) e por
// onde lançá-lo.
struct Sombra {
    ok: bool,
    l: vec3<f32>,
    t_max: f32,
    contribuicao: vec3<f32>,
};

// As luzes escolhidas, uma por candidato (`SEM_ACERTO` se nenhuma tem peso), o peso de cada uma e a
// soma dos pesos.
struct Escolha {
    indices: array<u32, 4>,
    pesos: array<f32, 4>,
    soma: f32,
};

// A escolha por reservatório de `luz_artificial` (uma passada, um `peso_da_luz` por luz; B3), para
// `candidatos` candidatos (B3b). A luz `k` com peso `pk > 0` toma o lugar da escolhida do candidato
// `c` quando `u · (soma até k) < pk`, isto é, com probabilidade `pk / soma até k`: a chance final de
// cada luz é `peso / soma` (a CPU, `caminho::escolher_luzes_do_ponto`, faz o mesmo, com o mesmo `u`,
// a dimensão `dim_da_escolha(c, k)`). À parte de `luz_artificial` para os testes compararem a
// escolha (um inteiro) com a da CPU, com as mesmas dimensões do sorteio.
//
// Os quatro candidatos vão escritos um a um, com índice fixo, e não num laço `for c < candidatos`:
// no Windows (DX12), o FXC recusa gravar em `e.indices` e `e.pesos` com índice variável dentro do
// laço das luzes (X3511, "unable to unroll loop") e o compute inteiro deixava de compilar. Com índice
// fixo o resultado é o mesmo (`candidatos` vale de 1 a `CANDIDATOS_DE_LUZ_MAXIMOS`).
fn escolher_a_luz(p: vec3<f32>, n: vec3<f32>, pixel: u32, amostra: u32, j: u32, candidatos: u32) -> Escolha {
    var e: Escolha;
    e.indices = array<u32, 4>(SEM_ACERTO, SEM_ACERTO, SEM_ACERTO, SEM_ACERTO);
    e.pesos = array<f32, 4>(0.0, 0.0, 0.0, 0.0);
    e.soma = 0.0;
    let n_luzes = P.dims.w;
    for (var k = 0u; k < n_luzes; k = k + 1u) {
        let pk = peso_da_luz(k, p, n);
        if (pk > 0.0) {
            e.soma = e.soma + pk;
            if (candidatos > 0u && aleatorio(pixel, amostra, j, dim_da_escolha(0u, k)) * e.soma < pk) {
                e.indices[0] = k;
                e.pesos[0] = pk;
            }
            if (candidatos > 1u && aleatorio(pixel, amostra, j, dim_da_escolha(1u, k)) * e.soma < pk) {
                e.indices[1] = k;
                e.pesos[1] = pk;
            }
            if (candidatos > 2u && aleatorio(pixel, amostra, j, dim_da_escolha(2u, k)) * e.soma < pk) {
                e.indices[2] = k;
                e.pesos[2] = pk;
            }
            if (candidatos > 3u && aleatorio(pixel, amostra, j, dim_da_escolha(3u, k)) * e.soma < pk) {
                e.indices[3] = k;
                e.pesos[3] = pk;
            }
        }
    }
    return e;
}

// O candidato `c` de `luz_artificial`, a luz `luz` de peso `peso` (soma `soma`), até antes do raio de
// sombra: sorteia o ponto nela e calcula a contribuição **sem** sombra (já dividida pela chance de a
// luz ter sido escolhida).
fn candidato_de_luz(
    s: Sup, wo: vec3<f32>, lb: Lobos, luz: u32, peso: f32, soma: f32,
    c: u32, pixel: u32, amostra: u32, j: u32,
) -> Sombra {
    var r: Sombra;
    r.ok = false;
    r.l = vec3<f32>(0.0);
    r.t_max = 0.0;
    r.contribuicao = vec3<f32>(0.0);
    let p_escolha = peso / soma;
    let am = amostrar_luz(luz, s.p, aleatorio(pixel, amostra, j, dim_do_ponto_da_luz(c)));
    if (!am.ok) {
        return r;
    }
    let n_l = dot(s.n, am.l);
    if (n_l <= 0.0) {
        return r;
    }
    let t_max = max(am.distancia * (1.0 - 1e-4) - P.desloc.w, 0.0);
    if (t_max <= 0.0) {
        return r;
    }
    r.ok = true;
    r.l = am.l;
    r.t_max = t_max;
    r.contribuicao = brdf(am.l, wo, s.n, lb) * am.lux * (n_l / p_escolha);
    return r;
}

struct Canais {
    indireta: vec3<f32>,
    ceu_visivel: vec3<f32>,
    invalida: bool,
    objeto_invalido: u32,
};

fn slot_do_objeto(obj: u32) -> u32 {
    let max_slots = arrayLength(&invalidas_por_objeto) / 3u;
    if (max_slots == 0u) {
        return 0u;
    }
    return select(0u, obj, obj < max_slots);
}

// `sanear`.
fn sanear(c: vec3<f32>, invalida: ptr<function, bool>) -> vec3<f32> {
    if (!finito3(c)) {
        *invalida = true;
        return vec3<f32>(0.0);
    }
    return max(c, vec3<f32>(0.0));
}

// O teto de brilho (`ContextoDoCaminho::limitar`): `P.limites.x` é a luminância máxima de uma
// contribuição do raio `k` quando `k >= P.limites.z` (f32::MAX = sem teto). Acima dele a cor é
// escalada, sem mudar de matiz. Quando corta contribuição acima de 10x o teto (ex.: > 1e9 para
// teto 1e8), registra brilho anômalo no objeto atingido.
fn limitar(c: vec3<f32>, k: u32, objeto: u32) -> vec3<f32> {
    let l = luminancia(c);
    if (l > P.limites.x && f32(k) >= P.limites.z) {
        if (!nao_finito(l) && P.limites.x < 1.0e30 && l > P.limites.x * 10.0) {
            let slot = slot_do_objeto(objeto);
            atomicAdd(&invalidas_por_objeto[slot * 3u + 1u], 1u);
        }
        return c * (P.limites.x / l);
    }
    return c;
}

// As etapas do caminho (ver `caminho`).
const E_ESCOLHER: u32 = 0u;
const E_ACHOU: u32 = 1u;
const E_SOL: u32 = 2u;
const E_SOL_VOLTOU: u32 = 3u;
const E_LUZ: u32 = 4u;
const E_LUZ_VOLTOU: u32 = 5u;
const E_FIM: u32 = 6u;
// B3b: o próximo candidato da luz artificial (ver `luz_artificial` da CPU).
const E_LUZ_CAND: u32 = 7u;

// `caminho` (sem a luz direta do ponto visível: a fase A a calcula). `vies0` é o viés do primeiro
// raio (o do ponto do G-buffer é maior).
//
// **Um único ponto de travessia** (B3). O caminho tem três tipos de raio: o do rebatimento (o mais
// perto), o de sombra do sol e o de sombra da luz artificial. Escritos em sequência, cada um tinha a
// sua cópia inlinada de `percorrer` (quatro, com a do raio da câmera). Aqui o laço é uma máquina de
// etapas: cada volta **prepara** um raio (`o`, `d`, `t_max`, `qualquer`), **lança** com uma única
// chamada de `percorrer` e **consome** o resultado, que decide a etapa seguinte:
//
//   E_ESCOLHER  sorteia a direção do rebatimento `k`, a roleta e lança o raio mais perto
//   E_ACHOU     voltou: céu (acaba) ou uma superfície nova, que vira a atual (`s`); prepara a luz
//   E_SOL       raio de sombra do sol (qualquer acerto); a contribuição fica em `pendente`
//   E_LUZ       sorteia os candidatos de luz artificial (B3b)
//   E_LUZ_CAND  raio de sombra do próximo candidato; sem mais candidatos, escolhe um visível
//   E_*_VOLTOU  sem acerto, a contribuição pendente entra na luz direta da superfície
//   E_FIM       soma `peso · (emissão + luz direta)` e passa ao rebatimento seguinte
//
// A conta de cada passo é a do código em sequência (mesmas operações, na mesma ordem), então o
// resultado é igual bit a bit ao da versão com as quatro cópias.
fn caminho(s0: Sup, wo0: vec3<f32>, pixel: u32, amostra: u32, vies0: f32, objeto_primario: u32) -> Canais {
    var indireta = vec3<f32>(0.0);
    var ultimo_objeto = objeto_primario;
    // "Tocada" (fusível, slot * 3 + 2): só no primeiro contato do caminho com um objeto. Assim o
    // caminho faz no máximo um `atomicAdd` desse contador, e não um a cada rebatimento.
    var tocou = false;
    var ficou_invalido = false;
    var obj_invalido = objeto_primario;
    if (objeto_primario > 0u) {
        let slot0 = slot_do_objeto(objeto_primario);
        atomicAdd(&invalidas_por_objeto[slot0 * 3u + 2u], 1u);
        tocou = true;
    }
    var ceu_visivel = vec3<f32>(0.0);
    var s = s0;
    var wo = wo0;
    var lb = lobos_de(s, wo);
    var peso = vec3<f32>(1.0);
    let rebatimentos = P.cfg.x;
    let roleta_a_partir_de = P.cfg.y;
    var k = 1u;
    var etapa = E_ESCOLHER;
    var o = vec3<f32>(0.0);
    var d = vec3<f32>(0.0);
    var t_max = 0.0;
    var qualquer = false;
    // A luz direta da superfície atual e a contribuição do raio de sombra em voo.
    var direta = vec3<f32>(0.0);
    var pendente = vec3<f32>(0.0);
    // O vidro (B3b): quantas vidraças o raio de rebatimento em voo já cruzou, e se o laço volta
    // direto ao ponto de travessia com o mesmo raio, recomeçado depois da vidraça.
    var cruzamentos = 0u;
    var retomar = false;
    // Os candidatos da luz artificial (B3b): a luz de cada um, a contribuição sem sombra, a
    // transmissão do raio de sombra, quantos são e qual é o próximo.
    var c_luz = array<u32, 4>(SEM_ACERTO, SEM_ACERTO, SEM_ACERTO, SEM_ACERTO);
    var c_val = array<vec3<f32>, 4>(vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
    var c_tr = array<vec3<f32>, 4>(vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
    var c_pesos = array<f32, 4>(0.0, 0.0, 0.0, 0.0);
    var c_soma = 0.0;
    var n_cand = 1u;
    var cand = 0u;
    loop {
        var lancar = false;
        if (retomar) {
            retomar = false;
            lancar = true;
        } else {
        if (etapa == E_FIM) {
            let c = peso * (s.emissao + direta);
            if (!ficou_invalido && (!finito3(c) || !finito3(peso) || !finito3(direta))) {
                ficou_invalido = true;
                obj_invalido = ultimo_objeto;
            }
            indireta = indireta + limitar(c, k, ultimo_objeto);
            if (!ficou_invalido && !finito3(indireta)) {
                ficou_invalido = true;
                obj_invalido = ultimo_objeto;
            }
            k = k + 1u;
            etapa = E_ESCOLHER;
        }
        if (etapa == E_ESCOLHER) {
            if (k > rebatimentos + 1u) {
                break;
            }
            let j = k - 1u;
            let dir = sortear_direcao(s, lb, wo, pixel, amostra, j);
            if (!dir.ok) {
                break;
            }
            peso = peso * dir.w;
            if (!ficou_invalido && !finito3(peso)) {
                ficou_invalido = true;
                obj_invalido = ultimo_objeto;
            }
            if (k >= roleta_a_partir_de) {
                let q = clamp(maximo3(peso), 0.0, 1.0);
                if (q <= 0.0 || aleatorio(pixel, amostra, j, DIM_ROLETA) >= q) {
                    break;
                }
                peso = peso * (1.0 / q);
                if (!ficou_invalido && !finito3(peso)) {
                    ficou_invalido = true;
                    obj_invalido = ultimo_objeto;
                }
            }
            let vies = select(P.desloc.w, vies0, j == 0u);
            o = s.p + s.ng * vies;
            d = dir.wi;
            t_max = LONGE;
            qualquer = false;
            lancar = true;
            cruzamentos = 0u;
            etapa = E_ACHOU;
        }
        if (etapa == E_SOL) {
            etapa = E_LUZ;
            if (P.sol_dir.w > 0.5) {
                let l = dentro_do_cone(
                    P.sol_dir.xyz,
                    P.sol_lux.w,
                    aleatorio(pixel, amostra, k, DIM_SOL_U),
                    aleatorio(pixel, amostra, k, DIM_SOL_V),
                );
                let n_l = dot(s.n, l);
                if (n_l > 0.0) {
                    pendente = brdf(l, wo, s.n, lb) * (P.sol_lux.xyz * n_l);
                    o = s.p + s.ng * P.desloc.w;
                    d = l;
                    t_max = LONGE;
                    qualquer = true;
                    lancar = true;
                    etapa = E_SOL_VOLTOU;
                }
            }
        }
        if (etapa == E_LUZ) {
            etapa = E_FIM;
            if (P.dims.w > 0u) {
                n_cand = clamp(u32(P.limites.w), 1u, CANDIDATOS_DE_LUZ_MAXIMOS);
                let e = escolher_a_luz(s.p, s.n, pixel, amostra, k, n_cand);
                if (n_cand == 1u) {
                    // Um candidato só (o padrão): o caminho curto, sem os vetores de candidatos (o
                    // fator `(Σ τ / M) / τ_y` vale 1): um raio de sombra, a transmissão dele
                    // multiplica a contribuição.
                    if (e.indices[0] != SEM_ACERTO) {
                        let sombra = candidato_de_luz(s, wo, lb, e.indices[0], e.pesos[0], e.soma, 0u, pixel, amostra, k);
                        if (sombra.ok) {
                            pendente = sombra.contribuicao;
                            o = s.p + s.ng * P.desloc.w;
                            d = sombra.l;
                            t_max = sombra.t_max;
                            qualquer = true;
                            lancar = true;
                            etapa = E_LUZ_VOLTOU;
                        }
                    }
                } else {
                    c_luz = e.indices;
                    c_pesos = e.pesos;
                    c_soma = e.soma;
                    for (var c = 0u; c < CANDIDATOS_DE_LUZ_MAXIMOS; c = c + 1u) {
                        c_val[c] = vec3<f32>(0.0);
                        c_tr[c] = vec3<f32>(0.0);
                    }
                    cand = 0u;
                    etapa = E_LUZ_CAND;
                }
            }
        }
        if (etapa == E_LUZ_CAND) {
            // O próximo candidato com raio de sombra a lançar (os sem luz, sem contribuição ou
            // repetidos de uma luz pontual não lançam nada).
            var lanca_candidato = false;
            loop {
                if (cand >= n_cand) {
                    break;
                }
                let luz = c_luz[cand];
                if (luz == SEM_ACERTO) {
                    cand = cand + 1u;
                    continue;
                }
                var repetido = false;
                if (i32(luz_t(luz, 0u).w + 0.5) != 2) {
                    for (var a = 0u; a < cand; a = a + 1u) {
                        if (!repetido && c_luz[a] == luz) {
                            c_val[cand] = c_val[a];
                            c_tr[cand] = c_tr[a];
                            repetido = true;
                        }
                    }
                }
                if (repetido) {
                    cand = cand + 1u;
                    continue;
                }
                let sombra = candidato_de_luz(s, wo, lb, luz, c_pesos[cand], c_soma, cand, pixel, amostra, k);
                if (!sombra.ok) {
                    cand = cand + 1u;
                    continue;
                }
                c_val[cand] = sombra.contribuicao;
                o = s.p + s.ng * P.desloc.w;
                d = sombra.l;
                t_max = sombra.t_max;
                qualquer = true;
                lancar = true;
                lanca_candidato = true;
                etapa = E_LUZ_VOLTOU;
                break;
            }
            if (!lanca_candidato) {
                // Sem mais raios: um dos visíveis, com probabilidade proporcional à luminância da
                // transmissão `τ`, e a contribuição dele vezes `(Σ τ / M) / τ_y` (ver `luz_artificial`).
                var soma_tau = 0.0;
                for (var c = 0u; c < n_cand; c = c + 1u) {
                    soma_tau = soma_tau + luminancia(c_tr[c]);
                }
                if (soma_tau > 0.0) {
                    let alvo = aleatorio(pixel, amostra, k, DIM_LUZ) * soma_tau;
                    var y = 0u;
                    var acumulado = 0.0;
                    var parou = false;
                    for (var c = 0u; c < n_cand; c = c + 1u) {
                        let tau = luminancia(c_tr[c]);
                        if (tau > 0.0 && !parou) {
                            y = c;
                            acumulado = acumulado + tau;
                            if (alvo < acumulado) {
                                parou = true;
                            }
                        }
                    }
                    let tau_y = luminancia(c_tr[y]);
                    direta = direta + c_val[y] * c_tr[y] * ((soma_tau / f32(n_cand)) / tau_y);
                }
                etapa = E_FIM;
            }
        }
        }
        if (!lancar) {
            continue;
        }
        // O único ponto de travessia do caminho (o vidro dos raios de sombra a cruza dentro dela).
        let a = percorrer(o, d, t_max, qualquer, true);
        let acertou = a.triangulo != SEM_ACERTO;
        if (etapa == E_ACHOU) {
            if (acertou) {
                // Vidraça: multiplica o peso pela transmissão e relança o mesmo raio dali
                // (`BvhPlana::atravessar`); acima do limite o raio é dado como absorvido.
                let tri_v = tri_em(a.triangulo);
                let obj_acerto = tri_v.objeto;
                ultimo_objeto = obj_acerto;
                if (obj_acerto > 0u && !tocou) {
                    tocou = true;
                    let slot_t = slot_do_objeto(obj_acerto);
                    atomicAdd(&invalidas_por_objeto[slot_t * 3u + 2u], 1u);
                }
                let m_v = materiais[tri_v.aparencia];
                if (m_v.vidro > 0.5) {
                    if (cruzamentos >= FACES_DE_VIDRO_MAXIMAS) {
                        break;
                    }
                    cruzamentos = cruzamentos + 1u;
                    peso = peso * transmissao_do_vidro(tri_v, m_v, d);
                    if (!ficou_invalido && !finito3(peso)) {
                        ficou_invalido = true;
                        obj_invalido = ultimo_objeto;
                    }
                    let avanco = a.t + P.desloc.w;
                    o = o + d * avanco;
                    t_max = t_max - avanco;
                    retomar = true;
                    continue;
                }
            }
            if (!acertou) {
                let c = peso * ceu_na_direcao(d);
                if (!ficou_invalido && !finito3(c)) {
                    ficou_invalido = true;
                    obj_invalido = ultimo_objeto;
                }
                if (k >= 2u) {
                    indireta = indireta + limitar(c, k, ultimo_objeto);
                } else {
                    ceu_visivel = ceu_visivel + c;
                }
                break;
            }
            if (k > rebatimentos) {
                break;
            }
            s = superficie_de(a, d);
            wo = -d;
            lb = lobos_de(s, wo);
            direta = vec3<f32>(0.0);
            etapa = E_SOL;
        } else if (etapa == E_SOL_VOLTOU) {
            if (!acertou) {
                direta = direta + pendente * a.trans;
            }
            etapa = E_LUZ;
        } else {
            if (n_cand == 1u) {
                // Um candidato só: a contribuição pendente vezes a transmissão que sobrou.
                if (!acertou) {
                    direta = direta + pendente * a.trans;
                }
                etapa = E_FIM;
            } else {
                // O raio de sombra do candidato voltou: a transmissão que sobrou (0 se algo opaco).
                if (!acertou) {
                    c_tr[cand] = a.trans;
                }
                cand = cand + 1u;
                etapa = E_LUZ_CAND;
            }
        }
    }
    var invalida = false;
    var r: Canais;
    r.indireta = sanear(indireta, &invalida);
    r.ceu_visivel = sanear(ceu_visivel, &invalida);
    r.invalida = invalida;
    r.objeto_invalido = select(ultimo_objeto, obj_invalido, ficou_invalido);
    return r;
}

fn gravar(pixel: u32, c: Canais, divisor: vec3<f32>) {
    let i = pixel * 6u;
    let ind = c.indireta / divisor;
    let ceu = c.ceu_visivel / divisor;
    acc[i] = acc[i] + ind.x;
    acc[i + 1u] = acc[i + 1u] + ind.y;
    acc[i + 2u] = acc[i + 2u] + ind.z;
    acc[i + 3u] = acc[i + 3u] + ceu.x;
    acc[i + 4u] = acc[i + 4u] + ceu.y;
    acc[i + 5u] = acc[i + 5u] + ceu.z;
    if (c.invalida) {
        let slot = slot_do_objeto(c.objeto_invalido);
        atomicAdd(&invalidas_por_objeto[slot * 3u], 1u);
    }
}

// As entradas da passada de 1 amostra por pixel (ou de uma **faixa** de linhas dela: as linhas de
// `P.faixa.x` a `P.faixa.y`; `gid.y` conta a partir da primeira). Duas entradas, uma por modo de ponto
// primário, para que a da vista não carregue o código do outro:
//   `caminho_gbuffer`  o ponto vem do G-buffer da fase A (a vista);
//   `caminho_camera`   o raio da câmera na BVH, como a CPU (testes e bancada).

// Modo (a): o raio da câmera na BVH, como a CPU (`ContextoDoCaminho::amostra`).
@compute @workgroup_size(LADO_X, LADO_Y, 1)
fn caminho_camera(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_index) indice: u32,
) {
    coluna = indice;
    let largura = P.dims.x;
    let altura = P.dims.y;
    let y = gid.y + P.faixa.x;
    if (gid.x >= largura || y >= P.faixa.y) {
        return;
    }
    let pixel = y * largura + gid.x;
    let amostra = P.dims.z;
    let jx = aleatorio(pixel, amostra, 0u, DIM_PIXEL_X);
    let jy = aleatorio(pixel, amostra, 0u, DIM_PIXEL_Y);
    let ndc_x = 2.0 * (f32(gid.x) + jx) / f32(largura) - 1.0;
    let ndc_y = 1.0 - 2.0 * (f32(y) + jy) / f32(altura);
    let perto4 = P.inv_vp * vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    let longe4 = P.inv_vp * vec4<f32>(ndc_x, ndc_y, 1.0, 1.0);
    let perto = perto4.xyz / perto4.w;
    let longe = longe4.xyz / longe4.w;
    let d = normalizar(longe - perto);
    if (!finito3(d)) {
        return;
    }
    // O raio primário atravessa o vidro sem multiplicar (`BvhPlana::atravessar` com `multiplicar`
    // falso): a fase A o redesenha por cima.
    var o_primario = perto;
    var a = percorrer(o_primario, d, LONGE, false, false);
    for (var i = 0u; i < FACES_DE_VIDRO_MAXIMAS; i = i + 1u) {
        if (a.triangulo == SEM_ACERTO || materiais[tri_em(a.triangulo).aparencia].vidro < 0.5) {
            break;
        }
        o_primario = o_primario + d * (a.t + P.desloc.w);
        a = percorrer(o_primario, d, LONGE, false, false);
    }
    if (a.triangulo == SEM_ACERTO || materiais[tri_em(a.triangulo).aparencia].vidro > 0.5) {
        return;
    }
    let s = superficie_de(a, d);
    let obj_primario = tri_em(a.triangulo).objeto;
    gravar(pixel, caminho(s, -d, pixel, amostra, P.desloc.w, obj_primario), vec3<f32>(1.0));
}

// A normal unitária de um octaedro `e` em `[-1, 1]²` (a `codifica_octaedro` do `fs_gbuffer`).
fn decodifica_octaedro(e: vec2<f32>) -> vec3<f32> {
    var v = vec3<f32>(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    if (v.z < 0.0) {
        let sx = select(-1.0, 1.0, v.x >= 0.0);
        let sy = select(-1.0, 1.0, v.y >= 0.0);
        v = vec3<f32>((1.0 - abs(v.y)) * sx, (1.0 - abs(v.x)) * sy, v.z);
    }
    return normalizar(v);
}

fn dims_cheias() -> vec2<i32> {
    return vec2<i32>(i32(P.meia.x), i32(P.meia.y));
}

fn profundidade_em(q: vec2<i32>) -> f32 {
    return textureLoad(gb_prof, q, 0).x;
}

// ESTA FUNÇÃO É IGUAL, LETRA A LETRA, À DE `compor.wgsl` (um teste confere): o ponto do bloco 2 x 2
// `b` que o compute traça é o mais próximo da câmera (o primeiro, na ordem de leitura, em caso de
// empate). A composição acha o mesmo ponto para reconstruir a luz de cada pixel cheio.
fn representante(b: vec2<i32>) -> vec2<i32> {
    let d = dims_cheias();
    var melhor = vec2<i32>(2 * b.x, 2 * b.y);
    var z = 2.0;
    for (var k = 0; k < 4; k = k + 1) {
        let q = vec2<i32>(2 * b.x + (k & 1), 2 * b.y + (k >> 1));
        if (q.x < d.x && q.y < d.y) {
            let zq = profundidade_em(q);
            if (zq < z) {
                z = zq;
                melhor = q;
            }
        }
    }
    return melhor;
}

// Modo (b): o ponto primário vem do G-buffer da fase A (profundidade, normal, albedo). Com a meia
// resolução (`meia.z = 2`) cada invocação traça o ponto mais próximo do bloco 2 x 2 do G-buffer
// cheio, e o hash é o do pixel do acumulador (`pixel`, o da meia).
@compute @workgroup_size(LADO_X, LADO_Y, 1)
fn caminho_gbuffer(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_index) indice: u32,
) {
    coluna = indice;
    let largura = P.dims.x;
    let y = gid.y + P.faixa.x;
    if (gid.x >= largura || y >= P.faixa.y) {
        return;
    }
    let pixel = y * largura + gid.x;
    let amostra = P.dims.z;
    var px = vec2<i32>(i32(gid.x), i32(y));
    if (P.meia.z > 1u) {
        px = representante(px);
    }
    let prof = textureLoad(gb_prof, px, 0).x;
    if (prof >= 1.0) {
        return;
    }
    let ga = textureLoad(gb_a, px, 0);
    let gb = textureLoad(gb_b, px, 0);
    if (gb.w < -0.5) {
        // Espelho planar: o reflexo planar da fase A fica (nem `ceu_visivel` nem indireta).
        return;
    }
    let ndc = vec2<f32>(
        (f32(px.x) + 0.5) / f32(P.meia.x) * 2.0 - 1.0,
        1.0 - (f32(px.y) + 0.5) / f32(P.meia.y) * 2.0,
    );
    let h = P.inv_vp_vista * vec4<f32>(ndc, prof, 1.0);
    let p = h.xyz / h.w + P.desloc.xyz;
    var n = normalizar(ga.xyz);
    var wo = P.para_olho.xyz;
    if (P.olho.w > 0.5) {
        wo = normalizar(P.olho.xyz - p);
    }
    // O lado e o viés vêm da normal geométrica (M6: com a perturbada, um relevo em ângulo rasante
    // põe a origem do raio dentro da superfície ou do lado errado dela); sem ela (G-buffer sem a
    // textura), a de sombreamento faz as duas coisas, como antes. A de sombreamento fica do mesmo
    // lado da geométrica (N4: a que a fase A grava pode estar de costas para o olho).
    var ng = n;
    if ((P.cfg.z & 8u) != 0u) {
        ng = decodifica_octaedro(textureLoad(gb_g, px, 0).xy);
        if (dot(ng, wo) < 0.0) {
            ng = -ng;
        }
        if (dot(n, ng) < 0.0) {
            n = -n;
        }
    } else if (dot(n, wo) < 0.0) {
        n = -n;
        ng = n;
    }
    var s: Sup;
    s.p = p;
    s.n = n;
    s.ng = ng;
    s.base = gb.xyz;
    s.rugosidade = ga.w;
    s.metalico = gb.w;
    s.emissao = vec3<f32>(0.0);
    // A posição vem da profundidade (32 bits, mas perspectiva): o viés cresce com a distância.
    let vies0 = max(P.desloc.w, P.limites.y * comprimento(p - P.olho.xyz));
    var divisor = vec3<f32>(1.0);
    if ((P.cfg.z & 4u) != 0u) {
        divisor = max(s.base, vec3<f32>(1e-3));
    }
    gravar(pixel, caminho(s, wo, pixel, amostra, vies0, 0u), divisor);
}

// A fusão de uma amostra feita em faixas: soma a amostra em curso (`parcial`, binding 14) ao
// acumulador (binding 6) e a zera para a amostra seguinte. A passada em faixas escreve em `parcial`
// (o mesmo código, outro buffer no binding 6), e só a fusão mexe no acumulador: a imagem composta
// mostra **só amostras completas**, nunca metade das linhas com uma amostra a mais.
@compute @workgroup_size(8, 8, 1)
fn fundir(
    @builtin(workgroup_id) grupo: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
) {
    // O despacho é 2D (o limite é de 65535 grupos por dimensão): `faixa.z` é quantos grupos cabem
    // numa linha do despacho. O índice é linear, `grupo linear * 64 + invocação local`: as 64
    // leituras de um grupo ficam contíguas na memória (M6 do PR 51), em vez de 8 retalhos de 32 B.
    let i = (grupo.x + grupo.y * P.faixa.z) * 64u + local;
    if (i >= P.dims.x * P.dims.y * 6u) {
        return;
    }
    acc[i] = acc[i] + parcial[i];
    parcial[i] = 0.0;
}

// ---- Pontos de entrada de teste ----

// Os hashes e o número em [0, 1) de cada quádrupla de entrada.
@compute @workgroup_size(8, 1, 1)
fn hash_teste(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= arrayLength(&t_in_u)) {
        return;
    }
    let v = t_in_u[i];
    t_saida[2u * i] = pcg4d(v);
    t_saida[2u * i + 1u] = vec4<u32>(bitcast<u32>(aleatorio(v.x, v.y, v.z, v.w)), 0u, 0u, 0u);
}

// A escolha de luz por reservatório: (pixel, amostra, rebatimento, 0) e (p, 0) -> (índice ou
// 0xffffffff, peso, soma dos pesos) em bits.
@compute @workgroup_size(8, 1, 1)
fn escolha_de_luz_teste(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= arrayLength(&t_in_u)) {
        return;
    }
    let q = t_in_u[i];
    // `q.w` é o candidato consultado (a escolha é feita para os 4).
    let e = escolher_a_luz(t_in_f[2u * i].xyz, t_in_f[2u * i + 1u].xyz, q.x, q.y, q.z, CANDIDATOS_DE_LUZ_MAXIMOS);
    let c = min(q.w, CANDIDATOS_DE_LUZ_MAXIMOS - 1u);
    t_saida[i] = vec4<u32>(e.indices[c], bitcast<u32>(e.pesos[c]), bitcast<u32>(e.soma), 0u);
}

// A travessia de cada raio de entrada: (o, t_max), (d, qualquer) -> (t, triângulo, u, v) em bits.
@compute @workgroup_size(8, 1, 1)
fn raios_teste(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_index) indice: u32,
) {
    coluna = indice;
    let i = gid.x;
    if (2u * i + 1u >= arrayLength(&t_in_f)) {
        return;
    }
    let a = t_in_f[2u * i];
    let b = t_in_f[2u * i + 1u];
    // `b.w`: 0 = o mais perto, 1 = qualquer (geometria pura, o vidro é parede), 2 = a sombra do
    // caminho (o vidro multiplica `trans`, devolvido no lugar de `t`, `u` e `v`).
    let r = percorrer(a.xyz, b.xyz, a.w, b.w > 0.5, b.w > 1.5);
    if (b.w > 1.5) {
        t_saida[i] = vec4<u32>(bitcast<u32>(r.trans.x), r.triangulo, bitcast<u32>(r.trans.y), bitcast<u32>(r.trans.z));
        return;
    }
    t_saida[i] = vec4<u32>(bitcast<u32>(r.t), r.triangulo, bitcast<u32>(r.u), bitcast<u32>(r.v));
}

// A base ortonormal e as direções sorteadas: (n, 0), (u1, u2, alfa, 0) -> t, b, cosseno, GGX.
@compute @workgroup_size(8, 1, 1)
fn amostragem_teste(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (2u * i + 1u >= arrayLength(&t_in_f)) {
        return;
    }
    let n = t_in_f[2u * i].xyz;
    let q = t_in_f[2u * i + 1u];
    let t = do_espaco_tangente(vec3<f32>(1.0, 0.0, 0.0), n);
    let b = do_espaco_tangente(vec3<f32>(0.0, 1.0, 0.0), n);
    let c = do_espaco_tangente(cosseno_no_hemisferio(q.x, q.y), n);
    let h = meio_vetor_ggx(n, q.z, q.x, q.y);
    t_saida[4u * i] = bitcast<vec4<u32>>(vec4<f32>(t, 0.0));
    t_saida[4u * i + 1u] = bitcast<vec4<u32>>(vec4<f32>(b, 0.0));
    t_saida[4u * i + 2u] = bitcast<vec4<u32>>(vec4<f32>(c, 0.0));
    t_saida[4u * i + 3u] = bitcast<vec4<u32>>(vec4<f32>(h, 0.0));
}

// O céu em direções dadas (a tabela bilinear).
@compute @workgroup_size(8, 1, 1)
fn ceu_teste(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= arrayLength(&t_in_f)) {
        return;
    }
    let c = ceu_na_direcao(normalizar(t_in_f[i].xyz));
    t_saida[i] = bitcast<vec4<u32>>(vec4<f32>(c, 0.0));
}

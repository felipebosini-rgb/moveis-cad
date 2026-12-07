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
//
// MEIA RESOLUÇÃO (B3 desempenho 2, P1): com `p.c.x = 1` o acumulador tem um pixel por bloco 2 x 2 (o
// ponto representativo do bloco é o **mais próximo da câmera**, `representante`, o mesmo do compute)
// e a indireta de cada pixel cheio sai de uma **reconstrução guiada**: um filtro bilateral conjunto
// sobre os 4 blocos mais próximos, com o peso bilinear vezes
//   - a distância do ponto representativo ao PLANO do pixel (profundidade, em pixels do alvo), e
//   - o cosseno entre as normais (elevado à 16: uma quina de 90° não deixa passar nada e uma de 45° pesa
//     0,4 %), e
//   - a semelhança de albedo (peso cheio até a razão de luminância 2, zero a partir de 4): o compute
//     divide pelo albedo do representante, e a divisão só cancela com a multiplicação aqui no termo
//     difuso; o especular do 1º vértice (F0 de 0,04 num dielétrico) não é proporcional ao albedo e,
//     sem este peso, uma borda de cor no mesmo plano ganharia halos de 2 a 4 vezes,
// todos lidos do G-buffer CHEIO. Luz de um objeto não passa para outro nem pela silhueta; o albedo
// (alta frequência) também vem do G-buffer cheio. Um pixel sem nenhum bloco parecido (fresta de 1 a
// 2 pixels desalinhada com a grade: nenhum bloco a traçou) fica com a fase A. Com `p.c.x = 0` o
// caminho é o de sempre (o texto do ramo cheio não mudou).

struct Params {
    // x: largura; y: altura; z: fator de exposição; w: peso da mistura (0 = só a fase A).
    a: vec4<f32>,
    // x: 1 / amostras; y: 1 = multiplica pelo albedo (acúmulo demodulado).
    b: vec4<f32>,
    // x: 1 = o acumulador é de meia resolução; y: largura e z: altura do acumulador (blocos);
    // w: tolerância do plano, em pixels do alvo.
    c: vec4<f32>,
    // Recorte -> mundo relativo à origem da vista (a inversa da `vp` da fase A).
    inv_vp: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var cache_a: texture_2d<f32>;
@group(0) @binding(2) var cache_b: texture_2d<f32>;
@group(0) @binding(3) var profundidade: texture_2d<f32>;
@group(0) @binding(4) var base_metalico: texture_2d<f32>;
@group(0) @binding(5) var<storage, read> acc: array<f32>;
@group(0) @binding(6) var normal_rugosidade: texture_2d<f32>;

@vertex
fn vs_tela(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}


// ---- Meia resolução ----

fn dims_cheias() -> vec2<i32> {
    return vec2<i32>(i32(p.a.x), i32(p.a.y));
}

fn profundidade_em(q: vec2<i32>) -> f32 {
    return textureLoad(profundidade, q, 0).x;
}

// ESTA FUNÇÃO É IGUAL, LETRA A LETRA, À DE `indireta/caminho.wgsl` (um teste confere): o ponto do
// bloco 2 x 2 `b` que o compute traçou é o mais próximo da câmera (o primeiro, na ordem de leitura,
// em caso de empate).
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

fn posicao(px: vec2<i32>, z: f32) -> vec3<f32> {
    let d = dims_cheias();
    let ndc = vec2<f32>(
        (f32(px.x) + 0.5) / f32(d.x) * 2.0 - 1.0,
        1.0 - (f32(px.y) + 0.5) / f32(d.y) * 2.0,
    );
    let h = p.inv_vp * vec4<f32>(ndc, z, 1.0);
    return h.xyz / h.w;
}

// O tamanho de um pixel do alvo, no mundo, à profundidade `z` (perspectiva ou paralela).
fn pegada(px: vec2<i32>, z: f32) -> f32 {
    let d = dims_cheias();
    let ndc = vec2<f32>(
        (f32(px.x) + 0.5) / f32(d.x) * 2.0 - 1.0,
        1.0 - (f32(px.y) + 0.5) / f32(d.y) * 2.0,
    );
    let h0 = p.inv_vp * vec4<f32>(ndc, z, 1.0);
    let h1 = p.inv_vp * vec4<f32>(ndc.x + 2.0 / f32(d.x), ndc.y, z, 1.0);
    return length(h1.xyz / h1.w - h0.xyz / h0.w);
}

struct Reconstruido {
    ind: vec3<f32>,
    ceu: vec3<f32>,
    // false: nenhum dos 4 blocos vizinhos se parece com o pixel (uma fresta de 1 a 2 pixels que não
    // é o ponto mais próximo de nenhum bloco, ou uma borda de cor sem vizinho parecido); a
    // composição deixa o pixel à fase A, em vez de herdar a luz de outro objeto.
    ok: bool,
}

// Os seis canais (indireta e céu visível, somados) reconstruídos no pixel `px`, cuja profundidade é
// `z`, cuja normal é `n` e cujo albedo é `alb`. `ok = false` se nenhum bloco vizinho se parece.
fn reconstruir(px: vec2<i32>, z: f32, n: vec3<f32>, k: f32, alb: vec3<f32>) -> Reconstruido {
    let la = dot(max(alb, vec3<f32>(1e-3)), vec3<f32>(0.2126, 0.7152, 0.0722));
    let largura = i32(p.c.y);
    let altura = i32(p.c.z);
    // O centro do bloco `b` está em `2 b + 1` (em coordenadas de canto) e o do pixel em `X + 0,5`.
    let fx = (f32(px.x) - 0.5) * 0.5;
    let fy = (f32(px.y) - 0.5) * 0.5;
    let ix = floor(fx);
    let iy = floor(fy);
    let tx = fx - ix;
    let ty = fy - iy;
    let p0 = posicao(px, z);
    let tolerancia = max(p.c.w * pegada(px, z), 1e-6);
    var soma = 0.0;
    var ind = vec3<f32>(0.0);
    var ceu = vec3<f32>(0.0);
    // Se a soma dos pesos some (a posição bilinear cai num bloco só e ele é só parecido), o bloco que
    // mais se parece com o pixel, desde que se pareça de fato.
    var melhor = -1.0;
    var melhor_semelhanca = 0.0;
    var ind_m = vec3<f32>(0.0);
    var ceu_m = vec3<f32>(0.0);
    for (var c = 0; c < 4; c = c + 1) {
        let dx = c & 1;
        let dy = c >> 1;
        let bx = clamp(i32(ix) + dx, 0, largura - 1);
        let by = clamp(i32(iy) + dy, 0, altura - 1);
        let rep = representante(vec2<i32>(bx, by));
        let zr = profundidade_em(rep);
        let gb = textureLoad(base_metalico, rep, 0);
        if (zr >= 1.0 || gb.w < -0.5) {
            continue;
        }
        var w_esp = 1.0 - tx;
        if (dx == 1) {
            w_esp = tx;
        }
        if (dy == 1) {
            w_esp = w_esp * ty;
        } else {
            w_esp = w_esp * (1.0 - ty);
        }
        let nr = normalize(textureLoad(normal_rugosidade, rep, 0).xyz);
        let plano = abs(dot(n, posicao(rep, zr) - p0));
        let w_d = clamp(2.0 - 2.0 * plano / tolerancia, 0.0, 1.0);
        let cos_n = max(dot(n, nr), 0.0);
        let c2 = cos_n * cos_n;
        let c4 = c2 * c2;
        let c8 = c4 * c4;
        let lr = dot(max(gb.xyz, vec3<f32>(1e-3)), vec3<f32>(0.2126, 0.7152, 0.0722));
        let w_alb = clamp(2.0 - abs(log2(la / lr)), 0.0, 1.0);
        let semelhanca = w_d * c8 * c8 * w_alb;
        let i = (u32(by * largura + bx)) * 6u;
        let v_ind = vec3<f32>(acc[i], acc[i + 1u], acc[i + 2u]);
        let v_ceu = vec3<f32>(acc[i + 3u], acc[i + 4u], acc[i + 5u]);
        let w = w_esp * semelhanca;
        soma = soma + w;
        ind = ind + v_ind * w;
        ceu = ceu + v_ceu * w;
        melhor_semelhanca = max(melhor_semelhanca, semelhanca);
        let chave = semelhanca + 1e-6 * w_esp;
        if (chave > melhor) {
            melhor = chave;
            ind_m = v_ind;
            ceu_m = v_ceu;
        }
    }
    // Nenhum candidato parecido (semelhança < 1e-3): a fase A.
    if (melhor_semelhanca < 1e-3) {
        return Reconstruido(vec3<f32>(0.0), vec3<f32>(0.0), false);
    }
    if (soma > 1e-4) {
        let inv = k / soma;
        return Reconstruido(ind * inv, ceu * inv, true);
    }
    return Reconstruido(ind_m * k, ceu_m * k, true);
}

@fragment
fn fs_compor(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(pos.xy);
    let a = textureLoad(cache_a, px, 0);
    let gb = textureLoad(base_metalico, px, 0);
    if (textureLoad(profundidade, px, 0).x >= 1.0 || gb.w < -0.5 || p.a.w <= 0.0) {
        return a;
    }
    let k = p.b.x;
    var ind: vec3<f32>;
    var ceu: vec3<f32>;
    if (p.c.x > 0.5) {
        let z = textureLoad(profundidade, px, 0).x;
        let rec = reconstruir(px, z, normalize(textureLoad(normal_rugosidade, px, 0).xyz), k, gb.xyz);
        if (!rec.ok) {
            return a;
        }
        ind = rec.ind;
        ceu = rec.ceu;
    } else {
        let largura = u32(p.a.x);
        let i = (u32(px.y) * largura + u32(px.x)) * 6u;
        ind = vec3<f32>(acc[i], acc[i + 1u], acc[i + 2u]) * k;
        ceu = vec3<f32>(acc[i + 3u], acc[i + 4u], acc[i + 5u]) * k;
    }
    var albedo = vec3<f32>(1.0);
    if (p.b.y > 0.5) {
        albedo = max(gb.xyz, vec3<f32>(1e-3));
    }
    let b = textureLoad(cache_b, px, 0);
    let c = b.rgb + min((ind + ceu) * albedo * p.a.z, vec3<f32>(1000.0));
    return vec4<f32>(mix(a.rgb, c, p.a.w), 1.0);
}

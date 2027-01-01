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
    // x: modo (0 sombreado, 1 sombreado com arestas, 2 raio X, 3 só arestas, 4 Maquete).
    modo: vec4<u32>,
    // Modo Maquete (ver `maquete.rs`).
    // x: raio da silhueta em pixels do lado do objeto; y: fator do traço (cor da face
    // escurecida); z: raio da silhueta do lado do fundo.
    maquete: vec4<f32>,
    // Limites dos degraus de tom, de `maquete.rs`: x mais iluminada (difusa >=), y contra a luz
    // (difusa <), z por baixo (n.z <).
    limites: vec4<f32>,
    // xyz: direção PARA a luz do Maquete (própria, diferente de `luz`).
    luz_maquete: vec4<f32>,
    // Fatores de tom: mais iluminada, meio, contra a luz, por baixo.
    tons: vec4<f32>,
    // rgb: cor única das faces; w = 1 liga (Branca, Esboço), 0 usa a cor do material.
    cor_face: vec4<f32>,
    // rgb: cor fixa do traço; w = 1 liga, 0 usa a cor da face escurecida.
    cor_traco: vec4<f32>,
    cor_silhueta: vec4<f32>,
    // Plano de corte (ver `corte.rs`): xyz normal do lado que fica; w distância à origem da
    // malha. Um ponto p fica se dot(xyz, p) >= w.
    corte: vec4<f32>,
    // rgb: cor sólida da tampa (sRGB); w = 1 liga o corte, 0 desliga.
    corte_tampa: vec4<f32>,
    // Ids (até 16) dos objetos esmaecidos que recuam; zero no resto. Só o desenho de id e de cor.
    recuados: array<vec4<u32>, 4>,
};

@group(0) @binding(0) var<uniform> g: Globais;

// Verdadeiro se o ponto (relativo à origem) está do lado retirado do plano de corte.
fn cortado(p: vec3<f32>) -> bool {
    // Uma folga de 1 µm (em mm) para que a face exatamente na cota fique inteira, sem pontilhar.
    return g.corte_tampa.w > 0.5 && dot(g.corte.xyz, p) < g.corte.w - 0.001;
}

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

struct EntradaInstancia {
    @location(6) modelo_0: vec4<f32>,
    @location(7) modelo_1: vec4<f32>,
    @location(8) modelo_2: vec4<f32>,
    @location(9) normal_0: vec3<f32>,
    @location(10) normal_1: vec3<f32>,
    @location(11) normal_2: vec3<f32>,
    @location(12) id: u32,
};

fn transformar_posicao_instancia(p: vec3<f32>, inst: EntradaInstancia) -> vec3<f32> {
    let h = vec4<f32>(p, 1.0);
    return vec3<f32>(dot(inst.modelo_0, h), dot(inst.modelo_1, h), dot(inst.modelo_2, h));
}

fn transformar_normal_instancia(n: vec3<f32>, inst: EntradaInstancia) -> vec3<f32> {
    return vec3<f32>(dot(inst.normal_0, n), dot(inst.normal_1, n), dot(inst.normal_2, n));
}

// Direção, em mm, do ponto para o olho (na projeção paralela, a direção do uniforme).
fn direcao_ao_olho(p: vec3<f32>) -> vec3<f32> {
    if (g.olho.w > 0.5) {
        return normalize(g.olho.xyz - p);
    }
    return g.para_olho.xyz;
}

// Fração do fundo na mistura do esmaecido (55 %). Constante de módulo, e não literal no ramo da Maquete.
const FUNDO_DO_ESMAECIDO: f32 = 0.55;

// Verdadeiro se o id é de um objeto esmaecido (até 16 ids no uniforme; o 0 é o fundo).
fn recuado(id: u32) -> bool {
    if (id == 0u || g.recuados[0].x == 0u) {
        return false;
    }
    for (var i = 0u; i < 4u; i = i + 1u) {
        let v = g.recuados[i];
        if (v.x == id || v.y == id || v.z == id || v.w == id) {
            return true;
        }
    }
    return false;
}

// Quanto a profundidade (na escala de `w`) muda ao afastar 2 mm do olho, entre 1e-6 e 8e-6 de `w`: é o
// recuo de um objeto esmaecido. Com o vértice atrás do olho (w <= 0), só a folga de 1e-6 (linear em `w`).
// Usa a profundidade antes do ajuste do corte, para a face e a aresta dela darem o mesmo passo.
// Na prática o recuo é de ~2 mm perto e maior longe (22 mm a 30 m, com o plano perto em 40). Dois
// esmaecidos coincidentes entre si podem piscar (limite).
fn passo_do_recuo(p: vec3<f32>) -> f32 {
    let c = g.vp * vec4<f32>(p, 1.0);
    let longe = g.vp * vec4<f32>(p - 2.0 * direcao_ao_olho(p), 1.0);
    if (c.w <= 0.0 || longe.w <= 0.0) {
        return 1.0e-6 * c.w;
    }
    let d2mm = longe.z * c.w / longe.w - c.z;
    return clamp(d2mm, 1.0e-6 * c.w, 8.0e-6 * c.w);
}

// Aresta de objeto esmaecido: alfa 200 em `cor_face` (`ALFA_ARESTA_RECUADA` em `montagem.rs`).
fn aresta_recuada(alfa: f32) -> bool {
    return abs(alfa - 200.0 / 255.0) < 0.01;
}

// Com o corte ligado, a face de trás (a tampa) ganha o empate de profundidade com a face de outro
// objeto no mesmo plano (a base de um móvel apoiado no piso). Só o z muda: x, y e w ficam iguais.
// O avanço é de 5e-7 em profundidade normalizada, umas 8 vezes o passo do f32 perto de 1 e 1/8 do
// que `vs_linha` puxa, para as arestas da tampa não sumirem. Nunca passa do que vale 1 mm no
// mundo, para a face de trás de uma chapa fina ao longe não atravessar a da frente.
fn posicao_da_face(p: vec3<f32>, n: vec3<f32>, id: u32) -> vec4<f32> {
    var c = g.vp * vec4<f32>(p, 1.0);
    if (g.corte_tampa.w > 0.5) {
        let ao_olho = direcao_ao_olho(p);
        if (dot(n, ao_olho) < 0.0) {
            // Vértice atrás do olho (w <= 0): o teto de 1 mm inverte o sinal e empurraria a tampa
            // para longe. Ali vale só a folga, que é linear em w.
            let um_mm = g.vp * vec4<f32>(p + ao_olho, 1.0);
            if (c.w > 0.0 && um_mm.w > 0.0) {
                c.z = c.z - min(5.0e-7 * c.w, c.z - um_mm.z * c.w / um_mm.w);
            } else {
                c.z = c.z - 5.0e-7 * c.w;
            }
        }
    }
    // Objeto esmaecido: recua depois da conta de hoje, para o objeto de trás ganhar o empate.
    if (recuado(id)) {
        c.z = c.z + passo_do_recuo(p);
    }
    return c;
}

@vertex
fn vs_malha(e: EntradaMalha) -> SaidaMalha {
    var s: SaidaMalha;
    s.posicao = posicao_da_face(e.posicao, e.normal, e.id);
    s.normal = e.normal;
    s.cor = e.cor;
    s.id = e.id;
    s.rel = e.posicao;
    return s;
}

@vertex
fn vs_malha_instanciada(e: EntradaMalha, inst: EntradaInstancia) -> SaidaMalha {
    var s: SaidaMalha;
    let p = transformar_posicao_instancia(e.posicao, inst);
    s.normal = transformar_normal_instancia(e.normal, inst);
    s.posicao = posicao_da_face(p, s.normal, inst.id);
    s.cor = e.cor;
    s.id = inst.id;
    s.rel = p;
    return s;
}

@fragment
fn fs_id(s: SaidaMalha) -> @location(0) u32 {
    // O que está do lado retirado não se seleciona.
    if (cortado(s.rel)) {
        discard;
    }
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
    if (cortado(s.rel)) {
        discard;
    }
    var c = cor_da_face(s);
    // Objeto esmaecido: 55 % de fundo (a cor normal, a Maquete e a tampa do corte; o alfa não muda).
    if (recuado(s.id)) {
        c = vec4<f32>(mix(c.rgb, g.fundo.rgb, FUNDO_DO_ESMAECIDO), c.a);
    }
    return c;
}

// Cor de uma face, sem o corte e sem o esmaecido (o corpo de antes de `fs_cor`).
fn cor_da_face(s: SaidaMalha) -> vec4<f32> {
    if (g.modo.x == 3u) {
        return vec4<f32>(g.fundo.rgb, 1.0);
    }
    var n = normalize(s.normal);
    var para_olho = g.para_olho.xyz;
    if (g.olho.w > 0.5) {
        para_olho = normalize(g.olho.xyz - s.rel);
    }
    // Face de trás (a normal original aponta para longe do olho). Com o corte ligado, a que
    // aparece pelo plano é a parede de dentro do objeto cortado: recebe a cor sólida da tampa.
    // Sem corte, as faces de trás seguem como antes (duas faces, normal virada para o olho).
    let de_tras = dot(n, para_olho) < 0.0;
    let alfa_tampa = select(1.0, 0.18, g.modo.x == 2u);
    // Limite: malha de dupla face (cada face repetida ao contrário) sai toda da cor da tampa.
    // No Raio X as faces são translúcidas e a tampa não se aplica (pintaria a cena inteira).
    if (g.corte_tampa.w > 0.5 && de_tras && g.modo.x != 2u) {
        return vec4<f32>(g.corte_tampa.rgb, alfa_tampa);
    }
    // Duas faces: a normal sempre olha para a câmera.
    if (de_tras) {
        n = -n;
    }
    if (g.modo.x == 4u) {
        // Maquete: a cor da face (ou a cor única da variante) vezes o fator do degrau. A luz e
        // os limites vêm do uniforme (constantes de `maquete.rs`). A conta é em sRGB, sem
        // passar pelo linear.
        let difusa_m = max(dot(n, normalize(g.luz_maquete.xyz)), 0.0);
        var degrau = g.tons.z;
        if (difusa_m >= g.limites.x) {
            degrau = g.tons.x;
        } else if (difusa_m >= g.limites.y) {
            degrau = g.tons.y;
        }
        if (n.z < g.limites.z) {
            degrau = g.tons.w;
        }
        var cor = s.cor.rgb;
        if (g.cor_face.w > 0.5) {
            cor = g.cor_face.rgb;
        }
        return vec4<f32>(clamp(cor * degrau, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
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
    // Cor da face vizinha; alfa 0 = linha de anotação (nunca recolorida pelo modo Maquete).
    @location(2) cor_face: vec4<f32>,
};

struct SaidaLinha {
    @builtin(position) posicao: vec4<f32>,
    @location(0) cor: vec4<f32>,
    @location(1) cor_face: vec4<f32>,
    @location(2) rel: vec3<f32>,
};

@vertex
fn vs_linha(e: EntradaLinha) -> SaidaLinha {
    var s: SaidaLinha;
    var p = g.vp * vec4<f32>(e.posicao, 1.0);
    if (aresta_recuada(e.cor_face.a)) {
        // Aresta do esmaecido: recua como a face e recebe o mesmo puxão de sempre.
        p.z = p.z + passo_do_recuo(e.posicao) - 4.0e-6 * p.w;
    } else {
        // Puxa a linha um pouco para a câmera, para não brigar em profundidade com as faces.
        p.z = p.z - 4.0e-6 * p.w;
    }
    s.posicao = p;
    s.cor = e.cor;
    s.cor_face = e.cor_face;
    s.rel = e.posicao;
    return s;
}

@vertex
fn vs_linha_instanciada(e: EntradaLinha, inst: EntradaInstancia) -> SaidaLinha {
    var s: SaidaLinha;
    let p_rel = transformar_posicao_instancia(e.posicao, inst);
    var p = g.vp * vec4<f32>(p_rel, 1.0);
    var cor_face = e.cor_face;
    if (recuado(inst.id)) {
        // Aresta do esmaecido (cópia instanciada): recua como a face e marca o alfa 200.
        p.z = p.z + passo_do_recuo(p_rel) - 4.0e-6 * p.w;
        cor_face.a = 200.0 / 255.0;
    } else {
        // Puxa a linha um pouco para a câmera, para não brigar em profundidade com as faces.
        p.z = p.z - 4.0e-6 * p.w;
    }
    s.posicao = p;
    s.cor = e.cor;
    s.cor_face = cor_face;
    s.rel = p_rel;
    return s;
}

@fragment
fn fs_linha(s: SaidaLinha) -> @location(0) vec4<f32> {
    // Só as arestas do modelo somem com o corte; as anotações (guias, fita, cruz) continuam.
    if (s.cor_face.a > 0.5 && cortado(s.rel)) {
        discard;
    }
    var c = vec4<f32>(s.cor.rgb, s.cor.a);
    if (g.modo.x == 4u && s.cor_face.a > 0.5) {
        if (g.cor_traco.w > 0.5) {
            c = vec4<f32>(g.cor_traco.rgb, 1.0);
        } else {
            c = vec4<f32>(s.cor_face.rgb * g.maquete.y, 1.0);
        }
    }
    if (aresta_recuada(s.cor_face.a)) {
        // Aresta do esmaecido: só se desenha onde a vizinhança 3x3 tem esmaecido (sobre a face coincidente
        // do vizinho, some) e sai com a mistura de 55 % de fundo. Só ela lê a imagem de id.
        // No Raio X a linha sempre sai (ela atravessa as faces); a imagem de id só guarda a primeira superfície.
        if (g.modo.x != 2u && !vizinho_esmaecido(vec2<i32>(s.posicao.xy))) {
            discard;
        }
        c = vec4<f32>(mix(c.rgb, g.fundo.rgb, FUNDO_DO_ESMAECIDO), c.a);
    }
    return c;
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

// ---- Silhueta do modo Maquete, sobre a imagem de id ----

// Grupo do pixel: as marcas guardam, acima do bit 0 (seleção), o grupo do objeto (as chapas
// de um móvel formam um grupo só). O fundo (id 0) é o grupo 0. Fora da imagem: -1.
fn grupo_em(c: vec2<i32>) -> i32 {
    let dim = vec2<i32>(textureDimensions(imagem_id));
    if (c.x < 0 || c.y < 0 || c.x >= dim.x || c.y >= dim.y) {
        return -1;
    }
    let id = textureLoad(imagem_id, c, 0).x;
    let tam = textureDimensions(marcas);
    let cel = vec2<u32>(id % 1024u, id / 1024u);
    if (cel.x >= tam.x || cel.y >= tam.y) {
        return 0;
    }
    // Sem o bit 31 (objeto esmaecido, ver `esmaecido_id`).
    return i32((textureLoad(marcas, vec2<i32>(cel), 0).x & 0x7fffffffu) >> 1u);
}

@fragment
fn fs_silhueta(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(p.xy);
    let eu = grupo_em(c);
    // Raio assimétrico: o vizinho de grupo menor (o fundo é o 0) fica do lado de fora, e o
    // traço se espalha com `maquete.x` do lado do grupo maior e `maquete.z` do menor. Assim o
    // Esboço (2 e 1) tem 3 px e as outras variantes (1 e 1) têm 2 px, sem decidir por pixel
    // qual lado "é" o objeto.
    let raio_dentro = g.maquete.x;
    let raio_fora = g.maquete.z;
    let r = i32(ceil(max(raio_dentro, raio_fora)));
    // Só esmaecido e fundo na vizinhança: o traço sai com a mistura (55 % de fundo). Com um objeto comum, cor cheia.
    var comum = g.recuados[0].x == 0u || (id_em(c) != 0u && !esmaecido_em(c));
    var diferente = false;
    for (var dy = -r; dy <= r; dy = dy + 1) {
        for (var dx = -r; dx <= r; dx = dx + 1) {
            let vizinho = c + vec2<i32>(dx, dy);
            if (!comum && id_em(vizinho) != 0u && !esmaecido_em(vizinho)) {
                comum = true;
            }
            if (dx == 0 && dy == 0) {
                continue;
            }
            let outro = grupo_em(c + vec2<i32>(dx, dy));
            if (outro < 0 || outro == eu) {
                continue;
            }
            var raio = raio_fora;
            if (outro < eu) {
                raio = raio_dentro;
            }
            if (sqrt(f32(dx * dx + dy * dy)) <= raio + 0.001) {
                diferente = true;
            }
        }
    }
    if (!diferente) {
        discard;
    }
    if (!comum) {
        return vec4<f32>(mix(g.cor_silhueta.rgb, g.fundo.rgb, FUNDO_DO_ESMAECIDO), 1.0);
    }
    return vec4<f32>(g.cor_silhueta.rgb, 1.0);
}

// ---- Esmaecer: leitura da imagem de id ----

// Id do pixel c (0 fora da imagem).
fn id_em(c: vec2<i32>) -> u32 {
    let dim = vec2<i32>(textureDimensions(imagem_id));
    if (c.x < 0 || c.y < 0 || c.x >= dim.x || c.y >= dim.y) {
        return 0u;
    }
    return textureLoad(imagem_id, c, 0).x;
}

// Verdadeiro se o id é de um objeto esmaecido (bit 31 da marca; ver `gpu.rs`).
fn esmaecido_id(id: u32) -> bool {
    let tam = textureDimensions(marcas);
    let cel = vec2<u32>(id % 1024u, id / 1024u);
    if (cel.x >= tam.x || cel.y >= tam.y) {
        return false;
    }
    return (textureLoad(marcas, vec2<i32>(cel), 0).x & 0x80000000u) != 0u;
}

fn esmaecido_em(c: vec2<i32>) -> bool {
    return esmaecido_id(id_em(c));
}

// Verdadeiro se algum pixel da vizinhança 3x3 é de objeto esmaecido.
fn vizinho_esmaecido(c: vec2<i32>) -> bool {
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            if (esmaecido_em(c + vec2<i32>(dx, dy))) {
                return true;
            }
        }
    }
    return false;
}

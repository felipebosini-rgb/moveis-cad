//! Etiquetas de peça em PDF (`etiquetas.pdf`).
//!
//! # O que sai
//!
//! **Uma etiqueta por peça física** (um grupo de 2 peças iguais dá 2 etiquetas, cada uma com
//! o seu número), na ordem das peças. O formato do papel é do perfil
//! ([`crate::perfil::FormatoEtiqueta`]): folha A4 com grade (páginas = ceil((etiquetas + posições
//! puladas) / por página)) ou rolo (uma etiqueta por página, do tamanho da etiqueta). Sem peça
//! nenhuma sai uma página em branco (um PDF sem página não abre em todo leitor).
//!
//! # Layout (tudo proporcional ao tamanho da etiqueta, em mm; origem no canto superior esquerdo)
//!
//! ```text
//! +--------------------------------------------+
//! | Obra                    |  croqui           |
//! | Ambiente / Móvel        |  (comprimento na  |
//! | Nome da peça (negrito)  |   horizontal;     |
//! | A-01-04  (grande)       |   traço grosso    |
//! | Corte: 764 x 560 x 18   |   nas bordas com  |
//! | Final: 770 x 562        |   fita; seta do   |
//! | Material                |   veio; furos)    |
//! | Bancada: rasgo          |                   |
//! | ||| ||||| código de barras Code 128 |||| |
//! +--------------------------------------------+
//! ```
//!
//! O texto vai do alto para baixo. **O número, a medida de corte, o material, a linha de
//! bancada e os avisos nunca se cortam nem se omitem**: se não cabem no corpo normal, o corpo
//! diminui (piso de [`PISO_PT`] pt); se ainda não cabem, o croqui sai; se mesmo assim não
//! cabem, a exportação das etiquetas falha com um erro que aponta a peça (e só as etiquetas
//! ficam de fora). O que sobra de altura recebe, nesta ordem de importância, o nome da peça,
//! as medidas finais, o ambiente/móvel e a obra (a obra sai primeiro; a mais longa pode ser
//! cortada com reticências). Os campos opcionais são de [`crate::perfil::CamposDaEtiqueta`].
//!
//! # Código de barras
//!
//! Code 128 de `etiquetas.conteudo_do_codigo` (padrão `{numero}`, o número da peça; a outra
//! variável é `{arquivo_dxf}`, o nome do DXF com o programa da peça, sem extensão). O módulo (a
//! barra mais fina) é o maior que cabe, até 0,5 mm, arredondado para baixo a um número inteiro
//! de pontos da impressora (`etiquetas.dpi`). O mínimo (`etiquetas.modulo_minimo_mm`, padrão
//! 0,25 mm) é arredondado **para cima** em pontos: a 203 dpi, 0,33 mm vira 3 pontos = 0,375 mm.
//! Se o que cabe ficar abaixo do mínimo, a exportação das etiquetas falha e aponta a peça:
//! código ilegível não é impresso.
//!
//! Peça com DXF de verso (`<nome>_verso.dxf`, só com o DXF ligado) leva a linha "Programa do
//! verso: <nome>_verso", que não se omite: quem opera sabe que a peça vira na máquina.
//!
//! # Croqui
//!
//! A peça na **medida de corte**, na escala que cabe, com o comprimento na horizontal e a
//! origem da peça (`C1` e `L1`) embaixo à esquerda. Traço grosso nas bordas com fita; seta de
//! duas pontas no sentido do veio (se a peça tem veio).
//!
//! # Furos e operações de bancada
//!
//! Saem no croqui os **furos** (círculo cheio = face principal, círculo vazio = verso, risco
//! curto para dentro = furo de borda), em coordenadas de corte, e só se a furação foi liberada
//! pelas travas ([`crate::Saidas::furacao_na_etiqueta`]). Quando as travas (`FB004`, `FB005`,
//! `FB009`, `FB014`) a bloqueiam, a etiqueta sai sem furos e com a linha "furação não
//! liberada" nas peças que têm furo (com ou sem croqui). Furo fora do contorno de corte não se
//! desenha (não se empurra para a borda): a etiqueta diz "furo fora do contorno". Rasgo e
//! rebaixo não se desenham (ficam no DXF), **exceto** o que o perfil manda para a bancada (face que
//! a máquina não usina, furo de borda sem máquina): isso vai na linha "Bancada: ..." (o `FB006`).
//! O recorte sai no croqui como o contorno da peça (a chapa menos os recortes), com a fita grossa
//! no trecho que a tem.

use std::collections::HashMap;

use modelo::{Borda, Face, Usinagem, Veio, linhas_da_regiao};

use crate::code128;
use crate::dxf::dxf_da_peca;
use crate::exportar::sanear_nome;
use crate::lista::agrupar;
use crate::pdf::{Documento, Fonte, Pagina, largura_do_texto, limitar_texto};
use crate::peca::PecaFabricacao;
use crate::perfil::{
    A4_ALTURA_MM, A4_LARGURA_MM, ArquivoPor, ConfigEtiquetas, FormatoEtiqueta, Perfil,
};
use crate::plano_dxf::{Destino, planejar};

/// Pontos por milímetro.
const PT: f64 = 72.0 / 25.4;
/// Altura de um corpo de 1 pt, em mm.
const MM_POR_PONTO: f64 = 25.4 / 72.0;
/// Menor corpo de texto das linhas que não se omitem, em pontos.
pub const PISO_PT: f64 = 5.0;
/// Módulo (barra mais fina) máximo do código de barras, em mm: mais largo que isso só gasta
/// papel.
const MODULO_MAXIMO_MM: f64 = 0.5;

/// Texto do aviso quando a furação não está liberada.
pub const AVISO_SEM_FURACAO: &str = "furação não liberada";
/// Texto do aviso quando um furo cai fora do contorno de corte (e por isso não é desenhado).
pub const AVISO_FURO_FORA: &str = "furo fora do contorno";

/// O que muda de uma etiqueta para outra no desenho.
pub struct Contexto<'a> {
    pub obra: &'a str,
    pub perfil: &'a Perfil,
    pub config: &'a ConfigEtiquetas,
    /// A furação está liberada para a etiqueta (`Saidas::furacao_na_etiqueta`).
    pub furacao_liberada: bool,
    /// Casas decimais e separador do perfil, para as medidas.
    pub casas: usize,
    pub separador: char,
    /// Por número de peça: nome do DXF com o programa (sem extensão) e se ele tem verso.
    pub programas: HashMap<String, (String, bool)>,
}

/// Confere o modelo de `etiquetas.conteudo_do_codigo`: só `{numero}` e `{arquivo_dxf}`, e o
/// texto fora das variáveis tem de caber no Code 128 B.
pub(crate) fn validar_conteudo_do_codigo(modelo: &str) -> Result<(), String> {
    if modelo.is_empty() {
        return Err("não pode ficar vazio".to_owned());
    }
    montar_conteudo(modelo, "0", "0").map(|_| ())
}

/// Troca as variáveis do modelo; erro para variável desconhecida, chave solta ou texto fora do
/// Code 128 B (o texto do modelo, não o dos valores).
fn montar_conteudo(modelo: &str, numero: &str, arquivo_dxf: &str) -> Result<String, String> {
    let mut saida = String::new();
    let mut resto = modelo;
    while let Some(i) = resto.find(['{', '}']) {
        saida.push_str(&resto[..i]);
        if resto[i..].starts_with('}') {
            return Err("tem `}` sem `{` antes; as variáveis são {numero} e {arquivo_dxf}".into());
        }
        let Some(fim) = resto[i..].find('}') else {
            return Err("tem `{` sem `}` depois".to_owned());
        };
        match &resto[i + 1..i + fim] {
            "numero" => saida.push_str(numero),
            "arquivo_dxf" => saida.push_str(arquivo_dxf),
            outra => {
                return Err(format!(
                    "variável desconhecida {{{outra}}}; use {{numero}} ou {{arquivo_dxf}}"
                ));
            }
        }
        resto = &resto[i + fim + 1..];
    }
    saida.push_str(resto);
    // Vale também o texto fixo do modelo: o dos valores é conferido peça a peça.
    let fixo: String = modelo.replace("{numero}", "").replace("{arquivo_dxf}", "");
    if let Err(e) = code128::modulos(&fixo) {
        return Err(format!("texto fora do Code 128 B: {e}"));
    }
    Ok(saida)
}

/// Nome do DXF (sem extensão) e se tem verso. Peça fora do mapa (não deveria): o próprio número.
fn programa_da_peca(ctx: &Contexto<'_>, peca: &PecaFabricacao) -> (String, bool) {
    ctx.programas
        .get(&peca.numero)
        .cloned()
        .unwrap_or_else(|| (sanear_nome(&peca.numero), false))
}

/// Nome do DXF e se ele tem verso, para cada peça (a mesma regra de `dxf::gerar_dxf`).
fn programas_das_pecas(
    perfil: &Perfil,
    pecas: &[PecaFabricacao],
) -> HashMap<String, (String, bool)> {
    let por_grupo = perfil.usinagem.arquivo_por == ArquivoPor::Grupo && perfil.lista.agrupar_iguais;
    let dxf_ligado = perfil.identificacao.saidas.dxf;
    let mut mapa = HashMap::new();
    for grupo in agrupar(pecas, por_grupo) {
        let nome = sanear_nome(&grupo.primeira.numero);
        // Erro do DXF não é das etiquetas: a exportação do DXF o reporta.
        let verso =
            dxf_ligado && dxf_da_peca(perfil, grupo.primeira).is_ok_and(|d| d.verso.is_some());
        for numero in grupo.numeros {
            mapa.insert(numero.to_owned(), (nome.clone(), verso));
        }
    }
    mapa
}

/// Quantas páginas saem para `etiquetas` etiquetas (no mínimo 1).
pub fn paginas_para(etiquetas: usize, por_pagina: usize) -> usize {
    etiquetas.div_ceil(por_pagina.max(1)).max(1)
}

/// Etiquetas em PDF: uma por peça. `material` devolve o texto do material de cada peça.
///
/// # Erros
///
/// Se o número, a medida de corte, o material ou o código de barras de alguma peça não cabem
/// na etiqueta (ver o módulo): a mensagem aponta a peça. Nada é gerado.
pub fn gerar_etiquetas(
    obra: &str,
    perfil: &Perfil,
    pecas: &[PecaFabricacao],
    material: &dyn Fn(&PecaFabricacao) -> String,
    furacao_liberada: bool,
) -> Result<Vec<u8>, String> {
    let config = &perfil.etiquetas;
    let ctx = Contexto {
        obra,
        perfil,
        config,
        furacao_liberada,
        casas: usize::from(perfil.medidas.casas_decimais),
        separador: perfil.medidas.separador_decimal.caractere(),
        programas: programas_das_pecas(perfil, pecas),
    };
    let (w, h) = config.formato.tamanho_da_etiqueta_mm();
    let por_pagina = config.formato.por_pagina().max(1);
    let puladas = config.posicoes_puladas();
    let mut doc = Documento::novo(&format!("Etiquetas - {obra}"));
    for _ in 0..config.paginas_para(pecas.len()) {
        doc.paginas.push(match config.formato {
            FormatoEtiqueta::A4 { .. } => Pagina::nova(A4_LARGURA_MM * PT, A4_ALTURA_MM * PT),
            FormatoEtiqueta::Rolo { .. } => Pagina::nova(w * PT, h * PT),
        });
    }
    for (i, peca) in pecas.iter().enumerate() {
        let pagina = (i + puladas) / por_pagina;
        let posicao = (i + puladas) % por_pagina;
        let (x0, y0) = match config.formato {
            FormatoEtiqueta::A4 {
                colunas,
                margem_horizontal,
                margem_vertical,
                espacamento_horizontal,
                espacamento_vertical,
                ..
            } => {
                let coluna = posicao % colunas as usize;
                let linha = posicao / colunas as usize;
                (
                    margem_horizontal.mm() + coluna as f64 * (w + espacamento_horizontal.mm()),
                    margem_vertical.mm() + linha as f64 * (h + espacamento_vertical.mm()),
                )
            }
            FormatoEtiqueta::Rolo { .. } => (0.0, 0.0),
        };
        let (x0, y0) = (x0 + config.deslocamento_x_mm, y0 + config.deslocamento_y_mm);
        let altura_pagina = doc.paginas[pagina].altura;
        let mut tela = Tela {
            pagina: &mut doc.paginas[pagina],
            x0: x0 * PT,
            y_topo: altura_pagina - y0 * PT,
        };
        desenhar_etiqueta(&mut tela, w, h, peca, &material(peca), &ctx)?;
    }
    Ok(doc.para_bytes())
}

/// Página e canto superior esquerdo da etiqueta: converte milímetros (de cima para baixo) em
/// pontos do PDF (de baixo para cima).
struct Tela<'a> {
    pagina: &'a mut Pagina,
    x0: f64,
    y_topo: f64,
}

impl Tela<'_> {
    fn x(&self, x: f64) -> f64 {
        self.x0 + x * PT
    }

    fn y(&self, y: f64) -> f64 {
        self.y_topo - y * PT
    }

    fn texto(&mut self, x: f64, y: f64, fonte: Fonte, pontos: f64, texto: &str) {
        let (px, py) = (self.x(x), self.y(y));
        self.pagina.texto(px, py, fonte, pontos, texto);
    }

    fn linha(&mut self, a: (f64, f64), b: (f64, f64)) {
        let (x1, y1, x2, y2) = (self.x(a.0), self.y(a.1), self.x(b.0), self.y(b.1));
        self.pagina.linha(x1, y1, x2, y2);
    }

    fn retangulo(&mut self, x: f64, y: f64, largura: f64, altura: f64) {
        let (px, py) = (self.x(x), self.y(y + altura));
        self.pagina.retangulo(px, py, largura * PT, altura * PT);
    }

    fn retangulo_cheio(&mut self, x: f64, y: f64, largura: f64, altura: f64) {
        let (px, py) = (self.x(x), self.y(y + altura));
        self.pagina
            .retangulo_cheio(px, py, largura * PT, altura * PT);
    }

    fn circulo(&mut self, c: (f64, f64), r: f64, cheio: bool) {
        let (cx, cy) = (self.x(c.0), self.y(c.1));
        if cheio {
            self.pagina.circulo_cheio(cx, cy, r * PT);
        } else {
            self.pagina.circulo(cx, cy, r * PT);
        }
    }

    fn triangulo_cheio(&mut self, pontos: [(f64, f64); 3]) {
        let v: Vec<(f64, f64)> = pontos
            .iter()
            .map(|(x, y)| (self.x(*x), self.y(*y)))
            .collect();
        self.pagina.poligono_cheio(&v);
    }
}

/// Uma linha de texto: conteúdo, fonte e múltiplo do tamanho base.
struct LinhaDeTexto {
    texto: String,
    fonte: Fonte,
    escala: f64,
    /// Nunca se corta nem se omite (ver o módulo).
    essencial: bool,
    /// Das opcionais: quanto maior, mais tarde sai quando falta altura.
    importancia: u8,
}

impl LinhaDeTexto {
    fn essencial(texto: String, fonte: Fonte, escala: f64) -> Self {
        LinhaDeTexto {
            texto,
            fonte,
            escala,
            essencial: true,
            importancia: u8::MAX,
        }
    }

    fn opcional(texto: String, fonte: Fonte, escala: f64, importancia: u8) -> Self {
        LinhaDeTexto {
            texto,
            fonte,
            escala,
            essencial: false,
            importancia,
        }
    }
}

fn medida_texto(ctx: &Contexto<'_>, mm: f64) -> String {
    format!("{mm:.*}", ctx.casas).replace('.', &ctx.separador.to_string())
}

/// Corpo (pt) de uma linha: o desejado, reduzido por `k`, nunca abaixo do piso.
fn corpo_reduzido(base: f64, escala: f64, k: f64) -> f64 {
    (base * escala * k).max(PISO_PT)
}

fn altura_da_linha(corpo: f64) -> f64 {
    corpo * 1.2 * MM_POR_PONTO
}

/// Distribui as linhas em `largura` x `altura` mm: devolve o corpo de cada linha (`None` = omitida)
/// ou `None` se as linhas essenciais não cabem nem no piso.
fn encaixar(
    linhas: &[LinhaDeTexto],
    largura: f64,
    altura: f64,
    base: f64,
) -> Option<Vec<Option<f64>>> {
    // Maior corpo em que cada linha essencial cabe na largura (sem reticências).
    let maximo_pela_largura: Vec<f64> = linhas
        .iter()
        .map(|l| {
            let por_pt = largura_do_texto(l.fonte, 1.0, &l.texto);
            if por_pt <= 0.0 {
                f64::INFINITY
            } else {
                largura * PT / por_pt * 0.9999
            }
        })
        .collect();
    if linhas
        .iter()
        .zip(&maximo_pela_largura)
        .any(|(l, m)| l.essencial && *m < PISO_PT)
    {
        return None;
    }
    let corpo_essencial = |i: usize, l: &LinhaDeTexto, k: f64| {
        corpo_reduzido(base, l.escala, k).min(maximo_pela_largura[i])
    };
    // O maior `k` (reduz tudo por igual) em que as essenciais cabem na altura.
    let (k, usado) = (0..=50).find_map(|passo| {
        let k = 1.0 - f64::from(passo) * 0.02;
        let soma: f64 = linhas
            .iter()
            .enumerate()
            .filter(|(_, l)| l.essencial)
            .map(|(i, l)| altura_da_linha(corpo_essencial(i, l, k)))
            .sum();
        (soma <= altura + 0.01).then_some((k, soma))
    })?;
    let mut corpos: Vec<Option<f64>> = linhas
        .iter()
        .enumerate()
        .map(|(i, l)| l.essencial.then(|| corpo_essencial(i, l, k)))
        .collect();
    // O que sobra de altura vai para as opcionais, da mais importante para a menos.
    let mut sobra = altura - usado;
    let mut ordem: Vec<usize> = (0..linhas.len())
        .filter(|i| !linhas[*i].essencial)
        .collect();
    ordem.sort_by_key(|i| std::cmp::Reverse(linhas[*i].importancia));
    for i in ordem {
        let corpo = corpo_reduzido(base, linhas[i].escala, k);
        let a = altura_da_linha(corpo);
        if a > sobra + 0.01 {
            break;
        }
        sobra -= a;
        corpos[i] = Some(corpo);
    }
    Some(corpos)
}

/// Texto da linha "Bancada: ..." (operações por tipo), se a peça tem alguma. Os furos só entram
/// com a furação liberada (senão o aviso de furação cobre).
fn texto_da_bancada(peca: &PecaFabricacao, ctx: &Contexto<'_>) -> Option<String> {
    // (singular, plural) na ordem em que aparecem.
    const TIPOS: [(&str, &str); 5] = [
        ("rasgo", "rasgos"),
        ("rebaixo", "rebaixos"),
        ("recorte", "recortes"),
        ("furo", "furos"),
        ("furo de borda", "furos de borda"),
    ];
    let mut contagem = [0usize; 5];
    for item in usinagens_de_bancada(ctx, peca) {
        let tipo = match item {
            Usinagem::Rasgo { .. } => 0,
            Usinagem::Rebaixo { .. } => 1,
            Usinagem::Recorte { .. } => 2,
            Usinagem::Furo { face, .. } if face.borda().is_some() => 4,
            Usinagem::Furo { .. } => 3,
        };
        if tipo >= 3 && !ctx.furacao_liberada {
            continue;
        }
        contagem[tipo] += 1;
    }
    let partes: Vec<String> = TIPOS
        .iter()
        .zip(contagem)
        .filter(|(_, n)| *n > 0)
        .map(|((um, varios), n)| {
            if n == 1 {
                (*um).to_owned()
            } else {
                format!("{n} {varios}")
            }
        })
        .collect();
    (!partes.is_empty()).then(|| format!("Bancada: {}", partes.join(", ")))
}

/// As linhas de bancada e de recorte: "Bancada: ..." se a peça tem operação de bancada (essencial).
/// O recorte não entra na bancada: o `planejar` manda o recorte ao DXF, exceto o que não tem face
/// principal (`Motivo::RecorteSemFacePrincipal`, que o DXF omite). A linha "Com recorte: ver
/// desenho" é a desta função, e é opcional por decisão do gerente: uma etiqueta que não cabe com
/// ela sai sem ela, e nunca vira erro.
fn linhas_de_bancada_e_recorte(peca: &PecaFabricacao, ctx: &Contexto<'_>) -> Vec<LinhaDeTexto> {
    let mut linhas = Vec::new();
    if let Some(bancada) = texto_da_bancada(peca, ctx) {
        linhas.push(LinhaDeTexto::essencial(bancada, Fonte::Normal, 1.0));
    }
    if peca.tem_recorte() {
        // Importância 4: acima do nome da peça (3) e das demais opcionais, então é a última a sair.
        linhas.push(LinhaDeTexto::opcional(
            "Com recorte: ver desenho".to_owned(),
            Fonte::Normal,
            1.0,
            4,
        ));
    }
    linhas
}

/// As usinagens que o perfil manda para a bancada (a mesma decisão do DXF e do `FB006`).
fn usinagens_de_bancada<'a>(ctx: &Contexto<'_>, peca: &'a PecaFabricacao) -> Vec<&'a Usinagem> {
    planejar(ctx.perfil, peca)
        .into_iter()
        .filter_map(|i| match i.destino {
            Destino::Omite(motivo) if motivo.e_de_bancada() => Some(i.usinagem),
            _ => None,
        })
        .collect()
}

/// Posição do furo dentro do contorno de corte (`comp` x `larg`)? Furo de borda: a posição ao
/// longo da borda.
fn furo_dentro(face: Face, x: f64, y: f64, comp: f64, larg: f64) -> bool {
    let em = |v: f64, max: f64| (-1e-9..=max + 1e-9).contains(&v);
    match face {
        Face::Principal | Face::Verso => em(x, comp) && em(y, larg),
        Face::C1 | Face::C2 => em(x, comp),
        Face::L1 | Face::L2 => em(x, larg),
    }
}

fn furos(peca: &PecaFabricacao) -> impl Iterator<Item = (Face, f64, f64, f64)> + '_ {
    peca.usinagens.iter().filter_map(|u| match u {
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            ..
        } => Some((*face, x.mm(), y.mm(), diametro.mm())),
        _ => None,
    })
}

/// Número com vírgula decimal e até 3 casas, sem zeros à direita (0,375; 0,25; 2).
fn mm_com_virgula(v: f64) -> String {
    let t = format!("{v:.3}");
    t.trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

/// Módulo (mm) do Code 128 com `n` módulos em `largura` mm: o maior até [`MODULO_MAXIMO_MM`],
/// arredondado para baixo a um número inteiro de pontos da impressora. O mínimo também é um
/// número inteiro de pontos: `ceil(modulo_minimo_mm x dpi / 25,4)`.
fn modulo_do_codigo(
    config: &ConfigEtiquetas,
    peca: &PecaFabricacao,
    largura: f64,
    n: usize,
) -> Result<f64, String> {
    let pontos_por_mm = f64::from(config.dpi) / 25.4;
    let teto = MODULO_MAXIMO_MM.max(config.modulo_minimo_mm);
    let cabe = (largura / n as f64).min(teto);
    let pontos = (cabe * pontos_por_mm + 1e-9).floor();
    let minimo_pontos = (config.modulo_minimo_mm * pontos_por_mm - 1e-9)
        .ceil()
        .max(1.0);
    if pontos < minimo_pontos {
        let minimo_mm = minimo_pontos / pontos_por_mm;
        return Err(format!(
            "etiqueta da peça {} ({}): o código de barras não cabe. Com o módulo de {} pontos \
             ({} mm) a {} dpi, o código precisa de {} mm e a etiqueta tem {} mm úteis. \
             Aumente a etiqueta, reduza `etiquetas.margem_interna_mm` ou o \
             `etiquetas.modulo_minimo_mm`, ou desligue o código de barras.",
            peca.numero,
            peca.nome,
            minimo_pontos,
            mm_com_virgula(minimo_mm),
            config.dpi,
            format!("{:.1}", n as f64 * minimo_mm).replace('.', ","),
            format!("{largura:.1}").replace('.', ","),
        ));
    }
    Ok(pontos / pontos_por_mm)
}

fn desenhar_etiqueta(
    t: &mut Tela<'_>,
    w: f64,
    h: f64,
    peca: &PecaFabricacao,
    material: &str,
    ctx: &Contexto<'_>,
) -> Result<(), String> {
    let campos = &ctx.config.campos;
    let pad = ctx.config.margem_interna_mm;
    let interna_w = w - 2.0 * pad;
    let base = (h * 0.155).clamp(PISO_PT, 10.0);
    t.pagina.largura_do_traco(0.25);
    if ctx.config.moldura {
        t.retangulo(0.0, 0.0, w, h);
    }

    // Código de barras na base.
    let altura_barras = if campos.codigo_de_barras {
        (h * 0.2).clamp(5.0, 14.0)
    } else {
        0.0
    };
    let fundo_do_texto = if altura_barras > 0.0 {
        h - pad - altura_barras - 1.0
    } else {
        h - pad
    };
    if altura_barras > 0.0 {
        // Conteúdo fora do Code 128 B (caractere não ASCII) fica sem código de barras.
        let (arquivo_dxf, _) = programa_da_peca(ctx, peca);
        let conteudo = montar_conteudo(&ctx.config.conteudo_do_codigo, &peca.numero, &arquivo_dxf)
            .unwrap_or_else(|_| peca.numero.clone());
        if let Ok(modulos) = code128::modulos(&conteudo) {
            let largura_do_modulo = modulo_do_codigo(ctx.config, peca, interna_w, modulos.len())?;
            let inicio = pad + (interna_w - largura_do_modulo * modulos.len() as f64) / 2.0;
            let topo = h - pad - altura_barras;
            for (ini, n) in code128::barras(&modulos) {
                t.retangulo_cheio(
                    inicio + ini as f64 * largura_do_modulo,
                    topo,
                    n as f64 * largura_do_modulo,
                    altura_barras,
                );
            }
        }
    }

    // Linhas de texto, na ordem em que aparecem.
    let (comp, larg) = (peca.comprimento_corte.mm(), peca.largura_corte.mm());
    let mut linhas: Vec<LinhaDeTexto> = Vec::new();
    if campos.obra && !ctx.obra.trim().is_empty() {
        linhas.push(LinhaDeTexto::opcional(
            ctx.obra.to_owned(),
            Fonte::Normal,
            1.0,
            0,
        ));
    }
    if campos.ambiente_e_movel {
        linhas.push(LinhaDeTexto::opcional(
            format!("{} / {}", peca.nome_ambiente, peca.nome_movel),
            Fonte::Normal,
            1.0,
            1,
        ));
    }
    linhas.push(LinhaDeTexto::opcional(
        peca.nome.clone(),
        Fonte::Negrito,
        1.15,
        3,
    ));
    linhas.push(LinhaDeTexto::essencial(
        peca.numero.clone(),
        Fonte::Negrito,
        1.9,
    ));
    linhas.push(LinhaDeTexto::essencial(
        format!(
            "Corte: {} x {} x {}",
            medida_texto(ctx, comp),
            medida_texto(ctx, larg),
            medida_texto(ctx, peca.espessura.mm())
        ),
        Fonte::Normal,
        1.0,
    ));
    if campos.medidas_finais {
        linhas.push(LinhaDeTexto::opcional(
            format!(
                "Final: {} x {}",
                medida_texto(ctx, peca.comprimento_final.mm()),
                medida_texto(ctx, peca.largura_final.mm())
            ),
            Fonte::Normal,
            1.0,
            2,
        ));
    }
    if campos.material && !material.trim().is_empty() {
        linhas.push(LinhaDeTexto::essencial(
            material.to_owned(),
            Fonte::Normal,
            1.0,
        ));
    }
    if !peca.bordas_inclinadas.is_empty() {
        // Comprimento da fita de cada borda inclinada (canto diagonal), por material.
        let fitas: Vec<String> = peca
            .bordas_inclinadas
            .iter()
            .map(|b| format!("{} mm", medida_texto(ctx, b.comprimento.mm())))
            .collect();
        linhas.push(LinhaDeTexto::opcional(
            format!("Fita inclinada: {}", fitas.join(" + ")),
            Fonte::Normal,
            1.0,
            2,
        ));
    }
    if let (arquivo, true) = programa_da_peca(ctx, peca) {
        linhas.push(LinhaDeTexto::essencial(
            format!("Programa do verso: {arquivo}_verso"),
            Fonte::Negrito,
            1.0,
        ));
    }
    linhas.extend(linhas_de_bancada_e_recorte(peca, ctx));
    let tem_furo = furos(peca).next().is_some();
    let furo_de_bancada = usinagens_de_bancada(ctx, peca)
        .iter()
        .any(|u| matches!(u, Usinagem::Furo { .. }));
    if !ctx.furacao_liberada && tem_furo && (campos.furos || furo_de_bancada) {
        linhas.push(LinhaDeTexto::essencial(
            AVISO_SEM_FURACAO.to_owned(),
            Fonte::Normal,
            0.85,
        ));
    }
    let furo_fora = campos.croqui
        && campos.furos
        && ctx.furacao_liberada
        && furos(peca).any(|(face, x, y, _)| !furo_dentro(face, x, y, comp, larg));
    if furo_fora {
        linhas.push(LinhaDeTexto::essencial(
            AVISO_FURO_FORA.to_owned(),
            Fonte::Normal,
            0.85,
        ));
    }

    // Com croqui; se as linhas essenciais não cabem, sem croqui; se nem assim, erro.
    let altura_do_texto = fundo_do_texto - pad;
    let modos: &[bool] = if campos.croqui {
        &[true, false]
    } else {
        &[false]
    };
    let escolhido = modos.iter().find_map(|&croqui| {
        let largura = if croqui { interna_w * 0.52 } else { interna_w };
        encaixar(&linhas, largura, altura_do_texto, base).map(|c| (croqui, largura, c))
    });
    let Some((croqui_ligado, largura_do_texto, corpos)) = escolhido else {
        return Err(format!(
            "etiqueta da peça {} ({}): o número, a medida de corte, o material e os avisos não \
             cabem em {:.1} x {:.1} mm, nem sem o croqui, com corpo de pelo menos {} pt. Aumente a \
             etiqueta ou reduza `etiquetas.margem_interna_mm`.",
            peca.numero, peca.nome, w, h, PISO_PT
        ));
    };

    let mut cursor = pad;
    for (l, corpo) in linhas.iter().zip(&corpos) {
        let Some(corpo) = *corpo else {
            continue;
        };
        let texto = if l.essencial {
            l.texto.clone()
        } else {
            limitar_texto(l.fonte, corpo, &l.texto, largura_do_texto * PT)
        };
        t.texto(
            pad,
            cursor + corpo * 0.95 * MM_POR_PONTO,
            l.fonte,
            corpo,
            &texto,
        );
        cursor += altura_da_linha(corpo);
    }

    if croqui_ligado {
        let x = pad + largura_do_texto + 1.5;
        let area = Area {
            x,
            y: pad,
            largura: (w - pad - x).max(0.0),
            altura: altura_do_texto.max(0.0),
        };
        desenhar_croqui(t, &area, peca, ctx);
    }
    Ok(())
}

/// Retângulo livre para o croqui, em mm.
struct Area {
    x: f64,
    y: f64,
    largura: f64,
    altura: f64,
}

fn desenhar_croqui(t: &mut Tela<'_>, area: &Area, peca: &PecaFabricacao, ctx: &Contexto<'_>) {
    let (comp, larg) = (peca.comprimento_corte.mm(), peca.largura_corte.mm());
    if comp <= 0.0 || larg <= 0.0 || area.largura <= 0.0 || area.altura <= 0.0 {
        return;
    }
    let campos = &ctx.config.campos;
    let folga = 1.0;
    let escala = ((area.largura - 2.0 * folga) / comp).min((area.altura - 2.0 * folga) / larg);
    if escala <= 0.0 {
        return;
    }
    let (rw, rh) = (comp * escala, larg * escala);
    let rx = area.x + (area.largura - rw) / 2.0;
    let ry = area.y + folga + (area.altura - 2.0 * folga - rh) / 2.0;
    // Coordenadas de corte (x ao longo do comprimento, y ao longo da largura, origem embaixo à
    // esquerda) para a etiqueta (y para baixo).
    let ponto = |x: f64, y: f64| (rx + x * escala, ry + rh - y * escala);

    if peca.tem_recorte() {
        desenhar_contorno_com_recorte(t, peca, (rx, ry, rw, rh, escala));
    } else {
        desenhar_chapa_inteira(t, peca, (rx, ry, rw, rh), &ponto);
    }

    // Veio: seta de duas pontas no meio da peça.
    let (cx, cy) = (comp / 2.0, larg / 2.0);
    let veio = match peca.veio {
        Veio::Comprimento => Some(((cx - comp * 0.3, cy), (cx + comp * 0.3, cy))),
        Veio::Largura => Some(((cx, cy - larg * 0.3), (cx, cy + larg * 0.3))),
        Veio::Indiferente => None,
    };
    if let Some((a, b)) = veio {
        let (pa, pb) = (ponto(a.0, a.1), ponto(b.0, b.1));
        let comprimento = ((pb.0 - pa.0).powi(2) + (pb.1 - pa.1).powi(2)).sqrt();
        if comprimento >= 3.0 {
            t.linha(pa, pb);
            let cabeca = (comprimento / 4.0).min(1.4);
            let (dx, dy) = ((pb.0 - pa.0) / comprimento, (pb.1 - pa.1) / comprimento);
            for (ponta, sinal) in [(pb, -1.0), (pa, 1.0)] {
                let base_x = ponta.0 + sinal * dx * cabeca;
                let base_y = ponta.1 + sinal * dy * cabeca;
                t.triangulo_cheio([
                    ponta,
                    (base_x - dy * cabeca * 0.45, base_y + dx * cabeca * 0.45),
                    (base_x + dy * cabeca * 0.45, base_y - dx * cabeca * 0.45),
                ]);
            }
        }
    }

    // Furos, se liberados. Furo fora do contorno não se desenha (a etiqueta avisa em texto).
    if campos.furos && ctx.furacao_liberada {
        for (face, x, y, diametro) in furos(peca) {
            if !furo_dentro(face, x, y, comp, larg) {
                continue;
            }
            let raio = (diametro / 2.0 * escala).max(0.35);
            match face {
                Face::Principal => t.circulo(ponto(x, y), raio, true),
                Face::Verso => t.circulo(ponto(x, y), raio, false),
                borda => {
                    // Furo de borda: risco curto para dentro da peça, na posição ao longo da borda.
                    let (de, para) = match borda {
                        Face::C1 => ((x, 0.0), (x, 1.5 / escala)),
                        Face::C2 => ((x, larg), (x, larg - 1.5 / escala)),
                        Face::L1 => ((0.0, x), (1.5 / escala, x)),
                        _ => ((comp, x), (comp - 1.5 / escala, x)),
                    };
                    t.linha(ponto(de.0, de.1), ponto(para.0, para.1));
                }
            }
        }
    }
}

/// O croqui de peça sem recorte: o retângulo da chapa de corte, com a fita grossa em cada borda que
/// leva fita. `quadro` é (x, y, largura, altura) do retângulo no desenho, em mm.
fn desenhar_chapa_inteira(
    t: &mut Tela<'_>,
    peca: &PecaFabricacao,
    quadro: (f64, f64, f64, f64),
    ponto: &dyn Fn(f64, f64) -> (f64, f64),
) {
    let (comp, larg) = (peca.comprimento_corte.mm(), peca.largura_corte.mm());
    let (rx, ry, rw, rh) = quadro;
    t.pagina.largura_do_traco(0.4);
    t.retangulo(rx, ry, rw, rh);

    // Fita: traço grosso na borda.
    t.pagina.largura_do_traco(2.0);
    for (borda, a, b) in [
        (Borda::C1, (0.0, 0.0), (comp, 0.0)),
        (Borda::C2, (0.0, larg), (comp, larg)),
        (Borda::L1, (0.0, 0.0), (0.0, larg)),
        (Borda::L2, (comp, 0.0), (comp, larg)),
    ] {
        if peca.fitas.obter(borda).is_some() {
            t.linha(ponto(a.0, a.1), ponto(b.0, b.1));
        }
    }
    t.pagina.largura_do_traco(0.4);
}

/// O croqui de peça com recorte: por trás, a chapa de corte em traço fino (0,15); por cima, o
/// contorno da peça, que é a chapa menos os recortes (`linhas_da_regiao`), em traço 0,4. A fita
/// grossa sai só no trecho da borda que continua na peça, não na borda inteira. `quadro` é
/// (x, y, largura, altura, escala) do retângulo da chapa no desenho.
fn desenhar_contorno_com_recorte(
    t: &mut Tela<'_>,
    peca: &PecaFabricacao,
    quadro: (f64, f64, f64, f64, f64),
) {
    let (rx, ry, rw, rh, escala) = quadro;
    // Os recortes e a chapa vêm em µm inteiros; o desenho em mm, com y para baixo.
    let (cw, ch) = (
        i64::from(peca.comprimento_corte.um()),
        i64::from(peca.largura_corte.um()),
    );
    let ponto = |x: f64, y: f64| (rx + x * escala, ry + rh - y * escala);
    t.pagina.largura_do_traco(0.15);
    t.retangulo(rx, ry, rw, rh);

    let mut contornos: Vec<Vec<[i64; 2]>> = vec![vec![[0, 0], [cw, 0], [cw, ch], [0, ch]]];
    // Arestas dos recortes que levam fita: o trecho do contorno sobre uma delas sai grosso.
    let mut arestas_com_fita: Vec<([i64; 2], [i64; 2])> = Vec::new();
    for u in &peca.usinagens {
        let Usinagem::Recorte { contorno, fita, .. } = u else {
            continue;
        };
        if contorno.len() >= 3 {
            let pontos: Vec<[i64; 2]> = contorno
                .iter()
                .map(|p| [i64::from(p.x.um()), i64::from(p.y.um())])
                .collect();
            if fita.is_some() {
                for i in 0..pontos.len() {
                    arestas_com_fita.push((pontos[i], pontos[(i + 1) % pontos.len()]));
                }
            }
            contornos.push(pontos);
        }
    }
    let dentro = |d: &[bool]| d[0] && !d[1..].iter().any(|&x| x);
    let um_em_mm = |v: i64| v as f64 / 1000.0;
    t.pagina.largura_do_traco(0.4);
    for (a, b) in linhas_da_regiao(&contornos, dentro) {
        // Na borda da chapa vale a fita da borda; no canto diagonal, a do recorte.
        let com_fita = match borda_do_trecho(a, b, cw, ch) {
            Some(borda) => peca.fitas.obter(borda).is_some(),
            None => arestas_com_fita
                .iter()
                .any(|&(p, q)| trecho_sobre_aresta(a, b, p, q)),
        };
        t.pagina.largura_do_traco(if com_fita { 2.0 } else { 0.4 });
        t.linha(
            ponto(um_em_mm(a[0]), um_em_mm(a[1])),
            ponto(um_em_mm(b[0]), um_em_mm(b[1])),
        );
    }
    t.pagina.largura_do_traco(0.4);
}

/// Se o trecho `a`-`b` (µm) fica sobre a aresta `p`-`q` do recorte: o meio do trecho está a até 2 µm
/// da reta da aresta e dentro dela. A tolerância é do arredondamento ao µm do cruzamento
/// (`linhas_da_regiao`). Conta com o dobro das coordenadas (o meio sai inteiro): com
/// `cruz = dx·my − dy·mx`, a distância em µm é `|cruz| / (2·√(dx²+dy²))`, então a condição é
/// `cruz² ≤ 4²·(dx²+dy²)`. Em `i128`; se a conta estoura, compara em `f64`. Aresta de comprimento
/// zero não serve.
fn trecho_sobre_aresta(a: [i64; 2], b: [i64; 2], p: [i64; 2], q: [i64; 2]) -> bool {
    let m = [
        i128::from(a[0]) + i128::from(b[0]),
        i128::from(a[1]) + i128::from(b[1]),
    ];
    let p = [2 * i128::from(p[0]), 2 * i128::from(p[1])];
    let q = [2 * i128::from(q[0]), 2 * i128::from(q[1])];
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let (mx, my) = (m[0] - p[0], m[1] - p[1]);
    let no_comprimento = dx != 0 || dy != 0;
    let comprimento2 = dx * dx + dy * dy;
    let cruz = dx * my - dy * mx;
    let na_reta = match (cruz.checked_mul(cruz), comprimento2.checked_mul(16)) {
        (Some(cruz2), Some(limite)) => cruz2 <= limite,
        _ => (cruz as f64).abs() <= 4.0 * (comprimento2 as f64).sqrt(),
    };
    let dentro = (0..=comprimento2).contains(&(dx * mx + dy * my));
    no_comprimento && na_reta && dentro
}

/// A borda da chapa de corte em que um trecho (µm) fica sobre a aresta, se ficar: a da base (`C1`,
/// y = 0), a do topo (`C2`), a da esquerda (`L1`, x = 0) e a da direita (`L2`).
fn borda_do_trecho(a: [i64; 2], b: [i64; 2], cw: i64, ch: i64) -> Option<Borda> {
    if a[0] == b[0] {
        if a[0] == 0 {
            return Some(Borda::L1);
        }
        if a[0] == cw {
            return Some(Borda::L2);
        }
    }
    if a[1] == b[1] {
        if a[1] == 0 {
            return Some(Borda::C1);
        }
        if a[1] == ch {
            return Some(Borda::C2);
        }
    }
    None
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn paginas_sao_o_teto_da_divisao_e_nunca_zero() {
        assert_eq!(paginas_para(0, 24), 1);
        assert_eq!(paginas_para(1, 24), 1);
        assert_eq!(paginas_para(24, 24), 1);
        assert_eq!(paginas_para(25, 24), 2);
        assert_eq!(paginas_para(48, 24), 2);
        assert_eq!(paginas_para(49, 24), 3);
        assert_eq!(paginas_para(5, 1), 5);
    }

    #[test]
    fn a4_3x8_padrao_tem_70_por_37() {
        let (l, a) = FormatoEtiqueta::a4_3x8().tamanho_da_etiqueta_mm();
        assert!((l - 70.0).abs() < 1e-9, "{l}");
        assert!((a - 36.9375).abs() < 1e-9, "{a}");
        assert_eq!(FormatoEtiqueta::a4_3x8().por_pagina(), 24);
    }
}

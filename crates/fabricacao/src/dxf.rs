//! DXF por peça: escritor ASCII próprio (sem biblioteca), só R12.
//!
//! # Arquivos
//!
//! Com `usinagem.arquivo_por = peca` (padrão) sai `dxf/<número>.dxf` (a face principal vista de
//! cima) para **cada número de peça** e, se alguma usinagem do verso vai à máquina,
//! `dxf/<número>_verso.dxf`: quem bipa o código de barras da etiqueta acha o programa, mesmo
//! com a lista agrupando peças iguais. Com `arquivo_por = grupo` o arquivo segue o agrupamento
//! da lista (`lista.agrupar_iguais`; peças de mesmo móvel, material, medidas, fitas, veio e
//! usinagens saem num arquivo só, com o **número da primeira peça do grupo**) e o `resumo.txt`
//! diz a quais outras peças ele vale. Toda peça tem o arquivo principal, mesmo sem usinagem
//! (só o contorno). Com `usinagem.contorno_no_verso = false` o verso não leva contorno.
//!
//! # Formato
//!
//! - DXF **R12** (`$ACADVER` = `AC1009`), ASCII, fim de linha **CRLF** (o mesmo da lista; é o
//!   que as máquinas em Windows esperam e todo leitor de DXF aceita), pares código/valor com o
//!   código alinhado à direita em 3 colunas, terminado em `EOF`. R2000 ainda **não** é
//!   suportado: o perfil com o DXF ligado e `R2000` é recusado na validação.
//! - Seções `HEADER` (`$ACADVER`, `$INSUNITS`, `$EXTMIN`, `$EXTMAX`), `TABLES` (`LTYPE` com
//!   `CONTINUOUS` e `LAYER` para cada camada usada, em ordem alfabética) e `ENTITIES`.
//!   `$INSUNITS` não existe no R12 original (nasce no R2000); fica porque os leitores atuais
//!   o entendem e os antigos ignoram a variável (4 = mm, 5 = cm, 1 = polegada).
//! - Números com ponto decimal, formato fixo e determinístico, até 3 casas em mm (4 em cm, 5 em
//!   polegada), sem zeros à direita mas sempre com ao menos uma casa (`100.0`, `37.5`).
//!   Unidade do perfil (`usinagem.unidade`), padrão mm.
//! - Z é sempre `0`, exceto no furo de borda (ver abaixo).
//!
//! # Origem e eixos
//!
//! A peça é desenhada no retângulo da medida em que a máquina a recebe (ver
//! [Momento](#momento-da-usinagem)). O perfil escolhe o canto da origem e o eixo do X
//! (`usinagem.origem`): X e Y são **distâncias a partir do canto**, X ao longo do lado dado em
//! `eixo_x` e Y ao longo do outro, sempre para dentro da peça. Com o padrão (canto inferior
//! esquerdo, X ao longo do comprimento) o desenho é a face principal vista de cima, como no
//! modelo. Nos outros cantos o desenho é fiel às coordenadas medidas a partir daquele canto,
//! o que pode espelhar a figura (a verificação `FB018` avisa quando espelha); é o que uma máquina
//! que lê "X a partir do canto" precisa.
//!
//! # Verso
//!
//! O modelo guarda as usinagens do verso com as mesmas coordenadas da face principal (peça
//! vista "através"). No `_verso.dxf` a peça é desenhada **como a máquina a vê depois de
//! virada**: com `usinagem.virar_em_torno_de = largura` (padrão, "página de livro") o
//! comprimento se espelha (`x' = comprimento - x`); com `comprimento` a largura se espelha
//! (`y' = largura - y`). Depois vale a mesma origem do perfil. O arquivo do verso leva o
//! contorno e as usinagens do verso; recorte atravessa a peça e sai só no arquivo principal
//! (cortado uma vez só).
//!
//! # Representação de cada usinagem
//!
//! | Usinagem | Entidade R12 | Camada (modelo do perfil) |
//! | --- | --- | --- |
//! | contorno | `POLYLINE` fechada de 4 vértices | `contorno` |
//! | recorte | `POLYLINE` fechada | `recorte` |
//! | rebaixo | `POLYLINE` fechada (o contorno do rebaixo) | `rebaixo` |
//! | rasgo, serra | `LINE` do eixo (de, até) | `rasgo` |
//! | rasgo, fresa | `POLYLINE` fechada: retângulo da largura do rasgo centrado no eixo, pontas retas | `rasgo` |
//! | furo de face | `CIRCLE` com o diâmetro | `furo_face` |
//! | furo de borda | `LINE` da borda da peça até o fundo do furo | `furo_borda` |
//!
//! O furo de borda é desenhado **de cima** como uma linha perpendicular à borda, que vai da
//! borda do contorno até o fundo do furo (o comprimento da linha é a profundidade a partir da
//! borda do DXF) e tem **Z igual à altura do eixo do furo na espessura**, contada a partir do
//! verso (a coordenada `y` da face da borda no modelo). Ele fica sempre no arquivo principal.
//! Rasgo e rebaixo só existem nas faces principal e verso; os de borda não são desenhados.
//!
//! # Alívio de canto (dogbone)
//!
//! Com `usinagem.alivio_de_canto` (raio da fresa) preenchido, cada canto **convexo para dentro**
//! da área removida de um rebaixo, recorte ou rasgo de fresa (polígono) ganha um `CIRCLE` do
//! diâmetro da fresa centrado no canto, na mesma camada da usinagem. A fresa arredonda o canto
//! interno pelo próprio raio; o círculo o deixa vivo, para a peça de encaixe entrar. Canto que
//! cai sobre o contorno da peça não recebe alívio (já está aberto), nem canto reentrante (em L).
//! Vazio (padrão) não desenha nada a mais.
//!
//! O nome da camada vem do modelo do perfil com as variáveis `{diametro}`, `{profundidade}`,
//! `{face}`, `{largura}` (do rasgo), `{altura}` (do eixo do furo de borda), `{ferramenta}` (`BROCA`, `SERRA` ou `FRESA`) e
//! `{passante}`. Em R12 o nome tem de ser válido (maiúsculas, até 31 caracteres): um nome
//! inválido para aquele valor é erro, nunca camada gravada errada. O furo escareado (de face
//! ou de borda) é o mesmo desenho do furo comum, só que na camada `camadas.furo_escareado`
//! do perfil (o DXF não tem como dizer "escareado" de outro jeito).
//!
//! # Momento da usinagem
//!
//! A profundidade de uma usinagem de borda é medida da face acabada, **com a fita**
//! (`modelo::usinagem`). Conforme `usinagem.momento`:
//!
//! - `antes_da_fita` (padrão): contorno na medida de corte (com a sobra), posições em
//!   coordenadas de corte e o furo de borda termina no mesmo ponto da peça pronta, então a
//!   profundidade desconta a fita **descontada** daquela borda (e soma a sobra, se a borda for
//!   L2 ou C2 e a peça tiver sobra): `p - fita descontada`. O nome da camada usa essa
//!   profundidade já descontada. Furo que não alcança a peça cortada (profundidade menor ou
//!   igual a zero) não vai ao DXF e o resumo avisa.
//!   A aresta inclinada do canto diagonal com fita desconta a fita como uma reta, quando a regra
//!   do perfil desconta (`BordaInclinada::descontada`): ela anda para dentro da peça e o recorte
//!   se desloca por essa espessura. Se o deslocamento não dá um contorno simples, o recorte sai
//!   sem o desconto e a verificação `FB017` avisa que a peça sai a espessura da fita a mais
//!   naquela borda (é preciso descontar no fornecedor). Vértices repetidos do contorno saem antes
//!   da conta.
//! - `depois_da_fita`: contorno na medida **final**, posições em coordenadas finais
//!   (somando de volta a fita descontada de L1 e C1) e profundidade igual à do projeto.
//!
//! # O que não vai ao DXF
//!
//! Quem decide é [`crate::plano_dxf::planejar`], a mesma função que as verificações leem, então
//! nada some sem aviso que peça ciência **antes** de exportar:
//!
//! - face que o perfil não usina (`faces_usinadas`) e furo de borda que a máquina não faz
//!   (`aceita_furo_de_borda = false`): operação de bancada, `FB006`; o `resumo.txt` lista a
//!   peça ("furo de bancada" para o furo de borda, "usinagem de bancada" para o resto);
//! - rasgo e rebaixo em borda, recorte quando a face principal não é usinada, furo de borda
//!   que não alcança a peça cortada e geometria degenerada: `FB013`;
//! - rasgo, rebaixo e recorte que passam do contorno de corte (o rasgo do fundo corre de ponta a
//!   ponta em medida final e, antes da fita, as pontas caem na fita): o plano os **recorta**
//!   pelo contorno (o eixo do rasgo preso ao contorno, o retângulo da fresa montado nele;
//!   polígonos por Sutherland-Hodgman) e o resumo traz uma observação. O que some inteiro no
//!   recorte é `FB013`;
//! - furo que sai do contorno de corte (círculo de face que não cabe, furo de borda fora da
//!   extensão da borda): `FB014`, erro que bloqueia a usinagem. Se mesmo assim o escritor for
//!   chamado, ele **não desenha** esse furo e registra a observação.
//!
//! `gerar_dxf` e `dxf_da_peca` não são públicos: não rodam as travas, só `exportar` as roda.
//! Os testes de integração os chamam por `fabricacao::para_testes`, módulo oculto.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use modelo::Face;

use crate::exportar::sanear_nome;
use crate::lista::{FIM_DE_LINHA, agrupar};
use crate::peca::PecaFabricacao;
use crate::perfil::{
    ArquivoPor, Canto, ConfigUsinagem, LadoDaPeca, Perfil, UnidadeDxf, Variaveis, VersaoDxf,
    renderizar_camada_para,
};
use crate::plano_corte::ChapaDoPlano;
use crate::plano_dxf::{
    Desenhada, Destino, Forma, Item, P, Quadro, furo_de_borda, planejar, ponto_na_chapa, quadro,
    um, variaveis_de_corte,
};

/// Os arquivos de uma peça.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DxfDaPeca {
    /// Face principal.
    pub principal: Vec<u8>,
    /// Verso, se alguma usinagem do verso vai à máquina.
    pub verso: Option<Vec<u8>>,
    /// Observações para o resumo (bancada, furo fora do contorno...), sem o número da peça.
    pub observacoes: Vec<String>,
}

/// Os arquivos `dxf/...` de uma exportação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaidaDxf {
    /// Caminho relativo (`dxf/<número>.dxf`) e conteúdo.
    pub arquivos: BTreeMap<String, Vec<u8>>,
    /// Linhas "- ..." da seção DXF do `resumo.txt`.
    pub linhas: Vec<String>,
}

enum Entidade {
    Polilinha {
        camada: String,
        pontos: Vec<P>,
    },
    Linha {
        camada: String,
        a: (i64, i64, i64),
        b: (i64, i64, i64),
    },
    Circulo {
        camada: String,
        centro: P,
        diametro: i64,
    },
}

const COR_CONTORNO: u32 = 7;

/// O que a peça precisa para virar um arquivo.
struct Desenho<'a> {
    cfg: &'a ConfigUsinagem,
    q: Quadro,
    verso: bool,
}

impl Desenho<'_> {
    /// Ponto do quadro da peça para o do DXF: espelho do verso e origem do perfil.
    fn saida(&self, (x, y): P) -> P {
        let (x, y) = if self.verso {
            match self.cfg.virar_em_torno_de {
                LadoDaPeca::Largura => (self.q.comp - x, y),
                LadoDaPeca::Comprimento => (x, self.q.larg - y),
            }
        } else {
            (x, y)
        };
        let direito = matches!(
            self.cfg.origem.canto,
            Canto::InferiorDireito | Canto::SuperiorDireito
        );
        let superior = matches!(
            self.cfg.origem.canto,
            Canto::SuperiorEsquerdo | Canto::SuperiorDireito
        );
        let a = if direito { self.q.comp - x } else { x };
        let b = if superior { self.q.larg - y } else { y };
        match self.cfg.origem.eixo_x {
            LadoDaPeca::Comprimento => (a, b),
            LadoDaPeca::Largura => (b, a),
        }
    }

    fn tamanho_de_saida(&self) -> P {
        match self.cfg.origem.eixo_x {
            LadoDaPeca::Comprimento => (self.q.comp, self.q.larg),
            LadoDaPeca::Largura => (self.q.larg, self.q.comp),
        }
    }
}

/// Texto de um número em micrômetros (`num / den`) na unidade do DXF (ver o módulo).
fn numero(unidade: UnidadeDxf, num: i64, den: i64) -> String {
    let (casas, u): (usize, i128) = match unidade {
        UnidadeDxf::Milimetro => (3, 1000),
        UnidadeDxf::Centimetro => (4, 10_000),
        UnidadeDxf::Polegada => (5, 25_400),
    };
    let escala = 10i128.pow(casas as u32);
    let n = i128::from(num) * escala;
    let d = i128::from(den) * u;
    let q = (n.abs() * 2 + d) / (2 * d);
    let sinal = if n < 0 && q != 0 { "-" } else { "" };
    let (inteiro, fracao) = (q / escala, q % escala);
    let f = format!("{fracao:0>casas$}");
    let f = f.trim_end_matches('0');
    format!("{sinal}{inteiro}.{}", if f.is_empty() { "0" } else { f })
}

struct Escritor {
    unidade: UnidadeDxf,
    texto: String,
}

impl Escritor {
    fn par(&mut self, codigo: u32, valor: &str) {
        let _ = write!(self.texto, "{codigo:>3}{FIM_DE_LINHA}{valor}{FIM_DE_LINHA}");
    }

    fn coord(&mut self, codigo: u32, valor: i64) {
        let v = numero(self.unidade, valor, 1);
        self.par(codigo, &v);
    }

    fn ponto(&mut self, base: u32, (x, y): P, z: i64) {
        self.coord(base, x);
        self.coord(base + 10, y);
        self.coord(base + 20, z);
    }
}

fn camada(
    cfg: &ConfigUsinagem,
    modelo: &str,
    v: &Variaveis,
    cor: u32,
    camadas: &mut BTreeMap<String, u32>,
) -> Result<String, String> {
    let nome = renderizar_camada_para(modelo, v, cfg.versao_dxf)?;
    camadas.entry(nome.clone()).or_insert(cor);
    Ok(nome)
}

fn escrever(
    unidade: UnidadeDxf,
    tamanho: P,
    camadas: &BTreeMap<String, u32>,
    entidades: &[Entidade],
) -> Vec<u8> {
    let mut e = Escritor {
        unidade,
        texto: String::new(),
    };
    e.par(0, "SECTION");
    e.par(2, "HEADER");
    e.par(9, "$ACADVER");
    e.par(1, "AC1009");
    e.par(9, "$INSUNITS");
    e.par(
        70,
        match unidade {
            UnidadeDxf::Milimetro => "4",
            UnidadeDxf::Centimetro => "5",
            UnidadeDxf::Polegada => "1",
        },
    );
    e.par(9, "$EXTMIN");
    e.ponto(10, (0, 0), 0);
    // O Z máximo é o da linha mais alta (furo de borda); sem linha, 0.
    let z_max = entidades
        .iter()
        .filter_map(|e| match e {
            Entidade::Linha { a, b, .. } => Some(a.2.max(b.2)),
            _ => None,
        })
        .fold(0, i64::max);
    e.par(9, "$EXTMAX");
    e.ponto(10, tamanho, z_max);
    e.par(0, "ENDSEC");
    e.par(0, "SECTION");
    e.par(2, "TABLES");
    e.par(0, "TABLE");
    e.par(2, "LTYPE");
    e.par(70, "1");
    e.par(0, "LTYPE");
    e.par(2, "CONTINUOUS");
    e.par(70, "0");
    e.par(3, "Solid line");
    e.par(72, "65");
    e.par(73, "0");
    e.par(40, "0.0");
    e.par(0, "ENDTAB");
    e.par(0, "TABLE");
    e.par(2, "LAYER");
    e.par(70, &camadas.len().to_string());
    for (nome, cor) in camadas {
        e.par(0, "LAYER");
        e.par(2, nome);
        e.par(70, "0");
        e.par(62, &cor.to_string());
        e.par(6, "CONTINUOUS");
    }
    e.par(0, "ENDTAB");
    e.par(0, "ENDSEC");
    e.par(0, "SECTION");
    e.par(2, "ENTITIES");
    for ent in entidades {
        match ent {
            Entidade::Polilinha { camada, pontos } => {
                e.par(0, "POLYLINE");
                e.par(8, camada);
                e.par(66, "1");
                e.ponto(10, (0, 0), 0);
                e.par(70, "1");
                for p in pontos {
                    e.par(0, "VERTEX");
                    e.par(8, camada);
                    e.ponto(10, *p, 0);
                }
                e.par(0, "SEQEND");
                e.par(8, camada);
            }
            Entidade::Linha { camada, a, b } => {
                e.par(0, "LINE");
                e.par(8, camada);
                e.ponto(10, (a.0, a.1), a.2);
                e.ponto(11, (b.0, b.1), b.2);
            }
            Entidade::Circulo {
                camada,
                centro,
                diametro,
            } => {
                e.par(0, "CIRCLE");
                e.par(8, camada);
                e.ponto(10, *centro, 0);
                let r = numero(unidade, *diametro, 2);
                e.par(40, &r);
            }
        }
    }
    e.par(0, "ENDSEC");
    e.par(0, "EOF");
    e.texto.into_bytes()
}

/// Gera o DXF principal (e o do verso, se houver) de uma peça. Erro: versão que o escritor não
/// grava ou nome de camada inválido para algum valor da peça.
///
/// Só desenha o que [`planejar`] manda desenhar e que cabe no contorno de corte; o que fica de
/// fora vira observação (e, antes de exportar, as verificações `FB006`, `FB013` e `FB014`).
pub(crate) fn dxf_da_peca(perfil: &Perfil, peca: &PecaFabricacao) -> Result<DxfDaPeca, String> {
    let cfg = &perfil.usinagem;
    if cfg.versao_dxf != VersaoDxf::R12 {
        return Err("R2000 ainda não suportado: use R12".to_owned());
    }
    let q = quadro(perfil, peca);
    let (comp, larg) = (q.comp, q.larg);
    let princ = Desenho {
        cfg,
        q: quadro(perfil, peca),
        verso: false,
    };
    let verso = Desenho {
        cfg,
        q: quadro(perfil, peca),
        verso: true,
    };
    let mut camadas_p: BTreeMap<String, u32> = BTreeMap::new();
    let mut camadas_v: BTreeMap<String, u32> = BTreeMap::new();
    let mut ents_p: Vec<Entidade> = Vec::new();
    let mut ents_v: Vec<Entidade> = Vec::new();
    let mut obs: Vec<String> = Vec::new();
    let mut furos_de_bancada = 0usize;
    let mut outras_de_bancada = 0usize;

    let retangulo = [(0, 0), (comp, 0), (comp, larg), (0, larg)];
    for (d, face, camadas, ents) in [
        (&princ, Face::Principal, &mut camadas_p, &mut ents_p),
        (&verso, Face::Verso, &mut camadas_v, &mut ents_v),
    ] {
        if face == Face::Verso && !cfg.contorno_no_verso {
            continue;
        }
        let v = variaveis_de_corte(&d.q, face);
        ents.push(Entidade::Polilinha {
            camada: camada(cfg, &cfg.camadas.contorno, &v, COR_CONTORNO, camadas)?,
            pontos: retangulo.iter().map(|p| d.saida(*p)).collect(),
        });
    }

    for item in planejar(perfil, peca) {
        match item.destino {
            Destino::Omite(motivo) => {
                if motivo.e_de_bancada() && furo_de_borda(item.usinagem) {
                    furos_de_bancada += 1;
                } else if motivo.e_de_bancada() {
                    outras_de_bancada += 1;
                } else {
                    obs.push(format!("{}: fora do DXF", motivo.texto()));
                }
            }
            Destino::Desenha(desenhada) => {
                if let Some(fora) = &desenhada.fora_do_contorno {
                    obs.push(format!("{fora}: fora do DXF"));
                    continue;
                }
                if let Some(recortada) = &desenhada.recortada {
                    obs.push(recortada.clone());
                }
                let (d, camadas, ents) = if desenhada.verso {
                    (&verso, &mut camadas_v, &mut ents_v)
                } else {
                    (&princ, &mut camadas_p, &mut ents_p)
                };
                entidades_da_usinagem(
                    cfg,
                    &desenhada,
                    (d.q.comp, d.q.larg),
                    &|p| d.saida(p),
                    camadas,
                    ents,
                )?;
            }
        }
    }
    if furos_de_bancada > 0 {
        obs.push(format!(
            "furo de bancada: {furos_de_bancada} furo(s) de borda fora do DXF (a máquina do perfil não faz furo de borda ou não usina a borda)"
        ));
    }
    if outras_de_bancada > 0 {
        obs.push(format!(
            "usinagem de bancada: {outras_de_bancada} usinagem(ns) fora do DXF (face que a máquina do perfil não usina)"
        ));
    }
    let unidade = cfg.unidade;
    let principal = escrever(unidade, princ.tamanho_de_saida(), &camadas_p, &ents_p);
    // Sem usinagem no verso (só o contorno, se ele for escrito) = nada a usinar lá.
    let so_contorno = usize::from(cfg.contorno_no_verso);
    let verso_bytes = (ents_v.len() > so_contorno)
        .then(|| escrever(unidade, verso.tamanho_de_saida(), &camadas_v, &ents_v));
    Ok(DxfDaPeca {
        principal,
        verso: verso_bytes,
        observacoes: obs,
    })
}

/// Cantos de alívio (dogbone) de uma área removida, polígono fechado em `pontos`: os vértices
/// convexos para dentro dela (o mesmo sentido da área do polígono) que não estão sobre o
/// contorno da peça (`comp` x `larg`). Canto sobre a borda da peça já está aberto para fora, e
/// um polígono sem área não tem canto.
fn cantos_de_alivio(pontos: &[P], comp: i64, larg: i64) -> Vec<P> {
    let n = pontos.len();
    if n < 3 {
        return Vec::new();
    }
    let cruz = |a: P, b: P, c: P| {
        i128::from(b.0 - a.0) * i128::from(c.1 - b.1)
            - i128::from(b.1 - a.1) * i128::from(c.0 - b.0)
    };
    let area2: i128 = (0..n)
        .map(|i| {
            let (a, b) = (pontos[i], pontos[(i + 1) % n]);
            i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1)
        })
        .sum();
    if area2 == 0 {
        return Vec::new();
    }
    (0..n)
        .filter_map(|i| {
            let (a, b, c) = (pontos[(i + n - 1) % n], pontos[i], pontos[(i + 1) % n]);
            let sobre_o_contorno = b.0 <= 0 || b.0 >= comp || b.1 <= 0 || b.1 >= larg;
            (cruz(a, b, c).signum() == area2.signum() && !sobre_o_contorno).then_some(b)
        })
        .collect()
}

/// A entidade R12 de uma usinagem decidida por [`planejar`]. `ponto` leva cada ponto do quadro da
/// peça para o desenho (o do arquivo da peça ou o da chapa).
fn entidade(
    cfg: &ConfigUsinagem,
    u: &Desenhada,
    camadas: &mut BTreeMap<String, u32>,
    ponto: &dyn Fn(P) -> P,
) -> Result<Entidade, String> {
    let nome = camada(
        cfg,
        u.camada.modelo(&cfg.camadas),
        &u.variaveis,
        u.camada.cor(),
        camadas,
    )?;
    Ok(match &u.forma {
        Forma::Circulo { centro, diametro } => Entidade::Circulo {
            camada: nome,
            centro: ponto(*centro),
            diametro: *diametro,
        },
        Forma::Linha { a, b, z } => {
            let (a, b) = (ponto(*a), ponto(*b));
            Entidade::Linha {
                camada: nome,
                a: (a.0, a.1, *z),
                b: (b.0, b.1, *z),
            }
        }
        Forma::Poligono(pontos) => Entidade::Polilinha {
            camada: nome,
            pontos: pontos.iter().map(|p| ponto(*p)).collect(),
        },
    })
}

/// As entidades de uma usinagem: a própria e, se for polígono com alívio de canto, um círculo por
/// canto (ver o módulo). Usada pelo DXF da peça e pelo DXF da chapa (só muda `ponto`).
fn entidades_da_usinagem(
    cfg: &ConfigUsinagem,
    u: &Desenhada,
    (comp, larg): (i64, i64),
    ponto: &dyn Fn(P) -> P,
    camadas: &mut BTreeMap<String, u32>,
    ents: &mut Vec<Entidade>,
) -> Result<(), String> {
    ents.push(entidade(cfg, u, camadas, ponto)?);
    if let (Some(raio), Forma::Poligono(pontos)) = (cfg.alivio_de_canto, &u.forma) {
        for centro in cantos_de_alivio(pontos, comp, larg) {
            let alivio = Desenhada {
                forma: Forma::Circulo {
                    centro,
                    diametro: 2 * i64::from(raio.um()),
                },
                ..u.clone()
            };
            ents.push(entidade(cfg, &alivio, camadas, ponto)?);
        }
    }
    Ok(())
}

/// Nome do DXF da chapa de índice `indice` (de 0), na ordem do plano: `chapas/chapa-01.dxf`.
/// Dois dígitos no mínimo.
pub(crate) fn nome_do_arquivo_da_chapa(indice: usize) -> String {
    format!("chapas/chapa-{:02}.dxf", indice + 1)
}

/// O DXF de uma chapa inteira do arranjo livre, vista de cima com a face principal das peças para
/// cima. Coordenadas da chapa (origem no canto inferior esquerdo da chapa, ver
/// [`ponto_na_chapa`]): cada peça leva o contorno e as usinagens da face principal que o DXF da
/// peça também leva, com o alívio de canto. Fora ficam o verso e o furo de borda, que se fazem
/// depois do corte (`FB019`). `usinagem.origem` não se aplica à chapa (o espelho do perfil é da
/// peça). `$EXTMIN` é 0,0 e `$EXTMAX` é o tamanho da chapa.
pub(crate) fn dxf_da_chapa(
    perfil: &Perfil,
    chapa: &ChapaDoPlano,
    pecas: &[PecaFabricacao],
) -> Result<Vec<u8>, String> {
    let cfg = &perfil.usinagem;
    if cfg.versao_dxf != VersaoDxf::R12 {
        return Err("R2000 ainda não suportado: use R12".to_owned());
    }
    let mut camadas: BTreeMap<String, u32> = BTreeMap::new();
    let mut ents: Vec<Entidade> = Vec::new();
    for pos in &chapa.pecas {
        let peca = pecas
            .get(pos.indice)
            .ok_or_else(|| format!("peça {} não encontrada no projeto", pos.numero))?;
        let q = quadro(perfil, peca);
        let ponto = |p: P| ponto_na_chapa(&q, pos, chapa.refilo, p);
        let retangulo = [(0, 0), (q.comp, 0), (q.comp, q.larg), (0, q.larg)];
        let v = variaveis_de_corte(&q, Face::Principal);
        ents.push(Entidade::Polilinha {
            camada: camada(cfg, &cfg.camadas.contorno, &v, COR_CONTORNO, &mut camadas)?,
            pontos: retangulo.iter().map(|p| ponto(*p)).collect(),
        });
        for Item { usinagem, destino } in planejar(perfil, peca) {
            let Destino::Desenha(desenhada) = destino else {
                continue;
            };
            if desenhada.verso || desenhada.fora_do_contorno.is_some() || furo_de_borda(usinagem) {
                continue;
            }
            entidades_da_usinagem(
                cfg,
                &desenhada,
                (q.comp, q.larg),
                &ponto,
                &mut camadas,
                &mut ents,
            )?;
        }
    }
    let tamanho = (um(chapa.comprimento), um(chapa.largura));
    Ok(escrever(cfg.unidade, tamanho, &camadas, &ents))
}

/// Os DXF de todas as chapas do plano, por nome (`chapas/chapa-NN.dxf`). Erro = o da primeira
/// chapa que não sai (versão, nome de camada), com o número da chapa.
pub(crate) fn gerar_dxf_chapas(
    perfil: &Perfil,
    chapas: &[ChapaDoPlano],
    pecas: &[PecaFabricacao],
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut arquivos = BTreeMap::new();
    for (i, chapa) in chapas.iter().enumerate() {
        let bytes =
            dxf_da_chapa(perfil, chapa, pecas).map_err(|e| format!("chapa {}: {e}", i + 1))?;
        arquivos.insert(nome_do_arquivo_da_chapa(i), bytes);
    }
    Ok(arquivos)
}

/// Gera os `dxf/...` de todas as peças: um arquivo por peça diferente (ver o módulo).
///
/// Não confere as travas (`FB004`, `FB005`, `FB009`, `FB013`, `FB014`...): só [`crate::exportar`]
/// as roda antes, por isso a função não é pública.
pub(crate) fn gerar_dxf(perfil: &Perfil, pecas: &[PecaFabricacao]) -> Result<SaidaDxf, String> {
    let mut arquivos = BTreeMap::new();
    let mut linhas = Vec::new();
    // `arquivo_por = peca` (padrão): um arquivo para cada número de peça, mesmo com a lista
    // agrupada; `grupo`: um por grupo da lista.
    let por_grupo = perfil.usinagem.arquivo_por == ArquivoPor::Grupo && perfil.lista.agrupar_iguais;
    for grupo in agrupar(pecas, por_grupo) {
        let numero = grupo.primeira.numero.as_str();
        let d = dxf_da_peca(perfil, grupo.primeira)
            .map_err(|e| format!("peça {numero} ({}): {e}", grupo.primeira.nome))?;
        let nome = sanear_nome(numero);
        arquivos.insert(format!("dxf/{nome}.dxf"), d.principal);
        if let Some(verso) = d.verso {
            arquivos.insert(format!("dxf/{nome}_verso.dxf"), verso);
        }
        if grupo.numeros.len() > 1 {
            linhas.push(format!(
                "- {numero}: o arquivo vale também para {}",
                grupo.numeros[1..].join(", ")
            ));
        }
        for o in d.observacoes {
            linhas.push(format!("- {}: {o}", grupo.numeros.join(", ")));
        }
    }
    Ok(SaidaDxf { arquivos, linhas })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::perfil::perfis_de_fabrica;
    use crate::testes_comuns::Cena;
    use modelo::{Medida, Usinagem};

    /// Cena com uma chapa de 700 x 500 x 18 com as usinagens dadas, e um perfil de chapas (nesting
    /// com fresa de 6 mm, sem folga, DXF por chapa ligado e todas as faces usinadas).
    fn cena_de_chapas(usinagens: Vec<Usinagem>) -> (crate::testes_comuns::Cena, Perfil) {
        let mut c = crate::testes_comuns::cena();
        let mut chapa = c.chapa(1, 700.0, 500.0, 18.0, modelo::Fitas::default());
        chapa.usinagens = usinagens;
        c.inserir(chapa);
        let mut perfil = perfis_de_fabrica().remove(2);
        perfil.usinagem.faces_usinadas = Face::TODAS.to_vec();
        perfil.usinagem.aceita_furo_de_borda = true;
        perfil.plano.nesting = Some(crate::perfil::ConfigNesting {
            diametro_da_fresa: Some(Medida::de_mm(6.0).expect("medida")),
            folga: Medida::ZERO,
        });
        perfil.identificacao.saidas.chapas = true;
        (c, perfil)
    }

    fn furo_em(face: Face, x: f64, y: f64) -> Usinagem {
        Usinagem::Furo {
            face,
            x: Medida::de_mm(x).expect("medida"),
            y: Medida::de_mm(y).expect("medida"),
            diametro: Medida::de_mm(8.0).expect("medida"),
            profundidade: Medida::de_mm(10.0).expect("medida"),
            passante: false,
            escareado: false,
            origem: modelo::OrigemUsinagem::Manual,
        }
    }

    #[test]
    fn chapa_leva_a_face_principal_e_deixa_o_verso_e_o_furo_de_borda_de_fora() {
        let (c, perfil) = cena_de_chapas(vec![
            furo_em(Face::Principal, 100.0, 100.0),
            furo_em(Face::Verso, 200.0, 100.0),
            furo_em(Face::C1, 300.0, 9.0),
        ]);
        let pecas = crate::peca::pecas_do_projeto(&c.projeto, &perfil);
        let plano = crate::plano_corte::planejar(&c.projeto, &perfil, &pecas).expect("plano");
        let arquivos = gerar_dxf_chapas(&perfil, &plano.chapas, &pecas).expect("chapas");
        let texto = String::from_utf8(arquivos["chapas/chapa-01.dxf"].clone()).expect("texto");
        assert_eq!(
            texto.matches("CIRCLE").count(),
            1,
            "só o furo da face principal"
        );
        assert_eq!(
            texto.matches("  0\r\nLINE\r\n").count(),
            0,
            "o furo de borda fica de fora"
        );
        assert_eq!(
            texto.matches("  0\r\nPOLYLINE\r\n").count(),
            1,
            "um contorno"
        );
        // EXTMAX é o tamanho da chapa inteira do cadastro (2750 x 1850), não o da peça.
        assert!(
            texto.contains(" 10\r\n2750.0\r\n 20\r\n1850.0\r\n"),
            "{texto}"
        );
    }

    /// Pares (código, valor) de um DXF de texto (um por linha, CRLF).
    fn pares(texto: &str) -> Vec<(String, String)> {
        let linhas: Vec<&str> = texto.split("\r\n").collect();
        linhas
            .chunks(2)
            .map(|p| {
                (
                    p[0].trim().to_owned(),
                    p.get(1).copied().unwrap_or("").to_owned(),
                )
            })
            .collect()
    }

    /// Centros dos CIRCLE de um DXF de texto.
    fn centros(texto: &str) -> Vec<(f64, f64)> {
        let pares = pares(texto);
        let mut saida = Vec::new();
        let mut i = 0;
        while i < pares.len() {
            if pares[i] != ("0".to_owned(), "CIRCLE".to_owned()) {
                i += 1;
                continue;
            }
            let (mut x, mut y) = (f64::NAN, f64::NAN);
            let mut j = i + 1;
            while j < pares.len() && pares[j].0 != "0" {
                match pares[j].0.as_str() {
                    "10" => x = pares[j].1.parse().unwrap_or(f64::NAN),
                    "20" => y = pares[j].1.parse().unwrap_or(f64::NAN),
                    _ => {}
                }
                j += 1;
            }
            saida.push((x, y));
            i = j;
        }
        saida
    }

    #[test]
    fn peca_girada_com_fita_leva_o_furo_no_lugar_da_chapa() {
        use crate::plano_corte::planejar;
        use crate::testes_comuns::{cena, chapa_mat};
        use modelo::{Fitas, TipoMaterial};
        // Chapa com veio: a peça com veio na largura entra girada. Fita na L1 (o comprimento
        // desconta 1 mm), para o furo ficar em coordenadas de corte e a conta da fita valer.
        let mut c = cena();
        let mut material = chapa_mat("Carvalho", 18.0);
        if let TipoMaterial::Chapa { tem_veio, .. } = &mut material.tipo {
            *tem_veio = true;
        }
        let mat = c.inserir(material);
        let mut chapa = c.chapa(
            1,
            700.0,
            500.0,
            18.0,
            Fitas {
                c1: None,
                c2: None,
                l1: Some(c.fita1),
                l2: None,
            },
        );
        chapa.material = mat;
        chapa.veio = modelo::Veio::Largura;
        chapa.usinagens = vec![Cena::furo(100.0, 120.0, 8.0, 10.0)];
        c.inserir(chapa);
        let mut perfil = perfis_de_fabrica().remove(2);
        perfil.usinagem.faces_usinadas = Face::TODAS.to_vec();
        perfil.plano.nesting = Some(crate::perfil::ConfigNesting {
            diametro_da_fresa: Some(Medida::de_mm(6.0).expect("medida")),
            folga: Medida::ZERO,
        });
        perfil.identificacao.saidas.chapas = true;
        let pecas = crate::peca::pecas_do_projeto(&c.projeto, &perfil);
        let plano = planejar(&c.projeto, &perfil, &pecas).expect("plano");
        let pos = plano.chapas[0].pecas[0].clone();
        assert!(pos.girada, "veio na largura põe a peça girada");
        let peca_txt = String::from_utf8(dxf_da_peca(&perfil, &pecas[0]).expect("peça").principal)
            .expect("texto");
        let chapa_txt = String::from_utf8(gerar_dxf_chapas(&perfil, &plano.chapas, &pecas).expect("chapas")
            ["chapas/chapa-01.dxf"]
            .clone())
        .expect("texto");
        let (furo_peca, furo_chapa) = (centros(&peca_txt), centros(&chapa_txt));
        assert_eq!(furo_peca.len(), 1, "{peca_txt}");
        // Girada: (largura - y, x) do quadro, mais a posição e o refilo da chapa.
        let refilo = plano.chapas[0].refilo.mm();
        let larg = pecas[0].largura_corte.mm();
        let (cx, cy) = furo_peca[0];
        let esperado = (larg - cy + pos.x.mm() + refilo, cx + pos.y.mm() + refilo);
        assert!(
            furo_chapa
                .iter()
                .any(|f| (f.0 - esperado.0).abs() < 1e-6 && (f.1 - esperado.1).abs() < 1e-6),
            "esperado {esperado:?} em {furo_chapa:?}"
        );
    }

    #[test]
    fn furo_que_sai_do_contorno_nao_vai_a_chapa_e_o_bom_da_mesma_peca_vai() {
        // Segunda defesa (o FB014 bloqueia antes de chegar aqui): o furo que sai do contorno de
        // corte furaria a peça vizinha na chapa arranjada, então não é desenhado. O furo bom da
        // mesma peça segue.
        let (c, perfil) = cena_de_chapas(vec![
            furo_em(Face::Principal, 100.0, 100.0),
            furo_em(Face::Principal, 2.0, 200.0),
        ]);
        let pecas = crate::peca::pecas_do_projeto(&c.projeto, &perfil);
        let plano = crate::plano_corte::planejar(&c.projeto, &perfil, &pecas).expect("plano");
        let arquivos = gerar_dxf_chapas(&perfil, &plano.chapas, &pecas).expect("chapas");
        let texto = String::from_utf8(arquivos["chapas/chapa-01.dxf"].clone()).expect("texto");
        let furos = centros(&texto);
        assert_eq!(furos.len(), 1, "{furos:?}");
        assert!(
            furos[0].0 > 50.0,
            "o furo que sobrou é o de x = 100: {furos:?}"
        );
    }

    #[test]
    fn numeros_em_formato_fixo() {
        let mm = UnidadeDxf::Milimetro;
        assert_eq!(numero(mm, 100_000, 1), "100.0");
        assert_eq!(numero(mm, 37_500, 1), "37.5");
        assert_eq!(numero(mm, 12_345, 1), "12.345");
        assert_eq!(numero(mm, -1_050, 1), "-1.05");
        assert_eq!(numero(mm, 0, 1), "0.0");
        assert_eq!(numero(mm, 35_000, 2), "17.5");
        assert_eq!(numero(mm, 1, 2), "0.001");
        assert_eq!(numero(UnidadeDxf::Centimetro, 25_000, 1), "2.5");
        assert_eq!(numero(UnidadeDxf::Polegada, 25_400, 1), "1.0");
        assert_eq!(numero(UnidadeDxf::Polegada, 12_700, 1), "0.5");
    }
}

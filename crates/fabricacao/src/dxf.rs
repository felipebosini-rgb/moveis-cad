//! DXF por peça: escritor ASCII próprio (sem biblioteca), só R12.
//!
//! # Arquivos
//!
//! Para cada peça **diferente** sai `dxf/<número>.dxf` (a face principal vista de cima) e, se
//! alguma usinagem do verso vai à máquina, `dxf/<número>_verso.dxf`. Peças iguais seguem o
//! mesmo agrupamento da lista (`lista.agrupar_iguais` do perfil; com o agrupamento ligado,
//! peças de mesmo móvel, material, medidas, fitas, veio e usinagens saem num arquivo só): o
//! arquivo leva o **número da primeira peça do grupo** e o `resumo.txt` diz a quais outras
//! peças ele vale. Toda peça tem o arquivo principal, mesmo sem usinagem (só o contorno).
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
//! o que pode espelhar a figura; é o que uma máquina que lê "X a partir do canto" precisa.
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
//! O nome da camada vem do modelo do perfil com as variáveis `{diametro}`, `{profundidade}`,
//! `{face}`, `{largura}` (do rasgo), `{ferramenta}` (`BROCA`, `SERRA` ou `FRESA`) e
//! `{passante}`. Em R12 o nome tem de ser válido (maiúsculas, até 31 caracteres): um nome
//! inválido para aquele valor é erro, nunca camada gravada errada. Escareado não tem
//! representação própria.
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
//! - `depois_da_fita`: contorno na medida **final**, posições em coordenadas finais
//!   (somando de volta a fita descontada de L1 e C1) e profundidade igual à do projeto.
//!
//! # O que não vai ao DXF
//!
//! Operação em face que o perfil não usina (`faces_usinadas`) e furo de borda que a máquina
//! não faz (`aceita_furo_de_borda = false`) ficam de fora e o `resumo.txt` lista a peça: "furo
//! de bancada" para o furo de borda recusado, "usinagem de bancada" para o resto.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use modelo::{Face, Ponto2, Usinagem};

use crate::exportar::sanear_nome;
use crate::lista::{FIM_DE_LINHA, agrupar};
use crate::peca::PecaFabricacao;
use crate::perfil::{
    Canto, ConfigUsinagem, FerramentaRasgo, LadoDaPeca, MomentoDaUsinagem, Perfil, UnidadeDxf,
    Variaveis, VersaoDxf, renderizar_camada_para,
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

type P = (i64, i64);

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

/// Medidas e deslocamentos do quadro em que a peça é desenhada (ver o módulo).
struct Quadro {
    /// Tamanho do retângulo do DXF, em micrômetros.
    comp: i64,
    larg: i64,
    /// Soma às coordenadas de corte para chegar ao quadro (`depois_da_fita`).
    soma: P,
    /// Soma às coordenadas finais (com fita) para chegar ao quadro (`antes_da_fita`).
    desl: P,
    final_: P,
}

fn um(m: modelo::Medida) -> i64 {
    i64::from(m.um())
}

fn quadro(perfil: &Perfil, peca: &PecaFabricacao) -> Quadro {
    use modelo::Borda::{C1, L1};
    let (dl1, dc1) = (um(peca.fitas.descontada(L1)), um(peca.fitas.descontada(C1)));
    let final_ = (um(peca.comprimento_final), um(peca.largura_final));
    match perfil.usinagem.momento {
        MomentoDaUsinagem::AntesDaFita => Quadro {
            comp: um(peca.comprimento_corte),
            larg: um(peca.largura_corte),
            soma: (0, 0),
            desl: (-dl1, -dc1),
            final_,
        },
        MomentoDaUsinagem::DepoisDaFita => Quadro {
            comp: final_.0,
            larg: final_.1,
            soma: (dl1, dc1),
            desl: (0, 0),
            final_,
        },
    }
}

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
    e.par(9, "$EXTMAX");
    e.ponto(10, tamanho, 0);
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

const COR_CONTORNO: u32 = 7;
const COR_FURO: u32 = 1;
const COR_FURO_BORDA: u32 = 5;
const COR_RASGO: u32 = 3;
const COR_REBAIXO: u32 = 4;
const COR_RECORTE: u32 = 6;

#[derive(Default)]
struct Contagem {
    furo_de_borda_bancada: usize,
    outras_bancada: usize,
}

/// Retângulo do rasgo de fresa: largura `largura` centrada no eixo `de`..`ate`, pontas retas.
fn retangulo_do_rasgo(de: P, ate: P, largura: i64) -> Vec<P> {
    let (dx, dy) = ((ate.0 - de.0) as f64, (ate.1 - de.1) as f64);
    let comprimento = dx.hypot(dy);
    let metade = largura as f64 / 2.0;
    let (nx, ny) = (-dy / comprimento * metade, dx / comprimento * metade);
    let (nx, ny) = (nx.round() as i64, ny.round() as i64);
    vec![
        (de.0 + nx, de.1 + ny),
        (ate.0 + nx, ate.1 + ny),
        (ate.0 - nx, ate.1 - ny),
        (de.0 - nx, de.1 - ny),
    ]
}

/// Gera o DXF principal (e o do verso, se houver) de uma peça. Erro: versão que o escritor não
/// grava ou nome de camada inválido para algum valor da peça.
pub fn dxf_da_peca(perfil: &Perfil, peca: &PecaFabricacao) -> Result<DxfDaPeca, String> {
    let cfg = &perfil.usinagem;
    if cfg.versao_dxf != VersaoDxf::R12 {
        return Err("R2000 ainda não suportado: use R12".to_owned());
    }
    let q = quadro(perfil, peca);
    let (comp, larg) = (q.comp, q.larg);
    let mut camadas_p: BTreeMap<String, u32> = BTreeMap::new();
    let mut camadas_v: BTreeMap<String, u32> = BTreeMap::new();
    let mut ents_p: Vec<Entidade> = Vec::new();
    let mut ents_v: Vec<Entidade> = Vec::new();
    let mut obs: Vec<String> = Vec::new();
    let mut conta = Contagem::default();
    let usina = |f: Face| cfg.faces_usinadas.contains(&f);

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
    let retangulo = [(0, 0), (comp, 0), (comp, larg), (0, larg)];
    let contorno = |d: &Desenho<'_>,
                    face: Face,
                    camadas: &mut BTreeMap<String, u32>|
     -> Result<Entidade, String> {
        let v = Variaveis {
            face: Some(face),
            ..Variaveis::default()
        };
        Ok(Entidade::Polilinha {
            camada: camada(cfg, &cfg.camadas.contorno, &v, COR_CONTORNO, camadas)?,
            pontos: retangulo.iter().map(|p| d.saida(*p)).collect(),
        })
    };
    ents_p.push(contorno(&princ, Face::Principal, &mut camadas_p)?);
    ents_v.push(contorno(&verso, Face::Verso, &mut camadas_v)?);
    let dentro = |p: P| p.0 >= 0 && p.0 <= comp && p.1 >= 0 && p.1 <= larg;

    for u in &peca.usinagens {
        match u {
            Usinagem::Furo {
                face,
                x,
                y,
                diametro,
                profundidade,
                passante,
                ..
            } if face.borda().is_none() => {
                if !usina(*face) {
                    conta.outras_bancada += 1;
                    continue;
                }
                let d = if *face == Face::Verso { &verso } else { &princ };
                let (camadas, ents) = if *face == Face::Verso {
                    (&mut camadas_v, &mut ents_v)
                } else {
                    (&mut camadas_p, &mut ents_p)
                };
                let p = (um(*x) + q.soma.0, um(*y) + q.soma.1);
                if !dentro(p) {
                    obs.push(format!(
                        "furo de {} mm na face {:?} fora do contorno da peça (x {}, y {})",
                        numero(UnidadeDxf::Milimetro, um(*diametro), 1),
                        face,
                        numero(UnidadeDxf::Milimetro, p.0, 1),
                        numero(UnidadeDxf::Milimetro, p.1, 1)
                    ));
                }
                let v = Variaveis {
                    diametro: Some(*diametro),
                    profundidade: Some(*profundidade),
                    face: Some(*face),
                    passante: Some(*passante),
                    ferramenta: Some("BROCA".to_owned()),
                    ..Variaveis::default()
                };
                ents.push(Entidade::Circulo {
                    camada: camada(cfg, &cfg.camadas.furo_face, &v, COR_FURO, camadas)?,
                    centro: d.saida(p),
                    diametro: um(*diametro),
                });
            }
            Usinagem::Furo {
                face,
                x,
                y,
                diametro,
                profundidade,
                passante,
                ..
            } => {
                if !(usina(*face) && cfg.aceita_furo_de_borda) {
                    conta.furo_de_borda_bancada += 1;
                    continue;
                }
                let prof = um(*profundidade);
                let ao_longo = um(*x);
                // Linha da borda do contorno até o fundo do furo, no quadro da peça; o fundo
                // fica onde a peça pronta o põe (`final - p`, ou `p` em L1 e C1), então a
                // profundidade no DXF é a distância da borda do DXF até ele.
                let (inicio, fim, extensao, ao_longo_p, prof_dxf) = match face {
                    Face::C1 | Face::C2 => {
                        let xp = ao_longo + q.soma.0;
                        let (y0, yf) = if *face == Face::C1 {
                            (0, prof + q.desl.1)
                        } else {
                            (larg, q.final_.1 - prof + q.desl.1)
                        };
                        ((xp, y0), (xp, yf), comp, xp, (yf - y0).abs())
                    }
                    _ => {
                        let yp = ao_longo + q.soma.1;
                        let (x0, xf) = if *face == Face::L1 {
                            (0, prof + q.desl.0)
                        } else {
                            (comp, q.final_.0 - prof + q.desl.0)
                        };
                        ((x0, yp), (xf, yp), larg, yp, (xf - x0).abs())
                    }
                };
                // Fundo além da borda do DXF (para fora da peça) = não alcança a peça.
                let alcanca = match face {
                    Face::C1 => fim.1 > 0,
                    Face::C2 => fim.1 < larg,
                    Face::L1 => fim.0 > 0,
                    _ => fim.0 < comp,
                };
                if !alcanca {
                    obs.push(format!(
                        "furo de borda {face:?} não alcança a peça no DXF (a fita descontada é maior que a profundidade): fora do DXF"
                    ));
                    continue;
                }
                if ao_longo_p < 0 || ao_longo_p > extensao {
                    obs.push(format!(
                        "furo de borda {face:?} fora do contorno da peça: desenhado mesmo assim"
                    ));
                }
                let v = Variaveis {
                    diametro: Some(*diametro),
                    profundidade: Some(modelo::Medida::de_um(
                        i32::try_from(prof_dxf).unwrap_or(i32::MAX),
                    )),
                    face: Some(*face),
                    passante: Some(*passante),
                    ferramenta: Some("BROCA".to_owned()),
                    ..Variaveis::default()
                };
                let z = um(*y);
                let (a, b) = (princ.saida(inicio), princ.saida(fim));
                ents_p.push(Entidade::Linha {
                    camada: camada(
                        cfg,
                        &cfg.camadas.furo_borda,
                        &v,
                        COR_FURO_BORDA,
                        &mut camadas_p,
                    )?,
                    a: (a.0, a.1, z),
                    b: (b.0, b.1, z),
                });
            }
            Usinagem::Rasgo {
                face,
                de,
                ate,
                largura,
                profundidade,
                ..
            } => {
                if face.borda().is_some() || !usina(*face) {
                    conta.outras_bancada += 1;
                    continue;
                }
                let (d, camadas, ents) = if *face == Face::Verso {
                    (&verso, &mut camadas_v, &mut ents_v)
                } else {
                    (&princ, &mut camadas_p, &mut ents_p)
                };
                let pt = |p: &Ponto2| (um(p.x) + q.soma.0, um(p.y) + q.soma.1);
                let (de, ate) = (pt(de), pt(ate));
                if de == ate {
                    obs.push("rasgo sem comprimento: fora do DXF".to_owned());
                    continue;
                }
                let ferramenta = match cfg.rasgo {
                    FerramentaRasgo::Serra => "SERRA",
                    FerramentaRasgo::Fresa => "FRESA",
                };
                let v = Variaveis {
                    profundidade: Some(*profundidade),
                    face: Some(*face),
                    largura: Some(*largura),
                    ferramenta: Some(ferramenta.to_owned()),
                    ..Variaveis::default()
                };
                let nome = camada(cfg, &cfg.camadas.rasgo, &v, COR_RASGO, camadas)?;
                ents.push(match cfg.rasgo {
                    FerramentaRasgo::Serra => {
                        let (a, b) = (d.saida(de), d.saida(ate));
                        Entidade::Linha {
                            camada: nome,
                            a: (a.0, a.1, 0),
                            b: (b.0, b.1, 0),
                        }
                    }
                    FerramentaRasgo::Fresa => Entidade::Polilinha {
                        camada: nome,
                        pontos: retangulo_do_rasgo(de, ate, um(*largura))
                            .into_iter()
                            .map(|p| d.saida(p))
                            .collect(),
                    },
                });
            }
            Usinagem::Rebaixo {
                face,
                contorno,
                profundidade,
                ..
            } => {
                if face.borda().is_some() || !usina(*face) || contorno.len() < 3 {
                    conta.outras_bancada += 1;
                    continue;
                }
                let (d, camadas, ents) = if *face == Face::Verso {
                    (&verso, &mut camadas_v, &mut ents_v)
                } else {
                    (&princ, &mut camadas_p, &mut ents_p)
                };
                let v = Variaveis {
                    profundidade: Some(*profundidade),
                    face: Some(*face),
                    ferramenta: Some("FRESA".to_owned()),
                    ..Variaveis::default()
                };
                ents.push(Entidade::Polilinha {
                    camada: camada(cfg, &cfg.camadas.rebaixo, &v, COR_REBAIXO, camadas)?,
                    pontos: contorno
                        .iter()
                        .map(|p| d.saida((um(p.x) + q.soma.0, um(p.y) + q.soma.1)))
                        .collect(),
                });
            }
            Usinagem::Recorte { contorno, .. } => {
                if !usina(Face::Principal) || contorno.len() < 3 {
                    conta.outras_bancada += 1;
                    continue;
                }
                let v = Variaveis {
                    face: Some(Face::Principal),
                    ferramenta: Some("FRESA".to_owned()),
                    ..Variaveis::default()
                };
                ents_p.push(Entidade::Polilinha {
                    camada: camada(cfg, &cfg.camadas.recorte, &v, COR_RECORTE, &mut camadas_p)?,
                    pontos: contorno
                        .iter()
                        .map(|p| princ.saida((um(p.x) + q.soma.0, um(p.y) + q.soma.1)))
                        .collect(),
                });
            }
        }
    }
    if conta.furo_de_borda_bancada > 0 {
        obs.push(format!(
            "furo de bancada: {} furo(s) de borda fora do DXF (a máquina do perfil não faz furo de borda)",
            conta.furo_de_borda_bancada
        ));
    }
    if conta.outras_bancada > 0 {
        obs.push(format!(
            "usinagem de bancada: {} usinagem(ns) fora do DXF (face que a máquina do perfil não usina)",
            conta.outras_bancada
        ));
    }
    let unidade = cfg.unidade;
    let principal = escrever(unidade, princ.tamanho_de_saida(), &camadas_p, &ents_p);
    // Só o contorno no verso = nada a usinar lá.
    let verso_bytes = (ents_v.len() > 1)
        .then(|| escrever(unidade, verso.tamanho_de_saida(), &camadas_v, &ents_v));
    Ok(DxfDaPeca {
        principal,
        verso: verso_bytes,
        observacoes: obs,
    })
}

/// Gera os `dxf/...` de todas as peças: um arquivo por peça diferente (ver o módulo).
pub fn gerar_dxf(perfil: &Perfil, pecas: &[PecaFabricacao]) -> Result<SaidaDxf, String> {
    let mut arquivos = BTreeMap::new();
    let mut linhas = Vec::new();
    for grupo in agrupar(pecas, perfil.lista.agrupar_iguais) {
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

    #[test]
    fn retangulo_de_rasgo_horizontal() {
        let r = retangulo_do_rasgo((0, 10_000), (50_000, 10_000), 6_000);
        assert_eq!(
            r,
            vec![(0, 13_000), (50_000, 13_000), (50_000, 7_000), (0, 7_000)]
        );
    }
}

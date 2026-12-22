//! Conferidor independente do G-code: lê o texto como a máquina leria e confere se ele faz a
//! trajetória que o plano pede.
//!
//! Este módulo **não gera G-code**. Ele é a outra ponta: a norma de leitura (o que a máquina aceita,
//! o que é erro e o que é só aviso) está escrita aqui, à parte do gerador, para que um erro de
//! interpretação não passe nos dois lados. O texto é lido linha a linha; cada posição da máquina é
//! levada de volta às coordenadas da chapa; e os cortes lidos são comparados, em ordem, com os da
//! trajetória neutra.
//!
//! Unidades: micrômetros inteiros (`i64`). `f64` só para o ângulo do arco. Nas mensagens, mm.
//!
//! Coordenadas da chapa: `x` ao longo do comprimento, `y` ao longo da largura, zero no canto
//! inferior esquerdo; `z` = 0 no topo da chapa, negativo para dentro. Coordenadas da máquina: a mesa
//! vista de cima, com o zero no canto indicado por `Mesa::origem`, e o Z do zero indicado por
//! `Mesa::zero_z`.

use std::f64::consts::{PI, TAU};
use std::iter::Peekable;
use std::str::Chars;

use crate::maquina::{EixoDaMesa, Ferramenta, Mesa, ZeroZ};
use crate::perfil::Canto;
use crate::trajetoria::{Movimento, Operacao};

/// Quantas divergências o conferidor devolve no máximo: depois disso a lista só repete.
pub const MAXIMO_DE_DIVERGENCIAS: usize = 20;

/// Códigos M que o conferidor conhece. Os demais dão aviso e tiram a posição (ou erro, com eixo).
const M_CONHECIDOS: [i64; 11] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 30];

/// O que o conferidor recebe: o texto, a trajetória esperada e o que a máquina e a chapa são.
pub struct ParaConferir<'a> {
    /// O texto do programa, como sai do gerador.
    pub texto: &'a str,
    /// A trajetória esperada, da chapa inteira.
    pub operacoes: &'a [Operacao],
    /// A mesa da máquina (curso, zero, altura segura).
    pub mesa: &'a Mesa,
    /// O cadastro de ferramentas da máquina, na ordem da posição.
    pub ferramentas: &'a [Ferramenta],
    /// Comprimento da chapa (X da chapa), em micrômetros.
    pub comprimento: i64,
    /// Largura da chapa, em micrômetros.
    pub largura: i64,
    /// Espessura da chapa, em micrômetros.
    pub espessura: i64,
    /// Quanto o corte pode passar do fundo, em micrômetros.
    pub passar: i64,
    /// Casas decimais do programa: 2 (passo de 10 µm) ou 3 (passo de 1 µm).
    pub casas: u8,
    /// Com `true`, a palavra T troca a ferramenta sozinha (sem M6).
    pub troca_so_com_t: bool,
}

/// O que o conferidor não sabe julgar, e os cortes lidos, já de volta às coordenadas da chapa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conferido {
    /// O que o conferidor não sabe julgar, para o usuário olhar.
    pub avisos: Vec<String>,
    /// Os cortes lidos do programa, na ordem em que a máquina os faz.
    pub trechos: Vec<TrechoLido>,
}

/// Um corte lido do programa, já de volta às coordenadas da chapa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrechoLido {
    /// Linha do programa, a partir de 1.
    pub linha: usize,
    /// Posição da ferramenta no cadastro (a T ativa na hora do corte).
    pub ferramenta: u32,
    /// Onde a ferramenta estava antes do corte, na chapa: (x, y, z) em micrômetros.
    pub inicio: (i64, i64, i64),
    /// O corte: nunca é `Rapido`.
    pub movimento: Movimento,
}

/// Um problema achado no programa: a linha (0 = o programa todo) e o que acontece na oficina.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergencia {
    /// Linha do programa, a partir de 1; 0 quando o problema é do programa todo.
    pub linha: usize,
    /// O que está errado e a consequência na oficina, com medidas em mm.
    pub mensagem: String,
}

/// Lê o programa e confere se ele faz a trajetória esperada.
///
/// Devolve os cortes lidos e os avisos quando o programa está de acordo. Devolve as divergências
/// (nunca vazias, no máximo [`MAXIMO_DE_DIVERGENCIAS`]) quando não está: primeiro a leitura, linha
/// por linha; depois, se a leitura passou, a comparação com a trajetória, parando na primeira.
pub fn conferir(p: &ParaConferir<'_>) -> Result<Conferido, Vec<Divergencia>> {
    let passo = match p.casas {
        2 => 10,
        3 => 1,
        outro => {
            return Err(vec![Divergencia {
                linha: 0,
                mensagem: format!(
                    "o conferidor lê programa com 2 ou 3 casas decimais, não {outro}: confira a configuração antes de mandar o programa"
                ),
            }]);
        }
    };
    let mut leitor = Leitor::novo(p, passo);
    let mut erros = Vec::new();
    for (i, linha) in p.texto.split('\n').enumerate() {
        let linha = linha.strip_suffix('\r').unwrap_or(linha);
        if let Err(mensagem) = leitor.linha(i + 1, linha) {
            erros.push(linha_erro(i + 1, mensagem));
        }
    }
    let ha_cortes = p
        .operacoes
        .iter()
        .flat_map(|op| op.movimentos.iter())
        .any(|m| !matches!(m, Movimento::Rapido { .. }));
    for mensagem in leitor.fim_do_texto(ha_cortes) {
        erros.push(Divergencia { linha: 0, mensagem });
    }
    if !erros.is_empty() {
        erros.truncate(MAXIMO_DE_DIVERGENCIAS);
        return Err(erros);
    }
    if let Err(divergencia) = comparar(&leitor.trechos, &esperados(p.operacoes), passo) {
        return Err(vec![divergencia]);
    }
    Ok(Conferido {
        avisos: leitor.avisos_finais(),
        trechos: leitor.trechos,
    })
}

/// Altura do Z na máquina, do ponto de vista do que o conferidor sabe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Altura {
    /// Z conhecido, em micrômetros da máquina.
    Conhecida(i64),
    /// No alto da máquina (`G53 Z`): acima de qualquer altura segura.
    Recolhida,
    /// Z que o conferidor não sabe: no começo do programa, depois de M6 ou de um M desconhecido.
    Desconhecida,
}

/// A conversão da máquina para a chapa (ver a tabela de `comum.md`, parte 1 a 3, lida ao contrário).
#[derive(Clone, Copy)]
struct Mapa {
    /// Largura, em X da máquina, do lado da chapa que encosta no zero.
    w: i64,
    /// Altura, em Y da máquina, da chapa.
    h: i64,
    /// Largura da chapa (o lado que não é o comprimento).
    largura: i64,
    /// `true` quando o comprimento corre no Y da mesa (giro de 90°).
    em_y: bool,
    /// Zero no lado direito da mesa (X negativo).
    direita: bool,
    /// Zero no lado de cima da mesa (Y negativo).
    superior: bool,
    /// Zero na face da mesa de sacrifício (o Z da chapa é o da máquina menos a espessura).
    sacrificio: bool,
    espessura: i64,
}

impl Mapa {
    fn de(p: &ParaConferir<'_>) -> Mapa {
        let em_y = p.mesa.comprimento_da_chapa_em == EixoDaMesa::Y;
        let (w, h) = if em_y {
            (p.largura, p.comprimento)
        } else {
            (p.comprimento, p.largura)
        };
        let (direita, superior) = match p.mesa.origem {
            Canto::InferiorEsquerdo => (false, false),
            Canto::InferiorDireito => (true, false),
            Canto::SuperiorEsquerdo => (false, true),
            Canto::SuperiorDireito => (true, true),
        };
        Mapa {
            w,
            h,
            largura: p.largura,
            em_y,
            direita,
            superior,
            sacrificio: p.mesa.zero_z == ZeroZ::MesaDeSacrificio,
            espessura: p.espessura,
        }
    }

    /// Posição (X, Y) da máquina para (x, y) da chapa.
    fn xy(&self, mx: i64, my: i64) -> (i64, i64) {
        let xm = if self.direita { mx + self.w } else { mx };
        let ym = if self.superior { my + self.h } else { my };
        if self.em_y {
            (ym, self.largura - xm)
        } else {
            (xm, ym)
        }
    }

    /// Z da máquina para z da chapa.
    fn z(&self, mz: i64) -> i64 {
        if self.sacrificio {
            mz - self.espessura
        } else {
            mz
        }
    }

    /// Ponto (x, y, z) da chapa para (X, Y, Z) da máquina.
    fn ponto(&self, mx: i64, my: i64, mz: i64) -> (i64, i64, i64) {
        let (x, y) = self.xy(mx, my);
        (x, y, self.z(mz))
    }
}

/// Uma palavra do G-code: a letra (maiúscula) e o valor. Para X, Y, Z, I e J o valor é em
/// micrômetros; para as demais letras, o número inteiro.
#[derive(Clone, Copy, Debug)]
struct Palavra {
    letra: char,
    valor: i64,
}

/// As palavras de uma linha, separadas por letra.
#[derive(Default)]
struct Campos {
    gs: Vec<i64>,
    ms: Vec<i64>,
    t: Option<i64>,
    s: Option<i64>,
    f: Option<i64>,
    h: Option<i64>,
    p: Option<i64>,
    x: Option<i64>,
    y: Option<i64>,
    z: Option<i64>,
    i: Option<i64>,
    j: Option<i64>,
}

impl Campos {
    fn de(palavras: &[Palavra]) -> Result<Campos, String> {
        let mut c = Campos::default();
        let mut vistos: Vec<char> = Vec::new();
        for p in palavras {
            if !"FSTHPNOGMXYZIJ".contains(p.letra) {
                return Err(format!(
                    "palavra {} não é aceita pelo conferidor: o programa só pode ter F S T H P N O G M X Y Z I J (R e K, por exemplo, mudam o arco ou o ciclo)",
                    p.letra
                ));
            }
            if p.letra != 'G' && p.letra != 'M' {
                if vistos.contains(&p.letra) {
                    return Err(format!(
                        "letra {} repetida na mesma linha: a máquina não sabe qual valor vale",
                        p.letra
                    ));
                }
                vistos.push(p.letra);
            }
            let v = p.valor;
            match p.letra {
                'G' => c.gs.push(v),
                'M' => c.ms.push(v),
                'T' => c.t = Some(v),
                'S' => c.s = Some(v),
                'F' => c.f = Some(v),
                'H' => c.h = Some(v),
                'P' => c.p = Some(v),
                'X' => c.x = Some(v),
                'Y' => c.y = Some(v),
                'Z' => c.z = Some(v),
                'I' => c.i = Some(v),
                'J' => c.j = Some(v),
                _ => {}
            }
        }
        Ok(c)
    }
}

/// O estado da máquina enquanto o texto é lido.
struct Leitor<'a> {
    ferramentas: &'a [Ferramenta],
    troca_so_com_t: bool,
    mapa: Mapa,
    /// Curso da mesa em X e em Y, em micrômetros (sempre positivo).
    tam_x: i64,
    tam_y: i64,
    /// Altura segura, em z da chapa (acima do topo).
    seguro: i64,
    /// Fundo permitido para o corte, em z da chapa (com a meia passada de tolerância).
    fundo: i64,
    passo: i64,
    /// M2 ou M30 já lidos: só linha vazia, comentário ou `%` pode vir depois.
    fim: bool,
    x: Option<i64>,
    y: Option<i64>,
    z: Altura,
    /// Último G de movimento (0 a 3): o modal das linhas que só têm eixos.
    modal: Option<i64>,
    /// F (avanço) modal, em mm/min.
    f: Option<i64>,
    /// S (rotação) modal, em rpm.
    s: Option<i64>,
    fuso: bool,
    /// T pedida e ainda não trocada (troca com M6).
    pedido: Option<&'a Ferramenta>,
    /// Ferramenta ativa.
    ferramenta: Option<&'a Ferramenta>,
    g90: bool,
    g21: bool,
    g17: bool,
    /// G90, G21 e G17 na hora do primeiro movimento.
    snapshot: Option<(bool, bool, bool)>,
    tem_arco: bool,
    /// Códigos M desconhecidos já avisados (um aviso por código).
    m_avisados: Vec<i64>,
    avisos: Vec<String>,
    trechos: Vec<TrechoLido>,
}

impl<'a> Leitor<'a> {
    fn novo(p: &ParaConferir<'a>, passo: i64) -> Self {
        Leitor {
            ferramentas: p.ferramentas,
            troca_so_com_t: p.troca_so_com_t,
            mapa: Mapa::de(p),
            tam_x: i64::from(p.mesa.tamanho_x.um()),
            tam_y: i64::from(p.mesa.tamanho_y.um()),
            seguro: i64::from(p.mesa.altura_segura.um()),
            fundo: -(p.espessura + p.passar) - passo / 2,
            passo,
            fim: false,
            x: None,
            y: None,
            z: Altura::Desconhecida,
            modal: None,
            f: None,
            s: None,
            fuso: false,
            pedido: None,
            ferramenta: None,
            g90: false,
            g21: false,
            g17: false,
            snapshot: None,
            tem_arco: false,
            m_avisados: Vec::new(),
            avisos: Vec::new(),
            trechos: Vec::new(),
        }
    }

    /// Lê uma linha do programa. Erro: a linha não é executada.
    fn linha(&mut self, n: usize, texto: &str) -> Result<(), String> {
        let palavras = ler_palavras(texto)?;
        let tem_conteudo = palavras.iter().any(|p| !matches!(p.letra, 'N' | 'O'));
        if self.fim {
            return if tem_conteudo {
                Err("depois do M30 só pode haver linha vazia, comentário ou %: a máquina já parou e o resto não deve existir".to_owned())
            } else {
                Ok(())
            };
        }
        if !tem_conteudo {
            return Ok(());
        }
        let c = Campos::de(&palavras)?;
        self.validar(&c)?;
        self.aplicar(n, &c)
    }

    /// As regras de forma da linha, sem olhar o estado da máquina.
    fn validar(&self, c: &Campos) -> Result<(), String> {
        let movimentos: Vec<i64> =
            c.gs.iter()
                .copied()
                .filter(|g| (0..=3).contains(g))
                .collect();
        let mov = movimentos.first().copied();
        if movimentos.iter().any(|m| Some(*m) != mov) {
            return Err(
                "dois G de movimento na mesma linha (G0, G1, G2 ou G3): a máquina não sabe qual vale"
                    .to_owned(),
            );
        }
        let dwell = c.gs.contains(&4);
        let g53 = c.gs.contains(&53);
        let g43 = c.gs.contains(&43);
        let tem_eixo = c.x.is_some() || c.y.is_some() || c.z.is_some();
        let desconhecido = c.ms.iter().any(|m| !M_CONHECIDOS.contains(m));
        if dwell && mov.is_some() {
            return Err(
                "G4 é espera: a linha inteira é espera e não pode ter movimento junto".to_owned(),
            );
        }
        if dwell && (c.i.is_some() || c.j.is_some()) {
            return Err("I e J numa linha de G4: não são de espera nem de arco; a máquina faria outra coisa".to_owned());
        }
        if g53 && mov != Some(0) {
            return Err("G53 só com G0 na mesma linha: sem G0 a máquina não sabe que o movimento é em coordenada da máquina".to_owned());
        }
        if g53 && c.z.is_some() && (c.x.is_some() || c.y.is_some()) {
            return Err("G53 com X/Y e Z na mesma linha: os dois mudam juntos num rápido; separe em duas linhas (primeiro o Z recolhido, depois X/Y)".to_owned());
        }
        if c.h.is_some() && !g43 {
            return Err("H fora de G43: o H só diz o comprimento da ferramenta; sem G43 a máquina não usa esse número".to_owned());
        }
        if g43 && c.h.is_none() {
            return Err(
                "G43 sem H: a máquina não sabe qual comprimento de ferramenta compensar".to_owned(),
            );
        }
        if c.p.is_some() && !dwell && !desconhecido {
            return Err(
                "P só com G4 (espera) ou com um M que o conferidor não conhece (sub-rotina)"
                    .to_owned(),
            );
        }
        if desconhecido && tem_eixo {
            return Err("M que o conferidor não conhece na mesma linha de eixo: a sub-rotina pode levar a fresa a qualquer lugar".to_owned());
        }
        Ok(())
    }

    /// Executa a linha, na ordem: T, M6, S e F, M3/M4/M5, outros M, G sem movimento, movimento e,
    /// por último, M2/M30.
    fn aplicar(&mut self, n: usize, c: &Campos) -> Result<(), String> {
        let mut trocou_nesta_linha = false;
        if let Some(t) = c.t {
            let ferramenta = self.ferramenta_do_cadastro(t)?;
            if self.troca_so_com_t {
                self.trocar(ferramenta)?;
                trocou_nesta_linha = true;
            } else {
                self.pedido = Some(ferramenta);
            }
        }
        if c.ms.contains(&6) && !trocou_nesta_linha {
            let ferramenta = self.pedido.take().ok_or_else(|| {
                "M6 sem T antes: a máquina trocaria para uma ferramenta que o programa não disse qual é".to_owned()
            })?;
            self.trocar(ferramenta)?;
        }
        if let Some(s) = c.s {
            self.s = Some(s);
        }
        if let Some(f) = c.f {
            self.f = Some(f);
        }
        if c.ms.contains(&4) {
            return Err(
                "M4 é fuso ao contrário (a fresa gira no sentido errado): use M3".to_owned(),
            );
        }
        if c.ms.contains(&3) && c.ms.contains(&5) {
            return Err(
                "M3 e M5 na mesma linha: o fuso ligaria e desligaria ao mesmo tempo".to_owned(),
            );
        }
        if c.ms.contains(&3) {
            self.fuso = true;
        }
        if c.ms.contains(&5) {
            self.fuso = false;
        }
        for &m in c.ms.iter().filter(|m| !M_CONHECIDOS.contains(*m)) {
            if !self.m_avisados.contains(&m) {
                self.m_avisados.push(m);
                self.avisos.push(format!(
                    "o conferidor não conhece M{m} (linha {n}): confira na máquina"
                ));
            }
            self.x = None;
            self.y = None;
            self.z = Altura::Desconhecida;
        }
        for &g in &c.gs {
            match g {
                0..=3 | 4 | 43 | 53 => {}
                17 => self.g17 = true,
                21 => self.g21 = true,
                90 => self.g90 = true,
                40 | 49 | 54..=59 | 61 | 64 | 80 | 94 => {}
                20 => {
                    return Err("G20 põe a máquina em polegadas: o programa tem de estar em milímetros (G21)".to_owned());
                }
                91 => {
                    return Err("G91 é coordenada incremental: muda o sentido de todos os movimentos seguintes; o programa tem de ser absoluto (G90)".to_owned());
                }
                41 | 42 => {
                    return Err(format!(
                        "G{g} liga a compensação de raio da fresa: o caminho sai deslocado da linha da peça; sem compensação, use G40"
                    ));
                }
                outro => {
                    return Err(format!(
                        "G{outro} não é aceito pelo conferidor: muda o significado do programa e a trajetória não pode ser conferida"
                    ));
                }
            }
        }
        if c.gs.contains(&43) {
            let h = c.h.unwrap_or(-1);
            match self.ferramenta {
                Some(f) if i64::from(f.posicao) == h => {}
                Some(f) => {
                    return Err(format!(
                        "G43 H{h} não é a ferramenta ativa, T{}: o Z sairia com o comprimento de outra fresa",
                        f.posicao
                    ));
                }
                None => {
                    return Err("G43 sem ferramenta ativa: não há T e M6 antes, e a compensação não tem a que se aplicar".to_owned());
                }
            }
        }
        let dwell = c.gs.contains(&4);
        let g53 = c.gs.contains(&53);
        let mov = c.gs.iter().copied().find(|g| (0..=3).contains(g));
        let tem_eixo = c.x.is_some() || c.y.is_some() || c.z.is_some();
        let eff: Option<i64> = if dwell {
            None
        } else if g53 {
            Some(0)
        } else if mov.is_some() {
            mov
        } else if tem_eixo {
            Some(self.modal.ok_or_else(|| {
                "eixo sem G de movimento: a máquina não sabe se é rápido ou corte; escreva G0 ou G1 (ou G2 ou G3)".to_owned()
            })?)
        } else {
            None
        };
        if let Some(g) = mov {
            self.modal = Some(g);
        }
        let arco = matches!(eff, Some(2) | Some(3));
        if !arco && (c.i.is_some() || c.j.is_some()) {
            return Err("I e J só valem com arco (G2 ou G3): fora do arco a máquina ignora o centro e faz outra coisa".to_owned());
        }
        let Some(g) = eff else {
            return self.fim_se_pedido(c);
        };
        if !tem_eixo && g < 2 {
            return self.fim_se_pedido(c);
        }
        if self.snapshot.is_none() {
            self.snapshot = Some((self.g90, self.g21, self.g17));
        }
        match g {
            0 if g53 => self.rapido_g53(c)?,
            0 => self.rapido(c)?,
            1 => self.corte(n, c)?,
            2 => self.arco(n, c, true)?,
            _ => self.arco(n, c, false)?,
        }
        self.fim_se_pedido(c)
    }

    /// M2 e M30: o programa acaba aqui, com a fresa fora do material.
    fn fim_se_pedido(&mut self, c: &Campos) -> Result<(), String> {
        if !(c.ms.contains(&2) || c.ms.contains(&30)) {
            return Ok(());
        }
        match self.z {
            Altura::Recolhida => {}
            Altura::Conhecida(z) if self.acima_do_seguro(z) => {}
            Altura::Conhecida(z) => {
                return Err(format!(
                    "fim do programa com a fresa a Z {} mm da chapa, abaixo da altura segura: ela fica dentro da peça ou da bancada até o operador mexer",
                    mm(self.mapa.z(z))
                ));
            }
            Altura::Desconhecida => {
                return Err("fim do programa com o Z desconhecido: não se sabe se a fresa ficou no material".to_owned());
            }
        }
        self.fim = true;
        Ok(())
    }

    fn ferramenta_do_cadastro(&self, posicao: i64) -> Result<&'a Ferramenta, String> {
        let cadastro: &'a [Ferramenta] = self.ferramentas;
        cadastro
            .iter()
            .find(|f| i64::from(f.posicao) == posicao)
            .ok_or_else(|| {
                format!("T{posicao} não está no cadastro da máquina: a troca pegaria uma ferramenta que não existe")
            })
    }

    /// A troca de ferramenta (M6, ou a palavra T com `troca_so_com_t`). Com o fuso ligado ou com a
    /// fresa abaixo da altura segura, não troca. Depois da troca, X, Y e Z são desconhecidos.
    fn trocar(&mut self, ferramenta: &'a Ferramenta) -> Result<(), String> {
        if self.fuso {
            return Err("troca de ferramenta com o fuso ligado: a fresa gira enquanto a máquina troca; desligue com M5 antes do M6".to_owned());
        }
        match self.z {
            Altura::Recolhida => {}
            Altura::Conhecida(z) if self.acima_do_seguro(z) => {}
            Altura::Conhecida(z) => {
                return Err(format!(
                    "troca de ferramenta com a fresa a Z {} mm da chapa, abaixo da altura segura: a fresa bate na peça ao trocar; suba o Z antes do M6",
                    mm(self.mapa.z(z))
                ));
            }
            Altura::Desconhecida => {
                return Err("troca de ferramenta com o Z desconhecido: não se sabe se a fresa está fora do material; suba o Z antes do M6".to_owned());
            }
        }
        self.ferramenta = Some(ferramenta);
        self.x = None;
        self.y = None;
        self.z = Altura::Desconhecida;
        Ok(())
    }

    fn acima_do_seguro(&self, mz: i64) -> bool {
        self.mapa.z(mz) >= self.seguro
    }

    fn no_curso(&self, x: i64, y: i64) -> bool {
        let (xa, xb) = if self.mapa.direita {
            (-self.tam_x, 0)
        } else {
            (0, self.tam_x)
        };
        let (ya, yb) = if self.mapa.superior {
            (-self.tam_y, 0)
        } else {
            (0, self.tam_y)
        };
        (xa..=xb).contains(&x) && (ya..=yb).contains(&y)
    }

    /// Ponto de destino de um corte ou de um arco: dentro do curso e não abaixo do fundo.
    fn confere_destino(&self, x: i64, y: i64, z: i64) -> Result<(), String> {
        if !self.no_curso(x, y) {
            return Err(format!(
                "ponto X {} Y {} mm fora do curso da mesa: a máquina não chega lá e dá alarme ou bate no fim de curso",
                mm(x),
                mm(y)
            ));
        }
        if self.mapa.z(z) < self.fundo {
            return Err(format!(
                "corte a Z {} mm da chapa, abaixo do fundo permitido ({} mm): a fresa passa além da mesa de sacrifício",
                mm(self.mapa.z(z)),
                mm(self.fundo)
            ));
        }
        Ok(())
    }

    /// Rápido (G0). Ou muda X/Y com o Z na altura segura ou recolhido, ou só muda o Z (que não pode
    /// descer abaixo da altura segura).
    fn rapido(&mut self, c: &Campos) -> Result<(), String> {
        let mudou_xy = (c.x.is_some() && c.x != self.x) || (c.y.is_some() && c.y != self.y);
        let mudou_z = c.z.is_some_and(|z| self.z != Altura::Conhecida(z));
        if mudou_xy && mudou_z {
            return Err("X/Y e Z mudam juntos num rápido: a fresa anda na diagonal e pode raspar a peça; separe em duas linhas (primeiro o Z na altura segura, depois X/Y)".to_owned());
        }
        if mudou_xy {
            match self.z {
                Altura::Conhecida(z) if !self.acima_do_seguro(z) => {
                    return Err(format!(
                        "rápido de X/Y com a fresa a Z {} mm da chapa, abaixo da altura segura ({} mm): ela arrasta sobre a peça; suba o Z antes",
                        mm(self.mapa.z(z)),
                        mm(self.seguro)
                    ));
                }
                Altura::Desconhecida => {
                    return Err("rápido de X/Y com o Z desconhecido: não se sabe se a fresa está fora do material; suba o Z antes".to_owned());
                }
                Altura::Conhecida(_) | Altura::Recolhida => {}
            }
        }
        if let Some(z) = c.z
            && !self.acima_do_seguro(z)
        {
            return Err(format!(
                "rápido desce a Z {} mm da chapa, abaixo da altura segura ({} mm): a fresa entra no material com um rápido",
                mm(self.mapa.z(z)),
                mm(self.seguro)
            ));
        }
        let nx = c.x.or(self.x);
        let ny = c.y.or(self.y);
        if let (Some(a), Some(b)) = (nx, ny)
            && !self.no_curso(a, b)
        {
            return Err(format!(
                "ponto X {} Y {} mm fora do curso da mesa: a máquina não chega lá e dá alarme ou bate no fim de curso",
                mm(a),
                mm(b)
            ));
        }
        self.x = nx;
        self.y = ny;
        if let Some(z) = c.z {
            self.z = Altura::Conhecida(z);
        }
        Ok(())
    }

    /// G0 G53. O Z vai ao alto da máquina (recolhido). X/Y só com o Z já recolhido de antes, e
    /// depois ficam desconhecidos.
    fn rapido_g53(&mut self, c: &Campos) -> Result<(), String> {
        if c.z.is_some() {
            self.z = Altura::Recolhida;
        }
        if c.x.is_some() || c.y.is_some() {
            if self.z != Altura::Recolhida {
                return Err("G0 G53 com X/Y só vale com o Z já recolhido numa linha anterior: senão a máquina vai ao ponto de máquina com a fresa dentro do material".to_owned());
            }
            self.x = None;
            self.y = None;
        }
        Ok(())
    }

    /// O que todo corte e todo arco precisam ter: ferramenta, fuso girando, S igual à rotação da
    /// ferramenta e F definido.
    fn preparo_de_corte(&self) -> Result<(&'a Ferramenta, u32), String> {
        let ferramenta = self
            .ferramenta
            .ok_or_else(|| "corte sem ferramenta ativa: falta T e M6 antes do corte".to_owned())?;
        if !self.fuso {
            return Err(
                "corte com o fuso parado: a fresa não gira e raspa a peça; use M3 antes do corte"
                    .to_owned(),
            );
        }
        match self.s {
            Some(s) if s == i64::from(ferramenta.rotacao) => {}
            Some(s) => {
                return Err(format!(
                    "S{s} não é a rotação da ferramenta T{} ({} rpm): a fresa gira errado",
                    ferramenta.posicao, ferramenta.rotacao
                ));
            }
            None => return Err("corte sem S: a rotação do fuso não está definida".to_owned()),
        }
        let f = self
            .f
            .ok_or_else(|| "corte sem F: o avanço não está definido".to_owned())?;
        let avanco = u32::try_from(f)
            .ok()
            .filter(|v| *v > 0)
            .ok_or_else(|| format!("F{f} inválido: o avanço tem de ser de 1 em diante"))?;
        Ok((ferramenta, avanco))
    }

    /// Corte reto (G1). Precisa de X, Y e Z conhecidos no início.
    fn corte(&mut self, n: usize, c: &Campos) -> Result<(), String> {
        let (ferramenta, avanco) = self.preparo_de_corte()?;
        let (Some(x0), Some(y0)) = (self.x, self.y) else {
            return Err("corte sem X/Y conhecidos: depois de M6 ou de uma sub-rotina a máquina não sabe onde está; ande com G0 antes".to_owned());
        };
        let Altura::Conhecida(z0) = self.z else {
            return Err("corte com o Z recolhido ou desconhecido: a fresa não sabe de que altura corta; desça com G1 a partir de uma altura conhecida (G0 Z)".to_owned());
        };
        let x1 = c.x.unwrap_or(x0);
        let y1 = c.y.unwrap_or(y0);
        let z1 = c.z.unwrap_or(z0);
        self.confere_destino(x1, y1, z1)?;
        let inicio = self.mapa.ponto(x0, y0, z0);
        let (fx, fy, fz) = self.mapa.ponto(x1, y1, z1);
        self.trechos.push(TrechoLido {
            linha: n,
            ferramenta: ferramenta.posicao,
            inicio,
            movimento: Movimento::Corte {
                x: fx,
                y: fy,
                z: fz,
                avanco,
            },
        });
        self.x = Some(x1);
        self.y = Some(y1);
        self.z = Altura::Conhecida(z1);
        Ok(())
    }

    /// Arco (G2 horário, G3 anti-horário), com I e J a partir do início. Hélice se o Z muda.
    fn arco(&mut self, n: usize, c: &Campos, horario: bool) -> Result<(), String> {
        let (ferramenta, avanco) = self.preparo_de_corte()?;
        let (Some(i), Some(j)) = (c.i, c.j) else {
            return Err(
                "G2 ou G3 sem I e J: a máquina não sabe onde fica o centro do arco".to_owned(),
            );
        };
        let (Some(x0), Some(y0)) = (self.x, self.y) else {
            return Err("arco sem X/Y conhecidos no início: ande com G0 antes".to_owned());
        };
        let Altura::Conhecida(z0) = self.z else {
            return Err("arco com o Z recolhido ou desconhecido: a fresa não sabe de que altura começa o arco".to_owned());
        };
        let x1 = c.x.unwrap_or(x0);
        let y1 = c.y.unwrap_or(y0);
        let z1 = c.z.unwrap_or(z0);
        if (x1, y1) == (x0, y0) {
            return Err("arco que acaba onde começou: é volta inteira, a máquina faz o círculo todo; o ponto final tem de ser outro".to_owned());
        }
        let (cx, cy) = (x0 + i, y0 + j);
        let r0 = raio_de(x0 - cx, y0 - cy);
        if r0 == 0 {
            return Err(
                "arco de raio zero: o centro (I e J) cai no próprio ponto inicial".to_owned(),
            );
        }
        let r1 = raio_de(x1 - cx, y1 - cy);
        let tolerancia = 2 * self.passo + 2;
        if (r0 - r1).abs() > tolerancia {
            return Err(format!(
                "arco com raio de {} mm no início e de {} mm no fim: o ponto final não está no círculo do centro (I e J); a máquina faz outro arco e a fresa sai do desenho",
                mm(r0),
                mm(r1)
            ));
        }
        let varrido = varrido_rad((x0, y0), (x1, y1), (cx, cy), horario);
        let folga = (4.0 * (self.passo + 1) as f64 / r0 as f64).min(0.5);
        if varrido > PI + folga {
            return Err("arco de mais de 180°: o conferidor só confere até meia volta; divida o arco em dois".to_owned());
        }
        self.confere_destino(x1, y1, z1)?;
        let inicio = self.mapa.ponto(x0, y0, z0);
        let (fx, fy, fz) = self.mapa.ponto(x1, y1, z1);
        let (ccx, ccy) = self.mapa.xy(cx, cy);
        self.trechos.push(TrechoLido {
            linha: n,
            ferramenta: ferramenta.posicao,
            inicio,
            movimento: Movimento::Arco {
                x: fx,
                y: fy,
                z: fz,
                cx: ccx,
                cy: ccy,
                horario,
                avanco,
            },
        });
        self.tem_arco = true;
        self.x = Some(x1);
        self.y = Some(y1);
        self.z = Altura::Conhecida(z1);
        Ok(())
    }

    /// Avisos do fim: os que dependem do primeiro movimento (G90, G21, e G17 havendo arco).
    fn avisos_finais(&self) -> Vec<String> {
        let mut v = self.avisos.clone();
        if let Some((g90, g21, g17)) = self.snapshot {
            if !g90 {
                v.push(
                    "o programa não diz G90: a máquina precisa já estar em coordenada absoluta"
                        .to_owned(),
                );
            }
            if !g21 {
                v.push(
                    "o programa não diz G21: a máquina precisa já estar em milímetros".to_owned(),
                );
            }
            if self.tem_arco && !g17 {
                v.push(
                    "o programa não diz G17: a máquina precisa já estar no plano XY para o arco"
                        .to_owned(),
                );
            }
        }
        v
    }

    /// Erros que só se veem no fim do texto.
    fn fim_do_texto(&self, ha_cortes: bool) -> Vec<String> {
        let mut v = Vec::new();
        if !self.fim {
            v.push("o programa não tem M2 nem M30: a máquina não sabe quando parar e fica com a fresa onde estiver".to_owned());
        }
        if ha_cortes && self.trechos.is_empty() {
            v.push("nenhum corte lido, mas a trajetória da peça tem cortes: o programa não corta a peça".to_owned());
        }
        v
    }
}

/// Separa a linha em palavras: letra e número, com ou sem espaço, maiúscula ou minúscula.
fn ler_palavras(linha: &str) -> Result<Vec<Palavra>, String> {
    let limpa = sem_comentarios(linha)?;
    if limpa.trim() == "%" {
        return Ok(Vec::new());
    }
    let mut it = limpa.chars().peekable();
    let mut saida = Vec::new();
    loop {
        pular_espacos(&mut it);
        let Some(c) = it.next() else {
            break;
        };
        if !c.is_ascii_alphabetic() {
            return Err(format!(
                "caractere «{c}» ilegível: o conferidor não lê isso no G-code (vírgula, colchete, # e = não são aceitos)"
            ));
        }
        let letra = c.to_ascii_uppercase();
        pular_espacos(&mut it);
        let mut texto = String::new();
        while let Some(&d) = it.peek() {
            if d.is_ascii_digit() || d == '.' || ((d == '+' || d == '-') && texto.is_empty()) {
                texto.push(d);
                it.next();
            } else {
                break;
            }
        }
        if !texto.chars().any(|ch| ch.is_ascii_digit()) {
            return Err(format!("palavra {letra} sem número"));
        }
        let valor = valor_da_palavra(letra, &texto)?;
        saida.push(Palavra { letra, valor });
    }
    Ok(saida)
}

fn pular_espacos(it: &mut Peekable<Chars<'_>>) {
    while matches!(it.peek(), Some(' ') | Some('\t')) {
        it.next();
    }
}

/// O texto da linha sem os comentários: `( ... )` (que tem de fechar na mesma linha) e `;` até o
/// fim. Cada comentário vira um espaço.
fn sem_comentarios(linha: &str) -> Result<String, String> {
    let mut saida = String::new();
    let mut it = linha.chars();
    while let Some(c) = it.next() {
        match c {
            '(' => {
                let mut fechou = false;
                for d in it.by_ref() {
                    if d == ')' {
                        fechou = true;
                        break;
                    }
                }
                if !fechou {
                    return Err("comentário «(» sem «)» na mesma linha: o resto da linha some para a máquina".to_owned());
                }
                saida.push(' ');
            }
            ')' => return Err("«)» sem «(» antes: o comentário está errado".to_owned()),
            ';' => break,
            outro => saida.push(outro),
        }
    }
    Ok(saida)
}

/// O valor de uma palavra. Para os eixos e I/J: até 3 casas, em micrômetros. Para as outras letras:
/// número inteiro, não negativo.
fn valor_da_palavra(letra: char, texto: &str) -> Result<i64, String> {
    let (negativo, corpo) = match texto.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, texto.strip_prefix('+').unwrap_or(texto)),
    };
    let (inteiro, fracao) = match corpo.split_once('.') {
        Some((a, b)) => (a, b),
        None => (corpo, ""),
    };
    if fracao.contains('.')
        || !inteiro.chars().all(|c| c.is_ascii_digit())
        || !fracao.chars().all(|c| c.is_ascii_digit())
    {
        return Err(format!(
            "número «{texto}» ilegível na palavra {letra}: confira o ponto e os dígitos"
        ));
    }
    let parte_inteira: i64 = if inteiro.is_empty() {
        0
    } else {
        inteiro
            .parse()
            .map_err(|_| format!("número grande demais na palavra {letra}"))?
    };
    if matches!(letra, 'X' | 'Y' | 'Z' | 'I' | 'J') {
        if fracao.len() > 3 {
            return Err(format!(
                "{letra}{texto} tem mais de 3 casas decimais: o conferidor lê até a micrômetro (milésimo de mm)"
            ));
        }
        let mut casas = fracao.to_owned();
        while casas.len() < 3 {
            casas.push('0');
        }
        let decimal: i64 = casas
            .parse()
            .map_err(|_| format!("número ilegível na palavra {letra}"))?;
        let micro = parte_inteira
            .checked_mul(1000)
            .and_then(|v| v.checked_add(decimal))
            .ok_or_else(|| format!("{letra}{texto} grande demais"))?;
        return Ok(if negativo { -micro } else { micro });
    }
    if !fracao.is_empty() {
        return Err(format!(
            "{letra}{texto}: a palavra {letra} é inteira, sem casas decimais"
        ));
    }
    if negativo {
        return Err(format!(
            "{letra}{texto}: a palavra {letra} não aceita valor negativo"
        ));
    }
    Ok(parte_inteira)
}

/// Um corte da trajetória esperada, na ordem em que a máquina o faz.
struct Esperado {
    ferramenta: u32,
    /// Onde a ferramenta está antes do corte (o rápido anterior ou o corte anterior).
    inicio: Option<(i64, i64, i64)>,
    fim: (i64, i64, i64),
    /// `Some((cx, cy, horario))` quando é arco; `None` quando é corte reto.
    arco: Option<(i64, i64, bool)>,
    avanco: u32,
}

/// Os cortes da trajetória, na ordem das operações. O rápido só fornece o início.
fn esperados(ops: &[Operacao]) -> Vec<Esperado> {
    let mut v = Vec::new();
    for op in ops {
        let mut anterior: Option<(i64, i64, i64)> = None;
        for m in &op.movimentos {
            match *m {
                Movimento::Rapido { x, y, z } => anterior = Some((x, y, z)),
                Movimento::Corte { x, y, z, avanco } => {
                    v.push(Esperado {
                        ferramenta: op.ferramenta,
                        inicio: anterior,
                        fim: (x, y, z),
                        arco: None,
                        avanco,
                    });
                    anterior = Some((x, y, z));
                }
                Movimento::Arco {
                    x,
                    y,
                    z,
                    cx,
                    cy,
                    horario,
                    avanco,
                } => {
                    v.push(Esperado {
                        ferramenta: op.ferramenta,
                        inicio: anterior,
                        fim: (x, y, z),
                        arco: Some((cx, cy, horario)),
                        avanco,
                    });
                    anterior = Some((x, y, z));
                }
            }
        }
    }
    v
}

/// Compara, em ordem, os cortes lidos com os esperados. Para na primeira divergência.
fn comparar(trechos: &[TrechoLido], esperados: &[Esperado], passo: i64) -> Result<(), Divergencia> {
    let mut k = 0usize;
    for e in esperados {
        let Some(t) = trechos.get(k) else {
            return Err(linha_erro(
                0,
                format!(
                    "falta corte: a peça pede corte até {} com a T{} e o programa não faz essa parte; a peça sai com pedaço sem cortar",
                    ponto_mm(e.fim),
                    e.ferramenta
                ),
            ));
        };
        let consumidos = match (e.arco, t.movimento) {
            (None, Movimento::Corte { .. }) => {
                confere_trecho(t, e, passo)?;
                1
            }
            (Some(_), Movimento::Arco { .. }) => {
                confere_arco(t, e, passo)?;
                1
            }
            (Some(_), Movimento::Corte { .. }) => {
                sequencia_de_cortes(trechos.get(k..).unwrap_or(&[]), e, passo)?
            }
            (None, _) => {
                return Err(linha_erro(
                    t.linha,
                    format!(
                        "a peça pede corte reto até {} e o programa faz um arco: a fresa segue outro caminho",
                        ponto_mm(e.fim)
                    ),
                ));
            }
            (Some(_), _) => {
                return Err(linha_erro(
                    t.linha,
                    format!(
                        "a peça pede arco até {} e o programa não faz esse arco: a peça sai com outra forma",
                        ponto_mm(e.fim)
                    ),
                ));
            }
        };
        k += consumidos;
    }
    if let Some(extra) = trechos.get(k) {
        return Err(linha_erro(
            extra.linha,
            "corte a mais: o programa corta onde a peça não pede; a fresa risca ou fura o que devia ficar inteiro".to_owned(),
        ));
    }
    Ok(())
}

/// Confere o início, o fim e o avanço de um trecho, com a ferramenta.
fn confere_pontas(
    t: &TrechoLido,
    e: &Esperado,
    fim: (i64, i64, i64),
    avanco: u32,
    passo: i64,
) -> Result<(), Divergencia> {
    if t.ferramenta != e.ferramenta {
        return Err(linha_erro(
            t.linha,
            format!(
                "a peça pede a ferramenta T{} aqui e o programa usa a T{}: a fresa errada faz o corte errado",
                e.ferramenta, t.ferramenta
            ),
        ));
    }
    if e.inicio
        .is_some_and(|inicio| !perto(t.inicio, inicio, passo))
    {
        let inicio = e.inicio.unwrap_or(t.inicio);
        return Err(linha_erro(
            t.linha,
            format!(
                "o corte começa em {} e a peça pede que comece em {}: é assim que uma subida esquecida aparece; a fresa risca a peça no lugar errado",
                ponto_mm(t.inicio),
                ponto_mm(inicio)
            ),
        ));
    }
    if !perto(fim, e.fim, passo) {
        return Err(linha_erro(
            t.linha,
            format!(
                "o corte termina em {} e a peça pede {}: a medida da peça sai errada",
                ponto_mm(fim),
                ponto_mm(e.fim)
            ),
        ));
    }
    if avanco != e.avanco {
        return Err(linha_erro(
            t.linha,
            format!(
                "avanço F{avanco} no corte, e a peça pede F{}: a velocidade muda o acabamento e pode quebrar a fresa",
                e.avanco
            ),
        ));
    }
    Ok(())
}

/// Um corte reto lido contra um corte reto esperado.
fn confere_trecho(t: &TrechoLido, e: &Esperado, passo: i64) -> Result<(), Divergencia> {
    let Movimento::Corte { x, y, z, avanco } = t.movimento else {
        return Err(linha_erro(
            t.linha,
            "erro interno: o trecho de corte não é corte".to_owned(),
        ));
    };
    confere_pontas(t, e, (x, y, z), avanco, passo)
}

/// Um arco lido contra um arco esperado: mesmo sentido, mesmo centro (2 passos) e mesmas pontas.
fn confere_arco(t: &TrechoLido, e: &Esperado, passo: i64) -> Result<(), Divergencia> {
    let Movimento::Arco {
        x,
        y,
        z,
        cx,
        cy,
        horario,
        avanco,
    } = t.movimento
    else {
        return Err(linha_erro(
            t.linha,
            "erro interno: o trecho de arco não é arco".to_owned(),
        ));
    };
    let Some((ecx, ecy, ehorario)) = e.arco else {
        return Err(linha_erro(
            t.linha,
            "erro interno: arco lido contra corte reto".to_owned(),
        ));
    };
    if horario != ehorario {
        return Err(linha_erro(
            t.linha,
            format!(
                "o arco da peça é {} e o programa faz {}: a fresa corta o lado de fora do que a peça pede",
                sentido(ehorario),
                sentido(horario)
            ),
        ));
    }
    if (cx - ecx).abs() > 2 * passo || (cy - ecy).abs() > 2 * passo {
        return Err(linha_erro(
            t.linha,
            format!(
                "centro do arco em X {} Y {} mm, e a peça pede X {} Y {}: o arco sai do desenho",
                mm(cx),
                mm(cy),
                mm(ecx),
                mm(ecy)
            ),
        ));
    }
    confere_pontas(t, e, (x, y, z), avanco, passo)
}

/// Um arco esperado feito por uma sequência de G1: cada ponto e cada meio de segmento perto do
/// círculo (30 µm mais 2 passos), o ângulo sempre avançando no sentido pedido, e o Z linear no ângulo.
/// Devolve quantos trechos consumiu, até o ponto final do arco.
fn sequencia_de_cortes(seg: &[TrechoLido], e: &Esperado, passo: i64) -> Result<usize, Divergencia> {
    let (Some((cx, cy, horario)), Some(inicio)) = (e.arco, e.inicio) else {
        return Err(linha_erro(
            0,
            "erro interno: arco esperado sem ponto inicial na trajetória".to_owned(),
        ));
    };
    let total = varrido_rad((inicio.0, inicio.1), (e.fim.0, e.fim.1), (cx, cy), horario);
    if total <= 0.0 {
        return Err(linha_erro(
            0,
            "erro interno: arco esperado sem varrido".to_owned(),
        ));
    }
    let raio = raio_de(inicio.0 - cx, inicio.1 - cy);
    let tol_raio = 30 + 2 * passo;
    let tol_z = (2 * passo) as f64;
    let z0 = inicio.2 as f64;
    let dz = (e.fim.2 - inicio.2) as f64;
    let mut anterior = inicio;
    let mut ang_anterior = ((inicio.1 - cy) as f64).atan2((inicio.0 - cx) as f64);
    let mut acumulado = 0.0_f64;
    let mut ultima_linha = 0;
    for (n, t) in seg.iter().enumerate() {
        ultima_linha = t.linha;
        let Movimento::Corte { x, y, z, avanco } = t.movimento else {
            return Err(linha_erro(
                t.linha,
                "o arco da peça acaba antes: o programa faz outra coisa no meio dele".to_owned(),
            ));
        };
        if t.ferramenta != e.ferramenta {
            return Err(linha_erro(
                t.linha,
                format!(
                    "a peça pede a ferramenta T{} no arco e o programa usa a T{}",
                    e.ferramenta, t.ferramenta
                ),
            ));
        }
        if avanco != e.avanco {
            return Err(linha_erro(
                t.linha,
                format!(
                    "avanço F{avanco} no arco feito de cortes, e a peça pede F{}",
                    e.avanco
                ),
            ));
        }
        if !perto(t.inicio, anterior, passo) {
            return Err(linha_erro(
                t.linha,
                format!(
                    "o caminho do arco não é contínuo: o corte começa em {} e o anterior parou em {}",
                    ponto_mm(t.inicio),
                    ponto_mm(anterior)
                ),
            ));
        }
        let ang_fim = ((y - cy) as f64).atan2((x - cx) as f64);
        let delta = if horario {
            (ang_anterior - ang_fim).rem_euclid(TAU)
        } else {
            (ang_fim - ang_anterior).rem_euclid(TAU)
        };
        if !(delta > 0.0 && delta < PI) {
            return Err(linha_erro(
                t.linha,
                "o caminho do arco volta ou para no mesmo ponto: a fresa não anda pelo círculo na ordem certa".to_owned(),
            ));
        }
        let meio = (
            (anterior.0 + x) / 2,
            (anterior.1 + y) / 2,
            (anterior.2 + z) / 2,
        );
        let raio_fim = raio_de(x - cx, y - cy);
        let raio_meio = raio_de(meio.0 - cx, meio.1 - cy);
        if (raio_fim - raio).abs() > tol_raio || (raio_meio - raio).abs() > tol_raio {
            return Err(linha_erro(
                t.linha,
                format!(
                    "o corte sai do arco: passa a {} mm do centro, e a peça pede {} mm; a peça sai com outra forma",
                    mm(raio_fim),
                    mm(raio)
                ),
            ));
        }
        acumulado += delta;
        let z_esperado = |a: f64| z0 + dz * (a / total);
        if (z as f64 - z_esperado(acumulado)).abs() > tol_z
            || (meio.2 as f64 - z_esperado(acumulado - delta / 2.0)).abs() > tol_z
        {
            return Err(linha_erro(
                t.linha,
                "a hélice não desce linear com o ângulo: o Z do arco sai da linha que a peça pede"
                    .to_owned(),
            ));
        }
        if perto((x, y, z), e.fim, passo) {
            return Ok(n + 1);
        }
        anterior = (x, y, z);
        ang_anterior = ang_fim;
    }
    Err(linha_erro(
        ultima_linha,
        format!(
            "o arco não chega ao fim: o programa para antes de {}, que a peça pede",
            ponto_mm(e.fim)
        ),
    ))
}

/// Uma divergência de um trecho: a linha entra no texto (linha 0 é do programa todo).
fn linha_erro(linha: usize, mensagem: String) -> Divergencia {
    let mensagem = if linha == 0 {
        mensagem
    } else {
        format!("linha {linha}: {mensagem}")
    };
    Divergencia { linha, mensagem }
}

/// Dois pontos a até `tol` µm em cada eixo.
fn perto(a: (i64, i64, i64), b: (i64, i64, i64), tol: i64) -> bool {
    (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol && (a.2 - b.2).abs() <= tol
}

fn ponto_mm(p: (i64, i64, i64)) -> String {
    format!("X {} Y {} Z {} mm", mm(p.0), mm(p.1), mm(p.2))
}

fn sentido(horario: bool) -> &'static str {
    if horario {
        "horário (G2)"
    } else {
        "anti-horário (G3)"
    }
}

/// Micrômetros em texto de milímetros, com três casas (sem ponto flutuante).
fn mm(v: i64) -> String {
    let sinal = if v < 0 { "-" } else { "" };
    format!(
        "{sinal}{}.{:03}",
        v.unsigned_abs() / 1000,
        v.unsigned_abs() % 1000
    )
}

/// Raio do arco: a distância, em micrômetros inteiros, do centro ao ponto (dx, dy).
fn raio_de(dx: i64, dy: i64) -> i64 {
    let quadrado = i128::from(dx) * i128::from(dx) + i128::from(dy) * i128::from(dy);
    i64::try_from(raiz(quadrado.unsigned_abs())).unwrap_or(i64::MAX)
}

/// Raiz quadrada inteira (a parte inteira), pelo método de Newton.
fn raiz(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// Varrido do arco, em radianos, de `inicio` a `fim` ao redor de `centro`, no sentido pedido.
fn varrido_rad(inicio: (i64, i64), fim: (i64, i64), centro: (i64, i64), horario: bool) -> f64 {
    let a0 = ((inicio.1 - centro.1) as f64).atan2((inicio.0 - centro.0) as f64);
    let a1 = ((fim.1 - centro.1) as f64).atan2((fim.0 - centro.0) as f64);
    if horario {
        (a0 - a1).rem_euclid(TAU)
    } else {
        (a1 - a0).rem_euclid(TAU)
    }
}

//! Girar e Escala no modo de edição (2D, parte E), em três cliques. Girar: o centro, a direção de onde o giro começa e a
//! direção final (ou o ângulo digitado). Escala: o ponto fixo, a referência e o tamanho (ou o fator, ou a medida
//! final). O que é pego, a prévia, a gravação, a cópia e o Esc são os do Mover (`transformar_livre.rs`). Só dentro do
//! modo.

use modelo_livre::{DMat4, DVec3};

use super::Sessao;
use super::desenho_livre::{
    PlanoDoClique, PontoDoDesenho, captura_exata, direcao_no_objeto, direcao_para_o_observador,
    indice_da_trava, plano_do_clique, plano_e_segundo_ponto, segundo_ponto_no_plano,
};
use super::edicao_livre::{EdicaoLivre, Pecas};
use super::transformar_livre::{
    COPIA_NO_MESMO_LUGAR, FrasesDaAcao, PegadaDeTransformar, com_o_ctrl, linha_no_mundo,
    linhas_da_previa,
};
use crate::inferencia::{
    Captura, TOLERANCIA_CAPTURA_PX, TipoCaptura, mundo_de_metros, ponto_objeto_de_mundo,
};
use crate::medida::formatar_mm;
use crate::plano_de_desenho::{
    EIXOS_DO_OBJETO, eixo_do_objeto, normal_do_plano, ponto_do_desenho, projetar_no_plano,
};

/// Abaixo disto (metros), o segundo ponto é o próprio centro (ou o próprio ponto fixo).
const MESMO_CENTRO_M: f64 = 1e-6;
/// Abaixo deste ângulo (graus) entre o raio do cursor e o plano do giro (ou o eixo da escala), o raio não mede.
const ANGULO_MINIMO_DO_RAIO_GRAUS: f64 = 15.0;

const E_O_CENTRO: &str = "Esse ponto é o próprio centro: escolha outro.";
const SEM_PONTO_NO_PLANO: &str =
    "Sem ponto no plano do giro: aponte para uma ponta ou gire a vista.";
const VISTA_DE_LADO: &str = "Vista de lado: digite o ângulo ou gire a vista.";
const ANGULO_NAO_LIDO: &str = "Digite o ângulo em graus.";
const ANGULO_GRANDE: &str = "Digite um ângulo entre -360 e 360.";
const ANGULO_ZERO: &str = "Esse ângulo não muda nada.";
const GIRO_ENTORTA: &str =
    "Uma face deixaria de ser plana. Gire a peça inteira. Nada foi alterado.";
/// O fator, em módulo, vai de 1e-6 a 1e6.
const MENOR_FATOR: f64 = 1e-6;
const MAIOR_FATOR: f64 = 1e6;
const E_O_PONTO_FIXO: &str = "A referência é o próprio ponto fixo: escolha outro.";
const REFERENCIA_NO_EIXO: &str =
    "Nesse eixo a referência está na mesma posição do ponto fixo: escolha outra ou solte a trava.";
const ESCALA_NAO_MEDE: &str =
    "Nesta vista o cursor não mede: digite o fator ou a medida, ou gire a vista.";
const FATOR_NAO_SERVE: &str = "Esse fator não serve.";
const TAMANHO_IGUAL: &str = "O tamanho não mudou.";
const ESCALA_ENTORTA: &str =
    "Uma face deixaria de ser plana. Escolha a peça inteira. Nada foi alterado.";

/// Um número com até `casas` decimais, vírgula, sem zeros à direita e sem "-0".
fn numero_curto(x: f64, casas: i32) -> String {
    let m = 10f64.powi(casas);
    let r = (x * m).round() / m;
    let r = if r == 0.0 { 0.0 } else { r };
    format!("{r}").replace('.', ",")
}

/// O giro de `graus` (anti-horário visto da ponta de `n`, unitária) em torno da reta por `centro`, em metros do objeto.
/// Múltiplo de 90° usa seno e cosseno exatos: nada de 6e-17 sobrando nas coordenadas.
fn matriz_do_giro(centro: DVec3, n: DVec3, graus: f64) -> DMat4 {
    let volta = graus.rem_euclid(360.0);
    let (sen, cos) = if volta == 0.0 {
        (0.0, 1.0)
    } else if volta == 90.0 {
        (1.0, 0.0)
    } else if volta == 180.0 {
        (0.0, -1.0)
    } else if volta == 270.0 {
        (-1.0, 0.0)
    } else {
        graus.to_radians().sin_cos()
    };
    // Rodrigues, coluna a coluna.
    let gira = |p: DVec3| p * cos + n.cross(p) * sen + n * (n.dot(p) * (1.0 - cos));
    let [x, y, z] = EIXOS_DO_OBJETO.map(gira);
    let t = centro - gira(centro);
    DMat4::from_cols_array(&[
        x.x, x.y, x.z, 0.0, y.x, y.y, y.z, 0.0, z.x, z.y, z.z, 0.0, t.x, t.y, t.z, 1.0,
    ])
}

/// O ângulo de `de` até `ate` (vetores no plano de normal `n`), em graus, de -180 a 180.
fn angulo_em_graus(n: DVec3, de: DVec3, ate: DVec3) -> f64 {
    de.cross(ate).dot(n).atan2(de.dot(ate)).to_degrees()
}

/// O que um ponto do objeto tem na tela, longe do cursor (mais que a tolerância da captura). Serve para não ficar preso:
/// uma aresta do que está sendo girado pode dar "nada muda" com o cursor longe do ponto que ela representa.
fn longe_do_cursor(pecas: &Pecas, p: DVec3, pos: (f64, f64)) -> bool {
    let (w, h) = pecas.viewport;
    pecas
        .camera
        .projetar(mundo_de_metros(&pecas.transformacao, p), w, h)
        .is_none_or(|(x, y, _)| (x - pos.0).hypot(y - pos.1) > TOLERANCIA_CAPTURA_PX * pecas.escala)
}

/// A normal do giro (unitária, no objeto): a da trava, ou a do plano do clique, virada para quem olha. Assim o ângulo
/// positivo é sempre anti-horário na tela.
fn normal_do_giro(pecas: &Pecas, pegada: &PegadaDeTransformar, trava: Option<usize>) -> DVec3 {
    let n = trava.map_or(pegada.plano.normal, |i| EIXOS_DO_OBJETO[i]);
    let n = match eixo_do_objeto(n) {
        Some((i, sinal)) => EIXOS_DO_OBJETO[i] * sinal,
        None => n,
    };
    let vista = direcao_para_o_observador(&pecas.camera, &pecas.transformacao, pegada.partida);
    if n.dot(vista) < 0.0 { -n } else { n }
}

/// O plano do giro no primeiro clique, sem a trava. Numa ponta, numa aresta ou na origem há mais de uma face, e a que está
/// sob o cursor é acaso do arredondamento: vale a regra da vista (o plano XY do objeto, ou o vertical mais de frente se a
/// vista é de lado). No meio de uma face, vale a face, como no Círculo.
pub(crate) fn plano_do_giro(pecas: &Pecas, pos: (f64, f64), captura: &Captura) -> PlanoDoClique {
    let plano = plano_do_clique(pecas, pos, captura);
    if !matches!(
        captura.tipo,
        TipoCaptura::Ponta | TipoCaptura::Origem | TipoCaptura::Meio | TipoCaptura::Aresta
    ) {
        return plano;
    }
    let vista = direcao_para_o_observador(&pecas.camera, &pecas.transformacao, plano.origem);
    PlanoDoClique {
        normal: normal_do_plano(None, None, vista),
        da_face: false,
        ..plano
    }
}

/// O que o cursor diz: um valor (graus, ou fator), ou a frase de por que não há valor.
type DoCursor = Result<f64, &'static str>;

/// Se o raio do cursor em `pos` faz pelo menos 15° com o plano de normal `n`.
fn raio_mede_no_plano(pecas: &Pecas, pos: (f64, f64), n: DVec3) -> bool {
    let (w, h) = pecas.viewport;
    pecas
        .camera
        .raio_do_pixel(pos.0, pos.1, w, h)
        .is_some_and(|raio| {
            let d = direcao_no_objeto(&pecas.transformacao, raio.direcao);
            d.dot(n).abs() >= ANGULO_MINIMO_DO_RAIO_GRAUS.to_radians().sin()
        })
}

/// O ângulo do cursor: pela captura exata, projetada no plano; senão, pelo raio no plano, no grau inteiro mais perto.
fn angulo_do_cursor(
    pecas: &Pecas,
    pegada: &PegadaDeTransformar,
    n: DVec3,
    captura: Option<&Captura>,
    pos: Option<(f64, f64)>,
) -> DoCursor {
    let pos = pos.ok_or(VISTA_DE_LADO)?;
    let c = pegada.partida;
    // A conta passa pela altura do segundo ponto: com o cursor em cima dele o ângulo é zero, mesmo fora do plano do centro.
    let p1 = pegada.segundo.ok_or(E_O_CENTRO)?;
    let u = projetar_no_plano(p1, c, n) - c;
    if u.length() < MESMO_CENTRO_M {
        return Err(E_O_CENTRO);
    }
    if let Some(cap) = captura.filter(|cap| captura_exata(cap.tipo)) {
        let p = projetar_no_plano(cap.ponto_objeto, c, n);
        let v = p - c;
        let a = angulo_em_graus(n, u, v);
        let nada = v.length() < MESMO_CENTRO_M || a.abs() < 1e-9;
        if !(nada && longe_do_cursor(pecas, projetar_no_plano(cap.ponto_objeto, p1, n), pos)) {
            return if v.length() < MESMO_CENTRO_M {
                Err(E_O_CENTRO)
            } else {
                Ok(a)
            };
        }
    }
    if !raio_mede_no_plano(pecas, pos, n) {
        return Err(VISTA_DE_LADO);
    }
    let p = segundo_ponto_no_plano(pecas, pos, None, p1, n, &pecas.transformacao)
        .ok_or(VISTA_DE_LADO)?;
    let p = projetar_no_plano(p, c, n);
    if (p - c).length() < MESMO_CENTRO_M {
        return Err(E_O_CENTRO);
    }
    let a = angulo_em_graus(n, u, p - c).round();
    Ok(if a == 0.0 { 0.0 } else { a })
}

/// O ângulo digitado, em graus.
fn angulo_digitado(e: &EdicaoLivre) -> DoCursor {
    let a = e.caixa.numero_puro().ok_or(ANGULO_NAO_LIDO)?;
    if a.abs() > 360.0 {
        Err(ANGULO_GRANDE)
    } else {
        Ok(a)
    }
}

/// A matriz da escala de fator `k` por `fixo` (metros do objeto): nos três eixos, ou só no `eixo` do objeto.
fn matriz_da_escala(fixo: DVec3, eixo: Option<usize>, k: f64) -> DMat4 {
    let mut s = eixo.map_or(DVec3::splat(k), |_| DVec3::ONE);
    if let Some(i) = eixo {
        s[i] = k;
    }
    DMat4::from_translation(fixo - fixo * s) * DMat4::from_scale(s)
}

/// A direção e o comprimento da escala: a unitária de F a R (uniforme), ou o eixo travado, e quanto R está de F nela
/// (com sinal no eixo).
fn regua_da_escala(
    fixo: DVec3,
    referencia: DVec3,
    eixo: Option<usize>,
) -> Result<(DVec3, f64), &'static str> {
    let v = referencia - fixo;
    if v.length() < MESMO_CENTRO_M {
        return Err(E_O_PONTO_FIXO);
    }
    match eixo {
        None => Ok((v.normalize(), v.length())),
        Some(i) if v[i].abs() < MESMO_CENTRO_M => Err(REFERENCIA_NO_EIXO),
        Some(i) => Ok((EIXOS_DO_OBJETO[i], v[i])),
    }
}

/// O fator do cursor: a posição, ao longo da direção da escala, da captura exata, ou do ponto mais perto do raio na reta
/// que passa pela referência (nesse caso, com 3 casas). Com o cursor em cima da referência, o fator é 1.
fn fator_do_cursor(
    pecas: &Pecas,
    fixo: DVec3,
    referencia: DVec3,
    (dir, comprimento): (DVec3, f64),
    captura: Option<&Captura>,
    pos: Option<(f64, f64)>,
) -> DoCursor {
    let pos = pos.ok_or(ESCALA_NAO_MEDE)?;
    if let Some(cap) = captura.filter(|cap| captura_exata(cap.tipo)) {
        let d = (cap.ponto_objeto - fixo).dot(dir);
        let nada = d.abs() < MESMO_CENTRO_M || (d - comprimento).abs() < MESMO_CENTRO_M;
        if !(nada && longe_do_cursor(pecas, referencia + dir * (d - comprimento), pos)) {
            return Ok(d / comprimento);
        }
    }
    let t = &pecas.transformacao;
    let (w, h) = pecas.viewport;
    let raio = pecas
        .camera
        .raio_do_pixel(pos.0, pos.1, w, h)
        .ok_or(ESCALA_NAO_MEDE)?;
    let d_raio = direcao_no_objeto(t, raio.direcao);
    if d_raio.cross(dir).length() < ANGULO_MINIMO_DO_RAIO_GRAUS.to_radians().sin() {
        return Err(ESCALA_NAO_MEDE);
    }
    let dir_mundo = t.aplicar_vetor([dir.x, dir.y, dir.z]);
    let q = crate::fita::raio_reta(&raio, mundo_de_metros(t, referencia), dir_mundo)
        .ok_or(ESCALA_NAO_MEDE)?;
    let k = (ponto_objeto_de_mundo(t, q) - fixo).dot(dir) / comprimento;
    Ok((k * 1000.0).round() / 1000.0)
}

/// O fator digitado: número puro é o fator; com unidade, é a medida final de F a R (que não espelha).
fn fator_digitado(e: &EdicaoLivre, comprimento: f64) -> Result<f64, String> {
    if e.caixa.texto().chars().any(char::is_alphabetic) {
        let mm = e.caixa.valor_mm().map_err(|erro| erro.to_string())?;
        return Ok(mm / 1000.0 / comprimento.abs());
    }
    match e.caixa.numero_puro() {
        Some(k) => Ok(k),
        None => Err(e
            .caixa
            .valor_com_sinal_mm()
            .map_or_else(|erro| erro.to_string(), |_| FATOR_NAO_SERVE.to_owned())),
    }
}

/// A frase do fator que não serve, ou que não muda nada.
fn recusa_do_fator(k: f64) -> Option<&'static str> {
    if !(MENOR_FATOR..=MAIOR_FATOR).contains(&k.abs()) {
        Some(FATOR_NAO_SERVE)
    } else if (k - 1.0).abs() < 1e-9 {
        Some(TAMANHO_IGUAL)
    } else {
        None
    }
}

impl Sessao {
    /// Um clique com Girar: a captura é a do cursor.
    pub(crate) fn clicar_girar(&mut self, pos: (f64, f64)) {
        self.garantir_captura();
        let captura = self.edicao_livre.as_ref().and_then(|e| e.captura);
        self.clicar_girar_com(pos, captura);
    }

    /// O clique do Girar com a captura dada: o centro (e o que é pego), a direção inicial, ou o ângulo.
    pub(crate) fn clicar_girar_com(&mut self, pos: (f64, f64), captura: Option<Captura>) {
        if !self.mover_tem_pegada() {
            if self.pegar_o_alvo(pos, captura) {
                self.atualizar_previa_do_girar();
            }
            return;
        }
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        let trava = e.inferencia.trava;
        let Some(pegada) = e.transformar.pegada.as_deref_mut() else {
            return;
        };
        if pegada.segundo.is_some() {
            let n = normal_do_giro(&pecas, pegada, indice_da_trava(trava));
            match angulo_do_cursor(&pecas, pegada, n, captura.as_ref(), Some(pos)) {
                Ok(a) => {
                    self.gravar_giro(a);
                }
                Err(frase) => self.mensagem = frase.to_owned(),
            }
            return;
        }
        // O segundo ponto: a mesma conta do Círculo (o plano pode passar à face que contém os dois pontos).
        let inicio = PontoDoDesenho {
            objeto: pegada.partida,
            mundo: pegada.partida_mundo,
            alvo: pegada.alvo,
        };
        let (_, normal, da_face, p) =
            plano_e_segundo_ponto(&pecas, pos, inicio, pegada.plano, trava);
        let Some(p) = p else {
            self.mensagem = SEM_PONTO_NO_PLANO.to_owned();
            return;
        };
        if (p - pegada.partida).length() < MESMO_CENTRO_M {
            self.mensagem = E_O_CENTRO.to_owned();
            return;
        }
        if trava.is_none() {
            pegada.plano.normal = normal;
            pegada.plano.da_face = da_face.is_some();
        }
        // O ponto capturado, na altura dele; a direção é a sua projeção no plano.
        pegada.segundo = Some(
            captura
                .filter(|c| captura_exata(c.tipo))
                .map_or(p, |c| c.ponto_objeto),
        );
        e.caixa.limpar();
        self.mensagem.clear();
        self.atualizar_previa_do_girar();
    }

    /// Grava o giro de `graus` em torno do centro.
    fn gravar_giro(&mut self, graus: f64) -> bool {
        let Some(matriz) = self.matriz_do_giro_corrente(graus) else {
            return false;
        };
        let volta = graus.rem_euclid(360.0);
        if volta.min(360.0 - volta) < 1e-9 {
            self.mensagem = if self.copia_ligada() {
                COPIA_NO_MESMO_LUGAR
            } else {
                ANGULO_ZERO
            }
            .to_owned();
            return false;
        }
        let a = numero_curto(graus, 2);
        self.gravar_matriz(
            matriz,
            FrasesDaAcao {
                nome: "Girar",
                nada: ANGULO_ZERO,
                entorta: Some(GIRO_ENTORTA),
                feito: format!("Girado {a}°."),
                copiado: format!("Copiado com giro de {a}°."),
            },
        )
    }

    /// A matriz do giro de `graus` com a pegada e a trava de agora.
    fn matriz_do_giro_corrente(&mut self, graus: f64) -> Option<DMat4> {
        let pecas = self.pecas_da_edicao()?;
        let e = self.edicao_livre.as_ref()?;
        let pegada = e.transformar.pegada.as_deref()?;
        let n = normal_do_giro(&pecas, pegada, indice_da_trava(e.inferencia.trava));
        Some(matriz_do_giro(pegada.partida, n, graus))
    }

    /// O Enter do Girar: com a caixa vazia vale como o clique no cursor; com número, é o ângulo em graus.
    pub(crate) fn enter_girar(&mut self) {
        self.garantir_captura();
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let pegada = e.transformar.pegada.as_deref();
        if pegada.is_none_or(|p| p.segundo.is_none() && !e.caixa.vazia()) {
            self.mensagem = "Clique no centro e na direção antes de digitar o ângulo.".to_owned();
            return;
        }
        if e.caixa.vazia() {
            let captura = e.captura;
            match e.cursor {
                Some(pos) => self.clicar_girar_com(pos, captura),
                None => self.mensagem = VISTA_DE_LADO.to_owned(),
            }
            return;
        }
        match angulo_digitado(e) {
            Ok(a) => {
                self.gravar_giro(a);
            }
            Err(frase) => self.mensagem = frase.to_owned(),
        }
    }

    /// A prévia e o rodapé do Girar: depois do centro, a linha até o cursor; depois da direção, a peça girada e as duas
    /// linhas do ângulo.
    pub(crate) fn atualizar_previa_do_girar(&mut self) {
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let t = pecas.transformacao;
        let (linhas, medidas) = match e.transformar.pegada.as_deref() {
            None => (Vec::new(), None),
            Some(p) if p.segundo.is_none() => {
                (linha_ate_o_cursor(&t, p.partida, e.captura.as_ref()), None)
            }
            Some(p) => {
                let n = normal_do_giro(&pecas, p, indice_da_trava(e.inferencia.trava));
                let do_cursor = angulo_do_cursor(&pecas, p, n, e.captura.as_ref(), e.cursor);
                let valor = if e.caixa.vazia() {
                    do_cursor
                } else {
                    angulo_digitado(e)
                };
                let graus = valor.or(do_cursor).unwrap_or(0.0);
                let m = matriz_do_giro(p.partida, n, graus);
                let mut linhas =
                    linhas_da_previa(&t, p, e.transformar.copia, |q| m.transform_point3(q));
                if let Some(p1) = p.segundo {
                    let p1 = projetar_no_plano(p1, p.partida, n);
                    linhas.push(linha_no_mundo(&t, p.partida, p1));
                    linhas.push(linha_no_mundo(&t, p.partida, m.transform_point3(p1)));
                }
                let verbo = if e.transformar.copia {
                    "Copiar"
                } else {
                    "Girar"
                };
                let medidas = match valor {
                    Ok(a) => format!("{verbo}: {}°", numero_curto(a, 2)),
                    Err(frase) => frase.to_owned(),
                };
                (linhas, Some(medidas))
            }
        };
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.previa = linhas;
            e.desenho.medidas = medidas;
        }
    }

    /// O rodapé do Girar.
    pub(crate) fn texto_do_passo_do_girar(&self) -> String {
        let Some(e) = self.edicao_livre.as_ref() else {
            return String::new();
        };
        let copia = e.transformar.copia;
        let texto = match e.transformar.pegada.as_deref() {
            None if e.escolhidos.is_empty() && copia => {
                "Copiar: clique no que quer copiar. O ponto do clique é o centro do giro. Esc sai."
                    .to_owned()
            }
            None if e.escolhidos.is_empty() => {
                "Clique no que quer girar: o ponto do clique é o centro. Esc sai.".to_owned()
            }
            None if copia => "Copiar: clique no centro do giro. Esc sai.".to_owned(),
            None => "Clique no centro do giro. Esc sai.".to_owned(),
            Some(p) if p.segundo.is_none() => {
                "Clique na direção de onde o giro começa. Setas escolhem o eixo. Esc cancela."
                    .to_owned()
            }
            Some(_) => self.medidas_e_proximo(
                e.desenho.medidas.as_deref(),
                "Clique na direção final, ou digite o ângulo e tecle Enter. Esc cancela.",
            ),
        };
        com_o_ctrl(&texto, copia, "girar")
    }
}

impl Sessao {
    /// Um clique com Escala: a captura é a do cursor.
    pub(crate) fn clicar_escala(&mut self, pos: (f64, f64)) {
        self.garantir_captura();
        let captura = self.edicao_livre.as_ref().and_then(|e| e.captura);
        self.clicar_escala_com(pos, captura);
    }

    /// O clique da Escala com a captura dada: o ponto fixo (e o que é pego), a referência, ou o tamanho.
    pub(crate) fn clicar_escala_com(&mut self, pos: (f64, f64), captura: Option<Captura>) {
        if !self.mover_tem_pegada() {
            if self.pegar_o_alvo(pos, captura) {
                self.atualizar_previa_da_escala();
            }
            return;
        }
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        let eixo = indice_da_trava(e.inferencia.trava);
        let Some(pegada) = e.transformar.pegada.as_deref_mut() else {
            return;
        };
        let fixo = pegada.partida;
        if let Some(r) = pegada.segundo {
            let k = regua_da_escala(fixo, r, eixo).and_then(|regua| {
                fator_do_cursor(&pecas, fixo, r, regua, captura.as_ref(), Some(pos))
            });
            match k {
                Ok(k) => {
                    self.gravar_escala(k);
                }
                Err(frase) => self.mensagem = frase.to_owned(),
            }
            return;
        }
        let Some(captura) = captura else {
            return;
        };
        // A referência é a captura, com o mesmo alinhamento do destino do Mover (a partir do ponto fixo).
        let r = ponto_do_desenho(Some(fixo), &captura);
        if let Err(frase) = regua_da_escala(fixo, r, eixo) {
            self.mensagem = frase.to_owned();
            return;
        }
        pegada.segundo = Some(r);
        e.caixa.limpar();
        self.mensagem.clear();
        self.atualizar_previa_da_escala();
    }

    /// Grava a escala de fator `k` (nos três eixos, ou só no travado).
    fn gravar_escala(&mut self, k: f64) -> bool {
        let Some(e) = self.edicao_livre.as_ref() else {
            return false;
        };
        let Some(pegada) = e.transformar.pegada.as_deref() else {
            return false;
        };
        if let Some(frase) = recusa_do_fator(k) {
            let igual = frase == TAMANHO_IGUAL && self.copia_ligada();
            self.mensagem = if igual { COPIA_NO_MESMO_LUGAR } else { frase }.to_owned();
            return false;
        }
        let matriz = matriz_da_escala(pegada.partida, indice_da_trava(e.inferencia.trava), k);
        let fator = numero_curto(k, 3);
        self.gravar_matriz(
            matriz,
            FrasesDaAcao {
                nome: "Escala",
                nada: TAMANHO_IGUAL,
                entorta: Some(ESCALA_ENTORTA),
                feito: format!("Escala de {fator} aplicada."),
                copiado: format!("Copiado com escala de {fator}."),
            },
        )
    }

    /// O Enter da Escala: com a caixa vazia vale como o clique no cursor; sem letra é o fator, com unidade é a medida.
    pub(crate) fn enter_escala(&mut self) {
        self.garantir_captura();
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let pegada = e.transformar.pegada.as_deref();
        if pegada.is_none_or(|p| p.segundo.is_none() && !e.caixa.vazia()) {
            self.mensagem = "Clique no ponto fixo e na referência antes de digitar.".to_owned();
            return;
        }
        if e.caixa.vazia() {
            let captura = e.captura;
            match e.cursor {
                Some(pos) => self.clicar_escala_com(pos, captura),
                None => self.mensagem = ESCALA_NAO_MEDE.to_owned(),
            }
            return;
        }
        let eixo = indice_da_trava(e.inferencia.trava);
        let Some((fixo, Some(r))) = pegada.map(|p| (p.partida, p.segundo)) else {
            return;
        };
        let k = regua_da_escala(fixo, r, eixo)
            .map_err(str::to_owned)
            .and_then(|(_, c)| fator_digitado(e, c));
        match k {
            Ok(k) => {
                self.gravar_escala(k);
            }
            Err(frase) => self.mensagem = frase,
        }
    }

    /// A prévia da Escala: depois do ponto fixo, a linha até o cursor; depois da referência, a peça no tamanho novo e a
    /// linha do ponto fixo até onde a referência vai.
    pub(crate) fn atualizar_previa_da_escala(&mut self) {
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let t = pecas.transformacao;
        let (linhas, medidas) = match e.transformar.pegada.as_deref().map(|p| (p, p.segundo)) {
            None => (Vec::new(), None),
            Some((p, None)) => (linha_ate_o_cursor(&t, p.partida, e.captura.as_ref()), None),
            Some((p, Some(r))) => {
                let eixo = indice_da_trava(e.inferencia.trava);
                let regua = regua_da_escala(p.partida, r, eixo);
                let do_cursor = regua
                    .and_then(|regua| {
                        fator_do_cursor(&pecas, p.partida, r, regua, e.captura.as_ref(), e.cursor)
                    })
                    .map_err(str::to_owned);
                let valor = match regua {
                    Ok((_, c)) if !e.caixa.vazia() => fator_digitado(e, c),
                    _ => do_cursor.clone(),
                };
                let k = valor.clone().or(do_cursor).unwrap_or(1.0);
                let m = matriz_da_escala(p.partida, eixo, k);
                let mut linhas =
                    linhas_da_previa(&t, p, e.transformar.copia, |q| m.transform_point3(q));
                linhas.push(linha_no_mundo(&t, p.partida, m.transform_point3(r)));
                let verbo = if e.transformar.copia {
                    "Copiar"
                } else {
                    "Escala"
                };
                let comprimento = regua.map_or(0.0, |(_, c)| c);
                let medidas = match valor {
                    Ok(k) => format!(
                        "{verbo}: {} ({})",
                        numero_curto(k, 3),
                        formatar_mm((k * comprimento).abs() * 1000.0)
                    ),
                    Err(frase) => frase,
                };
                (linhas, Some(medidas))
            }
        };
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.previa = linhas;
            e.desenho.medidas = medidas;
        }
    }

    /// O rodapé da Escala.
    pub(crate) fn texto_do_passo_da_escala(&self) -> String {
        let Some(e) = self.edicao_livre.as_ref() else {
            return String::new();
        };
        let copia = e.transformar.copia;
        let texto = match e.transformar.pegada.as_deref() {
            None if e.escolhidos.is_empty() && copia => {
                "Copiar: clique no que quer copiar. O ponto do clique é o ponto fixo. Esc sai."
                    .to_owned()
            }
            None if e.escolhidos.is_empty() => {
                "Clique no que quer escalar: o ponto do clique é o ponto fixo. Esc sai.".to_owned()
            }
            None if copia => "Copiar: clique no ponto fixo da escala. Esc sai.".to_owned(),
            None => "Clique no ponto fixo da escala. Esc sai.".to_owned(),
            Some(p) if p.segundo.is_none() => {
                "Clique no ponto de referência. Setas escalam num eixo só. Esc cancela.".to_owned()
            }
            Some(_) => self.medidas_e_proximo(
                e.desenho.medidas.as_deref(),
                "Clique no tamanho, ou digite o fator (2) ou a medida (900mm) e tecle Enter. Esc cancela.",
            ),
        };
        com_o_ctrl(&texto, copia, "escalar")
    }
}

/// A linha do primeiro ponto até o cursor, enquanto o segundo não vem.
fn linha_ate_o_cursor(
    t: &modelo::Transformacao,
    de: DVec3,
    captura: Option<&Captura>,
) -> Vec<vista3d::Linha3d> {
    captura
        .map(|c| linha_no_mundo(t, de, c.ponto_objeto))
        .into_iter()
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numero_curto_tira_zeros_e_usa_virgula() {
        assert_eq!(numero_curto(30.0, 2), "30");
        assert_eq!(numero_curto(22.5, 2), "22,5");
        assert_eq!(numero_curto(1.2345, 3), "1,235");
        assert_eq!(numero_curto(-0.0001, 2), "0");
    }

    #[test]
    fn giro_de_multiplo_de_90_e_exato() {
        // Seno e cosseno exatos: nada de 6e-17 nas coordenadas, para a comparação com `==`. Com o centro na origem,
        // a conta não soma nada que arredonde.
        let centro = DVec3::ZERO;
        for (graus, esperado) in [
            (0.0, DVec3::X),
            (90.0, DVec3::Y),
            (180.0, -DVec3::X),
            (270.0, -DVec3::Y),
            (360.0, DVec3::X),
            (-90.0, -DVec3::Y),
        ] {
            let m = matriz_do_giro(centro, DVec3::Z, graus);
            let ponto = m.transform_point3(centro + DVec3::X) - centro;
            assert_eq!(ponto, esperado, "giro de {graus}°");
        }
    }

    #[test]
    fn a_escala_e_o_giro_deixam_o_ponto_fixo_no_lugar() {
        // Conta: a escala com trava Z, a uniforme e o giro levam o próprio ponto fixo nele mesmo (± 1e-12).
        let fixo = DVec3::new(0.3, -0.2, 0.72);
        for m in [
            matriz_da_escala(fixo, Some(2), 0.5),
            matriz_da_escala(fixo, None, 2.5),
            matriz_do_giro(fixo, DVec3::Z, 37.0),
        ] {
            assert!((m.transform_point3(fixo) - fixo).length() < 1e-12);
        }
    }

    #[test]
    fn escala_uniforme_multiplica_a_distancia_ao_fixo() {
        let fixo = DVec3::ZERO;
        let m = matriz_da_escala(fixo, None, 2.0);
        assert_eq!(
            m.transform_point3(DVec3::new(0.6, 0.56, 0.72)),
            DVec3::new(1.2, 1.12, 1.44)
        );
    }

    #[test]
    fn regua_recusa_referencia_no_fixo_e_no_eixo_travado() {
        // |R − F| < 1e-6 m, e, com trava, |(R − F)·eixo| < 1e-6 m: as duas frases próprias.
        assert_eq!(
            regua_da_escala(DVec3::ZERO, DVec3::ZERO, None).unwrap_err(),
            E_O_PONTO_FIXO
        );
        assert_eq!(
            regua_da_escala(DVec3::ZERO, DVec3::new(0.6, 0.0, 0.0), Some(2)).unwrap_err(),
            REFERENCIA_NO_EIXO
        );
        // Com trava, o comprimento é o do eixo, com sinal; sem trava, a unitária de F a R e o módulo.
        let (dir, c) = regua_da_escala(DVec3::ZERO, DVec3::new(0.0, 0.0, -0.72), Some(2)).unwrap();
        assert_eq!((dir, c), (DVec3::Z, -0.72));
        let (dir, c) = regua_da_escala(DVec3::ZERO, DVec3::new(0.6, 0.0, 0.0), None).unwrap();
        assert_eq!((dir, c), (DVec3::X, 0.6));
    }

    #[test]
    fn angulo_entre_dois_eixos_e_o_sinal_do_giro() {
        assert!((angulo_em_graus(DVec3::Z, DVec3::X, DVec3::Y) - 90.0).abs() < 1e-12);
        assert!((angulo_em_graus(DVec3::Z, DVec3::Y, DVec3::X) + 90.0).abs() < 1e-12);
    }
}

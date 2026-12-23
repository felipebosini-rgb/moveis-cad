//! O diálogo "Inserir eletrodoméstico" e o painel da bandeja para o eletrodoméstico selecionado
//! (PR 5): o tipo, a variante, o acabamento, as medidas L × A × P, as folgas do nicho e a linha
//! calculada do nicho.
//!
//! A lógica (os textos, a leitura dos números, os limites e a receita) mora aqui e no pacote
//! `objetos`; o Slint só mostra o que este módulo manda e devolve o texto digitado. Na tela a ordem é
//! sempre L × A × P, como no painel do móvel; no modelo a medida é [X, Y, Z] = [L, P, A].

use editor::{Item, Sessao};
use modelo::{
    AberturaDaLavadora, AcabamentoDoObjeto, Ambiente, FormaDaCuba, Id, MontagemDaTorneira,
    ObjetoMalha, ObjetoParametrico, PortasDaGeladeira, TipoParametrico,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{CampoEletroUi, EletroUi, Estado, Janela};

/// Os seis campos, na ordem da tela: as medidas (L, A, P) e as folgas (L, A, P).
pub const CAMPO_LARGURA: usize = 0;
pub const CAMPO_ALTURA: usize = 1;
pub const CAMPO_PROFUNDIDADE: usize = 2;
pub const CAMPO_FOLGA_LARGURA: usize = 3;
pub const CAMPO_FOLGA_ALTURA: usize = 4;
pub const CAMPO_FOLGA_PROFUNDIDADE: usize = 5;

/// O nome de cada acabamento na lista da tela.
pub fn nome_do_acabamento(acabamento: AcabamentoDoObjeto) -> &'static str {
    match acabamento {
        AcabamentoDoObjeto::Inox => "Inox",
        AcabamentoDoObjeto::Branco => "Branco",
        AcabamentoDoObjeto::Preto => "Preto",
        AcabamentoDoObjeto::Cromado => "Cromado",
    }
}

/// Os acabamentos da lista da tela para o tipo (os três do eletrodoméstico, sem tipo escolhido).
fn acabamentos_da_tela(tipo: Option<&TipoParametrico>) -> Vec<AcabamentoDoObjeto> {
    match tipo {
        Some(t) => objetos::acabamentos_do_tipo(t).to_vec(),
        None => vec![
            AcabamentoDoObjeto::Inox,
            AcabamentoDoObjeto::Branco,
            AcabamentoDoObjeto::Preto,
        ],
    }
}

/// O nome de cada família (tipo) na lista. A ordem é a de `objetos::familias()` (ou a de
/// `objetos::familias_de_loucas()` no diálogo de louças e metais).
pub fn nome_da_familia(tipo: &TipoParametrico) -> &'static str {
    match tipo {
        TipoParametrico::Bacia { .. } => "Bacia sanitária",
        TipoParametrico::CubaDeBanheiro { .. } => "Cuba de banheiro",
        TipoParametrico::Lavatorio { .. } => "Lavatório",
        TipoParametrico::PiaDeCozinha { .. } => "Pia de cozinha",
        TipoParametrico::Torneira { .. } => "Torneira",
        TipoParametrico::Chuveiro { .. } => "Chuveiro",
        TipoParametrico::BoxDeVidro { .. } => "Box de vidro",
        TipoParametrico::Banheira { .. } => "Banheira",
        TipoParametrico::Geladeira { .. } => "Geladeira",
        TipoParametrico::Fogao { .. } => "Fogão",
        TipoParametrico::Cooktop { .. } => "Cooktop",
        TipoParametrico::Forno => "Forno de embutir",
        TipoParametrico::MicroOndas => "Micro-ondas",
        TipoParametrico::Coifa { .. } => "Coifa",
        TipoParametrico::LavaLoucas => "Lava-louças",
        TipoParametrico::Lavadora { .. } => "Lavadora",
        TipoParametrico::Secadora => "Secadora",
        TipoParametrico::Tanque { .. } => "Tanque",
        TipoParametrico::Televisor { .. } => "Televisor",
        TipoParametrico::ArCondicionado => "Ar-condicionado",
    }
}

/// O nome de cada variante na lista da família.
pub fn nome_da_variante(tipo: &TipoParametrico) -> String {
    match tipo {
        TipoParametrico::Geladeira { portas } => match portas {
            PortasDaGeladeira::Uma => "Uma porta".into(),
            PortasDaGeladeira::Duplex => "Duplex (freezer em cima)".into(),
            PortasDaGeladeira::Inversa => "Inversa (freezer embaixo)".into(),
            PortasDaGeladeira::LadoALado => "Lado a lado".into(),
        },
        TipoParametrico::Fogao { bocas } => format!("{bocas} bocas"),
        TipoParametrico::Cooktop { bocas, inducao } => {
            if *inducao {
                format!("{bocas} zonas de indução")
            } else {
                format!("{bocas} bocas a gás")
            }
        }
        TipoParametrico::Coifa { ilha } => {
            if *ilha {
                "De ilha".into()
            } else {
                "De parede".into()
            }
        }
        TipoParametrico::Lavadora { abertura } => match abertura {
            AberturaDaLavadora::Frontal => "Carga frontal".into(),
            AberturaDaLavadora::Superior => "Carga superior".into(),
        },
        TipoParametrico::Tanque { com_coluna } => {
            if *com_coluna {
                "Com coluna".into()
            } else {
                "Sem coluna".into()
            }
        }
        TipoParametrico::Televisor { com_pe } => {
            if *com_pe {
                "Com pé".into()
            } else {
                "Na parede".into()
            }
        }
        TipoParametrico::Bacia { com_caixa } => {
            if *com_caixa {
                "Caixa acoplada".into()
            } else {
                "Convencional".into()
            }
        }
        TipoParametrico::CubaDeBanheiro { forma } => match forma {
            FormaDaCuba::ApoioRedonda => "De apoio, redonda".into(),
            FormaDaCuba::ApoioRetangular => "De apoio, retangular".into(),
            FormaDaCuba::Embutir => "De embutir".into(),
        },
        TipoParametrico::Lavatorio { com_coluna } => {
            if *com_coluna {
                "Com coluna".into()
            } else {
                "Suspenso".into()
            }
        }
        TipoParametrico::PiaDeCozinha { duas_cubas } => {
            if *duas_cubas {
                "Duas cubas".into()
            } else {
                "Uma cuba".into()
            }
        }
        TipoParametrico::Torneira { montagem } => match montagem {
            MontagemDaTorneira::BancadaBaixa => "Bancada baixa".into(),
            MontagemDaTorneira::BancadaAlta => "Bancada alta".into(),
            MontagemDaTorneira::Parede => "Na parede".into(),
        },
        TipoParametrico::Chuveiro { de_parede } => {
            if *de_parede {
                "De parede".into()
            } else {
                "De teto".into()
            }
        }
        TipoParametrico::BoxDeVidro { de_canto } => {
            if *de_canto {
                "De canto".into()
            } else {
                "Reto".into()
            }
        }
        TipoParametrico::Banheira { de_embutir } => {
            if *de_embutir {
                "De embutir".into()
            } else {
                "Solta".into()
            }
        }
        TipoParametrico::Forno
        | TipoParametrico::MicroOndas
        | TipoParametrico::LavaLoucas
        | TipoParametrico::Secadora
        | TipoParametrico::ArCondicionado => "Padrão".into(),
    }
}

/// O nome do campo de medida ou de folga, como o diálogo e a mensagem de erro dizem.
fn rotulo_do_campo(campo: usize) -> &'static str {
    match campo {
        CAMPO_LARGURA => "Largura",
        CAMPO_ALTURA => "Altura",
        CAMPO_PROFUNDIDADE => "Profundidade",
        CAMPO_FOLGA_LARGURA => "Folga da largura",
        CAMPO_FOLGA_ALTURA => "Folga da altura",
        _ => "Folga da profundidade",
    }
}

/// O índice do eixo do modelo (X, Y, Z) de cada campo de medida (a tela é L, A, P).
fn eixo_do_campo(campo: usize) -> usize {
    match campo {
        CAMPO_LARGURA | CAMPO_FOLGA_LARGURA => 0,
        CAMPO_PROFUNDIDADE | CAMPO_FOLGA_PROFUNDIDADE => 1,
        _ => 2,
    }
}

/// Número de milímetros como a tela mostra: "700", "1.950", "-30", "700,5".
pub fn texto_mm(valor: f64) -> String {
    if valor.fract() == 0.0 {
        let inteiro = valor.abs() as u64;
        let digitos = inteiro.to_string();
        let mut agrupado = String::new();
        for (i, c) in digitos.chars().enumerate() {
            if i > 0 && (digitos.len() - i).is_multiple_of(3) {
                agrupado.push('.');
            }
            agrupado.push(c);
        }
        if valor < 0.0 {
            format!("-{agrupado}")
        } else {
            agrupado
        }
    } else {
        format!("{valor:.1}").replace('.', ",")
    }
}

/// Verdadeiro quando o texto tem pontos só como separador de milhar ("1.950", "1.850").
fn eh_milhar(texto: &str) -> bool {
    let partes: Vec<&str> = texto.trim_start_matches('-').split('.').collect();
    partes.len() > 1
        && partes[0].chars().all(|c| c.is_ascii_digit())
        && partes[0].len() <= 3
        && partes[1..]
            .iter()
            .all(|p| p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
}

/// Lê um número digitado em mm. Aceita vírgula ou ponto decimal, e ponto de milhar: "1.950" e
/// "1.850,5" (a parte antes da vírgula leva pontos de milhar). Recusa texto vazio, o que não é
/// número e o que não é finito.
pub fn ler_mm(texto: &str, rotulo: &str) -> Result<f64, String> {
    let limpo = texto.trim();
    let normalizado = match limpo.split_once(',') {
        Some((inteiro, decimal))
            if inteiro.is_empty() || eh_milhar(inteiro) || !inteiro.contains('.') =>
        {
            format!("{}.{}", inteiro.replace('.', ""), decimal)
        }
        Some(_) => limpo.to_owned(),
        None if eh_milhar(limpo) => limpo.replace('.', ""),
        None => limpo.to_owned(),
    };
    if normalizado.is_empty() {
        return Err(format!("{rotulo}: digite um número em mm."));
    }
    match normalizado.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(format!("{rotulo}: digite um número em mm.")),
    }
}

/// A linha calculada do nicho, na ordem da tela: "Nicho mínimo: 800 × 1.950 × 750 mm (L × A × P)".
/// O eixo sem folga aparece como "livre".
pub fn linha_do_nicho(receita: &ObjetoParametrico) -> String {
    let nicho = objetos::nicho_mm(receita);
    let texto = |eixo: usize| match nicho[eixo] {
        Some(v) => texto_mm(v),
        None => "livre".to_owned(),
    };
    format!(
        "{}: {} × {} × {} mm (L × A × P)",
        objetos::rotulo_do_nicho(&receita.tipo),
        texto(0),
        texto(2),
        texto(1)
    )
}

/// A receita pedida pelos seis campos (medidas L, A, P e folgas L, A, P, como texto digitado).
/// Valida a faixa do tipo: a mensagem diz qual campo e a faixa.
pub fn receita_dos_campos(
    tipo: TipoParametrico,
    campos: &[String; 6],
    acabamento: AcabamentoDoObjeto,
) -> Result<ObjetoParametrico, String> {
    let limites = objetos::limites(&tipo);
    let aplica = modelo::folga_aplicavel(&tipo);
    let mut medida = [0.0; 3];
    let mut folga = [0.0; 3];
    for campo in [CAMPO_LARGURA, CAMPO_ALTURA, CAMPO_PROFUNDIDADE] {
        let eixo = eixo_do_campo(campo);
        let valor = ler_mm(&campos[campo], rotulo_do_campo(campo))?;
        let [minimo, maximo] = limites[eixo];
        if valor < minimo || valor > maximo {
            return Err(format!(
                "{} precisa estar entre {} e {} mm.",
                rotulo_do_campo(campo),
                texto_mm(minimo),
                texto_mm(maximo)
            ));
        }
        medida[eixo] = valor;
    }
    for campo in [
        CAMPO_FOLGA_LARGURA,
        CAMPO_FOLGA_ALTURA,
        CAMPO_FOLGA_PROFUNDIDADE,
    ] {
        let eixo = eixo_do_campo(campo);
        if !aplica[eixo] {
            continue; // o eixo sem folga fica em zero, como a tela mostra "livre"
        }
        let valor = ler_mm(&campos[campo], rotulo_do_campo(campo))?;
        if !(modelo::FOLGA_MINIMA_MM..=modelo::FOLGA_MAXIMA_MM).contains(&valor) {
            return Err(format!(
                "{} precisa estar entre {} e {} mm.",
                rotulo_do_campo(campo),
                texto_mm(modelo::FOLGA_MINIMA_MM),
                texto_mm(modelo::FOLGA_MAXIMA_MM)
            ));
        }
        folga[eixo] = valor;
    }
    Ok(ObjetoParametrico {
        tipo,
        medida_mm: medida,
        folga_mm: folga,
        acabamento,
    })
}

/// Os seis campos (textos) de uma receita, como a tela mostra. A folga que não se aplica sai como
/// "livre" e fica marcada como não editável.
pub fn campos_da_receita(receita: &ObjetoParametrico) -> [String; 6] {
    let mut campos: [String; 6] = Default::default();
    for campo in [CAMPO_LARGURA, CAMPO_ALTURA, CAMPO_PROFUNDIDADE] {
        campos[campo] = texto_mm(receita.medida_mm[eixo_do_campo(campo)]);
    }
    let aplica = modelo::folga_aplicavel(&receita.tipo);
    for campo in [
        CAMPO_FOLGA_LARGURA,
        CAMPO_FOLGA_ALTURA,
        CAMPO_FOLGA_PROFUNDIDADE,
    ] {
        let eixo = eixo_do_campo(campo);
        campos[campo] = if aplica[eixo] {
            texto_mm(receita.folga_mm[eixo])
        } else {
            "livre".to_owned()
        };
    }
    campos
}

/// A receita atual com um campo trocado pelo texto digitado. Só o campo editado é lido e validado:
/// os outros seguem exatos (um texto arredondado para 0,1 mm não os estraga).
pub fn receita_com_campo(
    atual: &ObjetoParametrico,
    campo: usize,
    texto: &str,
) -> Result<ObjetoParametrico, String> {
    let eixo = eixo_do_campo(campo);
    let mut nova = *atual;
    if campo <= CAMPO_PROFUNDIDADE {
        let valor = ler_mm(texto, rotulo_do_campo(campo))?;
        let [minimo, maximo] = objetos::limites(&atual.tipo)[eixo];
        if valor < minimo || valor > maximo {
            return Err(format!(
                "{} precisa estar entre {} e {} mm.",
                rotulo_do_campo(campo),
                texto_mm(minimo),
                texto_mm(maximo)
            ));
        }
        nova.medida_mm[eixo] = valor;
    } else if modelo::folga_aplicavel(&atual.tipo)[eixo] {
        let valor = ler_mm(texto, rotulo_do_campo(campo))?;
        if !(modelo::FOLGA_MINIMA_MM..=modelo::FOLGA_MAXIMA_MM).contains(&valor) {
            return Err(format!(
                "{} precisa estar entre {} e {} mm.",
                rotulo_do_campo(campo),
                texto_mm(modelo::FOLGA_MINIMA_MM),
                texto_mm(modelo::FOLGA_MAXIMA_MM)
            ));
        }
        nova.folga_mm[eixo] = valor;
    }
    Ok(nova)
}

/// A receita da variante `tipo` a partir da atual: o que a pessoa mudou (medida ou folga diferente
/// do valor típico da variante antiga) fica; só o que ainda era típico passa ao típico da nova.
///
/// Limite aceito: a receita não guarda o que foi digitado. Um valor digitado que é igual ao típico
/// da variante antiga troca junto com o típico (no fogão, 760 digitado vira 510 ao ir a 6 bocas e
/// voltar a 4). No diálogo isso não acontece: lá o campo digitado fica marcado.
pub fn receita_da_nova_variante(
    atual: &ObjetoParametrico,
    tipo: TipoParametrico,
) -> ObjetoParametrico {
    let antiga = objetos::padrao(&atual.tipo);
    let nova = objetos::padrao(&tipo);
    let limites = objetos::limites(&tipo);
    let mut r = ObjetoParametrico { tipo, ..*atual };
    for (k, faixa) in limites.iter().enumerate() {
        // Uma medida que não cabe na faixa da variante nova passa ao típico dela (I5): sem isso a troca
        // recusava a própria bacia, com a medida que a antiga aceitava e a nova não.
        let fora_da_faixa = !(faixa[0]..=faixa[1]).contains(&atual.medida_mm[k]);
        if fora_da_faixa || atual.medida_mm[k] == antiga.medida_mm[k] {
            r.medida_mm[k] = nova.medida_mm[k];
        }
        if atual.folga_mm[k] == antiga.folga_mm[k] {
            r.folga_mm[k] = nova.folga_mm[k];
        }
    }
    r
}

/// Se o campo de folga se aplica ao tipo (o de medida, sempre).
fn campo_editavel(tipo: &TipoParametrico, campo: usize) -> bool {
    match campo {
        CAMPO_FOLGA_LARGURA | CAMPO_FOLGA_ALTURA | CAMPO_FOLGA_PROFUNDIDADE => {
            modelo::folga_aplicavel(tipo)[eixo_do_campo(campo)]
        }
        _ => true,
    }
}

/// O estado do diálogo "Inserir eletrodoméstico" e o erro da bandeja.
#[derive(Clone, Debug, Default)]
pub struct EstadoDoEletro {
    pub aberta: bool,
    /// O diálogo é o de louças e metais ("Inserir louça ou metal"): as famílias são as de louças.
    pub loucas: bool,
    familia: usize,
    variante: usize,
    /// O acabamento que a pessoa escolheu no diálogo: a troca de família o mantém se a lista da nova
    /// família o tiver (M5). Abrir o diálogo de novo volta ao típico da família.
    acabamento_escolhido: Option<AcabamentoDoObjeto>,
    campos: [String; 6],
    /// Os campos que a pessoa digitou desde a última troca de família. Um campo digitado fica
    /// quando a variante muda, mesmo que o texto seja igual ao típico da variante antiga.
    mexido: [bool; 6],
    erro: String,
    /// A recusa da última alteração pela bandeja (vazia quando a última deu certo).
    pub erro_da_bandeja: String,
    /// O objeto a que a recusa se refere: ao selecionar outro, a recusa some (M6).
    pub erro_do_objeto: Option<Id<ObjetoMalha>>,
    /// Sobe a cada espelho da bandeja: os campos da bandeja voltam ao valor do objeto.
    pub versao: i32,
    /// Sobe quando os campos do diálogo são repostos (ou trocados por uma variante): o campo
    /// digitado volta ao texto da receita mesmo que o valor típico seja o mesmo de antes.
    pub versao_do_dialogo: i32,
}

impl EstadoDoEletro {
    /// As famílias do diálogo: as de eletrodomésticos, ou as de louças e metais.
    fn familias_do_dialogo(loucas: bool) -> Vec<TipoParametrico> {
        if loucas {
            objetos::familias_de_loucas()
        } else {
            objetos::familias()
        }
    }

    /// As variantes da família `familia` de um diálogo (vazio se o índice não existe).
    fn variantes_do_dialogo(loucas: bool, familia: usize) -> Vec<TipoParametrico> {
        Self::familias_do_dialogo(loucas)
            .get(familia)
            .map(objetos::variantes)
            .unwrap_or_default()
    }

    /// As variantes da família escolhida no diálogo aberto.
    fn variantes(&self) -> Vec<TipoParametrico> {
        Self::variantes_do_dialogo(self.loucas, self.familia)
    }

    /// O tipo da variante escolhida no diálogo, se há.
    fn tipo_escolhido(&self) -> Option<TipoParametrico> {
        self.variantes().get(self.variante).copied()
    }

    /// O acabamento que vale para o tipo: o escolhido, se a lista do tipo o tem; senão o típico.
    fn acabamento_efetivo(&self, tipo: &TipoParametrico) -> AcabamentoDoObjeto {
        match self.acabamento_escolhido {
            Some(a) if objetos::acabamentos_do_tipo(tipo).contains(&a) => a,
            _ => objetos::acabamento_padrao(tipo),
        }
    }

    /// O título do diálogo na tela.
    pub fn titulo(&self) -> &'static str {
        if self.loucas {
            "Inserir louça ou metal"
        } else {
            "Inserir eletrodoméstico"
        }
    }

    /// Abre o diálogo "Inserir eletrodoméstico" com a primeira família e a primeira variante, com as
    /// medidas típicas.
    pub fn abrir(&mut self) {
        self.abrir_do_dialogo(false);
    }

    /// Abre o diálogo "Inserir louça ou metal" (o mesmo, filtrado pelo grupo de louças e metais).
    pub fn abrir_loucas(&mut self) {
        self.abrir_do_dialogo(true);
    }

    fn abrir_do_dialogo(&mut self, loucas: bool) {
        self.aberta = true;
        self.loucas = loucas;
        self.familia = 0;
        self.variante = 0;
        self.acabamento_escolhido = None;
        self.erro = String::new();
        self.repor_medidas();
    }

    pub fn fechar(&mut self) {
        self.aberta = false;
        self.erro = String::new();
    }

    pub fn escolher_familia(&mut self, familia: usize) {
        if familia < Self::familias_do_dialogo(self.loucas).len() {
            self.familia = familia;
            self.variante = 0;
            self.erro = String::new();
            self.repor_medidas();
        }
    }

    /// Troca a variante: só troca o campo que ainda era o valor típico da variante antiga e que a
    /// pessoa não digitou; o que ela digitou fica, mesmo que seja igual ao típico.
    pub fn escolher_variante(&mut self, variante: usize) {
        let variantes = self.variantes();
        if let Some(nova) = variantes.get(variante).copied() {
            let antigos = variantes
                .get(self.variante)
                .map(|t| campos_da_receita(&objetos::padrao(t)));
            self.variante = variante;
            self.erro = String::new();
            let tipicos = campos_da_receita(&objetos::padrao(&nova));
            if let Some(antigos) = antigos {
                for c in 0..6 {
                    if !self.mexido[c] && self.campos[c] == antigos[c] {
                        self.campos[c] = tipicos[c].clone();
                    }
                }
            }
            // A medida digitada que não cabe na faixa da variante nova passa ao típico dela (I5); as outras ficam.
            let limites = objetos::limites(&nova);
            for c in [CAMPO_LARGURA, CAMPO_ALTURA, CAMPO_PROFUNDIDADE] {
                let eixo = eixo_do_campo(c);
                let cabe = ler_mm(&self.campos[c], rotulo_do_campo(c))
                    .map(|v| (limites[eixo][0]..=limites[eixo][1]).contains(&v))
                    .unwrap_or(true);
                if !cabe {
                    // O típico reposto não é digitado: volta a ser do típico (menor 5, terceira rodada).
                    self.campos[c] = tipicos[c].clone();
                    self.mexido[c] = false;
                }
            }
            self.versao_do_dialogo = self.versao_do_dialogo.wrapping_add(1);
        }
    }

    /// Escolhe o acabamento pela posição na lista do tipo escolhido.
    pub fn escolher_acabamento(&mut self, acabamento: usize) {
        if let Some(a) = self
            .tipo_escolhido()
            .and_then(|tipo| objetos::acabamentos_do_tipo(&tipo).get(acabamento).copied())
        {
            self.acabamento_escolhido = Some(a);
        }
    }

    /// O texto digitado num campo (só guarda: a conta é no `receita`). O campo fica marcado como
    /// digitado até a família mudar.
    pub fn editar(&mut self, campo: usize, texto: &str) {
        if let (Some(c), Some(m)) = (self.campos.get_mut(campo), self.mexido.get_mut(campo)) {
            *c = texto.to_owned();
            *m = true;
        }
    }

    pub fn definir_erro(&mut self, erro: impl Into<String>) {
        self.erro = erro.into();
    }

    pub fn erro(&self) -> &str {
        &self.erro
    }

    /// A receita do diálogo, ou a mensagem do campo que não vale.
    pub fn receita(&self) -> Result<ObjetoParametrico, String> {
        let tipo = self
            .tipo_escolhido()
            .ok_or_else(|| "escolha uma variante".to_owned())?;
        receita_dos_campos(tipo, &self.campos, self.acabamento_efetivo(&tipo))
    }

    /// Repõe medidas e folgas típicas da variante escolhida (e limpa o erro do campo antigo). Tira
    /// a marca de digitado: a família nova começa só com os típicos.
    fn repor_medidas(&mut self) {
        if let Some(tipo) = self.tipo_escolhido() {
            self.campos = campos_da_receita(&objetos::padrao(&tipo));
        }
        self.mexido = [false; 6];
        self.versao_do_dialogo = self.versao_do_dialogo.wrapping_add(1);
    }

    /// Os textos da tela para o diálogo: (rótulo, valor, editável) de cada um dos seis campos.
    pub fn campos_da_tela(&self) -> Vec<(&'static str, String, bool)> {
        let tipo = self.tipo_escolhido();
        (0..6)
            .map(|c| {
                let editavel = tipo.is_none_or(|t| campo_editavel(&t, c));
                (rotulo_do_campo(c), self.campos[c].clone(), editavel)
            })
            .collect()
    }

    /// A linha do nicho para os campos atuais (ou um aviso se a medida não vale). Segue o que se
    /// digita: é o número que a marcenaria usa para o nicho.
    pub fn nicho_da_tela(&self) -> String {
        match self.receita() {
            Ok(r) => linha_do_nicho(&r),
            Err(_) => match self.tipo_escolhido() {
                Some(t) => format!("{}: confira as medidas", objetos::rotulo_do_nicho(&t)),
                None => String::new(),
            },
        }
    }
}

/// Os acabamentos que a lista da bandeja oferece para a receita: os do tipo e, se faltar, o da própria
/// receita (um arquivo que trouxe outro acabamento, como o inox de tanque ou um cromado de forno). O
/// arquivo não muda: a lista só mostra o que o objeto já tem (I6).
fn acabamentos_da_bandeja(receita: &ObjetoParametrico) -> Vec<AcabamentoDoObjeto> {
    let mut lista = objetos::acabamentos_do_tipo(&receita.tipo).to_vec();
    if !lista.contains(&receita.acabamento) {
        lista.push(receita.acabamento);
    }
    lista
}

/// A posição do acabamento na lista da tela (0 se não estiver nela).
fn posicao_do_acabamento(lista: &[AcabamentoDoObjeto], acabamento: AcabamentoDoObjeto) -> i32 {
    lista.iter().position(|a| *a == acabamento).unwrap_or(0) as i32
}

/// O eletrodoméstico selecionado (um único item, que é uma decoração com receita), se há um.
fn selecionado(s: &Sessao) -> Option<(Id<ObjetoMalha>, ObjetoParametrico)> {
    let mut itens = s.selecao().itens();
    let id = match (itens.next(), itens.next()) {
        (Some(Item::Decoracao(id)), None) => id,
        _ => return None,
    };
    s.objeto_parametrico(id).map(|r| (id, r))
}

/// As variantes da família do tipo (na ordem da tela) e a posição do tipo nelas.
fn variantes_e_posicao(tipo: &TipoParametrico) -> (Vec<TipoParametrico>, usize) {
    let variantes = objetos::variantes(tipo);
    let posicao = variantes.iter().position(|t| t == tipo).unwrap_or(0);
    (variantes, posicao)
}

/// O título da bandeja: louças e metais têm o seu; os eletrodomésticos, o deles.
fn titulo_da_bandeja(tipo: &TipoParametrico) -> &'static str {
    if objetos::grupo(tipo) == objetos::Grupo::Loucas {
        "Louça e metal"
    } else {
        "Eletrodoméstico"
    }
}

/// Aplica um campo da bandeja (Enter num campo): a receita nova vai para a sessão, num passo de
/// desfazer. Valor inválido: a mensagem fica na bandeja e nada muda.
fn aplicar_campo_da_bandeja(s: &mut Sessao, campo: usize, texto: &str) -> Result<(), String> {
    let (id, atual) = selecionado(s).ok_or("selecione o eletrodoméstico")?;
    let nova = receita_com_campo(&atual, campo, texto)?;
    s.alterar_objeto_parametrico(id, nova)
        .map_err(|e| e.to_string())
}

/// Troca a variante na bandeja: o que ainda era típico passa ao típico da nova (ver
/// [`receita_da_nova_variante`], com o limite do valor digitado igual ao típico).
fn escolher_variante_da_bandeja(s: &mut Sessao, variante: usize) -> Result<(), String> {
    let (id, atual) = selecionado(s).ok_or("selecione o eletrodoméstico")?;
    let (variantes, _) = variantes_e_posicao(&atual.tipo);
    let tipo = variantes
        .get(variante)
        .copied()
        .ok_or("variante fora da lista")?;
    let nova = receita_da_nova_variante(&atual, tipo);
    s.alterar_objeto_parametrico(id, nova)
        .map_err(|e| e.to_string())
}

/// Os ambientes do projeto na ordem da lista da bandeja (pelo piso, depois a ordem e o código), com o
/// nome e o nível de cada um. É a mesma ordem para mostrar e para escolher.
fn ambientes_da_bandeja(s: &Sessao) -> Vec<(Id<Ambiente>, String)> {
    let p = s.projeto();
    let mut lista: Vec<(f64, u32, u32, Id<Ambiente>, String)> = p
        .ambientes()
        .iter()
        .map(|(id, a)| {
            let nivel = a.nivel.and_then(|n| p.niveis().obter(n));
            let rotulo = match nivel {
                Some(n) => format!("{} ({})", a.nome, n.nome),
                None => a.nome.clone(),
            };
            (p.cota_do_ambiente(id), a.ordem, a.codigo, id, rotulo)
        })
        .collect();
    lista.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    lista
        .into_iter()
        .map(|(_, _, _, id, rotulo)| (id, rotulo))
        .collect()
}

/// Troca o ambiente do eletrodoméstico selecionado pelo `indice` da lista da bandeja (um passo de
/// desfazer; pelo caminho do móvel, a posição relativa ao piso não muda).
fn escolher_ambiente_da_bandeja(s: &mut Sessao, indice: usize) -> Result<(), String> {
    let (id, _) = selecionado(s).ok_or("selecione o eletrodoméstico")?;
    let (ambiente, _) = ambientes_da_bandeja(s)
        .get(indice)
        .cloned()
        .ok_or("ambiente fora da lista")?;
    s.mudar_ambiente_do_eletro(id, ambiente)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn escolher_acabamento_da_bandeja(s: &mut Sessao, acabamento: usize) -> Result<(), String> {
    let (id, atual) = selecionado(s).ok_or("selecione o eletrodoméstico")?;
    let acabamento = acabamentos_da_bandeja(&atual)
        .get(acabamento)
        .copied()
        .ok_or("acabamento fora da lista")?;
    if acabamento == atual.acabamento {
        return Ok(());
    }
    let nova = ObjetoParametrico {
        acabamento,
        ..atual
    };
    s.alterar_objeto_parametrico(id, nova)
        .map_err(|e| e.to_string())
}

fn modelo_de_acabamentos(lista: &[AcabamentoDoObjeto]) -> ModelRc<SharedString> {
    modelo_de_texto(
        lista
            .iter()
            .map(|a| nome_do_acabamento(*a).to_owned())
            .collect(),
    )
}

fn modelo_de_texto(itens: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        itens
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ))
}

fn campos_para_tela(campos: Vec<(&'static str, String, bool)>) -> ModelRc<CampoEletroUi> {
    ModelRc::new(VecModel::from(
        campos
            .into_iter()
            .map(|(rotulo, valor, editavel)| CampoEletroUi {
                rotulo: rotulo.into(),
                valor: valor.into(),
                editavel,
            })
            .collect::<Vec<_>>(),
    ))
}

/// Espelha o diálogo na interface.
pub fn espelhar(app: &Janela, e: &EstadoDoEletro) {
    let ui = app.global::<EletroUi>();
    ui.set_aberta(e.aberta);
    if !e.aberta {
        return;
    }
    ui.set_titulo(e.titulo().into());
    ui.set_familias(modelo_de_texto(
        EstadoDoEletro::familias_do_dialogo(e.loucas)
            .iter()
            .map(|t| nome_da_familia(t).to_owned())
            .collect(),
    ));
    ui.set_familia(e.familia as i32);
    let variantes = e.variantes();
    ui.set_variantes(modelo_de_texto(
        variantes.iter().map(nome_da_variante).collect(),
    ));
    ui.set_variante(e.variante as i32);
    let tipo = e.tipo_escolhido();
    let lista = acabamentos_da_tela(tipo.as_ref());
    let acabamento = tipo
        .as_ref()
        .map(|t| e.acabamento_efetivo(t))
        .unwrap_or(AcabamentoDoObjeto::Inox);
    ui.set_acabamentos(modelo_de_acabamentos(&lista));
    ui.set_acabamento(posicao_do_acabamento(&lista, acabamento));
    ui.set_campos(campos_para_tela(e.campos_da_tela()));
    ui.set_nicho(e.nicho_da_tela().into());
    ui.set_erro(e.erro().into());
    ui.set_versao_dialogo(e.versao_do_dialogo);
}

/// Espelha a bandeja do eletrodoméstico selecionado (ou desliga o painel).
pub fn espelhar_bandeja(app: &Janela, s: &Sessao, e: &mut EstadoDoEletro) {
    let ui = app.global::<EletroUi>();
    e.versao = e.versao.wrapping_add(1);
    ui.set_versao(e.versao);
    match selecionado(s) {
        Some((id_selecionado, receita)) => {
            prender_erro_ao_objeto(e, Some(id_selecionado));
            let (variantes, variante) = variantes_e_posicao(&receita.tipo);
            let campos = campos_da_receita(&receita);
            let acabamentos = acabamentos_da_bandeja(&receita);
            ui.set_bandeja_ativa(true);
            ui.set_bandeja_titulo(titulo_da_bandeja(&receita.tipo).into());
            ui.set_bandeja_acabamentos(modelo_de_acabamentos(&acabamentos));
            ui.set_bandeja_variantes(modelo_de_texto(
                variantes.iter().map(nome_da_variante).collect(),
            ));
            ui.set_bandeja_variante(variante as i32);
            ui.set_bandeja_acabamento(posicao_do_acabamento(&acabamentos, receita.acabamento));
            ui.set_bandeja_campos(campos_para_tela(
                (0..6)
                    .map(|c| {
                        (
                            rotulo_do_campo(c),
                            campos[c].clone(),
                            campo_editavel(&receita.tipo, c),
                        )
                    })
                    .collect(),
            ));
            ui.set_bandeja_nicho(linha_do_nicho(&receita).into());
            let ambientes = ambientes_da_bandeja(s);
            let atual = s
                .projeto()
                .malhas()
                .obter(id_selecionado)
                .map(|m| m.ambiente);
            ui.set_bandeja_ambientes(modelo_de_texto(
                ambientes.iter().map(|(_, r)| r.clone()).collect(),
            ));
            ui.set_bandeja_ambiente(
                atual
                    .and_then(|a| ambientes.iter().position(|(id, _)| *id == a))
                    .unwrap_or(0) as i32,
            );
            ui.set_bandeja_erro(e.erro_da_bandeja.as_str().into());
        }
        None => {
            prender_erro_ao_objeto(e, None);
            ui.set_bandeja_ativa(false);
            e.erro_da_bandeja.clear();
            ui.set_bandeja_erro("".into());
        }
    }
}

/// O botão Inserir do diálogo: o eletrodoméstico entra no ambiente da planta na tela (I3). Sem planta
/// com nível ou ambiente na tela, vale a regra da sessão (o ponto, se houver, ou o primeiro por ordem).
pub fn inserir_do_dialogo(
    s: &mut Sessao,
    receita: ObjetoParametrico,
) -> Result<Id<ObjetoMalha>, editor::ErroImportar> {
    let da_tela = s.ambiente_da_planta_na_tela();
    s.inserir_objeto_parametrico_no_ambiente(receita, None, da_tela)
}

/// Liga os callbacks do diálogo e da bandeja.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<EletroUi>();

    fn mudar(ctx: &Ctx, f: impl FnOnce(&mut Estado)) {
        ctx.com_estado_e_janela(|app, e| {
            f(e);
            espelhar(app, &e.eletro);
            crate::redesenhar(app, e);
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_abrir(move || mudar(&ctx, |e| e.eletro.abrir()));
    }
    {
        let ctx = ctx.clone();
        ui.on_abrir_loucas(move || mudar(&ctx, |e| e.eletro.abrir_loucas()));
    }
    {
        let ctx = ctx.clone();
        ui.on_cancelar(move || mudar(&ctx, |e| e.eletro.fechar()));
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_familia(move |i| {
            mudar(&ctx, |e| e.eletro.escolher_familia(i.max(0) as usize));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_variante(move |i| {
            mudar(&ctx, |e| e.eletro.escolher_variante(i.max(0) as usize));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_acabamento(move |i| {
            mudar(&ctx, |e| e.eletro.escolher_acabamento(i.max(0) as usize));
        });
    }
    {
        let ctx = ctx.clone();
        // O texto digitado não repõe os campos (o cursor ficaria no lugar errado): guarda o texto e
        // atualiza só a linha do nicho.
        ui.on_editar(move |campo, texto| {
            if let Ok(mut e) = ctx.estado.try_borrow_mut() {
                e.eletro.editar(campo.max(0) as usize, texto.as_str());
                if let Some(app) = ctx.app.upgrade() {
                    app.global::<EletroUi>()
                        .set_nicho(e.eletro.nicho_da_tela().into());
                }
            }
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar(move || {
            ctx.com_estado_e_janela(|app, e| {
                match e.eletro.receita() {
                    Ok(receita) => match inserir_do_dialogo(&mut e.projeto.sessao, receita) {
                        Ok(_) => {
                            e.eletro.fechar();
                            e.projeto.sessao.enquadrar_selecao();
                        }
                        Err(erro) => e.eletro.definir_erro(erro.to_string()),
                    },
                    Err(mensagem) => e.eletro.definir_erro(mensagem),
                }
                espelhar(app, &e.eletro);
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_campo(move |campo, texto| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = aplicar_campo_da_bandeja(
                    &mut e.projeto.sessao,
                    campo.max(0) as usize,
                    texto.as_str(),
                );
                concluir_bandeja(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_variante_bandeja(move |i| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado =
                    escolher_variante_da_bandeja(&mut e.projeto.sessao, i.max(0) as usize);
                concluir_bandeja(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_acabamento_bandeja(move |i| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado =
                    escolher_acabamento_da_bandeja(&mut e.projeto.sessao, i.max(0) as usize);
                concluir_bandeja(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_ambiente_bandeja(move |i| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado =
                    escolher_ambiente_da_bandeja(&mut e.projeto.sessao, i.max(0) as usize);
                concluir_bandeja(app, e, resultado);
            });
        });
    }
}

/// Só em compilações de teste: `AXIORDOS_TESTE_ELETRO=dialogo` abre o diálogo "Inserir
/// eletrodoméstico" e `bandeja` insere um fogão de quatro bocas na obra (fica selecionado, e a
/// bandeja mostra a receita). `cena-loucas` põe bacia, box, pia, torneira e chuveiro na planta.
/// Para as capturas sob Xvfb.
#[cfg(debug_assertions)]
pub fn gancho_de_teste(app: &Janela, e: &mut Estado, modo: &str) {
    match modo {
        "dialogo" => {
            e.eletro.abrir();
            espelhar(app, &e.eletro);
        }
        "dialogo-loucas" => {
            e.eletro.abrir_loucas();
            espelhar(app, &e.eletro);
        }
        "bandeja" => {
            let fogao = objetos::padrao(&TipoParametrico::Fogao { bocas: 4 });
            let _ = e.projeto.sessao.inserir_objeto_parametrico(fogao, None);
        }
        "bandeja-loucas" => {
            let bacia = objetos::padrao(&TipoParametrico::Bacia { com_caixa: true });
            let _ = e.projeto.sessao.inserir_objeto_parametrico(bacia, None);
        }
        "cena-loucas" => {
            // Bacia, box, pia, torneira e chuveiro na planta, para a captura de 1366x768.
            use modelo::PontoPlanta;
            let cena = [
                (TipoParametrico::Bacia { com_caixa: true }, 1200.0, 1500.0),
                (
                    TipoParametrico::BoxDeVidro { de_canto: false },
                    2100.0,
                    1500.0,
                ),
                (
                    TipoParametrico::PiaDeCozinha { duas_cubas: false },
                    1200.0,
                    2300.0,
                ),
                (
                    TipoParametrico::Torneira {
                        montagem: modelo::MontagemDaTorneira::BancadaBaixa,
                    },
                    1600.0,
                    2700.0,
                ),
                (
                    TipoParametrico::Chuveiro { de_parede: true },
                    3300.0,
                    2200.0,
                ),
            ];
            for (tipo, x, y) in cena {
                let receita = objetos::padrao(&tipo);
                let _ = e
                    .projeto
                    .sessao
                    .inserir_objeto_parametrico(receita, Some(PontoPlanta { x, y }));
            }
        }
        _ => {}
    }
}

/// Uma recusa da bandeja fica no painel; um acerto limpa a recusa e redesenha. A recusa é do objeto
/// selecionado agora (M6).
fn concluir_bandeja(app: &Janela, e: &mut Estado, resultado: Result<(), String>) {
    e.eletro.erro_do_objeto = selecionado(&e.projeto.sessao).map(|(id, _)| id);
    e.eletro.erro_da_bandeja = resultado.err().unwrap_or_default();
    espelhar_bandeja(app, &e.projeto.sessao, &mut e.eletro);
    crate::redesenhar(app, e);
}

/// Some com a recusa quando a seleção muda para outro objeto: a mensagem da bacia não aparece no box (M6).
fn prender_erro_ao_objeto(e: &mut EstadoDoEletro, atual: Option<Id<ObjetoMalha>>) {
    if e.erro_do_objeto != atual {
        e.erro_da_bandeja.clear();
        e.erro_do_objeto = atual;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn duplex() -> ObjetoParametrico {
        objetos::padrao(&TipoParametrico::Geladeira {
            portas: PortasDaGeladeira::Duplex,
        })
    }

    #[test]
    fn botao_inserir_usa_o_ambiente_da_planta_na_tela_sem_nivel_no_terreo() {
        // N3 pelo botão Inserir: a sala do térreo é sem nível e tem ordem maior que a lavanderia do
        // superior. Com o térreo na tela, a lavadora vai para a sala, base no piso do térreo (0).
        use modelo::{Comodo, Nivel, PontoPlanta};
        let quadrado = |x0: f64, x1: f64| {
            vec![
                PontoPlanta { x: x0, y: 0.0 },
                PontoPlanta { x: x1, y: 0.0 },
                PontoPlanta { x: x1, y: 2000.0 },
                PontoPlanta { x: x0, y: 2000.0 },
            ]
        };
        let mut s = Sessao::nova();
        let (terreo, sala, lavanderia) = s
            .aplicar_no_projeto(|p| {
                p.transacao("casa", |tx| {
                    let terreo = tx.inserir(Nivel {
                        nome: "Térreo".into(),
                        elevacao: 0.0,
                        pe_direito: 3000.0,
                        ordem: 0,
                        etiquetas: Vec::new(),
                    });
                    let superior = tx.inserir(Nivel {
                        nome: "Superior".into(),
                        elevacao: 3000.0,
                        pe_direito: 2700.0,
                        ordem: 1,
                        etiquetas: Vec::new(),
                    });
                    let sala = tx.inserir(Ambiente {
                        nome: "Sala".into(),
                        pe_direito: 2700.0,
                        ordem: 5,
                        nivel: None,
                        etiquetas: Vec::new(),
                        codigo: 1,
                    });
                    let lavanderia = tx.inserir(Ambiente {
                        nome: "Lavanderia".into(),
                        pe_direito: 2700.0,
                        ordem: 1,
                        nivel: Some(superior),
                        etiquetas: Vec::new(),
                        codigo: 2,
                    });
                    tx.inserir(Comodo {
                        nome: "Sala".into(),
                        nivel: terreo,
                        ambiente: Some(sala),
                        contorno: quadrado(0.0, 3000.0),
                        pe_direito: None,
                        etiquetas: Vec::new(),
                        medidas_travadas: Vec::new(),
                    });
                    tx.inserir(Comodo {
                        nome: "Lavanderia".into(),
                        nivel: superior,
                        ambiente: Some(lavanderia),
                        contorno: quadrado(3000.0, 4000.0),
                        pe_direito: None,
                        etiquetas: Vec::new(),
                        medidas_travadas: Vec::new(),
                    });
                    Ok((terreo, sala, lavanderia))
                })
            })
            .expect("a casa");
        s.planta_com(|p, _| {
            p.mostrar(editor::planta::QueMostrar::Planta(
                cad2d::vistas::Escopo::Nivel(Some(terreo)),
            ));
        });
        let lavadora = objetos::padrao(&TipoParametrico::Lavadora {
            abertura: AberturaDaLavadora::Frontal,
        });
        let base = objetos::base_inicial_mm(&lavadora);
        let id = inserir_do_dialogo(&mut s, lavadora).expect("insere");
        let m = s.projeto().malhas().obter(id).expect("o eletro");
        assert_ne!(
            m.ambiente, lavanderia,
            "o térreo na tela: a sala, não a lavanderia"
        );
        assert_eq!(m.ambiente, sala);
        assert_eq!(
            m.posicao.translacao[2], base,
            "a base no piso do térreo (cota 0)"
        );
    }

    #[test]
    fn numero_em_mm_aceita_virgula_e_milhar_e_recusa_o_resto() {
        assert_eq!(ler_mm("700", "Largura"), Ok(700.0));
        assert_eq!(ler_mm(" 700,5 ", "Largura"), Ok(700.5));
        assert_eq!(ler_mm("1.950", "Altura"), Ok(1950.0));
        assert_eq!(ler_mm("1.850,5", "Altura"), Ok(1850.5), "milhar e vírgula");
        assert_eq!(ler_mm("-1.850,5", "Altura"), Ok(-1850.5));
        assert!(
            ler_mm("1.5,5", "Altura").is_err(),
            "ponto de milhar fora do lugar"
        );
        assert_eq!(ler_mm("0.5", "Folga"), Ok(0.5), "um decimal não é milhar");
        assert_eq!(ler_mm("-30", "Folga"), Ok(-30.0));
        assert!(ler_mm("", "Largura").unwrap_err().starts_with("Largura:"));
        assert!(ler_mm("abc", "Largura").is_err());
        assert!(ler_mm("NaN", "Largura").is_err());
        assert!(ler_mm("inf", "Largura").is_err());
        assert!(ler_mm("1e400", "Largura").is_err(), "infinito recusado");
    }

    #[test]
    fn texto_de_mm_agrupa_milhar_e_usa_virgula() {
        assert_eq!(texto_mm(700.0), "700");
        assert_eq!(texto_mm(1950.0), "1.950");
        assert_eq!(texto_mm(-30.0), "-30");
        assert_eq!(texto_mm(700.5), "700,5");
        assert_eq!(texto_mm(1300.0), "1.300");
    }

    #[test]
    fn linha_do_nicho_segue_a_ordem_da_tela_e_o_rotulo_do_tipo() {
        assert_eq!(
            linha_do_nicho(&duplex()),
            "Nicho mínimo: 800 × 1.950 × 750 mm (L × A × P)"
        );
        let fogao = objetos::padrao(&TipoParametrico::Fogao { bocas: 4 });
        assert_eq!(
            linha_do_nicho(&fogao),
            "Nicho mínimo: 530 × livre × 630 mm (L × A × P)",
            "o fogão não tem nicho em altura"
        );
        let cooktop = objetos::padrao(&TipoParametrico::Cooktop {
            bocas: 4,
            inducao: false,
        });
        assert!(linha_do_nicho(&cooktop).starts_with("Recorte no tampo: "));
    }

    #[test]
    fn campos_da_receita_e_a_receita_dos_campos_se_ida_e_volta() {
        let r = duplex();
        let campos = campos_da_receita(&r);
        assert_eq!(campos[CAMPO_LARGURA], "700");
        assert_eq!(campos[CAMPO_ALTURA], "1.850");
        assert_eq!(campos[CAMPO_PROFUNDIDADE], "700");
        assert_eq!(campos[CAMPO_FOLGA_ALTURA], "100");
        let volta = receita_dos_campos(r.tipo, &campos, r.acabamento).unwrap();
        assert_eq!(volta, r);
    }

    #[test]
    fn medida_fora_da_faixa_diz_o_campo_e_a_faixa() {
        let mut campos = campos_da_receita(&duplex());
        campos[CAMPO_LARGURA] = "2.000".into();
        let erro =
            receita_dos_campos(duplex().tipo, &campos, AcabamentoDoObjeto::Inox).unwrap_err();
        assert_eq!(erro, "Largura precisa estar entre 450 e 1.300 mm.");
    }

    #[test]
    fn folga_fora_da_faixa_e_eixo_sem_folga() {
        let mut campos = campos_da_receita(&duplex());
        campos[CAMPO_FOLGA_PROFUNDIDADE] = "601".into();
        let erro =
            receita_dos_campos(duplex().tipo, &campos, AcabamentoDoObjeto::Inox).unwrap_err();
        assert_eq!(
            erro,
            "Folga da profundidade precisa estar entre -200 e 600 mm."
        );

        // No fogão a folga da altura não se aplica: qualquer texto ali é ignorado.
        let fogao = objetos::padrao(&TipoParametrico::Fogao { bocas: 4 });
        let mut campos = campos_da_receita(&fogao);
        assert_eq!(
            campos[CAMPO_FOLGA_ALTURA], "livre",
            "o campo mostra livre e não é editável"
        );
        campos[CAMPO_FOLGA_ALTURA] = "lixo".into();
        assert!(receita_dos_campos(fogao.tipo, &campos, AcabamentoDoObjeto::Inox).is_ok());
    }

    #[test]
    fn valor_invalido_no_diálogo_nao_muda_a_receita() {
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.editar(CAMPO_ALTURA, "muito");
        assert!(e.receita().is_err());
        e.editar(CAMPO_ALTURA, "1.850");
        assert!(e.receita().is_ok());
    }

    #[test]
    fn trocar_a_familia_repoe_as_medidas_tipicas() {
        let mut e = EstadoDoEletro::default();
        e.abrir();
        let duplex = objetos::padrao(&TipoParametrico::Geladeira {
            portas: PortasDaGeladeira::Duplex,
        });
        assert_eq!(
            e.receita().unwrap(),
            duplex,
            "abrir começa pela geladeira duplex"
        );
        e.escolher_familia(3);
        assert_eq!(e.familia, 3);
        assert_eq!(e.variante, 0);
        assert_eq!(e.receita().unwrap().tipo, TipoParametrico::Forno);
        assert_eq!(e.campos[CAMPO_ALTURA], "595");
    }

    #[test]
    fn variantes_do_fogao_e_do_cooktop() {
        let fogao = EstadoDoEletro::variantes_do_dialogo(false, 1);
        assert_eq!(fogao.len(), 3);
        let cooktop = EstadoDoEletro::variantes_do_dialogo(false, 2);
        assert_eq!(cooktop.len(), 6, "a gás e de indução");
        assert!(
            cooktop
                .iter()
                .any(|t| matches!(t, TipoParametrico::Cooktop { inducao: true, .. }))
        );
    }

    #[test]
    fn campos_da_tela_marcam_a_folga_que_nao_se_aplica() {
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.escolher_familia(1); // fogão
        let tela = e.campos_da_tela();
        assert!(!tela[CAMPO_FOLGA_ALTURA].2);
        assert!(tela[CAMPO_FOLGA_LARGURA].2);
        assert!(tela[CAMPO_LARGURA].2);
    }

    #[test]
    fn dialogo_repoe_os_campos_ao_trocar_a_familia_mesmo_com_o_mesmo_valor() {
        // A pessoa digitou 900 na largura. Ao trocar a família, a tela tem de voltar ao texto da
        // receita: a versão do diálogo sobe (a tela só repõe o campo quando ela muda).
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.editar(CAMPO_LARGURA, "900");
        let antes = e.versao_do_dialogo;
        e.escolher_familia(1); // fogão
        assert_ne!(e.versao_do_dialogo, antes);
        assert_eq!(e.campos[CAMPO_LARGURA], "510");
    }

    #[test]
    fn trocar_a_variante_mantem_o_que_a_pessoa_digitou() {
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.escolher_variante(0); // duplex
        e.editar(CAMPO_LARGURA, "650");
        e.editar(CAMPO_FOLGA_ALTURA, "80");
        e.escolher_variante(2); // inversa: a altura típica é a mesma, o digitado fica
        assert_eq!(e.campos[CAMPO_LARGURA], "650", "o digitado fica");
        assert_eq!(e.campos[CAMPO_FOLGA_ALTURA], "80", "a folga digitada fica");
        assert_eq!(
            e.campos[CAMPO_ALTURA], "1.850",
            "o que era típico segue típico"
        );
    }

    #[test]
    fn trocar_a_variante_nao_perde_o_digitado_igual_ao_tipico() {
        // Fogão de 4 bocas (largura típica 510). A pessoa digita 760, que é o típico de 6 bocas.
        // Ida e volta de variante não pode trocar o 760 digitado pelo 510.
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.escolher_familia(1); // fogão
        e.editar(CAMPO_LARGURA, "760");
        e.escolher_variante(1); // 5 bocas
        e.escolher_variante(2); // 6 bocas
        e.escolher_variante(0); // de volta a 4
        assert_eq!(e.campos[CAMPO_LARGURA], "760", "o digitado fica");

        // Geladeira duplex: a pessoa digita 700 (o típico da duplex) e troca para uma porta.
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.editar(CAMPO_LARGURA, "700");
        e.escolher_variante(1); // uma porta
        assert_eq!(e.campos[CAMPO_LARGURA], "700", "o digitado fica na troca");
    }

    #[test]
    fn trocar_a_familia_tira_a_marca_do_digitado() {
        // Depois de trocar a família, o 700 digitado na duplex já não conta como digitado: no fogão
        // a largura é a típica, e a troca de variante a leva ao típico da nova.
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.editar(CAMPO_LARGURA, "700");
        e.escolher_familia(1); // fogão: largura 510
        assert_eq!(e.campos[CAMPO_LARGURA], "510");
        e.escolher_variante(2); // 6 bocas
        assert_eq!(e.campos[CAMPO_LARGURA], "760");
    }

    #[test]
    fn receita_da_nova_variante_troca_so_o_que_era_tipico() {
        let mut atual = duplex();
        atual.medida_mm[0] = 650.0; // mudou
        let inversa = receita_da_nova_variante(
            &atual,
            TipoParametrico::Geladeira {
                portas: PortasDaGeladeira::Inversa,
            },
        );
        assert_eq!(
            inversa.tipo,
            TipoParametrico::Geladeira {
                portas: PortasDaGeladeira::Inversa
            }
        );
        assert_eq!(inversa.medida_mm, [650.0, 700.0, 1850.0]);
        // Fogão de 4 para 6 bocas: a largura típica era a de 4 (510), que muda para 760.
        let fogao = objetos::padrao(&TipoParametrico::Fogao { bocas: 4 });
        let seis = receita_da_nova_variante(&fogao, TipoParametrico::Fogao { bocas: 6 });
        assert_eq!(seis.medida_mm[0], 760.0);
    }

    #[test]
    fn editar_o_campo_nao_estraga_as_outras_medidas_arredondadas() {
        // A tela mostra 700,2 para 700,25; trocar a altura pela bandeja não pode mudar a largura.
        let mut s = Sessao::nova();
        let id = s
            .inserir_objeto_parametrico(duplex(), None)
            .expect("insere a geladeira");
        let mut receita = duplex();
        receita.medida_mm[0] = 700.25;
        s.alterar_objeto_parametrico(id, receita).unwrap();
        aplicar_campo_da_bandeja(&mut s, CAMPO_ALTURA, "1.900").unwrap();
        let atual = s.objeto_parametrico(id).unwrap();
        assert_eq!(atual.medida_mm, [700.25, 700.0, 1900.0]);
    }

    #[test]
    fn bandeja_mantem_a_selecao_depois_de_duas_alteracoes() {
        let mut s = Sessao::nova();
        let fogao = objetos::padrao(&TipoParametrico::Fogao { bocas: 4 });
        let id = s.inserir_objeto_parametrico(fogao, None).unwrap();
        aplicar_campo_da_bandeja(&mut s, CAMPO_LARGURA, "560").unwrap();
        assert_eq!(
            s.selecao().itens().collect::<Vec<_>>(),
            vec![Item::Decoracao(id)]
        );
        aplicar_campo_da_bandeja(&mut s, CAMPO_ALTURA, "900").unwrap();
        assert_eq!(
            s.selecao().itens().collect::<Vec<_>>(),
            vec![Item::Decoracao(id)]
        );
        assert_eq!(s.objeto_parametrico(id).unwrap().medida_mm[0], 560.0);
        assert_eq!(s.objeto_parametrico(id).unwrap().medida_mm[2], 900.0);
    }

    #[test]
    fn nicho_segue_o_que_se_digita() {
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.escolher_variante(0); // duplex: 700 × 700 × 1.850, folgas 100 / 50 / 100
        assert_eq!(
            e.nicho_da_tela(),
            "Nicho mínimo: 800 × 1.950 × 750 mm (L × A × P)"
        );
        e.editar(CAMPO_LARGURA, "900");
        assert_eq!(
            e.nicho_da_tela(),
            "Nicho mínimo: 1.000 × 1.950 × 750 mm (L × A × P)",
            "a linha acompanha a largura digitada"
        );
    }

    /// Índice da família que contém `tipo` (na ordem da lista).
    fn indice_da_familia(tipo: TipoParametrico) -> usize {
        objetos::familias()
            .iter()
            .position(|f| objetos::grupo(f) == objetos::grupo(&tipo) && *f == tipo)
            .unwrap_or_else(|| panic!("{tipo:?} não é família da lista"))
    }

    #[test]
    fn familias_da_lavanderia_e_da_sala_aparecem_depois_da_cozinha() {
        let nomes: Vec<&str> = objetos::familias().iter().map(nome_da_familia).collect();
        assert_eq!(
            nomes,
            vec![
                "Geladeira",
                "Fogão",
                "Cooktop",
                "Forno de embutir",
                "Micro-ondas",
                "Coifa",
                "Lava-louças",
                "Lavadora",
                "Secadora",
                "Televisor",
                "Ar-condicionado",
            ]
        );
        let lavanderia = indice_da_familia(TipoParametrico::Secadora);
        assert_eq!(lavanderia, 8);
        assert_eq!(
            EstadoDoEletro::variantes_do_dialogo(
                false,
                indice_da_familia(TipoParametrico::Lavadora {
                    abertura: AberturaDaLavadora::Frontal
                })
            )
            .iter()
            .map(nome_da_variante)
            .collect::<Vec<_>>(),
            vec!["Carga frontal", "Carga superior"]
        );
    }

    #[test]
    fn trocar_para_a_televisao_traz_o_acabamento_preto_e_a_lavadora_o_branco() {
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.escolher_familia(indice_da_familia(TipoParametrico::Televisor {
            com_pe: true,
        }));
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Preto);
        e.escolher_familia(indice_da_familia(TipoParametrico::Secadora));
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Branco);
        e.escolher_familia(indice_da_familia(TipoParametrico::Forno));
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Inox);
    }

    #[test]
    fn bandeja_troca_o_ambiente_do_eletro_pela_lista_dos_pavimentos() {
        // I3: a lista vai pelo piso (o térreo antes do superior), e a escolha põe o eletro no ambiente
        // do superior, com um passo de desfazer.
        let mut s = editor::Sessao::nova();
        let (sala, lavanderia) = s
            .aplicar_no_projeto(|p| {
                p.transacao("dois pavimentos", |tx| {
                    let terreo = tx.inserir(modelo::Nivel {
                        nome: "Térreo".into(),
                        elevacao: 0.0,
                        pe_direito: 3000.0,
                        ordem: 0,
                        etiquetas: Vec::new(),
                    });
                    let superior = tx.inserir(modelo::Nivel {
                        nome: "Superior".into(),
                        elevacao: 3000.0,
                        pe_direito: 2700.0,
                        ordem: 1,
                        etiquetas: Vec::new(),
                    });
                    let sala = tx.inserir(modelo::Ambiente {
                        nome: "Sala".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: Some(terreo),
                        etiquetas: Vec::new(),
                        codigo: 1,
                    });
                    let lavanderia = tx.inserir(modelo::Ambiente {
                        nome: "Lavanderia".into(),
                        pe_direito: 2700.0,
                        ordem: 1,
                        nivel: Some(superior),
                        etiquetas: Vec::new(),
                        codigo: 2,
                    });
                    Ok((sala, lavanderia))
                })
            })
            .expect("os pavimentos");
        let id = s
            .inserir_objeto_parametrico(
                objetos::padrao(&TipoParametrico::Lavadora {
                    abertura: modelo::AberturaDaLavadora::Frontal,
                }),
                None,
            )
            .expect("insere");
        let lista = ambientes_da_bandeja(&s);
        assert_eq!(
            lista.iter().map(|(a, _)| *a).collect::<Vec<_>>(),
            vec![sala, lavanderia]
        );
        assert_eq!(lista[1].1, "Lavanderia (Superior)");
        escolher_ambiente_da_bandeja(&mut s, 1).expect("troca");
        assert_eq!(s.projeto().malhas().obter(id).unwrap().ambiente, lavanderia);
        s.desfazer().expect("um passo");
        assert_eq!(s.projeto().malhas().obter(id).unwrap().ambiente, sala);
    }

    #[test]
    fn trocar_de_familia_mantem_o_acabamento_que_a_pessoa_escolheu() {
        // M5: o Branco escolhido na geladeira segue no fogão e na TV; quem não escolheu segue o típico.
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.escolher_familia(indice_da_familia(TipoParametrico::Geladeira {
            portas: PortasDaGeladeira::Duplex,
        }));
        e.escolher_acabamento(1);
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Branco);
        e.escolher_familia(indice_da_familia(TipoParametrico::Fogao { bocas: 4 }));
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Branco);
        e.escolher_familia(indice_da_familia(TipoParametrico::Televisor {
            com_pe: true,
        }));
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Branco);
        // Abrir de novo, sem escolher: volta ao típico da família.
        e.fechar();
        e.abrir();
        e.escolher_familia(indice_da_familia(TipoParametrico::Televisor {
            com_pe: true,
        }));
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Preto);
    }

    #[test]
    fn nicho_dos_tipos_novos_mostra_o_rotulo_e_o_livre() {
        // Tanque sem coluna: a altura é livre (a cuba assenta na bancada), e o rótulo é "Espaço mínimo".
        let tanque = objetos::padrao(&TipoParametrico::Tanque { com_coluna: false });
        assert_eq!(
            linha_do_nicho(&tanque),
            "Espaço mínimo: 600 × livre × 500 mm (L × A × P)"
        );
        let superior = objetos::padrao(&TipoParametrico::Lavadora {
            abertura: AberturaDaLavadora::Superior,
        });
        assert_eq!(
            linha_do_nicho(&superior),
            "Nicho mínimo: 650 × livre × 700 mm (L × A × P)",
            "a lavadora de tampa não tem folga na altura"
        );
        assert_eq!(
            linha_do_nicho(&objetos::padrao(&TipoParametrico::ArCondicionado)),
            "Espaço mínimo: 1.200 × 450 × 230 mm (L × A × P)"
        );
    }

    #[test]
    fn campos_da_tela_marcam_a_folga_livre_dos_tipos_novos() {
        // O tanque é de louças e metais: o diálogo dele é o outro.
        let mut e = EstadoDoEletro::default();
        e.abrir_loucas();
        let tanque = objetos::familias_de_loucas()
            .iter()
            .position(|f| *f == TipoParametrico::Tanque { com_coluna: true })
            .expect("o tanque é família de louças");
        e.escolher_familia(tanque);
        let campos = e.campos_da_tela();
        assert_eq!(campos[CAMPO_FOLGA_ALTURA].1, "livre");
        assert!(
            !campos[CAMPO_FOLGA_ALTURA].2,
            "a folga livre não é editável"
        );
        let mut e = EstadoDoEletro::default();
        e.abrir();
        e.escolher_familia(indice_da_familia(TipoParametrico::Televisor {
            com_pe: true,
        }));
        assert_eq!(e.campos_da_tela()[CAMPO_FOLGA_ALTURA].1, "100");
    }

    #[test]
    fn dialogo_de_loucas_lista_so_as_familias_de_loucas_e_o_titulo_dele() {
        let mut e = EstadoDoEletro::default();
        e.abrir_loucas();
        assert_eq!(e.titulo(), "Inserir louça ou metal");
        let nomes: Vec<&str> = EstadoDoEletro::familias_do_dialogo(true)
            .iter()
            .map(nome_da_familia)
            .collect();
        assert!(nomes.contains(&"Tanque"));
        assert!(nomes.contains(&"Torneira"));
        assert!(!nomes.contains(&"Geladeira"));
        // Abrir o eletrodoméstico de novo volta ao título e à lista dele.
        e.fechar();
        e.abrir();
        assert_eq!(e.titulo(), "Inserir eletrodoméstico");
        assert!(
            !EstadoDoEletro::familias_do_dialogo(false)
                .iter()
                .any(|t| objetos::grupo(t) == objetos::Grupo::Loucas)
        );
    }

    #[test]
    fn acabamento_da_louca_segue_a_lista_do_tipo() {
        // Bacia: branca ou preta. Torneira: cromada ou preta. A pia de cozinha é só de inox.
        let mut e = EstadoDoEletro::default();
        e.abrir_loucas();
        let bacia = EstadoDoEletro::familias_do_dialogo(true)
            .iter()
            .position(|t| matches!(t, TipoParametrico::Bacia { .. }))
            .unwrap();
        e.escolher_familia(bacia);
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Branco);
        e.escolher_acabamento(1);
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Preto);
        let torneira = EstadoDoEletro::familias_do_dialogo(true)
            .iter()
            .position(|t| matches!(t, TipoParametrico::Torneira { .. }))
            .unwrap();
        e.escolher_familia(torneira);
        // O preto da bacia segue na torneira (a lista dela tem o preto); o típico é o cromado.
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Preto);
        e.escolher_acabamento(0);
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Cromado);
        let pia = EstadoDoEletro::familias_do_dialogo(true)
            .iter()
            .position(|t| matches!(t, TipoParametrico::PiaDeCozinha { .. }))
            .unwrap();
        e.escolher_familia(pia);
        assert_eq!(e.receita().unwrap().acabamento, AcabamentoDoObjeto::Inox);
        assert_eq!(
            acabamentos_da_tela(e.tipo_escolhido().as_ref()),
            vec![AcabamentoDoObjeto::Inox]
        );
    }

    #[test]
    fn troca_de_variante_leva_a_medida_que_nao_cabe_ao_tipico() {
        // I5: em toda troca entre variantes de uma família, a receita fica válida; a medida que não cabe
        // na faixa nova passa ao típico dela.
        for familia in objetos::todas_as_familias() {
            let variantes = objetos::variantes(&familia);
            for antiga in &variantes {
                for nova in &variantes {
                    let limites_da_antiga = objetos::limites(antiga);
                    let mut atual = objetos::padrao(antiga);
                    for (medida, faixa) in atual.medida_mm.iter_mut().zip(limites_da_antiga.iter())
                    {
                        *medida = faixa[1];
                    }
                    let troca = receita_da_nova_variante(&atual, *nova);
                    assert!(
                        troca.defeito().is_none(),
                        "{antiga:?} -> {nova:?}: {:?}",
                        troca.defeito()
                    );
                    let limites_da_nova = objetos::limites(nova);
                    let tipico = objetos::padrao(nova);
                    for (k, faixa) in limites_da_nova.iter().enumerate() {
                        if !(faixa[0]..=faixa[1]).contains(&atual.medida_mm[k]) {
                            assert_eq!(troca.medida_mm[k], tipico.medida_mm[k], "{nova:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn troca_de_variante_no_dialogo_leva_a_medida_que_nao_cabe() {
        // A bacia com caixa aceita 780 de altura; a convencional, até 500. Ao trocar, o 780 digitado
        // volta ao típico da convencional (400), e a receita continua válida.
        let mut e = EstadoDoEletro::default();
        e.abrir_loucas();
        let bacia = EstadoDoEletro::familias_do_dialogo(true)
            .iter()
            .position(|t| matches!(t, TipoParametrico::Bacia { .. }))
            .unwrap();
        e.escolher_familia(bacia);
        e.editar(CAMPO_ALTURA, "780");
        assert!(e.receita().is_ok());
        e.escolher_variante(1);
        assert_eq!(e.campos_da_tela()[CAMPO_ALTURA].1, "400");
        assert!(e.receita().is_ok(), "{:?}", e.receita());
    }

    #[test]
    fn typico_reposto_na_troca_de_variante_nao_fica_marcado_como_digitado() {
        // Menor 5 (terceira rodada): cuba redonda com 600 de profundidade digitada. Ao virar retangular, o 600
        // não cabe e passa ao típico (380); ao voltar à redonda, o 380 não é digitado, então vira o típico da
        // redonda (400), e não fica em 380.
        let mut e = EstadoDoEletro::default();
        e.abrir_loucas();
        let cuba = EstadoDoEletro::familias_do_dialogo(true)
            .iter()
            .position(|t| matches!(t, TipoParametrico::CubaDeBanheiro { .. }))
            .unwrap();
        e.escolher_familia(cuba);
        let variantes = e.variantes();
        let posicao = |forma: modelo::FormaDaCuba| {
            variantes
                .iter()
                .position(
                    |t| matches!(t, TipoParametrico::CubaDeBanheiro { forma: f } if *f == forma),
                )
                .unwrap()
        };
        let (redonda, retangular) = (
            posicao(modelo::FormaDaCuba::ApoioRedonda),
            posicao(modelo::FormaDaCuba::ApoioRetangular),
        );
        e.escolher_variante(redonda);
        e.editar(CAMPO_PROFUNDIDADE, "600");
        e.escolher_variante(retangular);
        assert_eq!(e.campos_da_tela()[CAMPO_PROFUNDIDADE].1, "380");
        e.escolher_variante(redonda);
        assert_eq!(e.campos_da_tela()[CAMPO_PROFUNDIDADE].1, "400");
    }

    #[test]
    fn acabamento_de_arquivo_fora_da_lista_entra_na_lista_da_bandeja() {
        // I6: o tanque com inox mostra inox (não branco), e o cromado de um forno (fora da lista dele)
        // entra na lista do próprio objeto, na posição certa.
        let tanque = ObjetoParametrico {
            acabamento: AcabamentoDoObjeto::Inox,
            ..objetos::padrao(&TipoParametrico::Tanque { com_coluna: true })
        };
        let lista = acabamentos_da_bandeja(&tanque);
        let pos = posicao_do_acabamento(&lista, AcabamentoDoObjeto::Inox) as usize;
        assert_eq!(nome_do_acabamento(lista[pos]), "Inox");
        let forno = ObjetoParametrico {
            acabamento: AcabamentoDoObjeto::Cromado,
            ..objetos::padrao(&TipoParametrico::Forno)
        };
        let lista = acabamentos_da_bandeja(&forno);
        assert_eq!(lista.last(), Some(&AcabamentoDoObjeto::Cromado));
        assert_eq!(
            posicao_do_acabamento(&lista, AcabamentoDoObjeto::Cromado),
            lista.len() as i32 - 1
        );
        // O da lista do tipo não muda de posição.
        assert_eq!(
            acabamentos_da_bandeja(&objetos::padrao(&TipoParametrico::Forno))[0],
            AcabamentoDoObjeto::Inox
        );
    }

    #[test]
    fn recusa_da_bandeja_some_ao_selecionar_outro_objeto() {
        // M6: a recusa de um objeto não aparece no outro.
        let mut e = EstadoDoEletro::default();
        let bacia = Id::<ObjetoMalha>::novo();
        let box_ = Id::<ObjetoMalha>::novo();
        prender_erro_ao_objeto(&mut e, Some(bacia));
        e.erro_da_bandeja = "Altura precisa estar entre 350 e 500 mm.".into();
        prender_erro_ao_objeto(&mut e, Some(bacia));
        assert!(
            !e.erro_da_bandeja.is_empty(),
            "o mesmo objeto mantém a recusa"
        );
        prender_erro_ao_objeto(&mut e, Some(box_));
        assert!(
            e.erro_da_bandeja.is_empty(),
            "outro objeto não herda a recusa"
        );
    }

    #[test]
    fn titulo_da_bandeja_separa_louca_de_eletrodomestico() {
        assert_eq!(
            titulo_da_bandeja(&TipoParametrico::Tanque { com_coluna: true }),
            "Louça e metal"
        );
        assert_eq!(
            titulo_da_bandeja(&TipoParametrico::Fogao { bocas: 4 }),
            "Eletrodoméstico"
        );
    }
}

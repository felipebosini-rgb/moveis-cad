//! A pergunta "Dividir em módulos?" na tela, e a frase depois de criar. Sem `web_sys` nem `leptos` (como
//! `movel_tocado.rs`): a tela mostra o que sai daqui, e o "Criar" leva a escolha ao `croqui_movel`. Nada aqui
//! grava. Os números saem em mm, com a vírgula decimal (`numero_mm`).

use croqui_movel::{AvisoDoMovel, OfertaDeModulos};

use crate::croqui_tela::aplicar_cedo_demais;
use crate::movel_tocado::{com_avisos, numero_mm, tipo_do_nome};

/// A frase da ferragem de união, sempre a última da pergunta: ela ainda não é gerada pelo programa.
pub const UNIAO_NAO_GERADA: &str = "A ferragem que une os módulos ainda não é gerada pelo programa: não entra na lista nem na furação.";

/// A pergunta "Dividir em módulos?" na tela.
#[derive(Clone, Debug, PartialEq)]
pub struct PerguntaDeModulos {
    pub oferta: OfertaDeModulos,
    /// O nome do móvel (no "Móvel novo", `tipo.nome()`). Com `oferta.ao_lado`, a frase "Este balcão já tem peças..."
    /// sai dele.
    pub nome: String,
    /// Quantos módulos estão escolhidos. Nasce no mínimo.
    pub modulos: u32,
    /// Quando a pergunta abriu (ms do relógio), para o segundo toque de um toque duplo em "Confirmar" não criar.
    pub aberta_em_ms: f64,
}

impl PerguntaDeModulos {
    /// A pergunta com a oferta, com o número de módulos no mínimo.
    pub fn nova(oferta: OfertaDeModulos, nome: String, agora_ms: f64) -> Self {
        let modulos = oferta.minimo;
        Self {
            oferta,
            nome,
            modulos,
            aberta_em_ms: agora_ms,
        }
    }

    /// Se "−" ainda tira um módulo (não está no mínimo).
    pub fn pode_menos(&self) -> bool {
        self.modulos > self.oferta.minimo
    }

    /// Se "+" ainda põe um módulo (não está no máximo).
    pub fn pode_mais(&self) -> bool {
        self.modulos < self.oferta.maximo
    }

    /// Tira um módulo; no mínimo, nada.
    pub fn menos(&mut self) {
        if self.pode_menos() {
            self.modulos -= 1;
        }
    }

    /// Põe um módulo; no máximo, nada.
    pub fn mais(&mut self) {
        if self.pode_mais() {
            self.modulos += 1;
        }
    }

    /// Se "Criar" toca cedo demais depois de a pergunta abrir (ver `aplicar_cedo_demais`).
    pub fn cedo_demais(&self, agora_ms: f64) -> bool {
        aplicar_cedo_demais(Some(self.aberta_em_ms), agora_ms)
    }

    /// As frases da pergunta, um parágrafo por item, nesta ordem: o total e o limite; "Contando o refilo e a chapa
    /// do fundo, cada módulo vai até" (só se o limite é o refilo ou o fundo); com `ao_lado`, "Este balcão já tem
    /// peças por dentro e fica com N mm."; a pergunta com as larguras; com `ao_lado`, "A lateral da junção deixa de
    /// ser à vista." (só se era à vista); o limite do padrão (só se há `sem_aviso`); e a ferragem de união, que ainda
    /// não é gerada.
    pub fn frases(&self) -> Vec<String> {
        let oferta = &self.oferta;
        let mut frases = vec![format!(
            "{} mm passa {}.",
            numero_mm(oferta.total),
            oferta.limite
        )];
        if let Some(cada) = oferta.cada_ate {
            frases.push(format!(
                "Contando o refilo e a chapa do fundo, cada módulo vai até {} mm.",
                numero_mm(cada)
            ));
        }
        match oferta.ao_lado {
            Some(ao_lado) => {
                frases.push(format!(
                    "{} já tem peças por dentro e fica com {} mm.",
                    este_do_nome(&self.nome),
                    numero_mm(ao_lado.fica)
                ));
                frases.push(self.pergunta());
                if ao_lado.lateral_da_juncao {
                    frases.push("A lateral da junção deixa de ser à vista.".to_owned());
                }
            }
            None => frases.push(self.pergunta()),
        }
        if let Some(n) = oferta.sem_aviso {
            frases.push(self.frase_do_padrao(n));
        }
        frases.push(UNIAO_NAO_GERADA.to_owned());
        frases
    }

    /// "2 módulos" (no plural; "1 módulo" só se vier 1).
    pub fn contagem(&self) -> String {
        modulos_texto(self.modulos)
    }

    /// "Criar 2 módulos" ("Criar 1 módulo").
    pub fn criar(&self) -> String {
        format!("Criar {}", modulos_texto(self.modulos))
    }

    /// "Dividir em 2 módulos de 1500 mm?" se todas as larguras têm o mesmo texto; até 4 módulos diferentes,
    /// cada um listado ("Dividir em 3 módulos: 1831, 1830 e 1830 mm?"); com 5 ou mais, as vizinhas de texto
    /// igual agrupadas ("Dividir em 5 módulos: 1 de 1251 e 4 de 1250 mm?"). Com `ao_lado`, o mesmo com "Criar ao
    /// lado" e "vazios": "Criar ao lado 1 módulo vazio de 1000 mm?", "Criar ao lado 3 módulos vazios: 334, 333 e
    /// 333 mm?".
    fn pergunta(&self) -> String {
        let n = self.modulos;
        let verbo = if self.oferta.ao_lado.is_some() {
            "Criar ao lado "
        } else {
            "Dividir em "
        };
        let textos: Vec<String> = self.oferta.larguras(n).into_iter().map(numero_mm).collect();
        let grupos = grupos_de_vizinhas(&textos);
        if grupos.len() == 1 {
            return format!("{verbo}{} de {} mm?", self.quantos(n), textos[0]);
        }
        let lista = if textos.len() <= 4 {
            juntar(&textos)
        } else {
            let agrupados: Vec<String> = grupos
                .iter()
                .map(|(quantos, texto)| format!("{quantos} de {texto}"))
                .collect();
            juntar(&agrupados)
        };
        format!("{verbo}{}: {lista} mm?", self.quantos(n))
    }

    /// "2 módulos" ou, com `ao_lado`, "2 módulos vazios" ("1 módulo vazio").
    fn quantos(&self, n: u32) -> String {
        match (self.oferta.ao_lado.is_some(), n) {
            (true, 1) => "1 módulo vazio".to_owned(),
            (true, _) => format!("{n} módulos vazios"),
            (false, _) => modulos_texto(n),
        }
    }

    /// A frase do limite do padrão, para o número de módulos `n` que deixa portas e prateleiras dentro dele.
    /// Com o escolhido de `n` ou mais, "Nessa largura, ..."; com menos, as larguras de `n` (a maior, se
    /// diferentes).
    fn frase_do_padrao(&self, n: u32) -> String {
        if self.modulos >= n {
            return "Nessa largura, portas e prateleiras ficam dentro do limite do padrão."
                .to_owned();
        }
        let larguras = self.oferta.larguras(n);
        let textos: Vec<String> = larguras.iter().map(|l| numero_mm(*l)).collect();
        if textos.iter().all(|t| *t == textos[0]) {
            format!(
                "Com {n} módulos de {} mm, portas e prateleiras ficam dentro do limite do padrão.",
                textos[0]
            )
        } else {
            let maior = larguras.iter().copied().fold(f64::MIN, f64::max);
            format!(
                "Com {n} módulos de até {} mm, portas e prateleiras ficam dentro do limite do padrão.",
                numero_mm(maior)
            )
        }
    }
}

/// A frase depois de criar: quantos módulos (no plural do tipo do nome: balcões, aéreos, nichos, torres;
/// sem tipo, módulos), a ferragem de união e os avisos de todos os módulos somados.
pub fn frase_dos_modulos(nome: &str, modulos: usize, avisos: &[AvisoDoMovel]) -> String {
    let (um, varios) = match tipo_do_nome(nome) {
        Some("Balcão") => ("balcão", "balcões"),
        Some("Aéreo") => ("aéreo", "aéreos"),
        Some("Nicho") => ("nicho", "nichos"),
        Some("Torre") => ("torre", "torres"),
        _ => ("módulo", "módulos"),
    };
    let substantivo = if modulos == 1 { um } else { varios };
    let frase = format!("{modulos} {substantivo}. A ferragem de união não entra na lista.");
    com_avisos(frase, avisos)
}

/// A faixa depois de criar `modulos` módulos vazios ao lado de um móvel que já tem peças (`ao_lado`): "Balcão com 1
/// módulo vazio ao lado. A ferragem de união não entra na lista.", com "Móvel" se o nome não tem tipo, e os avisos
/// de todos os móveis, como `frase_dos_modulos`.
pub fn frase_dos_modulos_ao_lado(nome: &str, modulos: usize, avisos: &[AvisoDoMovel]) -> String {
    let quantos = if modulos == 1 {
        "1 módulo vazio".to_owned()
    } else {
        format!("{modulos} módulos vazios")
    };
    let frase = format!(
        "{} com {quantos} ao lado. A ferragem de união não entra na lista.",
        tipo_do_nome(nome).unwrap_or("Móvel")
    );
    com_avisos(frase, avisos)
}

/// Se a frase é a pergunta da tela (a que vai em negrito): "Dividir em ..." ou "Criar ao lado ...".
pub fn e_a_pergunta(frase: &str) -> bool {
    frase.starts_with("Dividir em ") || frase.starts_with("Criar ao lado ")
}

/// "Este balcão", "Esta torre" ou, sem tipo no nome, "Este móvel": o início da frase de quem já tem peças.
fn este_do_nome(nome: &str) -> &'static str {
    match tipo_do_nome(nome) {
        Some("Balcão") => "Este balcão",
        Some("Aéreo") => "Este aéreo",
        Some("Nicho") => "Este nicho",
        Some("Torre") => "Esta torre",
        _ => "Este móvel",
    }
}

/// "1 módulo" ou "{n} módulos".
fn modulos_texto(n: u32) -> String {
    if n == 1 {
        "1 módulo".to_owned()
    } else {
        format!("{n} módulos")
    }
}

/// Agrupa as larguras vizinhas de texto igual: (quantas, texto), na ordem.
fn grupos_de_vizinhas(textos: &[String]) -> Vec<(usize, &str)> {
    let mut grupos: Vec<(usize, &str)> = Vec::new();
    for texto in textos {
        match grupos.last_mut() {
            Some((quantos, atual)) if *atual == texto.as_str() => *quantos += 1,
            _ => grupos.push((1, texto.as_str())),
        }
    }
    grupos
}

/// "a, b e c": os itens separados por vírgula, com " e " antes do último.
fn juntar(itens: &[String]) -> String {
    match itens.split_last() {
        None => String::new(),
        Some((ultimo, [])) => ultimo.clone(),
        Some((ultimo, resto)) => format!("{} e {ultimo}", resto.join(", ")),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use croqui_movel::AoLado;

    fn oferta(
        total: f64,
        cada_ate: Option<f64>,
        minimo: u32,
        maximo: u32,
        sem_aviso: Option<u32>,
    ) -> OfertaDeModulos {
        OfertaDeModulos {
            total,
            limite: "da chapa (2750 × 1850 mm)".into(),
            cada_ate,
            minimo,
            maximo,
            sem_aviso,
            ao_lado: None,
        }
    }

    const PADRAO_NESSA_LARGURA: &str =
        "Nessa largura, portas e prateleiras ficam dentro do limite do padrão.";

    #[test]
    fn tres_mil_com_dois_e_com_tres_depois_de_mais() {
        let mut p = PerguntaDeModulos::nova(
            oferta(3000.0, None, 2, 8, Some(3)),
            "Balcão".to_owned(),
            0.0,
        );
        assert_eq!(p.modulos, 2);
        assert_eq!(
            p.frases(),
            vec![
                "3000 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Dividir em 2 módulos de 1500 mm?".to_owned(),
                "Com 3 módulos de 1000 mm, portas e prateleiras ficam dentro do limite do padrão."
                    .to_owned(),
                UNIAO_NAO_GERADA.to_owned(),
            ]
        );
        assert_eq!(p.contagem(), "2 módulos");
        assert_eq!(p.criar(), "Criar 2 módulos");

        p.mais();
        assert_eq!(p.modulos, 3);
        assert_eq!(
            p.frases(),
            vec![
                "3000 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Dividir em 3 módulos de 1000 mm?".to_owned(),
                PADRAO_NESSA_LARGURA.to_owned(),
                UNIAO_NAO_GERADA.to_owned(),
            ]
        );
        assert_eq!(p.contagem(), "3 módulos");
        assert_eq!(p.criar(), "Criar 3 módulos");
    }

    #[test]
    fn menos_e_mais_param_nas_pontas() {
        let mut p =
            PerguntaDeModulos::nova(oferta(3000.0, None, 2, 8, None), "Balcão".to_owned(), 0.0);
        assert!(!p.pode_menos());
        assert!(p.pode_mais());
        p.menos();
        assert_eq!(p.modulos, 2, "no mínimo, o − não muda nada");
        for _ in 0..10 {
            p.mais();
        }
        assert_eq!(p.modulos, 8);
        assert!(!p.pode_mais());
        assert!(p.pode_menos());
        p.mais();
        assert_eq!(p.modulos, 8, "no máximo, o + não muda nada");
    }

    #[test]
    fn cinco_mil_quatrocentos_e_noventa_e_um_com_minimo_3() {
        let p = PerguntaDeModulos::nova(oferta(5491.0, None, 3, 8, None), "Balcão".to_owned(), 0.0);
        assert_eq!(p.frases()[1], "Dividir em 3 módulos: 1831, 1830 e 1830 mm?");
    }

    #[test]
    fn meio_milimetro_com_dois_modulos() {
        let p = PerguntaDeModulos::nova(oferta(3000.5, None, 2, 8, None), "Balcão".to_owned(), 0.0);
        assert_eq!(
            p.frases(),
            vec![
                "3000,5 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Dividir em 2 módulos: 1500 e 1500,5 mm?".to_owned(),
                UNIAO_NAO_GERADA.to_owned(),
            ]
        );
    }

    #[test]
    fn cinco_modulos_agrupados_em_dois_e_em_tres_grupos() {
        let p = PerguntaDeModulos::nova(oferta(6251.0, None, 5, 8, None), "Balcão".to_owned(), 0.0);
        assert_eq!(
            p.frases()[1],
            "Dividir em 5 módulos: 1 de 1251 e 4 de 1250 mm?"
        );
        let p = PerguntaDeModulos::nova(oferta(6251.5, None, 5, 8, None), "Balcão".to_owned(), 0.0);
        assert_eq!(
            p.frases()[1],
            "Dividir em 5 módulos: 1 de 1251, 3 de 1250 e 1 de 1250,5 mm?"
        );
    }

    #[test]
    fn limite_do_padrao_com_larguras_diferentes_diz_a_maior() {
        // 3002 em 3 dá 1001, 1001 e 1000: com dois módulos ainda faltam portas e prateleiras no padrão.
        let p = PerguntaDeModulos::nova(
            oferta(3002.0, None, 2, 8, Some(3)),
            "Balcão".to_owned(),
            0.0,
        );
        assert_eq!(
            p.frases(),
            vec![
                "3002 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Dividir em 2 módulos de 1501 mm?".to_owned(),
                "Com 3 módulos de até 1001 mm, portas e prateleiras ficam dentro do limite do padrão."
                    .to_owned(),
                UNIAO_NAO_GERADA.to_owned(),
            ]
        );
    }

    #[test]
    fn sem_aviso_none_nao_tem_frase_do_padrao() {
        let p = PerguntaDeModulos::nova(oferta(3000.0, None, 2, 8, None), "Balcão".to_owned(), 0.0);
        let frases = p.frases();
        assert_eq!(frases.len(), 3);
        assert!(
            frases
                .iter()
                .all(|f| !f.starts_with("Com ") && f != PADRAO_NESSA_LARGURA)
        );
    }

    #[test]
    fn cada_ate_entra_logo_depois_do_total() {
        let p = PerguntaDeModulos::nova(
            oferta(5480.0, Some(2730.0), 3, 8, None),
            "Balcão".to_owned(),
            0.0,
        );
        assert_eq!(
            p.frases(),
            vec![
                "5480 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Contando o refilo e a chapa do fundo, cada módulo vai até 2730 mm.".to_owned(),
                "Dividir em 3 módulos: 1827, 1827 e 1826 mm?".to_owned(),
                UNIAO_NAO_GERADA.to_owned(),
            ]
        );
    }

    #[test]
    fn cedo_demais_ate_500_ms() {
        let p = PerguntaDeModulos::nova(
            oferta(3000.0, None, 2, 8, None),
            "Balcão".to_owned(),
            1000.0,
        );
        assert!(p.cedo_demais(1499.0));
        assert!(!p.cedo_demais(1500.0));
    }

    #[test]
    fn frase_dos_modulos_com_os_tipos_e_gaveteiro_no_plural() {
        assert_eq!(
            frase_dos_modulos("Balcão", 2, &[]),
            "2 balcões. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos("Aéreo", 2, &[]),
            "2 aéreos. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos("Nicho", 2, &[]),
            "2 nichos. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos("Torre", 2, &[]),
            "2 torres. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos("Gaveteiro", 2, &[]),
            "2 módulos. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos("Torre 2", 2, &[]),
            "2 torres. A ferragem de união não entra na lista."
        );
    }

    #[test]
    fn frase_dos_modulos_com_um_no_singular() {
        assert_eq!(
            frase_dos_modulos("Balcão", 1, &[]),
            "1 balcão. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos("Aéreo", 1, &[]),
            "1 aéreo. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos("Nicho", 1, &[]),
            "1 nicho. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos("Torre 2", 1, &[]),
            "1 torre. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos("Gaveteiro", 1, &[]),
            "1 módulo. A ferragem de união não entra na lista."
        );
    }

    #[test]
    fn frase_dos_modulos_com_avisos_diz_o_primeiro_e_quantos_mais() {
        let um = AvisoDoMovel::PassaDoPeDireito { quanto: 100.0 };
        let primeiro = um.frase();
        assert_eq!(
            frase_dos_modulos("Balcão", 1, std::slice::from_ref(&um)),
            format!("1 balcão. A ferragem de união não entra na lista. {primeiro}")
        );
        let tres = [um.clone(), um.clone(), um.clone()];
        assert_eq!(
            frase_dos_modulos("Balcão", 1, &tres),
            format!(
                "1 balcão. A ferragem de união não entra na lista. {primeiro} E mais 2 avisos."
            )
        );
    }

    /// A oferta de um móvel com peças: `total` pedida, `fica` a largura que o móvel já tem (`ao_lado`).
    fn oferta_ao_lado(
        total: f64,
        fica: f64,
        lateral_da_juncao: bool,
        cada_ate: Option<f64>,
        minimo: u32,
        maximo: u32,
        sem_aviso: Option<u32>,
    ) -> OfertaDeModulos {
        OfertaDeModulos {
            total,
            limite: "da chapa (2750 × 1850 mm)".into(),
            cada_ate,
            minimo,
            maximo,
            sem_aviso,
            ao_lado: Some(AoLado {
                fica,
                lateral_da_juncao,
            }),
        }
    }

    /// Com peças, 3000 com o balcão de 2000 e lateral à vista: as sete frases, nesta ordem, e a pergunta com 1.
    #[test]
    fn ao_lado_tem_as_sete_frases_com_lateral_e_padrao() {
        let oferta = oferta_ao_lado(3000.0, 2000.0, true, Some(1500.0), 1, 3, Some(2));
        let p = PerguntaDeModulos::nova(oferta, "Balcão".to_owned(), 0.0);
        assert_eq!(
            p.frases(),
            vec![
                "3000 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Contando o refilo e a chapa do fundo, cada módulo vai até 1500 mm.".to_owned(),
                "Este balcão já tem peças por dentro e fica com 2000 mm.".to_owned(),
                "Criar ao lado 1 módulo vazio de 1000 mm?".to_owned(),
                "A lateral da junção deixa de ser à vista.".to_owned(),
                "Com 2 módulos de 500 mm, portas e prateleiras ficam dentro do limite do padrão."
                    .to_owned(),
                UNIAO_NAO_GERADA.to_owned(),
            ]
        );
        assert_eq!(p.contagem(), "1 módulo");
        assert_eq!(p.criar(), "Criar 1 módulo");
    }

    /// Sem lateral à vista, a frase da lateral some; sem cada_ate e sem sem_aviso, sobram quatro frases.
    #[test]
    fn ao_lado_sem_lateral_nao_tem_a_frase_da_lateral() {
        let oferta = oferta_ao_lado(3000.0, 2000.0, false, None, 1, 3, None);
        let p = PerguntaDeModulos::nova(oferta, "Balcão".to_owned(), 0.0);
        assert_eq!(
            p.frases(),
            vec![
                "3000 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Este balcão já tem peças por dentro e fica com 2000 mm.".to_owned(),
                "Criar ao lado 1 módulo vazio de 1000 mm?".to_owned(),
                UNIAO_NAO_GERADA.to_owned(),
            ]
        );
    }

    /// Com 3 módulos, as larguras da diferença (1000 mm) em lista: 334, 333 e 333.
    #[test]
    fn ao_lado_com_tres_modulos_lista_as_larguras() {
        let oferta = oferta_ao_lado(3000.0, 2000.0, false, None, 1, 3, None);
        let mut p = PerguntaDeModulos::nova(oferta, "Balcão".to_owned(), 0.0);
        p.mais();
        p.mais();
        assert_eq!(p.modulos, 3);
        assert_eq!(
            p.frases()[1],
            "Este balcão já tem peças por dentro e fica com 2000 mm."
        );
        assert_eq!(
            p.frases()[2],
            "Criar ao lado 3 módulos vazios: 334, 333 e 333 mm?"
        );
        assert_eq!(p.criar(), "Criar 3 módulos");
    }

    /// Com 5 módulos da diferença de 1251 mm, as vizinhas de texto igual agrupadas, como na pergunta de dividir.
    #[test]
    fn ao_lado_com_cinco_ou_mais_agrupa_como_hoje() {
        let oferta = oferta_ao_lado(6251.0, 5000.0, false, None, 1, 8, None);
        let mut p = PerguntaDeModulos::nova(oferta, "Balcão".to_owned(), 0.0);
        p.modulos = 5;
        assert_eq!(
            p.frases()[2],
            "Criar ao lado 5 módulos vazios: 1 de 251 e 4 de 250 mm?"
        );
    }

    /// Cada tipo de nome tem a sua frase de quem já tem peças; nome sem tipo, "Este móvel".
    #[test]
    fn ao_lado_cada_nome_de_tipo() {
        for (nome, inicio) in [
            ("Balcão", "Este balcão"),
            ("Aéreo", "Este aéreo"),
            ("Nicho", "Este nicho"),
            ("Torre 2", "Esta torre"),
            ("Gaveteiro", "Este móvel"),
        ] {
            let oferta = oferta_ao_lado(3000.0, 2000.0, false, None, 1, 3, None);
            let p = PerguntaDeModulos::nova(oferta, nome.to_owned(), 0.0);
            assert_eq!(
                p.frases()[1],
                format!("{inicio} já tem peças por dentro e fica com 2000 mm."),
                "{nome}"
            );
        }
    }

    /// A faixa do ao lado com avisos: o primeiro aviso e, com três, "E mais 2 avisos." (como `frase_dos_modulos`).
    #[test]
    fn faixa_do_ao_lado_com_avisos_diz_o_primeiro_e_quantos_mais() {
        let um = AvisoDoMovel::PassaDoPeDireito { quanto: 100.0 };
        let primeiro = um.frase();
        assert_eq!(
            frase_dos_modulos_ao_lado("Balcão", 1, std::slice::from_ref(&um)),
            format!(
                "Balcão com 1 módulo vazio ao lado. A ferragem de união não entra na lista. {primeiro}"
            )
        );
        let tres = [um.clone(), um.clone(), um.clone()];
        assert_eq!(
            frase_dos_modulos_ao_lado("Balcão", 1, &tres),
            format!(
                "Balcão com 1 módulo vazio ao lado. A ferragem de união não entra na lista. {primeiro} E mais 2 avisos."
            )
        );
    }

    /// A faixa depois de criar, no singular e no plural, com o tipo do nome.
    #[test]
    fn faixa_do_ao_lado_com_um_e_com_dois() {
        assert_eq!(
            frase_dos_modulos_ao_lado("Balcão", 1, &[]),
            "Balcão com 1 módulo vazio ao lado. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos_ao_lado("Balcão", 2, &[]),
            "Balcão com 2 módulos vazios ao lado. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos_ao_lado("Gaveteiro", 1, &[]),
            "Móvel com 1 módulo vazio ao lado. A ferragem de união não entra na lista."
        );
    }

    /// Só as frases "Dividir em ..." e "Criar ao lado ..." são a pergunta (a que vai em negrito).
    #[test]
    fn e_a_pergunta_so_as_duas_formas() {
        assert!(e_a_pergunta("Dividir em 2 módulos de 1500 mm?"));
        assert!(e_a_pergunta("Criar ao lado 1 módulo vazio de 1000 mm?"));
        assert!(!e_a_pergunta(
            "Este balcão já tem peças por dentro e fica com 2000 mm."
        ));
        assert!(!e_a_pergunta(UNIAO_NAO_GERADA));
    }
}

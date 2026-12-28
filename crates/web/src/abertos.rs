//! As regras das abas dos projetos abertos no iPad (T1, PR 1): a ordem de abertura, quem fica na
//! frente quando uma aba fecha, a igualdade de nomes sem diferenciar maiúsculas, e o teto de
//! projetos abertos (quantidade e memória estimada). Função pura, sem web_sys: roda no
//! `cargo test -p web` do Linux. A tela (`tela/abas.rs`) só chama estas funções.

/// Quantos projetos podem estar abertos ao mesmo tempo nesta aba do iPad.
pub const MAXIMO_ABERTOS: usize = 5;

/// Soma da memória estimada dos projetos abertos que o iPad aceita (300 MiB).
pub const MEMORIA_MAXIMA_BYTES: u64 = 300 * (1 << 20);

/// Memória estimada de um projeto aberto, a partir do tamanho do `.axarq` e da soma dos recursos
/// (texturas e malhas) em memória: 2 vezes o `.axarq`, os recursos uma vez, e 8 vezes o JSON. Sem o
/// tamanho do JSON (a abertura não o expõe), usa o que sobra do `.axarq` depois dos recursos.
pub fn estimativa_de_memoria(bytes_axarq: u64, bytes_recursos: u64) -> u64 {
    let bytes_json = bytes_axarq.saturating_sub(bytes_recursos);
    2 * bytes_axarq + bytes_recursos + 8 * bytes_json
}

/// `true` se um projeto de `novo` bytes estimados cabe junto com `outros` já abertos (que somam
/// `memoria_outros`). Um projeto sozinho sempre abre. Com outros, o teto é de quantidade (cinco
/// abertos no total) e de memória (a soma até [`MEMORIA_MAXIMA_BYTES`]).
pub fn cabe(outros: usize, memoria_outros: u64, novo: u64) -> bool {
    if outros == 0 {
        return true;
    }
    outros < MAXIMO_ABERTOS && memoria_outros.saturating_add(novo) <= MEMORIA_MAXIMA_BYTES
}

/// A posição do projeto `base` na lista de nomes, sem diferenciar maiúsculas (o nome vem do arquivo).
pub fn posicao<S: AsRef<str>>(bases: &[S], base: &str) -> Option<usize> {
    let procurado = base.to_lowercase();
    bases
        .iter()
        .position(|nome| nome.as_ref().to_lowercase() == procurado)
}

/// Quem fica na frente depois de fechar `fechada`. `ordem` são as abas antes de fechar, na ordem de
/// abertura; `frente` é a que está na frente (`None`, a lista). Se a fechada não era a da frente, a
/// frente não muda. Se era, vai a vizinha da direita, senão a da esquerda; sem nenhuma, `None` (a lista).
pub fn frente_depois_de_fechar<T: Copy + PartialEq>(
    ordem: &[T],
    frente: Option<T>,
    fechada: T,
) -> Option<T> {
    if frente != Some(fechada) {
        return frente;
    }
    let Some(i) = ordem.iter().position(|&aba| aba == fechada) else {
        return frente;
    };
    ordem
        .get(i + 1)
        .or_else(|| i.checked_sub(1).and_then(|anterior| ordem.get(anterior)))
        .copied()
}

/// Para onde a frente volta quando a abertura de `falhada` não deu certo (falha ou teto): à frente do
/// toque (`toque`: a lista, `None`, ou a aba de onde a pessoa tocou), se ela ainda está aberta e não é
/// a própria `falhada`. Senão, `None` (a lista). Nunca a vizinha: a pessoa não pediu essa aba.
pub fn frente_do_toque_depois_de_falhar<T: Copy + PartialEq>(
    ordem: &[T],
    toque: Option<T>,
    falhada: T,
) -> Option<T> {
    toque.filter(|&aba| aba != falhada && ordem.contains(&aba))
}

/// O aviso quando não cabe abrir os projetos `bases` (um ou mais) por causa do teto.
pub fn aviso_do_teto(bases: &[String]) -> String {
    match bases {
        [] => String::new(),
        [uma] => format!(
            "Há projetos demais abertos para a memória do aparelho. Feche um para abrir “{uma}”."
        ),
        varios => format!(
            "Há projetos demais abertos para a memória do aparelho. Feche alguns para abrir {}.",
            lista_de_nomes(varios)
        ),
    }
}

/// Os nomes entre aspas, separados por vírgula e o último com "e".
fn lista_de_nomes(nomes: &[String]) -> String {
    let citados: Vec<String> = nomes.iter().map(|nome| format!("“{nome}”")).collect();
    match citados.split_last() {
        Some((ultimo, resto)) if !resto.is_empty() => format!("{} e {ultimo}", resto.join(", ")),
        Some((ultimo, _)) => ultimo.clone(),
        None => String::new(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const MIB: u64 = 1 << 20;

    #[test]
    fn a_ordem_de_abertura_e_a_posicao_na_lista() {
        let nomes = ["sala", "cozinha", "quarto"];
        assert_eq!(posicao(&nomes, "sala"), Some(0));
        assert_eq!(posicao(&nomes, "quarto"), Some(2));
        assert_eq!(posicao(&nomes, "banheiro"), None);
    }

    #[test]
    fn fechar_a_da_frente_vai_para_a_vizinha_da_direita() {
        let ordem = [1, 2, 3];
        assert_eq!(frente_depois_de_fechar(&ordem, Some(2), 2), Some(3));
    }

    #[test]
    fn fechar_a_da_frente_sem_vizinha_da_direita_vai_para_a_da_esquerda() {
        let ordem = [1, 2, 3];
        assert_eq!(frente_depois_de_fechar(&ordem, Some(3), 3), Some(2));
    }

    #[test]
    fn fechar_a_unica_da_frente_leva_a_lista() {
        let ordem = [7];
        assert_eq!(frente_depois_de_fechar(&ordem, Some(7), 7), None);
    }

    #[test]
    fn fechar_uma_do_meio_sem_ser_a_da_frente_nao_muda_a_frente() {
        let ordem = [1, 2, 3];
        assert_eq!(frente_depois_de_fechar(&ordem, Some(1), 2), Some(1));
        assert_eq!(frente_depois_de_fechar(&ordem, None, 2), None);
    }

    #[test]
    fn fechar_a_do_meio_quando_ela_esta_na_frente_vai_para_a_direita() {
        let ordem = [1, 2, 3];
        assert_eq!(frente_depois_de_fechar(&ordem, Some(2), 2), Some(3));
    }

    #[test]
    fn nome_repetido_sem_diferenciar_maiusculas_e_o_mesmo_projeto() {
        let abertos = ["Sala".to_owned(), "Movéis".to_owned()];
        assert_eq!(posicao(&abertos, "sala"), Some(0));
        assert_eq!(posicao(&abertos, "SALA"), Some(0));
        assert_eq!(posicao(&abertos, "MOVÉIS"), Some(1));
        assert_eq!(posicao(&abertos, "sala-2"), None);
    }

    #[test]
    fn teto_por_quantidade_recusa_o_sexto_projeto() {
        assert!(cabe(0, 0, 0));
        assert!(cabe(4, 0, 0), "o quinto cabe");
        assert!(!cabe(5, 0, 0), "o sexto não cabe");
    }

    #[test]
    fn teto_por_memoria_soma_ate_300_mib() {
        assert!(cabe(1, 299 * MIB, MIB), "exatamente 300 MiB cabe");
        assert!(!cabe(1, 299 * MIB, MIB + 1), "um byte a mais não cabe");
        assert!(cabe(2, 150 * MIB, 150 * MIB));
    }

    #[test]
    fn um_projeto_sozinho_sempre_abre_mesmo_grande() {
        assert!(cabe(0, 0, u64::MAX));
        assert!(cabe(0, 0, 900 * MIB));
    }

    #[test]
    fn a_estimativa_segue_a_conta_do_plano() {
        // 2 x 100 + 40 (recursos) + 8 x 60 (o que sobra do .axarq é o JSON)
        assert_eq!(estimativa_de_memoria(100, 40), 200 + 40 + 480);
        // Recursos maiores que o arquivo: o JSON conta zero, nunca negativo.
        assert_eq!(estimativa_de_memoria(100, 200), 200 + 200);
    }

    #[test]
    fn abertura_que_falha_volta_a_frente_do_toque_e_nao_a_vizinha() {
        let ordem = [1, 2, 3];
        // Tocou na lista (None): volta à lista, mesmo com abas abertas ao lado.
        assert_eq!(frente_do_toque_depois_de_falhar(&ordem, None, 3), None);
        // Tocou na aba 1 (de onde se abriu): volta a ela, não à vizinha 2.
        assert_eq!(
            frente_do_toque_depois_de_falhar(&ordem, Some(1), 3),
            Some(1)
        );
        // A aba do toque já fechou: a lista.
        assert_eq!(frente_do_toque_depois_de_falhar(&ordem, Some(9), 3), None);
        // A própria falhada nunca é a frente de volta.
        assert_eq!(frente_do_toque_depois_de_falhar(&ordem, Some(3), 3), None);
    }

    #[test]
    fn o_aviso_do_teto_diz_o_que_fazer() {
        let um = aviso_do_teto(&["sala".to_owned()]);
        assert_eq!(
            um,
            "Há projetos demais abertos para a memória do aparelho. Feche um para abrir “sala”."
        );
        let dois = aviso_do_teto(&["a".to_owned(), "b".to_owned()]);
        assert!(
            dois.contains("Feche alguns para abrir “a” e “b”."),
            "{dois}"
        );
        let tres = aviso_do_teto(&["a".to_owned(), "b".to_owned(), "c".to_owned()]);
        assert!(tres.contains("“a”, “b” e “c”."), "{tres}");
    }
}

//! Os textos da pergunta "Dividir em módulos?": funções puras, sem tela e sem disco. Quem usa são o `web`
//! (pelo `croqui_movel`) e a janela de inserir do Windows. `numero_mm` é a regra do `web` (inteiro a menos
//! de 0,05 mm, senão uma casa com vírgula). Nada aqui grava; as larguras chegam em mm.

/// A frase da ferragem de união, sempre a última da pergunta: ela ainda não é gerada pelo programa.
pub const UNIAO_NAO_GERADA: &str = "A ferragem que une os módulos ainda não é gerada pelo programa: não entra na lista nem na furação.";

/// Um número de mm para a frase: inteiro quando está a menos de 0,05 do inteiro, senão uma casa com
/// vírgula ("1500", "3000,5").
pub fn numero_mm(valor: f64) -> String {
    if (valor - valor.round()).abs() < 0.05 {
        format!("{valor:.0}")
    } else {
        format!("{valor:.1}").replace('.', ",")
    }
}

/// "1 módulo" ou "{n} módulos".
pub fn quantos_modulos(n: u32) -> String {
    if n == 1 {
        "1 módulo".to_owned()
    } else {
        format!("{n} módulos")
    }
}

/// "3000 mm passa da chapa (2750 × 1850 mm)." (`limite` é o texto do limite, sem o ponto final).
pub fn frase_do_total(total: f64, limite: &str) -> String {
    format!("{} mm passa {limite}.", numero_mm(total))
}

/// "Contando o refilo e a chapa do fundo, cada módulo vai até 2730 mm."
pub fn frase_do_maximo(cada: f64) -> String {
    format!(
        "Contando o refilo e a chapa do fundo, cada módulo vai até {} mm.",
        numero_mm(cada)
    )
}

/// A pergunta com as larguras, a partir de `inicio` (ex.: "Dividir em 2 módulos"). Todas iguais:
/// "Dividir em 2 módulos de 1500 mm?". Diferentes, até 4: "Dividir em 3 módulos: 1831, 1830 e 1830 mm?".
/// Com 5 ou mais, as vizinhas de texto igual agrupadas: "Dividir em 5 módulos: 1 de 1251 e 4 de 1250
/// mm?". Sem larguras, só `inicio` e "?".
pub fn com_as_larguras(inicio: &str, larguras: &[f64]) -> String {
    let textos: Vec<String> = larguras.iter().map(|l| numero_mm(*l)).collect();
    if textos.is_empty() {
        return format!("{inicio}?");
    }
    let grupos = grupos_de_vizinhas(&textos);
    if grupos.len() == 1 {
        return format!("{inicio} de {} mm?", textos[0]);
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
    format!("{inicio}: {lista} mm?")
}

/// A frase do limite do padrão (portas e prateleiras), para `n` módulos que deixam o que o móvel tem
/// dentro dele. Com `escolhidos` ou mais, "Nessa largura, {quem} dentro do limite do padrão."; com
/// menos, "Com {n} módulos de {x} mm, {quem} dentro do limite do padrão." (ou "de até {a maior} mm"
/// quando as larguras de `n` são diferentes). `larguras_de_n` não pode estar vazia.
pub fn frase_do_padrao(n: u32, escolhidos: u32, larguras_de_n: &[f64], quem: &str) -> String {
    if escolhidos >= n {
        return format!("Nessa largura, {quem} dentro do limite do padrão.");
    }
    let textos: Vec<String> = larguras_de_n.iter().map(|l| numero_mm(*l)).collect();
    match textos.first() {
        Some(primeiro) if textos.iter().all(|t| t == primeiro) => {
            format!("Com {n} módulos de {primeiro} mm, {quem} dentro do limite do padrão.")
        }
        _ => {
            let maior = larguras_de_n.iter().copied().fold(f64::MIN, f64::max);
            format!(
                "Com {n} módulos de até {} mm, {quem} dentro do limite do padrão.",
                numero_mm(maior)
            )
        }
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

    const PADRAO: &str = "portas e prateleiras ficam";

    #[test]
    fn modulos_em_texto_numero_mm_inteiro_e_com_virgula() {
        assert_eq!(numero_mm(1500.0), "1500");
        assert_eq!(numero_mm(1500.04), "1500", "a menos de 0,05 é inteiro");
        assert_eq!(numero_mm(3000.5), "3000,5");
        assert_eq!(numero_mm(1500.2), "1500,2");
    }

    #[test]
    fn modulos_em_texto_quantos_modulos_no_singular_e_no_plural() {
        assert_eq!(quantos_modulos(1), "1 módulo");
        assert_eq!(quantos_modulos(2), "2 módulos");
    }

    #[test]
    fn modulos_em_texto_frase_do_total_e_do_maximo() {
        assert_eq!(
            frase_do_total(3000.0, "da chapa (2750 × 1850 mm)"),
            "3000 mm passa da chapa (2750 × 1850 mm)."
        );
        assert_eq!(
            frase_do_maximo(2730.0),
            "Contando o refilo e a chapa do fundo, cada módulo vai até 2730 mm."
        );
    }

    #[test]
    fn modulos_em_texto_larguras_iguais_diferentes_e_agrupadas() {
        assert_eq!(
            com_as_larguras("Dividir em 2 módulos", &[1500.0, 1500.0]),
            "Dividir em 2 módulos de 1500 mm?"
        );
        assert_eq!(
            com_as_larguras("Dividir em 3 módulos", &[1831.0, 1830.0, 1830.0]),
            "Dividir em 3 módulos: 1831, 1830 e 1830 mm?"
        );
        assert_eq!(
            com_as_larguras(
                "Dividir em 5 módulos",
                &[1251.0, 1250.0, 1250.0, 1250.0, 1250.0]
            ),
            "Dividir em 5 módulos: 1 de 1251 e 4 de 1250 mm?"
        );
        assert_eq!(
            com_as_larguras("Criar ao lado 1 módulo vazio", &[1000.0]),
            "Criar ao lado 1 módulo vazio de 1000 mm?"
        );
    }

    #[test]
    fn modulos_em_texto_sem_larguras_sai_so_o_inicio() {
        assert_eq!(
            com_as_larguras("Dividir em 2 módulos", &[]),
            "Dividir em 2 módulos?"
        );
    }

    #[test]
    fn modulos_em_texto_frase_do_padrao_com_e_sem_a_largura_escolhida() {
        assert_eq!(
            frase_do_padrao(3, 2, &[1000.0, 1000.0, 1000.0], PADRAO),
            "Com 3 módulos de 1000 mm, portas e prateleiras ficam dentro do limite do padrão."
        );
        assert_eq!(
            frase_do_padrao(3, 3, &[1000.0, 1000.0, 1000.0], "as portas ficam"),
            "Nessa largura, as portas ficam dentro do limite do padrão."
        );
        assert_eq!(
            frase_do_padrao(3, 2, &[1001.0, 1001.0, 1000.0], PADRAO),
            "Com 3 módulos de até 1001 mm, portas e prateleiras ficam dentro do limite do padrão."
        );
    }

    #[test]
    fn modulos_em_texto_quem_entra_na_frase_do_padrao() {
        assert_eq!(
            frase_do_padrao(3, 2, &[1000.0; 3], "as prateleiras ficam"),
            "Com 3 módulos de 1000 mm, as prateleiras ficam dentro do limite do padrão."
        );
    }

    #[test]
    fn modulos_em_texto_a_ferragem_que_nao_e_gerada() {
        assert_eq!(
            UNIAO_NAO_GERADA,
            "A ferragem que une os módulos ainda não é gerada pelo programa: não entra na lista nem na furação."
        );
    }
}

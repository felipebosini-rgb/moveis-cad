//! Normalização de texto em português (remoção de acentos, caixa alta e separadores) para
//! classificação de camadas, nomes de blocos e comparação de nomes de cômodos.

/// Converte `texto` para maiúsculas ASCII sem acentos portugueses.
pub fn sem_acento_maiusculo(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for c in texto.chars() {
        let base = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
            'ç' | 'Ç' => 'C',
            'ñ' | 'Ñ' => 'N',
            outro => outro.to_ascii_uppercase(),
        };
        saida.push(base);
    }
    saida
}

/// Normaliza nome de camada/bloco removendo acentos, caixa e separadores (`-`, `_`, espaço, `.`).
pub fn normalizar_identificador(texto: &str) -> String {
    sem_acento_maiusculo(texto)
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' ' | '.'))
        .collect()
}

/// Normaliza nome de cômodo: sem acento, caixa alta, espaços colapsados e aparados.
pub fn normalizar_nome_comodo(texto: &str) -> String {
    let maiusculo = sem_acento_maiusculo(texto);
    maiusculo.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Separa `texto` em palavras normalizadas (sem acento e em caixa alta) pelos separadores
/// `-`, `_`, espaço e `.`.
pub fn palavras_normalizadas(texto: &str) -> Vec<String> {
    sem_acento_maiusculo(texto)
        .split(['-', '_', ' ', '.'])
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

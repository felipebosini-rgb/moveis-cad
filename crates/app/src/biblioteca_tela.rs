//! A biblioteca da empresa na tela de Móveis > Acervo (PR 9): a origem (Todos, Acervo, Minha empresa), a grade
//! mista, os filtros de subcategoria, a busca e os textos do painel do item. Função pura: não fala com o
//! Slint nem com o disco (a leitura da pasta é de `biblioteca_ui`, na thread de trabalho).

use std::path::{Path, PathBuf};

use acervo::{Acervos, Apoio, Item, Subcategoria};
use editor::biblioteca::{
    ARQUIVO_DA_MINIATURA, ErroBiblioteca, ItemDaBiblioteca, ItemLido, Lido, Medida, Problema,
};
use editor::biblioteca_empresa::apoio_inicial;
use modelo::ObjetoParametrico;
use vista3d::realista::texturas::imagem::decodificar;

use crate::acervo_tela::{self, Aba, FiltroDeObjeto, Miniatura, normalizar_busca};

/// O prefixo do id de um item da empresa na grade. O id do acervo nunca o tem, então os dois não se misturam
/// quando a tela devolve o clique.
pub const PREFIXO_DO_ID: &str = "empresa:";

/// O nome da pasta da biblioteca quando a pessoa não escolheu outra (dentro da pasta de configuração).
pub const NOME_DA_PASTA_PADRAO: &str = "biblioteca-da-empresa";

/// De onde vêm os objetos da grade da aba Objetos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origem {
    #[default]
    Todos,
    Acervo,
    Empresa,
}

impl Origem {
    /// As origens na ordem da linha de chips.
    pub const TODAS: [Origem; 3] = [Origem::Todos, Origem::Acervo, Origem::Empresa];

    pub fn rotulo(self) -> &'static str {
        match self {
            Origem::Todos => "Todos",
            Origem::Acervo => "Acervo",
            Origem::Empresa => "Minha empresa",
        }
    }

    pub fn indice(self) -> usize {
        Origem::TODAS.iter().position(|o| *o == self).unwrap_or(0)
    }

    pub fn do_indice(indice: usize) -> Option<Origem> {
        Origem::TODAS.get(indice).copied()
    }

    /// Se a origem mostra os objetos do acervo.
    pub fn mostra_acervo(self) -> bool {
        self != Origem::Empresa
    }

    /// Se a origem mostra os objetos da empresa.
    pub fn mostra_empresa(self) -> bool {
        self != Origem::Acervo
    }
}

/// A pasta da biblioteca: a escolhida pela pessoa, ou a padrão dentro da pasta de configuração (que pode não
/// existir, se o computador não tem onde guardar a configuração).
pub fn pasta_efetiva(escolhida: Option<&str>, padrao: Option<PathBuf>) -> Option<PathBuf> {
    match escolhida.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => Some(PathBuf::from(p)),
        None => padrao.map(|p| p.join(NOME_DA_PASTA_PADRAO)),
    }
}

/// O id de um item da empresa como aparece na grade.
pub fn id_na_grade(id_do_item: &str) -> String {
    format!("{PREFIXO_DO_ID}{id_do_item}")
}

/// O id do item da biblioteca de um id da grade (`None` se é do acervo).
pub fn id_da_biblioteca(id_na_grade: &str) -> Option<&str> {
    id_na_grade.strip_prefix(PREFIXO_DO_ID)
}

/// Uma linha da grade: um objeto do acervo ou um item da empresa (com a pasta dele).
#[derive(Clone, Copy)]
pub enum Linha<'a> {
    Acervo(&'a Item),
    Empresa(&'a ItemLido),
}

impl Linha<'_> {
    /// O id como a grade o conhece (o do acervo, ou o da empresa com o prefixo).
    pub fn id(&self) -> String {
        match self {
            Linha::Acervo(item) => item.id.clone(),
            Linha::Empresa(lido) => id_na_grade(&lido.item.id),
        }
    }

    fn nome_para_ordem(&self) -> String {
        match self {
            Linha::Acervo(item) => normalizar_busca(&item.nome),
            Linha::Empresa(lido) => normalizar_busca(&lido.item.nome),
        }
    }
}

/// Os filtros de subcategoria da linha da aba Objetos, para a origem escolhida: "Todos", as subcategorias que
/// existem nos objetos dessa origem (na ordem do enum) e "Outros" se há objeto do acervo sem subcategoria.
pub fn filtros_de_objetos(
    acervo: Option<&Acervos>,
    empresa: &[ItemLido],
    origem: Origem,
) -> Vec<FiltroDeObjeto> {
    let do_acervo: Vec<Option<Subcategoria>> = match acervo {
        Some(a) if origem.mostra_acervo() => a
            .itens()
            .into_iter()
            .filter(|i| i.categoria == acervo::Categoria::Objeto)
            .map(|i| i.subcategoria)
            .collect(),
        _ => Vec::new(),
    };
    let da_empresa: Vec<Subcategoria> = if origem.mostra_empresa() {
        empresa.iter().map(|l| l.item.subcategoria).collect()
    } else {
        Vec::new()
    };
    let mut filtros = vec![FiltroDeObjeto::Todos];
    filtros.extend(
        Subcategoria::TODAS
            .into_iter()
            .filter(|sub| do_acervo.contains(&Some(*sub)) || da_empresa.contains(sub))
            .map(FiltroDeObjeto::Subcategoria),
    );
    if do_acervo.contains(&None) {
        filtros.push(FiltroDeObjeto::Outros);
    }
    filtros
}

/// Os campos em que a busca procura um item da empresa, já normalizados (o mesmo critério do acervo: nome, id,
/// subcategoria e apoio; a bancada só casa com "bancada").
fn campos_da_empresa(item: &ItemDaBiblioteca) -> Vec<String> {
    let termo_apoio = match item.apoio {
        Apoio::Bancada => "bancada",
        outro => outro.rotulo(),
    };
    vec![
        normalizar_busca(&item.nome),
        normalizar_busca(&item.id),
        normalizar_busca(item.subcategoria.rotulo()),
        normalizar_busca(termo_apoio),
    ]
}

fn empresa_passa(lido: &ItemLido, palavras: &[&str], filtro: FiltroDeObjeto) -> bool {
    let sub_ok = match filtro {
        FiltroDeObjeto::Todos => true,
        FiltroDeObjeto::Subcategoria(sub) => lido.item.subcategoria == sub,
        // "Outros" é só para o acervo: todo item da empresa tem subcategoria.
        FiltroDeObjeto::Outros => false,
    };
    if !sub_ok {
        return false;
    }
    let campos = campos_da_empresa(&lido.item);
    palavras
        .iter()
        .all(|p| campos.iter().any(|c| c.contains(p)))
}

/// Se a tela do acervo mostra as abas e a grade: com o acervo instalado, sempre; sem ele, só quando a biblioteca
/// da empresa tem item (a aba Objetos é a que o alcança). Sem nada, a tela diz o motivo.
pub fn mostra_grade(acervo_instalado: bool, empresa: &[ItemLido]) -> bool {
    acervo_instalado || !empresa.is_empty()
}

/// Os objetos da grade da aba Objetos (ou os da aba que a origem não toca) para a busca e o filtro, na ordem
/// do nome normalizado (depois o id). Fora da aba Objetos, só o acervo, como sempre.
pub fn linhas_da_grade<'a>(
    acervo: Option<&'a Acervos>,
    empresa: &'a [ItemLido],
    aba: Aba,
    origem: Origem,
    busca: &str,
    filtro: FiltroDeObjeto,
) -> Vec<Linha<'a>> {
    let mut linhas: Vec<Linha<'a>> = Vec::new();
    let so_objetos = aba == Aba::Objetos;
    if let Some(acervo) = acervo
        && (!so_objetos || origem.mostra_acervo())
    {
        linhas.extend(
            acervo_tela::itens_da_tela(acervo, aba, busca, filtro)
                .into_iter()
                .map(Linha::Acervo),
        );
    }
    if so_objetos && origem.mostra_empresa() {
        let termo = normalizar_busca(busca);
        let palavras: Vec<&str> = termo.split(' ').filter(|p| !p.is_empty()).collect();
        linhas.extend(
            empresa
                .iter()
                .filter(|l| empresa_passa(l, &palavras, filtro))
                .map(Linha::Empresa),
        );
    }
    linhas.sort_by(|a, b| {
        a.nome_para_ordem()
            .cmp(&b.nome_para_ordem())
            .then_with(|| a.id().cmp(&b.id()))
    });
    linhas
}

/// O id da grade do item escolhido (se ainda está na grade): o que a busca e a origem deixam.
pub fn escolha_que_sobra<'a>(linhas: &[Linha<'a>], escolhido: Option<&str>) -> Option<String> {
    let id = escolhido?;
    linhas.iter().any(|l| l.id() == id).then(|| id.to_owned())
}

/// Medidas do item da empresa em milímetros: "1.200 × 600 × 750 mm" (largura, profundidade, altura).
pub fn medidas_da_empresa(medida: Medida) -> String {
    // O mesmo formato do acervo (`acervo_tela::medidas_do_objeto`): arredonda para o milímetro e separa o milhar.
    let lados = [medida.largura, medida.profundidade, medida.altura]
        .map(|mm| acervo_tela::milhar(mm.round() as u64));
    format!("{} mm", lados.join(" × "))
}

/// O texto da linha do item da empresa na grade: as medidas, como no cartão de objeto do acervo (a subcategoria
/// já está nos filtros, e o cartão de 150 px não cabe as duas).
pub fn detalhe_da_empresa(item: &ItemDaBiblioteca) -> String {
    medidas_da_empresa(item.medida_mm)
}

/// Os textos do painel do item da empresa: (fonte, licença), com um traço quando o campo ficou vazio.
pub fn fonte_e_licenca(item: &ItemDaBiblioteca) -> (String, String) {
    (
        item.fonte.clone().unwrap_or_else(|| "Não informada".into()),
        item.licenca
            .clone()
            .unwrap_or_else(|| "Não informada".into()),
    )
}

/// Os apoios na ordem da lista do diálogo.
pub const APOIOS: [Apoio; 4] = [Apoio::Chao, Apoio::Parede, Apoio::Teto, Apoio::Bancada];

/// A subcategoria de uma posição da lista (`None` se fora da lista).
pub fn subcategoria_do_indice(indice: i32) -> Option<Subcategoria> {
    usize::try_from(indice)
        .ok()
        .and_then(|i| Subcategoria::TODAS.get(i).copied())
}

/// A posição de uma subcategoria na lista do diálogo.
pub fn indice_da_subcategoria(sub: Subcategoria) -> i32 {
    Subcategoria::TODAS
        .iter()
        .position(|s| *s == sub)
        .unwrap_or(0) as i32
}

/// O apoio de uma posição da lista (`None` se fora da lista).
pub fn apoio_do_indice(indice: i32) -> Option<Apoio> {
    usize::try_from(indice)
        .ok()
        .and_then(|i| APOIOS.get(i).copied())
}

/// A posição de um apoio na lista do diálogo.
pub fn indice_do_apoio(apoio: Apoio) -> i32 {
    APOIOS.iter().position(|a| *a == apoio).unwrap_or(0) as i32
}

/// A miniatura de um item da empresa: o `miniatura.jpg` da pasta, decodificado e reduzido como as do acervo.
/// `None` se a pasta não tem miniatura ou ela não se lê (aí a grade mostra o quadro cinza).
pub fn miniatura_da_pasta(pasta: &Path) -> Option<Miniatura> {
    let caminho = pasta.join(ARQUIVO_DA_MINIATURA);
    let meta = std::fs::symlink_metadata(&caminho).ok()?;
    if !meta.is_file() || meta.len() > editor::biblioteca::LIMITE_MINIATURA_BYTES {
        return None;
    }
    let bytes = std::fs::read(&caminho).ok()?;
    let imagem = decodificar(&bytes).ok()?;
    Some(acervo_tela::reduzir(
        &imagem,
        acervo_tela::LADO_DA_MINIATURA,
    ))
}

/// O que a leitura da pasta vira na tela: a biblioteca lida e o aviso (`None`: nada a dizer). Pasta padrão
/// ausente é biblioteca vazia, sem aviso (quem nunca guardou nada não vê alarme). Pasta escolhida que não abre diz
/// o motivo.
pub fn resultado_da_leitura(
    resultado: Result<Lido, ErroBiblioteca>,
    padrao: bool,
) -> (Lido, Option<String>) {
    match resultado {
        Ok(lido) => (lido, None),
        Err(ErroBiblioteca::PastaAusente) if padrao => (Lido::default(), None),
        Err(erro) => (Lido::default(), Some(erro.to_string())),
    }
}

/// Quantos itens que não puderam ser lidos o aviso nomeia (os outros entram como "e mais N").
pub const MOSTRADOS_NO_AVISO: usize = 3;

/// O texto do aviso dos itens que não puderam ser lidos: quantos, o nome da pasta e o motivo. `None` se
/// nenhum.
pub fn texto_dos_problemas(problemas: &[Problema]) -> Option<String> {
    match problemas {
        [] => None,
        [um] => Some(format!(
            "1 item não pôde ser lido: {} ({}).",
            um.pasta, um.motivo
        )),
        muitos => {
            // Até três nomes; o resto vira "e mais N", para o aviso não tomar a tela quando a pasta tem muitos itens
            // de um formato novo.
            let lista = muitos
                .iter()
                .take(MOSTRADOS_NO_AVISO)
                .map(|p| format!("{} ({})", p.pasta, p.motivo))
                .collect::<Vec<_>>()
                .join("; ");
            let resto = muitos.len().saturating_sub(MOSTRADOS_NO_AVISO);
            let mais = if resto == 0 {
                String::new()
            } else {
                format!("; e mais {resto}")
            };
            Some(format!(
                "{} itens não puderam ser lidos: {lista}{mais}.",
                muitos.len()
            ))
        }
    }
}

/// Os avisos da biblioteca: a pasta escolhida que não abre, e os itens que não puderam ser lidos. Aparecem na aba
/// Objetos e também quando a grade está escondida (sem acervo e sem item da empresa): sem eles a pessoa não teria
/// onde ver por que a biblioteca não aparece. Fora disso, nada.
pub fn avisos_da_biblioteca(
    na_aba_objetos: bool,
    grade_escondida: bool,
    erro: &str,
    problemas: &[Problema],
) -> Vec<String> {
    if !na_aba_objetos && !grade_escondida {
        return Vec::new();
    }
    let mut avisos = Vec::new();
    if !erro.is_empty() {
        avisos.push(erro.to_owned());
    }
    if let Some(texto) = texto_dos_problemas(problemas) {
        avisos.push(texto);
    }
    avisos
}

/// O texto da faixa de avisos da tela do acervo: o acervo que falta (só quando a grade aparece, com o motivo se um
/// pacote estragou) e os avisos da biblioteca (a aba Objetos, ou a grade escondida: N7). Sem nada, vazio.
pub fn texto_dos_avisos_do_acervo(
    instalado: bool,
    motivo: &str,
    empresa: &[ItemLido],
    na_aba_objetos: bool,
    erro_da_pasta: &str,
    problemas: &[Problema],
) -> String {
    let mostra_grade = mostra_grade(instalado, empresa);
    let mut avisos: Vec<String> = Vec::new();
    if !instalado && mostra_grade {
        let mut aviso = "Sem o acervo instalado, só aparecem os objetos da sua empresa.".to_owned();
        if !motivo.is_empty() {
            aviso.push(' ');
            aviso.push_str(motivo);
        }
        avisos.push(aviso);
    }
    avisos.extend(avisos_da_biblioteca(
        na_aba_objetos,
        !mostra_grade,
        erro_da_pasta,
        problemas,
    ));
    avisos.join(" ")
}

/// A origem de um objeto do acervo, a partir do item dele: o crédito (fonte, licença) e o apoio do item.
pub fn origem_do_item_do_acervo(
    fonte: &str,
    autor: &str,
    url: &str,
    licenca: &str,
    apoio: Option<Apoio>,
) -> (Option<String>, Option<String>, Option<Apoio>) {
    let (fonte, licenca) = credito_do_acervo(fonte, autor, url, licenca);
    (fonte, licenca, apoio)
}

/// O caminho da pasta da biblioteca que a pessoa digitou em Dados do escritório: vazio vale como a padrão.
/// Caminho relativo é recusado: ele seria relativo à pasta do programa.
pub fn pasta_digitada_valida(texto: &str) -> Result<Option<String>, String> {
    let limpo = texto.trim();
    if limpo.is_empty() {
        return Ok(None);
    }
    if !Path::new(limpo).is_absolute() {
        return Err(
            "A pasta da biblioteca precisa do caminho completo (com a unidade, ou começando por /).".into(),
        );
    }
    Ok(Some(limpo.to_owned()))
}

/// Por onde começa o apoio de um objeto guardado: o da receita, senão o do item do acervo de onde ele veio, senão
/// Chão. O segundo valor diz se deu para saber (sem palpite, a tela mostra o campo editável e avisa).
pub fn apoio_de_partida(
    receita: Option<&ObjetoParametrico>,
    do_acervo: Option<Apoio>,
) -> (Apoio, bool) {
    match apoio_inicial(receita).or(do_acervo) {
        Some(apoio) => (apoio, true),
        None => (Apoio::Chao, false),
    }
}

/// O crédito de um item do acervo, como vai para a biblioteca. Único ponto que copia fonte, autor, url e licença do
/// item do acervo, e junta autor e url na fonte. O crédito que o objeto já tem no projeto (PR 10) não passa aqui: vem
/// de `origem_do_objeto` (biblioteca_ui.rs).
pub fn credito_do_acervo(
    fonte: &str,
    autor: &str,
    url: &str,
    licenca: &str,
) -> (Option<String>, Option<String>) {
    let partes: Vec<&str> = [fonte, autor, url]
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let fonte = (!partes.is_empty()).then(|| partes.join(" · "));
    let licenca = Some(licenca.trim())
        .filter(|l| !l.is_empty())
        .map(str::to_owned);
    (fonte, licenca)
}

/// O id do acervo a partir do nome do arquivo que a inserção deu ao GLB (`id` com `/` trocado por `__`, e `.glb`).
/// `None` se o nome não tem essa forma.
pub fn id_do_acervo_pelo_arquivo(nome_original: &str) -> Option<String> {
    let base = nome_original.strip_suffix(".glb")?;
    (!base.is_empty()).then(|| base.replace("__", "/"))
}

/// O aviso do diálogo de guardar enquanto a biblioteca é lida para achar a fonte e a licença (Q1).
pub const AVISO_LENDO_ORIGEM: &str = "Lendo a biblioteca para achar a fonte e a licença…";
/// O aviso quando a fonte e a licença já vêm do crédito do objeto e só falta o apoio (D5).
pub const AVISO_LENDO_APOIO: &str = "Lendo a biblioteca para achar o apoio…";

/// Se o botão Guardar liga: a medida do objeto chegou e a origem da biblioteca já foi resolvida (lida, ou falhou).
/// Os dois chegam em qualquer ordem, e o que chega primeiro espera o outro. Guardar antes da origem gravaria o item
/// sem o crédito, sem aviso (Q1).
pub fn pode_guardar(medida_pronta: bool, origem_pendente: bool) -> bool {
    medida_pronta && !origem_pendente
}

/// O que se faz com a origem que chegou da biblioteca (ou falhou) (Q1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestinoDaOrigem {
    /// Entra nos campos agora.
    Aplicar,
    /// Há uma gravação em curso: a origem fica guardada e entra quando ela falhar, para a segunda tentativa levar o
    /// crédito.
    Esperar,
    /// O diálogo fechou ou é de outro objeto: a origem não tem para onde ir.
    Descartar,
}

/// Para onde vai a origem que chegou: `aberto` (o diálogo está aberto), `ocupado` (uma gravação está em curso) e
/// `mesmo_objeto` (a origem é do objeto que o diálogo guarda).
pub fn destino_da_origem(aberto: bool, ocupado: bool, mesmo_objeto: bool) -> DestinoDaOrigem {
    match (aberto && mesmo_objeto, ocupado) {
        (false, _) => DestinoDaOrigem::Descartar,
        (true, true) => DestinoDaOrigem::Esperar,
        (true, false) => DestinoDaOrigem::Aplicar,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn guardar_so_liga_com_medida_e_origem_resolvida_em_qualquer_ordem() {
        // Q1: a medida e a origem chegam em qualquer ordem. O botão liga só quando as duas chegaram.
        // Ao abrir, nada chegou: a origem ainda é pendente.
        assert!(!pode_guardar(false, true), "ao abrir, falta tudo");
        // Leitura antes da medida: a origem resolve, a medida ainda não chegou.
        assert!(!pode_guardar(false, false), "leitura antes: falta a medida");
        assert!(
            pode_guardar(true, false),
            "leitura antes, depois a medida: liga"
        );
        // Medida antes da leitura: a medida chegou, a origem ainda é pendente.
        assert!(
            !pode_guardar(true, true),
            "medida antes: a leitura ainda pendente, não liga"
        );
        assert!(
            pode_guardar(true, false),
            "medida antes, depois a leitura: liga"
        );
    }

    #[test]
    fn leitura_que_falha_tambem_solta_o_botao() {
        // Q1: pasta ausente ou erro de leitura resolve a origem (sem item). O botão liga com a medida pronta, e o
        // aviso de conferir a fonte e a licença é dado em outro lugar (`aviso_do_guardar`).
        assert!(
            !pode_guardar(false, true),
            "falha antes da medida: espera a medida"
        );
        assert!(
            pode_guardar(true, false),
            "falha da leitura com a medida pronta: liga"
        );
    }

    #[test]
    fn origem_que_chega_durante_gravacao_espera_e_entra_quando_a_gravacao_falha() {
        // Q1: a leitura chega com a gravação em curso. Ela não pode sumir: se a gravação falha, a origem entra e a
        // segunda tentativa leva o crédito. Se a gravação dá certo, o diálogo fecha e a origem não tem onde entrar.
        assert_eq!(
            destino_da_origem(true, true, true),
            DestinoDaOrigem::Esperar,
            "durante a gravação, espera"
        );
        assert_eq!(
            destino_da_origem(true, false, true),
            DestinoDaOrigem::Aplicar,
            "depois da gravação que falhou, entra"
        );
        assert_eq!(
            destino_da_origem(false, false, true),
            DestinoDaOrigem::Descartar,
            "diálogo fechado: descarta"
        );
        assert_eq!(
            destino_da_origem(true, false, false),
            DestinoDaOrigem::Descartar,
            "origem de outro objeto: descarta"
        );
    }

    fn item(id: &str, nome: &str, sub: Subcategoria, apoio: Apoio) -> ItemLido {
        ItemLido {
            item: ItemDaBiblioteca {
                formato: 1,
                id: id.into(),
                nome: nome.into(),
                subcategoria: sub,
                apoio,
                medida_mm: Medida {
                    largura: 1200.0,
                    profundidade: 600.0,
                    altura: 750.0,
                },
                glb_sha256: String::new(),
                glb_bytes: 0,
                fonte: None,
                licenca: None,
                receita: None,
                credito: None,
            },
            pasta: PathBuf::from(id),
            tem_miniatura: false,
        }
    }

    pub(super) fn lista() -> Vec<ItemLido> {
        vec![
            item("b", "Mesa de jantar", Subcategoria::Mesa, Apoio::Chao),
            item("a", "Cadeira da sala", Subcategoria::Cadeira, Apoio::Chao),
            item("c", "Vaso com planta", Subcategoria::Planta, Apoio::Bancada),
        ]
    }

    #[test]
    fn pasta_escolhida_vence_a_padrao_e_vazia_vale_como_padrao() {
        let padrao = Some(PathBuf::from("/cfg/AxiordosArq"));
        assert_eq!(
            pasta_efetiva(Some("  /rede/bib  "), padrao.clone()),
            Some(PathBuf::from("/rede/bib"))
        );
        assert_eq!(
            pasta_efetiva(Some("   "), padrao.clone()),
            Some(PathBuf::from("/cfg/AxiordosArq").join(NOME_DA_PASTA_PADRAO))
        );
        assert_eq!(pasta_efetiva(None, None), None);
    }

    #[test]
    fn id_da_grade_e_reversivel_e_nao_se_mistura_com_o_do_acervo() {
        let na_grade = id_na_grade("abc123");
        assert_eq!(id_da_biblioteca(&na_grade), Some("abc123"));
        assert_eq!(id_da_biblioteca("cadeira-do-acervo"), None);
    }

    #[test]
    fn origem_empresa_nao_mostra_o_acervo_e_todos_mostra_os_dois() {
        assert!(!Origem::Empresa.mostra_acervo());
        assert!(Origem::Todos.mostra_acervo() && Origem::Todos.mostra_empresa());
        assert!(!Origem::Acervo.mostra_empresa());
        assert_eq!(Origem::do_indice(2), Some(Origem::Empresa));
        assert_eq!(Origem::Empresa.rotulo(), "Minha empresa");
    }

    #[test]
    fn grade_da_empresa_vem_por_nome_com_id_prefixado() {
        let l = lista();
        let linhas = linhas_da_grade(
            None,
            &l,
            Aba::Objetos,
            Origem::Todos,
            "",
            FiltroDeObjeto::Todos,
        );
        let ids: Vec<String> = linhas.iter().map(Linha::id).collect();
        assert_eq!(ids, vec!["empresa:a", "empresa:b", "empresa:c"]);
    }

    #[test]
    fn busca_acha_por_nome_subcategoria_e_bancada() {
        let l = lista();
        let busca = |texto: &str| {
            linhas_da_grade(
                None,
                &l,
                Aba::Objetos,
                Origem::Empresa,
                texto,
                FiltroDeObjeto::Todos,
            )
            .len()
        };
        assert_eq!(busca("cadeira"), 1);
        assert_eq!(busca("CADEIRA sala"), 1, "todas as palavras, sem caixa");
        assert_eq!(busca("sofa"), 0, "palavra que nenhum campo tem");
        assert_eq!(
            busca("mesas"),
            1,
            "o rótulo Mesas da subcategoria acha pela palavra"
        );
        assert_eq!(busca("bancada"), 1, "o apoio bancada acha pela palavra");
        assert_eq!(
            busca("mesa"),
            1,
            "a subcategoria Mesas acha pela palavra mesa"
        );
    }

    #[test]
    fn filtro_de_subcategoria_vale_para_a_empresa() {
        let l = lista();
        let linhas = linhas_da_grade(
            None,
            &l,
            Aba::Objetos,
            Origem::Empresa,
            "",
            FiltroDeObjeto::Subcategoria(Subcategoria::Mesa),
        );
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].id(), "empresa:b");
        let outros = linhas_da_grade(
            None,
            &l,
            Aba::Objetos,
            Origem::Empresa,
            "",
            FiltroDeObjeto::Outros,
        );
        assert!(outros.is_empty(), "Outros é só do acervo");
    }

    #[test]
    fn origem_acervo_esconde_a_empresa_e_fora_da_aba_objetos_so_vale_o_acervo() {
        let l = lista();
        let so_acervo = linhas_da_grade(
            None,
            &l,
            Aba::Objetos,
            Origem::Acervo,
            "",
            FiltroDeObjeto::Todos,
        );
        assert!(so_acervo.is_empty(), "sem acervo instalado, nada aparece");
        let fora = linhas_da_grade(
            None,
            &l,
            Aba::Ceus,
            Origem::Todos,
            "",
            FiltroDeObjeto::Todos,
        );
        assert!(fora.is_empty(), "a empresa só aparece na aba Objetos");
    }

    #[test]
    fn filtros_da_origem_empresa_so_listam_as_subcategorias_dela() {
        let l = lista();
        let filtros = filtros_de_objetos(None, &l, Origem::Empresa);
        assert_eq!(
            filtros,
            vec![
                FiltroDeObjeto::Todos,
                FiltroDeObjeto::Subcategoria(Subcategoria::Cadeira),
                FiltroDeObjeto::Subcategoria(Subcategoria::Mesa),
                FiltroDeObjeto::Subcategoria(Subcategoria::Planta),
            ]
        );
        assert_eq!(
            filtros_de_objetos(None, &l, Origem::Acervo),
            vec![FiltroDeObjeto::Todos]
        );
    }

    #[test]
    fn escolha_some_quando_a_busca_esconde_o_item() {
        let l = lista();
        let mesa_so = linhas_da_grade(
            None,
            &l,
            Aba::Objetos,
            Origem::Empresa,
            "mesa",
            FiltroDeObjeto::Todos,
        );
        assert_eq!(
            escolha_que_sobra(&mesa_so, Some("empresa:b")),
            Some("empresa:b".into())
        );
        assert_eq!(escolha_que_sobra(&mesa_so, Some("empresa:a")), None);
    }

    #[test]
    fn sem_acervo_a_grade_aparece_so_com_item_da_empresa() {
        let com_item = vec![item("a", "Mesa", Subcategoria::Mesa, Apoio::Chao)];
        assert!(
            !mostra_grade(false, &[]),
            "sem acervo e sem item: a tela diz o motivo"
        );
        assert!(
            mostra_grade(false, &com_item),
            "sem acervo, o item da empresa é alcançável"
        );
        assert!(
            mostra_grade(true, &[]),
            "com acervo, a grade sempre aparece"
        );
    }

    #[test]
    fn sem_acervo_o_item_da_empresa_entra_na_grade_da_aba_objetos() {
        let com_item = vec![item("a", "Mesa", Subcategoria::Mesa, Apoio::Chao)];
        let linhas = linhas_da_grade(
            None,
            &com_item,
            Aba::Objetos,
            Origem::Todos,
            "",
            FiltroDeObjeto::Todos,
        );
        assert_eq!(linhas.len(), 1);
        assert!(matches!(linhas[0], Linha::Empresa(_)));
    }

    #[test]
    fn medidas_e_textos_do_painel() {
        let m = Medida {
            largura: 1200.0,
            profundidade: 600.0,
            altura: 750.0,
        };
        assert_eq!(medidas_da_empresa(m), "1.200 × 600 × 750 mm");
        let mut it = item("x", "X", Subcategoria::Mesa, Apoio::Chao).item;
        assert_eq!(fonte_e_licenca(&it).0, "Não informada");
        it.fonte = Some("Modelo próprio".into());
        assert_eq!(fonte_e_licenca(&it).0, "Modelo próprio");
    }

    #[test]
    fn cartao_da_empresa_traz_so_as_medidas_como_o_do_acervo() {
        // O cartão de 150 px corta "Eletros e eletrônicos · 700 × 700 × 1.850 mm": só as medidas cabem.
        let it = item("x", "X", Subcategoria::Mesa, Apoio::Chao).item;
        assert_eq!(detalhe_da_empresa(&it), "1.200 × 600 × 750 mm");
    }

    #[test]
    fn medida_da_empresa_sai_inteira_como_no_acervo() {
        // A medida que vem do modelo tem fração residual (699,9999 mm): não pode aparecer "700,0". O acervo arredonda
        // para o milímetro e separa o milhar com ponto; a tela da empresa segue o mesmo formato.
        let m = Medida {
            largura: 699.999_999_9,
            profundidade: 700.000_000_1,
            altura: 1_849.999_999_9,
        };
        assert_eq!(medidas_da_empresa(m), "700 × 700 × 1.850 mm");
    }

    #[test]
    fn indices_da_lista_do_dialogo_voltam_ao_que_foram() {
        for sub in Subcategoria::TODAS {
            assert_eq!(
                subcategoria_do_indice(indice_da_subcategoria(sub)),
                Some(sub)
            );
        }
        for apoio in APOIOS {
            assert_eq!(apoio_do_indice(indice_do_apoio(apoio)), Some(apoio));
        }
        assert_eq!(subcategoria_do_indice(-1), None);
        assert_eq!(apoio_do_indice(99), None);
    }

    #[test]
    fn miniatura_ausente_ou_ilegivel_da_none() {
        let pasta =
            std::env::temp_dir().join(format!("biblioteca-tela-miniatura-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        assert!(miniatura_da_pasta(&pasta).is_none(), "sem arquivo");
        std::fs::write(pasta.join(ARQUIVO_DA_MINIATURA), b"nao e jpeg").unwrap();
        assert!(
            miniatura_da_pasta(&pasta).is_none(),
            "arquivo que não decodifica"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }
}

#[cfg(test)]
mod testes_da_correcao {
    use super::testes::lista;
    use super::*;

    fn problema(pasta: &str, motivo: &str) -> Problema {
        Problema {
            pasta: pasta.into(),
            motivo: motivo.into(),
        }
    }

    #[test]
    fn pasta_padrao_ausente_e_biblioteca_vazia_sem_aviso() {
        let (lido, aviso) = resultado_da_leitura(Err(ErroBiblioteca::PastaAusente), true);
        assert!(lido.itens.is_empty());
        assert!(
            aviso.is_none(),
            "quem nunca guardou não vê alarme: {aviso:?}"
        );
    }

    #[test]
    fn pasta_escolhida_ausente_diz_que_nao_abre() {
        let (lido, aviso) = resultado_da_leitura(Err(ErroBiblioteca::PastaAusente), false);
        assert!(lido.itens.is_empty());
        assert!(
            aviso
                .expect("aviso da pasta escolhida")
                .contains("não está acessível")
        );
    }

    #[test]
    fn leitura_que_abre_devolve_os_problemas_sem_aviso_de_pasta() {
        let lido = Lido {
            itens: vec![],
            problemas: vec![problema("abc", "falta o objeto.glb")],
        };
        let (volta, aviso) = resultado_da_leitura(Ok(lido.clone()), false);
        assert_eq!(volta, lido);
        assert!(aviso.is_none());
    }

    #[test]
    fn um_item_que_nao_le_aparece_com_pasta_e_motivo() {
        let texto =
            texto_dos_problemas(&[problema("3f2a", "o objeto.glb mudou depois de guardado")])
                .expect("há o que dizer");
        assert!(texto.starts_with("1 item não pôde ser lido"), "{texto}");
        assert!(texto.contains("3f2a"));
        assert!(texto.contains("o objeto.glb mudou"));
        assert!(texto_dos_problemas(&[]).is_none());
    }

    #[test]
    fn varios_itens_que_nao_leem_se_contam_e_se_listam() {
        let texto = texto_dos_problemas(&[problema("a", "x"), problema("b", "y")]).unwrap();
        assert!(
            texto.starts_with("2 itens não puderam ser lidos"),
            "{texto}"
        );
        assert!(texto.contains("a (x)") && texto.contains("b (y)"));
    }

    #[test]
    fn avisos_da_biblioteca_na_aba_objetos_ou_com_grade_escondida() {
        // N7: sem acervo e sem item da empresa a grade fica escondida, e o aviso tem de aparecer mesmo assim.
        let problemas = [problema("a", "x")];
        assert!(avisos_da_biblioteca(false, false, "erro", &problemas).is_empty());
        assert_eq!(
            avisos_da_biblioteca(true, false, "erro", &problemas).len(),
            2
        );
        assert_eq!(
            avisos_da_biblioteca(false, true, "erro", &problemas).len(),
            2
        );
        assert!(avisos_da_biblioteca(true, false, "", &[]).is_empty());
    }

    #[test]
    fn aviso_de_muitos_itens_nomeia_tres_e_conta_o_resto() {
        // N8: com 25 itens ilegíveis o aviso não lista os 25 (ocupava um terço da tela): três nomes e "e mais 22".
        let muitos: Vec<Problema> = (1..=25)
            .map(|n| problema(&format!("item{n:02}"), "motivo"))
            .collect();
        let texto = texto_dos_problemas(&muitos).expect("há o que dizer");
        assert!(
            texto.starts_with("25 itens não puderam ser lidos: "),
            "{texto}"
        );
        assert!(
            texto.contains("item01 (motivo)") && texto.contains("item03 (motivo)"),
            "{texto}"
        );
        assert!(!texto.contains("item04"), "{texto}");
        assert!(texto.ends_with("; e mais 22."), "{texto}");
    }

    #[test]
    fn aviso_com_ate_tres_itens_nao_conta_resto() {
        let tres = [problema("a", "x"), problema("b", "y"), problema("c", "z")];
        let texto = texto_dos_problemas(&tres).unwrap();
        assert!(texto.ends_with("c (z)."), "{texto}");
        assert!(!texto.contains("e mais"), "{texto}");
    }

    #[test]
    fn caminho_relativo_digitado_e_recusado_e_vazio_vale_como_padrao() {
        assert_eq!(pasta_digitada_valida("   "), Ok(None));
        assert!(pasta_digitada_valida("biblioteca").is_err());
        assert!(pasta_digitada_valida("./biblioteca").is_err());
        let absoluto = if cfg!(windows) {
            r"C:\Empresaiblioteca"
        } else {
            "/srv/empresa/biblioteca"
        };
        assert_eq!(
            pasta_digitada_valida(absoluto),
            Ok(Some(absoluto.to_owned()))
        );
    }

    #[test]
    fn apoio_da_receita_e_o_de_partida_e_decoracao_sem_receita_nao_tem_palpite() {
        let coifa_parede = objetos::padrao(&modelo::TipoParametrico::Coifa { ilha: false });
        assert_eq!(
            apoio_de_partida(Some(&coifa_parede), None),
            (Apoio::Parede, true)
        );
        assert_eq!(apoio_de_partida(None, None), (Apoio::Chao, false));
        // Fogão tem a base no piso: Chão é o certo, e sabido.
        let fogao = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 4 });
        assert_eq!(apoio_de_partida(Some(&fogao), None), (Apoio::Chao, true));
    }

    #[test]
    fn apoio_do_item_de_origem_vale_quando_a_receita_nao_diz() {
        // N3: um lustre do acervo (apoio teto) não abre como Chão: o apoio do item de origem entra no lugar da
        // receita, que não existe para a decoração.
        assert_eq!(
            apoio_de_partida(None, Some(Apoio::Teto)),
            (Apoio::Teto, true)
        );
        // N10: forno e televisor com pé não têm apoio pela receita; sem item de origem, Chão com o aviso.
        let forno = objetos::padrao(&modelo::TipoParametrico::Forno);
        assert_eq!(apoio_de_partida(Some(&forno), None), (Apoio::Chao, false));
        // Com o item de origem, o apoio dele vale para o forno.
        assert_eq!(
            apoio_de_partida(Some(&forno), Some(Apoio::Bancada)),
            (Apoio::Bancada, true)
        );
        // A receita ganha do item de origem quando ela diz algo.
        let coifa_ilha = objetos::padrao(&modelo::TipoParametrico::Coifa { ilha: true });
        assert_eq!(
            apoio_de_partida(Some(&coifa_ilha), Some(Apoio::Parede)),
            (Apoio::Teto, true)
        );
    }

    #[test]
    fn avisos_da_tela_do_acervo_passam_o_gate_da_grade_escondida() {
        // N7: sem acervo e sem item da empresa a grade fica escondida, e o aviso da pasta e dos itens ilegíveis tem
        // de aparecer mesmo fora da aba Objetos. Com a grade, o acervo que falta vem com o motivo.
        let problemas = [problema("ruim", "não abre")];
        let escondida =
            texto_dos_avisos_do_acervo(false, "motivo", &[], false, "Pasta não abre.", &problemas);
        assert!(escondida.contains("Pasta não abre."), "{escondida}");
        assert!(escondida.contains("ruim"), "{escondida}");
        assert!(!escondida.contains("Sem o acervo instalado"), "{escondida}");
        let com_grade = texto_dos_avisos_do_acervo(false, "motivo", &lista(), true, "", &[]);
        assert!(
            com_grade.starts_with("Sem o acervo instalado"),
            "{com_grade}"
        );
        assert!(com_grade.ends_with("motivo"), "{com_grade}");
        // Com a grade na tela e fora da aba Objetos, o aviso da biblioteca fica na aba Objetos (não entra aqui).
        let fora_da_aba = texto_dos_avisos_do_acervo(
            false,
            "motivo",
            &lista(),
            false,
            "Pasta não abre.",
            &problemas,
        );
        assert!(!fora_da_aba.contains("Pasta não abre."), "{fora_da_aba}");
        assert!(
            !texto_dos_avisos_do_acervo(true, "motivo", &lista(), true, "", &[])
                .contains("Sem o acervo")
        );
        assert_eq!(
            texto_dos_avisos_do_acervo(true, "", &[], false, "", &[]),
            ""
        );
    }

    #[test]
    fn origem_do_acervo_leva_o_credito_e_o_apoio_do_item() {
        // Crédito vindo do item do acervo (fonte, autor, url e licença) e o apoio dele, pela função que a origem usa.
        let (fonte, licenca, apoio) = origem_do_item_do_acervo(
            "Poly Haven",
            "Autora",
            "https://ex.org/x",
            "CC0",
            Some(Apoio::Teto),
        );
        assert_eq!(
            fonte.as_deref(),
            Some("Poly Haven · Autora · https://ex.org/x")
        );
        assert_eq!(licenca.as_deref(), Some("CC0"));
        assert_eq!(apoio, Some(Apoio::Teto));
    }

    #[test]
    fn credito_copia_fonte_autor_url_e_licenca_num_lugar_so() {
        let (fonte, licenca) = credito_do_acervo("Poly Haven", "Autora", "https://ex.org/x", "CC0");
        assert_eq!(
            fonte.as_deref(),
            Some("Poly Haven · Autora · https://ex.org/x")
        );
        assert_eq!(licenca.as_deref(), Some("CC0"));
        assert_eq!(credito_do_acervo("", " ", "", ""), (None, None));
    }

    #[test]
    fn id_do_acervo_sai_do_nome_do_arquivo() {
        assert_eq!(
            id_do_acervo_pelo_arquivo("polyhaven__mesas__mesa_1.glb").as_deref(),
            Some("polyhaven/mesas/mesa_1")
        );
        assert_eq!(id_do_acervo_pelo_arquivo("sem-extensao"), None);
        assert_eq!(id_do_acervo_pelo_arquivo(".glb"), None);
    }
}

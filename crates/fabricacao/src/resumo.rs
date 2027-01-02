//! `resumo.txt`: o registro do que foi exportado.
//!
//! Texto UTF-8 sem BOM, fim de linha LF. Nada vem do relógio nem do ambiente: a data entra
//! como parâmetro, então mesmo projeto + mesmo perfil + mesma data = mesmos bytes.
//!
//! Conteúdo, nesta ordem: obra, data, perfil (nome, versão do formato e SHA-256 do JSON do
//! perfil usado, ver [`sha256_do_perfil`]), versão do motor de
//! chapas, o teste no destino (só se o perfil diz algo dele: quem testou, ou o que conferir),
//! a versão do desenho por móvel, contagens, erros, avisos aceitos (código, peça e mensagem),
//! informações, o DXF, as etiquetas, o plano, as chapas e o G-code (quando saem), a furação das ferragens (quem conferiu
//! cada uma, só quando alguma ferragem fura peça), saídas bloqueadas (só as ligadas no perfil) e o
//! SHA-256 de cada arquivo gerado, em ordem de nome. O próprio `resumo.txt` não entra na lista (um
//! arquivo não consegue conter o próprio hash).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use chapas::VERSAO_MOTOR;
use sha2::{Digest, Sha256};

use modelo::{Conferencia, Id, ItemFerragem};

use crate::perfil::Perfil;
use crate::verificacao::{Nivel, Saidas, Verificacao};
use crate::versao_do_desenho::VersaoDoMovel;

/// Uma ferragem do projeto que fura alguma peça: a linha "Furação das ferragens" do resumo.
pub struct FerragemQueFura {
    /// Identificador do item no projeto (desempate da ordem: código, nome, id).
    pub id: Id<ItemFerragem>,
    pub codigo: String,
    pub nome: String,
    /// A conferência da furação com a ficha técnica (`None` = não conferida).
    pub conferido_em: Option<Conferencia>,
}

/// O que o resumo diz do DXF.
pub struct ResumoDxf {
    /// Arquivos `dxf/...` gerados.
    pub arquivos: usize,
    /// Uma linha "- <peças>: <observação>" por ocorrência.
    pub linhas: Vec<String>,
}

/// O que o resumo diz das etiquetas.
pub struct ResumoEtiquetas {
    /// Etiquetas (uma por peça física).
    pub etiquetas: usize,
    /// Páginas do PDF.
    pub paginas: usize,
    /// O que os furos têm na etiqueta.
    pub furos: FurosNaEtiqueta,
    /// Por que as etiquetas não saíram (algo não coube; ver [`crate::etiquetas`]).
    pub erro: Option<String>,
}

/// Os furos nas etiquetas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FurosNaEtiqueta {
    /// Marcados no croqui.
    Marcados,
    /// Não saem porque a furação não foi liberada pelas travas (a etiqueta traz o aviso).
    NaoLiberada,
    /// Não saem porque o perfil os desliga nas etiquetas (ou desliga o croqui).
    DesligadosNoPerfil,
}

/// O que o resumo diz do plano de corte.
pub struct ResumoPlano {
    /// Chapas inteiras do plano.
    pub chapas: usize,
    /// Uma linha "- ..." por material e espessura, o total, ou o erro.
    pub linhas: Vec<String>,
}

/// O que o resumo diz das chapas (um DXF por chapa do arranjo): as linhas prontas, o cabeçalho
/// incluído. Só existe com a saída de chapas ligada no perfil.
pub struct ResumoChapas {
    pub linhas: Vec<String>,
}

/// O que o resumo diz do G-code: as linhas prontas, o cabeçalho incluído. Só existe com a saída de
/// G-code ligada no perfil.
pub struct ResumoGcode {
    pub linhas: Vec<String>,
}

/// Tudo que o resumo registra.
pub struct DadosDoResumo<'a> {
    pub obra: &'a str,
    pub perfil: &'a Perfil,
    /// Data escrita como veio (por exemplo `2026-12-04`).
    pub data: &'a str,
    /// Versões do desenho dos móveis com peças, na ordem de exibição.
    pub versoes_do_desenho: &'a [VersaoDoMovel],
    /// Peças físicas (antes de agrupar).
    pub pecas: usize,
    /// Linhas de dados da lista (`None` = lista não gerada).
    pub linhas_lista: Option<usize>,
    /// Linhas de dados do orçamento (`None` = orçamento não gerado).
    pub linhas_orcamento: Option<usize>,
    /// Linhas de ferragem (item por ambiente).
    pub ferragens_linhas: usize,
    /// Ferragens somadas por unidade de compra ("un", "par"...), em ordem de unidade:
    /// unidades diferentes não se somam.
    pub ferragens_por_unidade: &'a BTreeMap<String, u32>,
    pub verificacoes: &'a [Verificacao],
    /// Saídas bloqueadas por erro **e** ligadas no perfil (saída desligada não é "bloqueada").
    pub saidas_bloqueadas: Saidas,
    /// DXF gerado (`None` = DXF não gerado): quantos arquivos e as linhas "- ..." (peças
    /// iguais, bancada, avisos do desenho).
    pub dxf: Option<&'a ResumoDxf>,
    /// Etiquetas geradas (`None` = etiquetas não geradas).
    pub etiquetas: Option<&'a ResumoEtiquetas>,
    /// Plano de corte gerado (`None` = plano não gerado).
    pub plano: Option<&'a ResumoPlano>,
    /// Chapas (`None` = a saída de chapas não está ligada no perfil).
    pub chapas: Option<&'a ResumoChapas>,
    /// Ferragens que furam alguma peça, conferidas ou não (vazio = a seção não sai).
    pub ferragens_que_furam: &'a [FerragemQueFura],
    /// Informações do plano de corte (vazio = a seção não sai).
    pub informacoes_do_plano: &'a [String],
    /// Arquivos gerados (caminho relativo e conteúdo), sem o próprio resumo.
    pub arquivos: &'a BTreeMap<String, Vec<u8>>,
}

/// SHA-256 em hexadecimal minúsculo.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(64);
    for b in Sha256::digest(bytes).iter() {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// SHA-256 (hexadecimal minúsculo) do JSON do perfil ([`Perfil::para_json`]): com ele se
/// reproduz a exportação com o mesmo perfil, mesmo que o nome tenha sido reaproveitado.
pub fn sha256_do_perfil(perfil: &Perfil) -> String {
    sha256_hex(perfil.para_json().as_bytes())
}

fn nomes_das_saidas(s: Saidas) -> String {
    let mut nomes = Vec::new();
    for (ativa, nome) in [
        (s.lista, "lista"),
        (s.orcamento, "orçamento"),
        (s.etiquetas, "etiquetas"),
        (s.furacao_na_etiqueta, "furação na etiqueta"),
        (s.dxf, "DXF"),
        (s.plano, "plano de corte"),
        (s.chapas, "DXF por chapa"),
        (s.gcode, "G-code"),
    ] {
        if ativa {
            nomes.push(nome);
        }
    }
    if nomes.is_empty() {
        "nenhuma".to_owned()
    } else {
        nomes.join(", ")
    }
}

/// Troca cada caractere de controle por um espaço para manter o texto em uma linha só.
fn sem_controle(texto: &str) -> String {
    texto
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// A linha de uma ferragem da furação: código, nome e a situação da conferência.
fn linha_da_ferragem(f: &FerragemQueFura) -> String {
    let situacao = match &f.conferido_em {
        Some(c) => format!(
            "conferida em {} por {}",
            sem_controle(&c.data),
            sem_controle(&c.por)
        ),
        None => "NÃO conferida com a ficha técnica".to_owned(),
    };
    format!(
        "- {} {}: {situacao}",
        sem_controle(&f.codigo),
        sem_controle(&f.nome)
    )
}

fn linha_de_verificacao(v: &Verificacao) -> String {
    match &v.numero_peca {
        Some(n) => format!("- {} [{}] {}", v.codigo, n, v.mensagem),
        None => format!("- {} {}", v.codigo, v.mensagem),
    }
}

/// Escreve o `resumo.txt` (ver o módulo). Avisos só entram como "aceitos" se
/// [`Verificacao::aceito`] estiver marcado; avisos pendentes não deveriam chegar aqui (a
/// exportação recusa) e saem sob "Avisos não aceitos" para não sumirem em silêncio.
pub fn escrever_resumo(d: &DadosDoResumo<'_>) -> Vec<u8> {
    escrever_resumo_com_gcode(d, None)
}

/// O teste no destino, quando o perfil diz algo dele: quem testou e quando, ou, sem teste, o que
/// conferir na central. Sem uma coisa nem outra, nada sai (o resumo de hoje não muda um byte).
fn escrever_teste_no_destino(t: &mut String, perfil: &Perfil) {
    if let Some(s) = &perfil.situacao_do_teste {
        let _ = writeln!(
            t,
            "Teste no destino: testado em {} por {}: {}",
            s.data, s.quem, s.texto
        );
    } else if !perfil.conferir_no_destino.is_empty() {
        let _ = writeln!(
            t,
            "Teste no destino: NÃO TESTADO. Confira na central antes de mandar o pedido:"
        );
        for ponto in &perfil.conferir_no_destino {
            let _ = writeln!(t, "- {ponto}");
        }
    }
}

/// Como [`escrever_resumo`], com a seção do G-code (`None` = o perfil não o liga, e o texto é o mesmo
/// de sempre).
pub fn escrever_resumo_com_gcode(d: &DadosDoResumo<'_>, gcode: Option<&ResumoGcode>) -> Vec<u8> {
    let mut t = String::new();
    let _ = writeln!(t, "Resumo da exportação");
    let _ = writeln!(t, "Obra: {}", d.obra);
    let _ = writeln!(t, "Data: {}", d.data);
    let _ = writeln!(
        t,
        "Perfil: {} (formato versão {})",
        d.perfil.identificacao.nome,
        d.perfil.versao_necessaria()
    );
    let _ = writeln!(t, "SHA-256 do perfil: {}", sha256_do_perfil(d.perfil));
    let _ = writeln!(t, "Versão do motor: {VERSAO_MOTOR}");
    if d.perfil.identificacao.saidas.lista {
        escrever_teste_no_destino(&mut t, d.perfil);
    }
    let _ = writeln!(t);
    if d.versoes_do_desenho.is_empty() {
        let _ = writeln!(t, "Versão do desenho: sem peças");
    } else {
        let _ = writeln!(t, "Versão do desenho, por móvel:");
        for versao in d.versoes_do_desenho {
            let _ = writeln!(
                t,
                "  {} {}: {}",
                versao.numero,
                sem_controle(&versao.nome),
                versao.codigo
            );
        }
    }
    let _ = writeln!(t);
    let _ = writeln!(t, "Contagens");
    let _ = writeln!(t, "Peças: {}", d.pecas);
    if let Some(n) = d.linhas_lista {
        let _ = writeln!(t, "Linhas da lista: {n}");
    }
    if let Some(n) = d.linhas_orcamento {
        let _ = writeln!(t, "Linhas do orçamento: {n}");
    }
    let por_unidade: Vec<String> = d
        .ferragens_por_unidade
        .iter()
        .map(|(unidade, n)| format!("{n} {unidade}"))
        .collect();
    let _ = writeln!(
        t,
        "Ferragens: {} em {} linha(s)",
        if por_unidade.is_empty() {
            "nenhuma".to_owned()
        } else {
            por_unidade.join(", ")
        },
        d.ferragens_linhas
    );

    let mut ordenadas: Vec<&Verificacao> = d.verificacoes.iter().collect();
    ordenadas.sort_by(|a, b| {
        (a.codigo, &a.numero_peca, &a.mensagem).cmp(&(b.codigo, &b.numero_peca, &b.mensagem))
    });
    let secao = |t: &mut String, titulo: &str, itens: Vec<&Verificacao>| {
        let _ = writeln!(t);
        let _ = writeln!(t, "{titulo}: {}", itens.len());
        for v in itens {
            let _ = writeln!(t, "{}", linha_de_verificacao(v));
        }
    };
    secao(
        &mut t,
        "Erros",
        ordenadas
            .iter()
            .copied()
            .filter(|v| v.nivel == Nivel::Erro)
            .collect(),
    );
    secao(
        &mut t,
        "Avisos aceitos",
        ordenadas
            .iter()
            .copied()
            .filter(|v| v.nivel == Nivel::Aviso && v.aceito)
            .collect(),
    );
    secao(
        &mut t,
        "Avisos não aceitos",
        ordenadas
            .iter()
            .copied()
            .filter(|v| v.nivel == Nivel::Aviso && !v.aceito)
            .collect(),
    );
    secao(
        &mut t,
        "Informações",
        ordenadas
            .iter()
            .copied()
            .filter(|v| v.nivel == Nivel::Informacao)
            .collect(),
    );
    if let Some(dxf) = d.dxf {
        let _ = writeln!(t);
        let _ = writeln!(t, "DXF: {} arquivo(s)", dxf.arquivos);
        for linha in &dxf.linhas {
            let _ = writeln!(t, "{linha}");
        }
    }
    if let Some(e) = d.etiquetas {
        let _ = writeln!(t);
        if let Some(erro) = &e.erro {
            let _ = writeln!(t, "Etiquetas: ERRO: as etiquetas não foram geradas: {erro}");
        } else {
            let _ = writeln!(t, "Etiquetas: {} em {} página(s)", e.etiquetas, e.paginas);
            match e.furos {
                FurosNaEtiqueta::Marcados => {}
                FurosNaEtiqueta::NaoLiberada => {
                    let _ = writeln!(t, "- sem furos: furação não liberada");
                }
                FurosNaEtiqueta::DesligadosNoPerfil => {
                    let _ = writeln!(t, "- sem furos: desligados no perfil");
                }
            }
        }
    }
    if let Some(pl) = d.plano {
        let _ = writeln!(t);
        let _ = writeln!(t, "Plano de corte: {} chapa(s) inteira(s)", pl.chapas);
        for linha in &pl.linhas {
            let _ = writeln!(t, "{linha}");
        }
    }
    if let Some(chapas) = d.chapas {
        let _ = writeln!(t);
        for linha in &chapas.linhas {
            let _ = writeln!(t, "{linha}");
        }
    }
    if let Some(gcode) = gcode {
        let _ = writeln!(t);
        for linha in &gcode.linhas {
            let _ = writeln!(t, "{linha}");
        }
    }
    if !d.ferragens_que_furam.is_empty() {
        let mut ordenadas: Vec<&FerragemQueFura> = d.ferragens_que_furam.iter().collect();
        ordenadas.sort_by(|a, b| (&a.codigo, &a.nome, a.id).cmp(&(&b.codigo, &b.nome, b.id)));
        let _ = writeln!(t);
        let _ = writeln!(t, "Furação das ferragens: {}", ordenadas.len());
        for f in ordenadas {
            let _ = writeln!(t, "{}", linha_da_ferragem(f));
        }
    }
    if !d.informacoes_do_plano.is_empty() {
        let _ = writeln!(t);
        let _ = writeln!(
            t,
            "Informações do plano de corte: {}",
            d.informacoes_do_plano.len()
        );
        for linha in d.informacoes_do_plano {
            let _ = writeln!(t, "- {linha}");
        }
    }
    let _ = writeln!(t);
    let _ = writeln!(
        t,
        "Saídas bloqueadas: {}",
        nomes_das_saidas(d.saidas_bloqueadas)
    );
    let _ = writeln!(t);
    let _ = writeln!(t, "SHA-256 dos arquivos");
    for (nome, bytes) in d.arquivos {
        let _ = writeln!(t, "{}  {}", sha256_hex(bytes), nome);
    }
    t.into_bytes()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sha256_de_valores_conhecidos() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn resumo_traz_o_sha256_do_json_do_perfil() {
        use crate::perfil::perfis_de_fabrica;
        let arquivos = BTreeMap::new();
        let escrever = |perfil: &Perfil| {
            let d = DadosDoResumo {
                obra: "Obra",
                perfil,
                data: "2026-12-04",
                versoes_do_desenho: &[],
                pecas: 0,
                linhas_lista: None,
                linhas_orcamento: None,
                ferragens_linhas: 0,
                ferragens_por_unidade: &BTreeMap::new(),
                verificacoes: &[],
                saidas_bloqueadas: Saidas::NENHUMA,
                dxf: None,
                etiquetas: None,
                plano: None,
                chapas: None,
                ferragens_que_furam: &[],
                informacoes_do_plano: &[],
                arquivos: &arquivos,
            };
            String::from_utf8(escrever_resumo(&d)).unwrap()
        };
        let mut perfil = perfis_de_fabrica().remove(0);
        let esperado = format!(
            "SHA-256 do perfil: {}\n",
            sha256_hex(perfil.para_json().as_bytes())
        );
        let texto = escrever(&perfil);
        assert!(texto.contains(&esperado), "{texto}");
        assert_eq!(sha256_do_perfil(&perfil).len(), 64);
        // Fica logo depois da linha do perfil.
        let linhas: Vec<&str> = texto.lines().collect();
        assert!(linhas[3].starts_with("Perfil: "), "{linhas:?}");
        assert!(linhas[4].starts_with("SHA-256 do perfil: "), "{linhas:?}");
        // Mudar qualquer campo do perfil muda o hash.
        let antes = sha256_do_perfil(&perfil);
        perfil.medidas.casas_decimais = 2;
        assert_ne!(sha256_do_perfil(&perfil), antes);
        assert_ne!(escrever(&perfil), texto);
    }
}

#[cfg(test)]
mod informacoes_do_plano_testes {
    use super::*;
    use crate::perfil::perfis_de_fabrica;

    fn texto(informacoes: &[String]) -> String {
        let perfil = perfis_de_fabrica().remove(0);
        let ferragens = BTreeMap::new();
        let arquivos = BTreeMap::new();
        let dados = DadosDoResumo {
            obra: "Obra",
            perfil: &perfil,
            data: "2026-12-29",
            versoes_do_desenho: &[],
            pecas: 1,
            linhas_lista: None,
            linhas_orcamento: None,
            ferragens_linhas: 0,
            ferragens_por_unidade: &ferragens,
            verificacoes: &[],
            saidas_bloqueadas: Saidas::NENHUMA,
            dxf: None,
            etiquetas: None,
            plano: None,
            chapas: None,
            ferragens_que_furam: &[],
            informacoes_do_plano: informacoes,
            arquivos: &arquivos,
        };
        String::from_utf8(escrever_resumo(&dados)).expect("utf-8")
    }

    #[test]
    fn resumo_traz_as_informacoes_antes_das_saidas_bloqueadas() {
        let infos = vec!["Primeira".to_owned(), "Segunda".to_owned()];
        let t = texto(&infos);
        let esperado =
            "\n\nInformações do plano de corte: 2\n- Primeira\n- Segunda\n\nSaídas bloqueadas:";
        assert!(t.contains(esperado), "{t}");
    }

    #[test]
    fn resumo_sem_informacoes_nao_traz_a_secao() {
        let t = texto(&[]);
        assert!(!t.contains("Informações do plano de corte"), "{t}");
    }
}

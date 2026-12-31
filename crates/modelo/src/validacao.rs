//! Regras de validação que toda transação e toda leitura de arquivo conferem.
//!
//! O que é validado aqui é a **integridade do modelo**: referências que existem, tipos de
//! material certos, medidas não negativas (inclusive as de obra, em `f64`), números finitos,
//! matrizes de rotação de verdade, nós da receita e profundidade da árvore de vãos, chaves
//! geradas únicas e só em móvel com receita, usinagem de ferragem só nas chapas que a
//! ferragem une, usinagem extra só manual, regras de furação e padrão construtivo coerentes
//! (passos e diâmetros positivos, tabelas de quantidade não vazias, em ordem e com a última
//! faixa aberta), recursos sem conteúdo repetido, contornos de cômodo, piso e forro que são polígonos simples e forro que
//! não passa do pé-direito. O que é **assunto de fabricação** (peça com medida zero ou menor que o mínimo,
//! furo que sai da peça, ferragem sem as duas chapas, ajuste órfão...) fica para as
//! verificações do pacote `chapas`, que avisam sem impedir a edição.
//!
//! A validação percorre as tabelas do projeto em ordem determinística e devolve o primeiro
//! problema encontrado. Há duas versões:
//!
//! - [`validar`], **completa**: tudo, inclusive o documento de cada desenho 2D. É a de abrir
//!   arquivo e de `Projeto::validar`;
//! - [`validar_incremental`], a **de cada transação**: as mesmas tabelas por inteiro, mas dos
//!   desenhos 2D só o que a transação tocou (ver [`documento_incremental`]). Parte da
//!   invariante de que o projeto era válido antes da transação; por isso **nunca aceita o que a
//!   completa recusa** (teste diferencial em `diferenca/testes.rs`).

use crate::construcao::{ApoioDoPonto, MedidaTravada, motivo_de_cano_invalido, ponto_no_poligono};
use std::collections::{BTreeSet, HashMap, HashSet};

use crate::ajuste::{Alvo, Mudanca, Valor};
use crate::apresentacao::Desenho2D;
use crate::catalogo::{
    AparenciaMaterial, FixacaoTrilho, Material, OrigemAcervo, PLANOS_MAXIMOS_DO_TRILHO,
    PLANOS_MINIMOS_DO_TRILHO, PadraoMaterial, RegraFuracao, TabelaQuantidade, TipoMaterial,
};
use crate::chapa::Chapa;
use crate::chave::{Chave, ChaveFerragem};
use crate::construcao::PerfilPilar;
use crate::desenho2d::{Documento2D, Entidade2D, Forma2D, mesmo_nome};
use crate::diferenca::{AlteracaoDesenho, DiferencaDocumento, DiferencaLista};
use crate::erro::{Erro, MotivoCamadaAtual, TipoEsperado};
use crate::geometria::{
    COORDENADA_MAXIMA, DefeitoPoligono, MAX_PONTOS_CONTORNO, PontoPlanta, TOLERANCIA_POLIGONO,
    Transformacao, poligono_simples,
};
use crate::geometria::{poligono_contido_em, poligonos_se_sobrepoem};
use crate::id::Id;
use crate::livre::{
    FORMATO_GEOMETRIA_LIVRE, MAX_BYTES_DO_MODELO_LIVRE, MAX_BYTES_DOS_MODELOS_LIVRES,
    MAX_ELEMENTOS_DO_MODELO_LIVRE, MAX_PROFUNDIDADE_DO_MODELO_LIVRE, ObjetoLivre, Secao,
};
use crate::malha::{
    ChaveDoLaudo, DefeitoParametrico, LIMITE_NOME_DO_ARQUIVO, MAX_CODIGOS_QUARENTENA,
    MAX_PARTES_OCULTAS, MM_POR_UNIDADE_MAXIMO, MM_POR_UNIDADE_MINIMO, ObjetoMalha,
    ObjetoParametrico, Quarentena,
};
use crate::medida::Medida;
use crate::movel::Movel;
use crate::objeto::{IdQualquer, Objeto};
use crate::padrao::{Fundo, PadraoConstrutivo};
use crate::prancha::{
    AREA_UTIL_MINIMA, CampoAutomatico, Carimbo, FormatoDaPrancha, MAX_CAMPOS_LIVRES,
    MAX_CARACTERES_DA_REVISAO, MAX_CARACTERES_DO_CAMPO, MAX_PRANCHAS, ModeloDoCarimbo,
    PAPEL_LADO_MAXIMO, PAPEL_LADO_MINIMO, Prancha, data_valida,
};
use crate::projeto::{Dados, MAX_CARACTERES_DO_CEU, VERSAO_FORMATO, VistaProjeto};
use crate::receita::{
    AVANCO_FRONTAL_MAXIMO_MM, Base, Caixa, ConstrucaoDoGaveteiro, Conteudo,
    FOLGA_MAXIMA_DO_ARREMATE_LATERAL_MM, FOLGA_MAXIMA_DO_ARREMATE_SUPERIOR_MM,
    FOLGA_MINIMA_DO_ARREMATE_MM, FOLHAS_MAXIMAS, FOLHAS_MINIMAS, Item, LadoDoArremate,
    LadoDoTamponamento, MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO, PROFUNDIDADE_MAXIMA_VAOS,
    REGUA_MAXIMA_MM, RETORNO_MAXIMO_DO_ARREMATE_MM, Receita, SOBRA_MAXIMA_DO_ARREMATE_MM,
    TRECHOS_MAXIMOS, Tamanho, Tampo, TipoFrente, Vao, motivo_de_canto_invalido, recusa_do_arremate,
    recusa_do_tamponamento,
};
use crate::usinagem::{OrigemUsinagem, Usinagem};
use crate::vista::{
    MAX_CARACTERES_DO_NOME, MAX_VISTAS, MODULO_MAXIMO_MM, MODULO_MINIMO_MM, TipoDaVista,
};

/// Maior largura do reforço de canto, em mm (a mesma faixa da régua de canto: 0 a 300 mm).
const REFORCO_DE_CANTO_MAXIMO_MM: f64 = 300.0;

mod ponte;

type R = Result<(), Erro>;

/// Um desenho 2D que a transação tocou: `mudanca` é a diferença para o estado anterior; `None`
/// se não há (desenho novo, ou sem diferença calculada): o documento é conferido por inteiro.
pub(crate) struct DesenhoTocado<'a> {
    pub id: Id<Desenho2D>,
    pub mudanca: Option<&'a AlteracaoDesenho>,
}

/// Um modelo livre que a transação tocou na geometria (formato, seção ou célula; mover o objeto
/// por fora não conta): o objeto é conferido por inteiro, com o tamanho da geometria e a
/// profundidade (as contas caras), que nos objetos que a transação não tocou ficam para a
/// validação completa ([`Projeto::validar`](crate::Projeto::validar)) e para abrir o arquivo.
/// `bytes_antes` é o tamanho JSON da geometria antes da transação (0 se o objeto não existia):
/// com ele a soma dos modelos livres mostra se a transação aumentou o projeto.
pub(crate) struct ModeloLivreTocado {
    pub id: Id<ObjetoLivre>,
    pub bytes_antes: usize,
}

/// Validação completa: o projeto inteiro, inclusive o documento de cada desenho 2D.
pub(crate) fn validar(d: &Dados) -> R {
    validar_com(d, None, None, false)
}

/// Validação de uma transação: as tabelas por inteiro; dos desenhos 2D, o dono de todos e o
/// documento só dos `tocados` (por inteiro os novos, só o que mudou nos alterados); dos modelos
/// livres, o tamanho e a profundidade só dos `livres` tocados. `conferir_soma` liga a soma dos
/// modelos livres (ver `soma_dos_modelos_livres`): só a transação do usuário a confere; desfazer,
/// refazer e recuperação reaplicam um passo já aceito.
pub(crate) fn validar_incremental(
    d: &Dados,
    tocados: &[DesenhoTocado<'_>],
    livres: &[ModeloLivreTocado],
    conferir_soma: bool,
) -> R {
    validar_com(d, Some(tocados), Some(livres), conferir_soma)
}

fn validar_com(
    d: &Dados,
    tocados: Option<&[DesenhoTocado<'_>]>,
    livres: Option<&[ModeloLivreTocado]>,
    conferir_soma: bool,
) -> R {
    if d.meta.versao_formato != VERSAO_FORMATO {
        return Err(Erro::VersaoDeFormato {
            encontrada: d.meta.versao_formato,
            esperada: VERSAO_FORMATO,
        });
    }
    ceu_realista(d)?;
    let v = Validador {
        d,
        tocados: tocados.map(|t| t.iter().map(|x| (x.id, x.mudanca)).collect()),
        livres: livres.map(|l| l.iter().map(|x| (x.id, x.bytes_antes)).collect()),
        soma: conferir_soma,
    };
    v.niveis()?;
    v.ambientes()?;
    v.paredes()?;
    v.aberturas()?;
    v.comodos()?;
    v.pisos()?;
    v.forros()?;
    v.pilares()?;
    v.vigas()?;
    v.lajes()?;
    v.coberturas()?;
    v.escadas()?;
    v.pontos()?;
    v.eletrodutos()?;
    v.moveis()?;
    v.chapas()?;
    v.ferragens()?;
    v.malhas()?;
    v.ponte()?;
    v.modelos_livres()?;
    v.materiais()?;
    v.itens_ferragem()?;
    v.recursos()?;
    v.vistas()?;
    v.pranchas()?;
    v.desenhos()?;
    v.cenas()?;
    v.avisos()?;
    Ok(())
}

/// O céu do Realista guardado no projeto: o id do item do acervo não vazio e de até
/// [`MAX_CARACTERES_DO_CEU`] caracteres, e o giro finito em [0, 360).
fn ceu_realista(d: &Dados) -> R {
    let Some(ceu) = &d.meta.ceu_realista else {
        return Ok(());
    };
    let objeto = IdQualquer::meta();
    if let Some(id) = &ceu.acervo {
        texto(
            objeto,
            "ceu_realista.acervo",
            id,
            MAX_CARACTERES_DO_CEU,
            true,
            false,
        )?;
    }
    let rotacao = ceu.rotacao_graus;
    if !rotacao.is_finite() {
        return Err(Erro::NumeroInvalido {
            objeto,
            campo: "ceu_realista.rotacao_graus".to_owned(),
        });
    }
    if !(0.0..360.0).contains(&rotacao) {
        return Err(Erro::ForaDaFaixa {
            objeto,
            campo: "ceu_realista.rotacao_graus".to_owned(),
            minimo: 0.0,
            maximo: 360.0,
        });
    }
    Ok(())
}

struct Validador<'a> {
    d: &'a Dados,
    /// `None`: validação completa. `Some`: só estes desenhos têm o documento conferido.
    tocados: Option<HashMap<Id<Desenho2D>, Option<&'a AlteracaoDesenho>>>,
    /// `None`: validação completa (tamanho e profundidade de todo modelo livre). `Some`: só estes.
    livres: Option<HashMap<Id<ObjetoLivre>, usize>>,
    /// Se a soma dos modelos livres é conferida (só na transação do usuário; ver
    /// `validar_incremental`).
    soma: bool,
}

fn referencia<T: Objeto>(d: &Dados, objeto: IdQualquer, campo: &str, alvo: Id<T>) -> R {
    if T::tabela(d).contem(alvo) {
        Ok(())
    } else {
        Err(Erro::ReferenciaInexistente {
            objeto,
            campo: campo.to_owned(),
            alvo: IdQualquer::de(alvo),
        })
    }
}

fn referencias<T>(d: &Dados, objeto: IdQualquer, campo: &str, ids: &[Id<T>]) -> R
where
    T: Objeto,
{
    for (i, id) in ids.iter().enumerate() {
        referencia(d, objeto, "", *id).map_err(|e| e.prefixar_campo(&format!("{campo}[{i}]")))?;
    }
    Ok(())
}

fn material(
    d: &Dados,
    objeto: IdQualquer,
    campo: &str,
    id: Id<Material>,
    esperado: TipoEsperado,
) -> R {
    let Some(m) = d.materiais.obter(id) else {
        return referencia(d, objeto, campo, id);
    };
    let certo = match esperado {
        TipoEsperado::Chapa => m.e_chapa(),
        TipoEsperado::Fita => m.e_fita(),
    };
    if certo {
        Ok(())
    } else {
        Err(Erro::TipoDeMaterialErrado {
            objeto,
            campo: campo.to_owned(),
            material: id,
            esperado,
        })
    }
}

fn fita_opcional(d: &Dados, objeto: IdQualquer, campo: &str, id: Option<Id<Material>>) -> R {
    id.map_or(Ok(()), |id| {
        material(d, objeto, campo, id, TipoEsperado::Fita)
    })
}

fn nao_negativa(objeto: IdQualquer, campo: &str, valor: Medida) -> R {
    if valor.e_negativa() {
        Err(Erro::MedidaNegativa {
            objeto,
            campo: campo.to_owned(),
            valor,
        })
    } else {
        Ok(())
    }
}

fn finito(objeto: IdQualquer, campo: &str, valor: f64) -> R {
    if valor.is_finite() {
        Ok(())
    } else {
        Err(Erro::NumeroInvalido {
            objeto,
            campo: campo.to_owned(),
        })
    }
}

/// Texto de usuário: `obrigatorio` recusa o vazio (só espaços conta como vazio), `maximo` limita
/// os caracteres, e caractere de controle é recusado (o `\n` só quando `quebra`).
fn texto(
    objeto: IdQualquer,
    campo: &str,
    valor: &str,
    maximo: usize,
    obrigatorio: bool,
    quebra: bool,
) -> R {
    let erro = |motivo: &'static str| Erro::TextoInvalido {
        objeto,
        campo: campo.to_owned(),
        motivo,
    };
    if obrigatorio && valor.trim().is_empty() {
        return Err(erro("está vazio"));
    }
    if valor.chars().nth(maximo).is_some() {
        return Err(erro("passa do máximo de caracteres"));
    }
    if valor
        .chars()
        .any(|c| c.is_control() && !(quebra && c == '\n'))
    {
        return Err(erro("tem caractere de controle"));
    }
    Ok(())
}

/// Letras de comando do ponto: até 3; cada uma de 1 ou 2 letras minúsculas de a a z; sem repetir.
fn conferir_comandos(objeto: IdQualquer, comandos: &[String]) -> R {
    let erro = |motivo: &'static str| Erro::TextoInvalido {
        objeto,
        campo: "comandos".to_owned(),
        motivo,
    };
    if comandos.len() > 3 {
        return Err(erro("o ponto aceita até 3 letras de comando"));
    }
    for c in comandos {
        let tamanho = c.chars().count();
        if !(1..=2).contains(&tamanho) || !c.chars().all(|ch| ch.is_ascii_lowercase()) {
            return Err(erro(
                "a letra do comando é de uma ou duas letras minúsculas, de a a z",
            ));
        }
    }
    for (i, c) in comandos.iter().enumerate() {
        if comandos[..i].contains(c) {
            return Err(erro("a letra do comando está repetida"));
        }
    }
    Ok(())
}

fn formato_da_prancha(objeto: IdQualquer, formato: &FormatoDaPrancha) -> R {
    if let FormatoDaPrancha::Personalizado { largura, altura } = *formato {
        for (campo, lado) in [("formato.largura", largura), ("formato.altura", altura)] {
            finito(objeto, campo, lado)?;
            if !(PAPEL_LADO_MINIMO..=PAPEL_LADO_MAXIMO).contains(&lado) {
                return Err(Erro::ForaDaFaixa {
                    objeto,
                    campo: campo.to_owned(),
                    minimo: PAPEL_LADO_MINIMO,
                    maximo: PAPEL_LADO_MAXIMO,
                });
            }
        }
    }
    Ok(())
}

fn margens_da_prancha(objeto: IdQualquer, p: &Prancha) -> R {
    let m = &p.margens;
    for (campo, v) in [
        ("margens.esquerda", m.esquerda),
        ("margens.direita", m.direita),
        ("margens.superior", m.superior),
        ("margens.inferior", m.inferior),
    ] {
        obra(objeto, campo, v)?;
    }
    let (largura, altura) = p.formato.dimensoes();
    for (campo, soma, lado) in [
        ("margens.esquerda", m.esquerda + m.direita, largura),
        ("margens.superior", m.superior + m.inferior, altura),
    ] {
        if soma > lado - AREA_UTIL_MINIMA {
            return Err(Erro::ForaDaFaixa {
                objeto,
                campo: campo.to_owned(),
                minimo: 0.0,
                maximo: lado - AREA_UTIL_MINIMA,
            });
        }
    }
    Ok(())
}

fn carimbo(objeto: IdQualquer, c: &Carimbo) -> R {
    texto(
        objeto,
        "carimbo.revisao",
        &c.revisao,
        MAX_CARACTERES_DA_REVISAO,
        true,
        false,
    )?;
    if let Some(data) = &c.data
        && !data_valida(data)
    {
        return Err(Erro::TextoInvalido {
            objeto,
            campo: "carimbo.data".to_owned(),
            motivo: "não é uma data AAAA-MM-DD",
        });
    }
    if let ModeloDoCarimbo::Bloco { nome } = &c.modelo {
        texto(
            objeto,
            "carimbo.modelo.nome",
            nome,
            MAX_CARACTERES_DO_NOME,
            true,
            false,
        )?;
    }
    if c.campos.len() > MAX_CAMPOS_LIVRES {
        return Err(Erro::ListaGrandeDemais {
            objeto,
            campo: "carimbo.campos".to_owned(),
            maximo: MAX_CAMPOS_LIVRES,
        });
    }
    for (etiqueta, valor) in &c.campos {
        let campo = format!("carimbo.campos.{etiqueta}");
        texto(
            objeto,
            &campo,
            etiqueta,
            MAX_CARACTERES_DO_NOME,
            true,
            false,
        )?;
        if CampoAutomatico::da_etiqueta(etiqueta).is_some() {
            return Err(Erro::TextoInvalido {
                objeto,
                campo,
                motivo: "é a etiqueta de um campo automático",
            });
        }
        texto(objeto, &campo, valor, MAX_CARACTERES_DO_CAMPO, false, true)?;
    }
    Ok(())
}

/// Medida de obra (`f64`, mm): finita e não negativa.
fn obra(objeto: IdQualquer, campo: &str, valor: f64) -> R {
    finito(objeto, campo, valor)?;
    if valor < 0.0 {
        Err(Erro::NumeroNegativo {
            objeto,
            campo: campo.to_owned(),
            valor,
        })
    } else {
        Ok(())
    }
}

/// Medida de obra (`f64`, mm): finita e maior que zero.
fn obra_positiva(objeto: IdQualquer, campo: &str, valor: f64) -> R {
    finito(objeto, campo, valor)?;
    if valor > 0.0 {
        Ok(())
    } else {
        Err(Erro::NumeroNaoPositivo {
            objeto,
            campo: campo.to_owned(),
            valor,
        })
    }
}

/// Número finito e dentro de `minimo..=maximo`.
fn na_faixa(objeto: IdQualquer, campo: &str, valor: f64, minimo: f64, maximo: f64) -> R {
    finito(objeto, campo, valor)?;
    if valor >= minimo && valor <= maximo {
        Ok(())
    } else {
        Err(Erro::ForaDaFaixa {
            objeto,
            campo: campo.to_owned(),
            minimo,
            maximo,
        })
    }
}

/// Licenças que o acervo aceita (as mesmas do pacote `acervo`).
const LICENCAS_DO_ACERVO: [&str; 2] = ["CC0-1.0", "Apache-2.0"];
/// Extensões de imagem aceitas para cor, relevo e rugosidade (minúsculas, como o `arquivo` grava).
const EXTENSOES_DE_IMAGEM: [&str; 3] = ["png", "jpg", "jpeg"];

/// Imagem do material (cor em `textura`, ou relevo e rugosidade em `mapas`): o recurso tem de
/// existir e ser png, jpg ou jpeg. A referência inexistente sai como nos outros campos.
fn imagem_do_material(
    d: &Dados,
    objeto: IdQualquer,
    campo: &str,
    id: Id<crate::malha::Recurso>,
) -> R {
    referencia(d, objeto, campo, id)?;
    if let Some(recurso) = d.recursos.obter(id)
        && !EXTENSOES_DE_IMAGEM.contains(&recurso.extensao.as_str())
    {
        return Err(Erro::RecursoNaoEImagem {
            objeto,
            campo: campo.to_owned(),
            extensao: recurso.extensao.clone(),
        });
    }
    Ok(())
}

/// Origem de uma aparência do acervo: id não vazio e de até 100 caracteres, revisão 1 ou mais, e
/// licença CC0-1.0 ou Apache-2.0.
fn origem_do_acervo(o: IdQualquer, origem: &OrigemAcervo) -> R {
    let id_valido = !origem.id.is_empty() && origem.id.chars().count() <= 100;
    if !id_valido {
        return Err(Erro::TextoInvalido {
            objeto: o,
            campo: "aparencia.acervo.id".to_owned(),
            motivo: "o id do item do acervo não pode ficar vazio nem passar de 100 caracteres",
        });
    }
    if origem.revisao == 0 {
        return Err(Erro::ForaDaFaixa {
            objeto: o,
            campo: "aparencia.acervo.revisao".to_owned(),
            minimo: 1.0,
            maximo: f64::from(u32::MAX),
        });
    }
    if !LICENCAS_DO_ACERVO.contains(&origem.licenca.as_str()) {
        return Err(Erro::TextoInvalido {
            objeto: o,
            campo: "aparencia.acervo.licenca".to_owned(),
            motivo: "a licença do acervo precisa ser CC0-1.0 ou Apache-2.0",
        });
    }
    Ok(())
}

/// Menor e maior tamanho físico (mm) aceitos para uma textura ou para a peça de um padrão: de
/// 0,01 mm (rejunte fino) a 1000 m. O que passar disso não é uma medida de marcenaria.
const TAMANHO_MIN_MM: f64 = 0.01;
const TAMANHO_MAX_MM: f64 = 1.0e6;

/// Medida física (mm) da aparência: finita e dentro de [`TAMANHO_MIN_MM`]..=[`TAMANHO_MAX_MM`].
fn tamanho_fisico(objeto: IdQualquer, campo: &str, valor: f64) -> R {
    na_faixa(objeto, campo, valor, TAMANHO_MIN_MM, TAMANHO_MAX_MM)
}

fn tamanhos_fisicos(objeto: IdQualquer, campo: &str, valores: [f64; 2]) -> R {
    for (i, v) in valores.into_iter().enumerate() {
        tamanho_fisico(objeto, &format!("{campo}[{i}]"), v)?;
    }
    Ok(())
}

/// A aparência do material para o render (ver [`AparenciaMaterial`]): números finitos, tamanhos
/// físicos maiores que zero e fatores (rugosidade, metal, transparência, reflexo) entre 0 e 1.
/// Sem isso, um `NaN` gravado vira `null` no JSON e o arquivo não abre mais.
fn aparencia_do_material(o: IdQualquer, a: &AparenciaMaterial) -> R {
    if let Some(t) = a.tamanho_mm {
        tamanhos_fisicos(o, "aparencia.tamanho_mm", t)?;
    }
    if let Some(origem) = &a.acervo {
        origem_do_acervo(o, origem)?;
    }
    for (campo, valor) in [
        ("aparencia.rugosidade", a.rugosidade),
        ("aparencia.metalico", a.metalico),
        ("aparencia.transparencia", a.transparencia),
        ("aparencia.reflexo", a.reflexo),
    ] {
        if let Some(v) = valor {
            na_faixa(o, campo, v, 0.0, 1.0)?;
        }
    }
    match &a.padrao {
        None => {}
        Some(PadraoMaterial::Madeira { espacamento_mm, .. }) => {
            tamanho_fisico(o, "aparencia.padrao.espacamento_mm", *espacamento_mm)?;
        }
        Some(PadraoMaterial::Pedra { grao_mm, .. }) => {
            tamanho_fisico(o, "aparencia.padrao.grao_mm", *grao_mm)?;
        }
        Some(PadraoMaterial::Azulejo {
            peca_mm,
            rejunte_mm,
            ..
        }) => {
            tamanhos_fisicos(o, "aparencia.padrao.peca_mm", *peca_mm)?;
            tamanho_fisico(o, "aparencia.padrao.rejunte_mm", *rejunte_mm)?;
        }
        Some(PadraoMaterial::Piso {
            peca_mm, junta_mm, ..
        }) => {
            tamanhos_fisicos(o, "aparencia.padrao.peca_mm", *peca_mm)?;
            tamanho_fisico(o, "aparencia.padrao.junta_mm", *junta_mm)?;
        }
        Some(
            PadraoMaterial::Concreto { .. }
            | PadraoMaterial::MetalEscovado { .. }
            | PadraoMaterial::Laminado { .. },
        ) => {}
    }
    Ok(())
}

/// Duas aberturas de uma laje não podem se sobrepor nem se tocar. Só entram no teste os pares
/// cujas caixas envolventes se tocam (com a margem de [`TOLERANCIA_POLIGONO`], que é a que
/// `poligonos_se_sobrepoem` usa), por varredura em x: um arquivo com muitos vãos separados não custa
/// quadrático. Devolve o primeiro par que se sobrepõe, com `primeira < segunda`.
fn aberturas_nao_se_sobrepoem(objeto: IdQualquer, aberturas: &[Vec<PontoPlanta>]) -> R {
    let margem = 2.0 * TOLERANCIA_POLIGONO;
    // [min x, min y, max x, max y]; os pontos já foram conferidos como finitos pelo `contorno`.
    let caixas: Vec<[f64; 4]> = aberturas
        .iter()
        .map(|ab| {
            ab.iter().fold(
                [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ],
                |c, p| [c[0].min(p.x), c[1].min(p.y), c[2].max(p.x), c[3].max(p.y)],
            )
        })
        .collect();
    let mut ordem: Vec<usize> = (0..aberturas.len()).collect();
    ordem.sort_by(|&a, &b| caixas[a][0].total_cmp(&caixas[b][0]));
    for (k, &a) in ordem.iter().enumerate() {
        for &b in &ordem[k + 1..] {
            // Ordenados pelo x mínimo: a partir daqui nenhum vão seguinte alcança o `a` em x.
            if caixas[b][0] > caixas[a][2] + margem {
                break;
            }
            if caixas[b][1] > caixas[a][3] + margem || caixas[a][1] > caixas[b][3] + margem {
                continue;
            }
            let (primeira, segunda) = (a.min(b), a.max(b));
            if poligonos_se_sobrepoem(&aberturas[primeira], &aberturas[segunda]) {
                return Err(Erro::AberturasDaLajeSeSobrepoem {
                    objeto,
                    primeira,
                    segunda,
                });
            }
        }
    }
    Ok(())
}

/// Contorno de polígono fechado simples (ver [`poligono_simples`]).
fn contorno(objeto: IdQualquer, campo: &str, pontos: &[PontoPlanta]) -> R {
    let campo_proprio = campo.to_owned();
    poligono_simples(pontos).map_err(|defeito| match defeito {
        DefeitoPoligono::PoucosPontos { quantidade } => Erro::ContornoComPoucosPontos {
            objeto,
            campo: campo_proprio,
            quantidade,
        },
        DefeitoPoligono::PontosDemais { quantidade } => Erro::ContornoComPontosDemais {
            objeto,
            campo: campo_proprio,
            quantidade,
        },
        DefeitoPoligono::PontoNaoFinito { ponto } => Erro::NumeroInvalido {
            objeto,
            campo: format!("{campo}[{ponto}]"),
        },
        DefeitoPoligono::CoordenadaGrande { ponto } => Erro::CoordenadaForaDoLimite {
            objeto,
            campo: format!("{campo}[{ponto}]"),
        },
        DefeitoPoligono::ArestaZero { aresta } => Erro::ContornoComArestaZero {
            objeto,
            campo: campo_proprio,
            aresta,
            fecha_sobre_o_primeiro: aresta + 1 == pontos.len(),
        },
        DefeitoPoligono::ArestasSeTocam { a, b } => Erro::ContornoComArestasQueSeTocam {
            objeto,
            campo: campo_proprio,
            a,
            b,
        },
        DefeitoPoligono::SemArea => Erro::ContornoSemArea {
            objeto,
            campo: campo_proprio,
        },
    })
}

/// Medidas travadas do cômodo: no máximo [`MAX_PONTOS_CONTORNO`], pontas finitas e dentro de
/// [`COORDENADA_MAXIMA`], distância maior que zero e sem duas iguais (mesmas pontas, em qualquer
/// ordem). Não se confere contra o contorno: a trava pode ficar vencida (ver [`MedidaTravada`]).
fn medidas_travadas(objeto: IdQualquer, medidas: &[MedidaTravada]) -> R {
    const CAMPO: &str = "medidas_travadas";
    if medidas.len() > MAX_PONTOS_CONTORNO {
        return Err(Erro::ListaGrandeDemais {
            objeto,
            campo: CAMPO.to_owned(),
            maximo: MAX_PONTOS_CONTORNO,
        });
    }
    for (i, m) in medidas.iter().enumerate() {
        for (ponta, nome) in [(m.de, "de"), (m.ate, "ate")] {
            if !ponta.e_finito() {
                return Err(Erro::NumeroInvalido {
                    objeto,
                    campo: format!("{CAMPO}[{i}].{nome}"),
                });
            }
            if ponta.x.abs() > COORDENADA_MAXIMA || ponta.y.abs() > COORDENADA_MAXIMA {
                return Err(Erro::CoordenadaForaDoLimite {
                    objeto,
                    campo: format!("{CAMPO}[{i}].{nome}"),
                });
            }
        }
        let valor = m.valor();
        if valor <= 0.0 {
            return Err(Erro::NumeroNaoPositivo {
                objeto,
                campo: format!("{CAMPO}[{i}]"),
                valor,
            });
        }
    }
    for (i, m) in medidas.iter().enumerate() {
        let repetida = medidas[..i].iter().any(|outra| {
            (outra.de == m.de && outra.ate == m.ate) || (outra.de == m.ate && outra.ate == m.de)
        });
        if repetida {
            return Err(Erro::ElementoRepetido {
                objeto,
                campo: CAMPO.to_owned(),
            });
        }
    }
    Ok(())
}

/// Medidas de forma (só do desenho 3D) presentes têm de ser maiores que zero. Ausente vale o
/// padrão do desenho, então não se confere.
fn forma_da_ferragem(o: IdQualquer, forma: &crate::FormaFerragem) -> R {
    let medidas = [
        ("comprimento", forma.comprimento),
        ("secao", forma.secao),
        ("afastamento", forma.afastamento),
        ("comprimento_braco", forma.comprimento_braco),
        ("altura", forma.altura),
        ("espessura", forma.espessura),
        ("largura", forma.largura),
        ("diametro", forma.diametro),
    ];
    for (nome, valor) in medidas {
        if let Some(valor) = valor {
            positiva(o, &format!("forma.{nome}"), valor)?;
        }
    }
    Ok(())
}

/// Medida que precisa ser maior que zero (diâmetro, passo, incremento).
fn positiva(objeto: IdQualquer, campo: &str, valor: Medida) -> R {
    if valor > Medida::ZERO {
        Ok(())
    } else {
        Err(Erro::MedidaNaoPositiva {
            objeto,
            campo: campo.to_owned(),
            valor,
        })
    }
}

fn opcional_nao_negativa(objeto: IdQualquer, campo: &str, valor: Option<Medida>) -> R {
    valor.map_or(Ok(()), |v| nao_negativa(objeto, campo, v))
}

fn finitos(objeto: IdQualquer, campo: &str, valores: &[f64]) -> R {
    if valores.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(Erro::NumeroInvalido {
            objeto,
            campo: campo.to_owned(),
        })
    }
}

/// As partes ocultas de um objeto de malha e as impressões delas: com teto de tamanho (um
/// arquivo hostil não pode encher a lista) e sem repetição (cada parte aparece uma vez).
fn partes_ocultas(o: IdQualquer, m: &ObjetoMalha) -> R {
    let tamanho = |campo: &str, n: usize| {
        if n > MAX_PARTES_OCULTAS {
            return Err(Erro::ListaGrandeDemais {
                objeto: o,
                campo: campo.to_owned(),
                maximo: MAX_PARTES_OCULTAS,
            });
        }
        Ok(())
    };
    tamanho("partes_ocultas", m.partes_ocultas.len())?;
    tamanho("impressoes_das_partes", m.impressoes_das_partes.len())?;
    let mut vistas = HashSet::with_capacity(m.partes_ocultas.len());
    for p in &m.partes_ocultas {
        if !vistas.insert(*p) {
            return Err(Erro::ElementoRepetido {
                objeto: o,
                campo: "partes_ocultas".to_owned(),
            });
        }
    }
    let mut vistas = HashSet::with_capacity(m.impressoes_das_partes.len());
    for i in &m.impressoes_das_partes {
        if !vistas.insert(i.parte) {
            return Err(Erro::ElementoRepetido {
                objeto: o,
                campo: "impressoes_das_partes".to_owned(),
            });
        }
    }
    Ok(())
}

/// A receita de um eletrodoméstico gerado por código: medidas finitas nos limites do tipo, folga
/// finita na faixa aceita e bocas que o tipo tem (ver [`ObjetoParametrico::defeito`]).
fn receita_parametrica(o: IdQualquer, receita: &ObjetoParametrico) -> R {
    let Some(defeito) = receita.defeito() else {
        return Ok(());
    };
    Err(match defeito {
        DefeitoParametrico::NaoFinito { campo } => Erro::NumeroInvalido {
            objeto: o,
            campo: format!("parametrico.{campo}"),
        },
        DefeitoParametrico::ForaDaFaixa {
            campo,
            minimo,
            maximo,
        } => Erro::ForaDaFaixa {
            objeto: o,
            campo: format!("parametrico.{campo}"),
            minimo,
            maximo,
        },
        DefeitoParametrico::BocasNaoAceitas { aceitas } => {
            let texto = aceitas
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            Erro::ValorNaoAceito {
                objeto: o,
                campo: "parametrico.tipo.bocas".to_owned(),
                aceitos: texto,
            }
        }
    })
}

/// Valida os campos de quarentena e laudo de um objeto de malha.
fn quarentena_e_laudo(o: IdQualquer, m: &ObjetoMalha) -> R {
    if let Some(q) = &m.quarentena {
        validar_quarentena(o, q)?;
    }
    if m.partes_em_quarentena.len() > MAX_PARTES_OCULTAS {
        return Err(Erro::ListaGrandeDemais {
            objeto: o,
            campo: "partes_em_quarentena".to_owned(),
            maximo: MAX_PARTES_OCULTAS,
        });
    }
    for par in m.partes_em_quarentena.windows(2) {
        match par[0].cmp(&par[1]) {
            std::cmp::Ordering::Less => {}
            std::cmp::Ordering::Equal => {
                return Err(Erro::ElementoRepetido {
                    objeto: o,
                    campo: "partes_em_quarentena".to_owned(),
                });
            }
            std::cmp::Ordering::Greater => {
                return Err(Erro::ListaForaDeOrdem {
                    objeto: o,
                    campo: "partes_em_quarentena".to_owned(),
                });
            }
        }
    }
    if m.impressoes_das_partes_em_quarentena.len() > MAX_PARTES_OCULTAS {
        return Err(Erro::ListaGrandeDemais {
            objeto: o,
            campo: "impressoes_das_partes_em_quarentena".to_owned(),
            maximo: MAX_PARTES_OCULTAS,
        });
    }
    for par in m.impressoes_das_partes_em_quarentena.windows(2) {
        match par[0].parte.cmp(&par[1].parte) {
            std::cmp::Ordering::Less => {}
            std::cmp::Ordering::Equal => {
                return Err(Erro::ElementoRepetido {
                    objeto: o,
                    campo: "impressoes_das_partes_em_quarentena".to_owned(),
                });
            }
            std::cmp::Ordering::Greater => {
                return Err(Erro::ListaForaDeOrdem {
                    objeto: o,
                    campo: "impressoes_das_partes_em_quarentena".to_owned(),
                });
            }
        }
    }
    if let Some(chave) = &m.laudo {
        validar_chave_do_laudo(o, chave)?;
    }
    if let Some(a) = &m.arquivo_original {
        arquivo_recebido(o, "arquivo_original", a)?;
    }
    Ok(())
}

/// Impressão digital de um arquivo recebido: o nome (obrigatório, até o limite) e o SHA-256 bom. `campo`
/// é o nome do campo que leva o arquivo (ex.: `arquivo_original`).
fn arquivo_recebido(o: IdQualquer, campo: &str, a: &crate::malha::ArquivoRecebido) -> R {
    texto(
        o,
        &format!("{campo}.nome"),
        &a.nome,
        LIMITE_NOME_DO_ARQUIVO,
        true,
        false,
    )?;
    if !sha256_bom(&a.sha256) {
        return Err(Erro::TextoInvalido {
            objeto: o,
            campo: format!("{campo}.sha256"),
            motivo: "o SHA-256 do arquivo precisa ter 64 caracteres hexadecimais minúsculos",
        });
    }
    Ok(())
}

/// SHA-256 em texto: 64 caracteres `0-9` e `a-f`, sem maiúscula.
fn sha256_bom(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn validar_quarentena(o: IdQualquer, q: &Quarentena) -> R {
    if q.codigos.is_empty() {
        return Err(Erro::TabelaVazia {
            objeto: o,
            campo: "quarentena.codigos".to_owned(),
        });
    }
    if q.codigos.len() > MAX_CODIGOS_QUARENTENA {
        return Err(Erro::ListaGrandeDemais {
            objeto: o,
            campo: "quarentena.codigos".to_owned(),
            maximo: MAX_CODIGOS_QUARENTENA,
        });
    }
    for (i, c) in q.codigos.iter().enumerate() {
        let valido =
            c.len() >= 2 && c.starts_with('B') && c.bytes().all(|b| b.is_ascii_alphanumeric());
        if !valido {
            return Err(Erro::TextoInvalido {
                objeto: o,
                campo: format!("quarentena.codigos[{i}]"),
                motivo: "código de quarentena deve começar com B e ter apenas letras e algarismos ASCII",
            });
        }
    }
    for par in q.codigos.windows(2) {
        match par[0].cmp(&par[1]) {
            std::cmp::Ordering::Less => {}
            std::cmp::Ordering::Equal => {
                return Err(Erro::ElementoRepetido {
                    objeto: o,
                    campo: "quarentena.codigos".to_owned(),
                });
            }
            std::cmp::Ordering::Greater => {
                return Err(Erro::ListaForaDeOrdem {
                    objeto: o,
                    campo: "quarentena.codigos".to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn validar_chave_do_laudo(o: IdQualquer, chave: &ChaveDoLaudo) -> R {
    if !sha256_bom(&chave.hash_recurso) {
        return Err(Erro::TextoInvalido {
            objeto: o,
            campo: "laudo.hash_recurso".to_owned(),
            motivo: "o hash do laudo precisa ter 64 caracteres hexadecimais minúsculos",
        });
    }
    if !chave.mm_por_unidade.is_finite() {
        return Err(Erro::NumeroInvalido {
            objeto: o,
            campo: "laudo.mm_por_unidade".to_owned(),
        });
    }
    if !(MM_POR_UNIDADE_MINIMO..=MM_POR_UNIDADE_MAXIMO).contains(&chave.mm_por_unidade) {
        return Err(Erro::ForaDaFaixa {
            objeto: o,
            campo: "laudo.mm_por_unidade".to_owned(),
            minimo: MM_POR_UNIDADE_MINIMO,
            maximo: MM_POR_UNIDADE_MAXIMO,
        });
    }
    if chave.versao_regras == 0 {
        return Err(Erro::ForaDaFaixa {
            objeto: o,
            campo: "laudo.versao_regras".to_owned(),
            minimo: 1.0,
            maximo: u32::MAX as f64,
        });
    }
    Ok(())
}

fn transformacao(objeto: IdQualquer, campo: &str, t: &Transformacao) -> R {
    if !t.e_finita() {
        Err(Erro::NumeroInvalido {
            objeto,
            campo: campo.to_owned(),
        })
    } else if !t.e_rotacao() {
        Err(Erro::RotacaoInvalida {
            objeto,
            campo: format!("{campo}.rotacao"),
        })
    } else {
        Ok(())
    }
}

/// Valida a usinagem; `chapa` é a chapa onde ela está (para conferir que a ferragem de origem
/// une essa chapa), ou `None` na usinagem extra de um ajuste.
fn usinagem(d: &Dados, objeto: IdQualquer, u: &Usinagem, chapa: Option<Id<Chapa>>) -> R {
    let origem = match u {
        Usinagem::Furo {
            diametro,
            profundidade,
            origem,
            ..
        } => {
            nao_negativa(objeto, "diametro", *diametro)?;
            nao_negativa(objeto, "profundidade", *profundidade)?;
            origem
        }
        Usinagem::Rasgo {
            largura,
            profundidade,
            origem,
            ..
        } => {
            nao_negativa(objeto, "largura", *largura)?;
            nao_negativa(objeto, "profundidade", *profundidade)?;
            origem
        }
        Usinagem::Rebaixo {
            profundidade,
            origem,
            ..
        } => {
            nao_negativa(objeto, "profundidade", *profundidade)?;
            origem
        }
        Usinagem::Recorte { origem, fita, .. } => {
            fita_opcional(d, objeto, "fita", *fita)?;
            origem
        }
    };
    match origem {
        OrigemUsinagem::Ferragem(f) => {
            referencia(d, objeto, "origem", *f)?;
            let une = d
                .ferragens
                .obter(*f)
                .is_none_or(|fer| chapa.is_none_or(|c| fer.chapas.contains(&c)));
            if une {
                Ok(())
            } else {
                Err(Erro::UsinagemForaDaFerragem {
                    objeto,
                    campo: "origem".to_owned(),
                    ferragem: *f,
                })
            }
        }
        OrigemUsinagem::Receita | OrigemUsinagem::Manual => Ok(()),
    }
}

/// Tabela de quantidade: não vazia, limites estritamente crescentes e não negativos, só a
/// última faixa aberta.
fn tabela_quantidade(objeto: IdQualquer, campo: &str, t: &TabelaQuantidade) -> R {
    let Some(ultima) = t.0.last() else {
        return Err(Erro::TabelaVazia {
            objeto,
            campo: campo.to_owned(),
        });
    };
    let mut anterior: Option<Medida> = None;
    for (i, faixa) in t.0.iter().enumerate() {
        let campo_ate = format!("{campo}[{i}].ate");
        let fora_de_ordem = || Erro::FaixasForaDeOrdem {
            objeto,
            campo: campo_ate.clone(),
        };
        if i > 0 && anterior.is_none() {
            // A faixa anterior era aberta: esta nunca seria usada.
            return Err(fora_de_ordem());
        }
        if let Some(ate) = faixa.ate {
            nao_negativa(objeto, &campo_ate, ate)?;
            if anterior.is_some_and(|a| ate <= a) {
                return Err(fora_de_ordem());
            }
        }
        anterior = faixa.ate;
    }
    if ultima.ate.is_some() {
        return Err(Erro::UltimaFaixaFechada {
            objeto,
            campo: campo.to_owned(),
        });
    }
    Ok(())
}

/// Regra de furação de um item de ferragem. Campos com o prefixo `regra.`.
fn regra(o: IdQualquer, r: &RegraFuracao) -> R {
    let c = |nome: &str| format!("regra.{nome}");
    match r {
        RegraFuracao::Minifix(m) => {
            positiva(o, &c("diametro_tambor"), m.diametro_tambor)?;
            nao_negativa(o, &c("distancia_centro_borda"), m.distancia_centro_borda)?;
            if m.profundidade_tambor.is_empty() {
                return Err(Erro::TabelaVazia {
                    objeto: o,
                    campo: c("profundidade_tambor"),
                });
            }
            let mut anterior: Option<Medida> = None;
            for (i, p) in m.profundidade_tambor.iter().enumerate() {
                let campo = c(&format!("profundidade_tambor[{i}]"));
                nao_negativa(o, &format!("{campo}.espessura_minima"), p.espessura_minima)?;
                nao_negativa(o, &format!("{campo}.profundidade"), p.profundidade)?;
                if anterior.is_some_and(|a| p.espessura_minima <= a) {
                    return Err(Erro::FaixasForaDeOrdem {
                        objeto: o,
                        campo: format!("{campo}.espessura_minima"),
                    });
                }
                anterior = Some(p.espessura_minima);
            }
            positiva(o, &c("diametro_haste"), m.diametro_haste)?;
            nao_negativa(o, &c("profundidade_haste"), m.profundidade_haste)?;
            positiva(o, &c("diametro_pino"), m.diametro_pino)?;
            nao_negativa(o, &c("profundidade_pino"), m.profundidade_pino)?;
            tabela_quantidade(o, &c("quantidade"), &m.quantidade)?;
            nao_negativa(o, &c("distancia_extremas"), m.distancia_extremas)
        }
        RegraFuracao::Cavilha(m) => {
            positiva(o, &c("diametro"), m.diametro)?;
            nao_negativa(o, &c("comprimento"), m.comprimento)?;
            nao_negativa(o, &c("profundidade_borda"), m.profundidade_borda)?;
            nao_negativa(o, &c("profundidade_face"), m.profundidade_face)?;
            nao_negativa(o, &c("distancia_do_minifix"), m.distancia_do_minifix)
        }
        RegraFuracao::ParafusoMontagem(m) => {
            positiva(o, &c("diametro_passante"), m.diametro_passante)?;
            positiva(o, &c("diametro_guia"), m.diametro_guia)?;
            nao_negativa(o, &c("profundidade_guia"), m.profundidade_guia)
        }
        RegraFuracao::DobradicaCaneco(m) => {
            positiva(o, &c("diametro_caneco"), m.diametro_caneco)?;
            nao_negativa(o, &c("profundidade_caneco"), m.profundidade_caneco)?;
            nao_negativa(o, &c("distancia_caneco_borda"), m.distancia_caneco_borda)?;
            positiva(o, &c("diametro_furo_calco"), m.diametro_furo_calco)?;
            nao_negativa(o, &c("profundidade_furo_calco"), m.profundidade_furo_calco)?;
            nao_negativa(o, &c("distancia_calco_borda"), m.distancia_calco_borda)?;
            nao_negativa(
                o,
                &c("distancia_entre_furos_calco"),
                m.distancia_entre_furos_calco,
            )?;
            tabela_quantidade(o, &c("quantidade"), &m.quantidade)?;
            nao_negativa(o, &c("distancia_extremas"), m.distancia_extremas)
        }
        RegraFuracao::CorredicaTelescopica(m) => {
            nao_negativa(o, &c("folga_lateral"), m.folga_lateral)?;
            positiva(o, &c("diametro_furo"), m.diametro_furo)?;
            nao_negativa(o, &c("profundidade_furo"), m.profundidade_furo)?;
            nao_negativa(o, &c("distancia_linha_furos"), m.distancia_linha_furos)?;
            nao_negativa(o, &c("altura_linha_furos"), m.altura_linha_furos)?;
            positiva(o, &c("passo"), m.passo)?;
            positiva(o, &c("distancia_entre_furos"), m.distancia_entre_furos)?;
            positiva(o, &c("comprimento_minimo"), m.comprimento_minimo)?;
            positiva(o, &c("comprimento_maximo"), m.comprimento_maximo)?;
            positiva(o, &c("incremento"), m.incremento)?;
            if m.comprimento_minimo > m.comprimento_maximo {
                return Err(Erro::ComprimentosIncoerentes {
                    objeto: o,
                    campo: c("comprimento_maximo"),
                });
            }
            nao_negativa(o, &c("folga_traseira"), m.folga_traseira)
        }
        RegraFuracao::SuportePrateleira(m) => {
            positiva(o, &c("diametro"), m.diametro)?;
            nao_negativa(o, &c("profundidade"), m.profundidade)?;
            nao_negativa(o, &c("distancia_frente"), m.distancia_frente)?;
            nao_negativa(o, &c("distancia_fundo"), m.distancia_fundo)?;
            positiva(o, &c("passo"), m.passo)?;
            nao_negativa(o, &c("queda"), m.queda)
        }
        RegraFuracao::Puxador(m) => {
            positiva(o, &c("diametro"), m.diametro)?;
            nao_negativa(o, &c("entre_furos"), m.entre_furos)
        }
        RegraFuracao::Pistao(m) => {
            positiva(o, &c("diametro_furo"), m.diametro_furo)?;
            nao_negativa(
                o,
                &c("profundidade_furo_lateral"),
                m.profundidade_furo_lateral,
            )?;
            nao_negativa(
                o,
                &c("profundidade_furo_frente"),
                m.profundidade_furo_frente,
            )?;
            nao_negativa(o, &c("distancia_entre_furos"), m.distancia_entre_furos)?;
            nao_negativa(
                o,
                &c("distancia_lateral_frente"),
                m.distancia_lateral_frente,
            )?;
            nao_negativa(o, &c("distancia_frente_borda"), m.distancia_frente_borda)?;
            nao_negativa(o, &c("distancia_topo_lateral"), m.distancia_topo_lateral)?;
            nao_negativa(o, &c("distancia_topo_frente"), m.distancia_topo_frente)
        }
        RegraFuracao::Trilho(m) => {
            if !(PLANOS_MINIMOS_DO_TRILHO..=PLANOS_MAXIMOS_DO_TRILHO).contains(&m.planos) {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: c("planos"),
                    minimo: f64::from(PLANOS_MINIMOS_DO_TRILHO),
                    maximo: f64::from(PLANOS_MAXIMOS_DO_TRILHO),
                });
            }
            nao_negativa(o, &c("distancia_entre_planos"), m.distancia_entre_planos)?;
            nao_negativa(o, &c("largura"), m.largura)?;
            if m.largura < m.distancia_entre_planos * (i32::from(m.planos) - 1) {
                return Err(Erro::LarguraDoTrilhoPequena {
                    objeto: o,
                    campo: c("largura"),
                });
            }
            nao_negativa(o, &c("recuo_frontal"), m.recuo_frontal)?;
            nao_negativa(o, &c("desconto_altura"), m.desconto_altura)?;
            nao_negativa(o, &c("comprimento_desconto"), m.comprimento_desconto)?;
            match m.fixacao {
                FixacaoTrilho::Parafusos {
                    diametro,
                    profundidade,
                    distancia_pontas,
                    espacamento_maximo,
                } => {
                    positiva(o, &c("fixacao.diametro"), diametro)?;
                    nao_negativa(o, &c("fixacao.profundidade"), profundidade)?;
                    nao_negativa(o, &c("fixacao.distancia_pontas"), distancia_pontas)?;
                    positiva(o, &c("fixacao.espacamento_maximo"), espacamento_maximo)
                }
                FixacaoTrilho::Canal {
                    largura,
                    profundidade,
                } => {
                    positiva(o, &c("fixacao.largura"), largura)?;
                    nao_negativa(o, &c("fixacao.profundidade"), profundidade)
                }
            }
        }
        RegraFuracao::DobradicaDeLigacao(m) => {
            positiva(o, &c("diametro_caneco"), m.diametro_caneco)?;
            nao_negativa(o, &c("profundidade_caneco"), m.profundidade_caneco)?;
            nao_negativa(o, &c("distancia_caneco_borda"), m.distancia_caneco_borda)?;
            positiva(o, &c("diametro_furo_base"), m.diametro_furo_base)?;
            nao_negativa(o, &c("profundidade_furo_base"), m.profundidade_furo_base)?;
            nao_negativa(o, &c("distancia_base_borda"), m.distancia_base_borda)?;
            nao_negativa(
                o,
                &c("distancia_entre_furos_base"),
                m.distancia_entre_furos_base,
            )?;
            tabela_quantidade(o, &c("quantidade"), &m.quantidade)?;
            nao_negativa(o, &c("distancia_extremas"), m.distancia_extremas)
        }
        RegraFuracao::FerragemDeCanto(m) => {
            if m.furos == 0 {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: c("furos"),
                    minimo: 1.0,
                    maximo: f64::from(u8::MAX),
                });
            }
            nao_negativa(o, &c("largura_minima"), m.largura_minima)?;
            nao_negativa(o, &c("profundidade_minima"), m.profundidade_minima)?;
            nao_negativa(o, &c("altura_minima"), m.altura_minima)?;
            positiva(o, &c("diametro_furo"), m.diametro_furo)?;
            nao_negativa(o, &c("profundidade_furo"), m.profundidade_furo)?;
            nao_negativa(o, &c("distancia_lado"), m.distancia_lado)?;
            nao_negativa(o, &c("distancia_profundidade"), m.distancia_profundidade)?;
            nao_negativa(o, &c("distancia_entre_furos"), m.distancia_entre_furos)?;
            nao_negativa(o, &c("altura_primeiro_furo"), m.altura_primeiro_furo)
        }
        RegraFuracao::TuboCabideiro(m) => {
            nao_negativa(o, &c("comprimento_desconto"), m.comprimento_desconto)?;
            nao_negativa(o, &c("distancia_topo"), m.distancia_topo)?;
            positiva(o, &c("largura_secao"), m.largura_secao)?;
            positiva(o, &c("altura_secao"), m.altura_secao)?;
            positiva(
                o,
                &c("largura_maxima_sem_apoio"),
                m.largura_maxima_sem_apoio,
            )?;
            positiva(o, &c("profundidade_minima"), m.profundidade_minima)?;
            positiva(o, &c("altura_minima_livre"), m.altura_minima_livre)
        }
        RegraFuracao::SuporteCabideiro(m) => {
            if !(FUROS_MINIMOS_DO_SUPORTE_CABIDEIRO..=FUROS_MAXIMOS_DO_SUPORTE_CABIDEIRO)
                .contains(&m.furos)
            {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: c("furos"),
                    minimo: f64::from(FUROS_MINIMOS_DO_SUPORTE_CABIDEIRO),
                    maximo: f64::from(FUROS_MAXIMOS_DO_SUPORTE_CABIDEIRO),
                });
            }
            positiva(o, &c("diametro_furo"), m.diametro_furo)?;
            nao_negativa(o, &c("profundidade_furo"), m.profundidade_furo)?;
            nao_negativa(o, &c("distancia_entre_furos"), m.distancia_entre_furos)
        }
        RegraFuracao::SemUsinagem => Ok(()),
    }
}

/// Menor e maior quantidade de furos de um suporte de cabideiro (a regra tem um campo `u8`; o
/// limite só barra o erro de digitação).
const FUROS_MINIMOS_DO_SUPORTE_CABIDEIRO: u8 = 1;
const FUROS_MAXIMOS_DO_SUPORTE_CABIDEIRO: u8 = 8;

/// Maior distância do topo do cabideiro que o item aceita (1000 mm).
const DISTANCIA_DO_TOPO_MAXIMA_DO_CABIDEIRO: Medida = Medida::de_decimos(10_000);

/// Padrão construtivo inteiro: nenhuma medida negativa. Campos com o prefixo `padrao.`.
fn padrao(o: IdQualquer, p: &PadraoConstrutivo) -> R {
    let c = |nome: &str| format!("padrao.{nome}");
    if let Fundo::Rasgo {
        recuo,
        profundidade,
        folga_largura,
        folga_profundidade,
    } = p.fundo
    {
        nao_negativa(o, &c("fundo.recuo"), recuo)?;
        nao_negativa(o, &c("fundo.profundidade"), profundidade)?;
        nao_negativa(o, &c("fundo.folga_largura"), folga_largura)?;
        nao_negativa(o, &c("fundo.folga_profundidade"), folga_profundidade)?;
    }
    nao_negativa(o, &c("folgas.entre_portas"), p.folgas.entre_portas)?;
    nao_negativa(o, &c("folgas.borda_externa"), p.folgas.borda_externa)?;
    nao_negativa(o, &c("folgas.entre_gavetas"), p.folgas.entre_gavetas)?;
    nao_negativa(o, &c("recuo_prateleira"), p.recuo_prateleira)?;
    base(o, &c("base"), &p.base)?;
    nao_negativa(o, &c("largura_travessa"), p.largura_travessa)?;
    nao_negativa(o, &c("folga_de_encaixe"), p.folga_de_encaixe)?;
    if !(0.0..=REGUA_MAXIMA_MM).contains(&p.regua_de_canto.mm()) {
        return Err(Erro::ForaDaFaixa {
            objeto: o,
            campo: c("regua_de_canto"),
            minimo: 0.0,
            maximo: REGUA_MAXIMA_MM,
        });
    }
    if !(0.0..=REFORCO_DE_CANTO_MAXIMO_MM).contains(&p.reforco_de_canto.mm()) {
        return Err(Erro::ForaDaFaixa {
            objeto: o,
            campo: c("reforco_de_canto"),
            minimo: 0.0,
            maximo: REFORCO_DE_CANTO_MAXIMO_MM,
        });
    }
    nao_negativa(
        o,
        &c("correr.sobreposicao_folhas"),
        p.correr.sobreposicao_folhas,
    )?;
    nao_negativa(o, &c("correr.folga_lateral"), p.correr.folga_lateral)?;
    nao_negativa(o, &c("correr.folga_interior"), p.correr.folga_interior)?;
    if !(FOLHAS_MINIMAS..=FOLHAS_MAXIMAS).contains(&usize::from(p.correr.folhas_padrao)) {
        return Err(Erro::ForaDaFaixa {
            objeto: o,
            campo: c("correr.folhas_padrao"),
            minimo: f64::from(u8::try_from(FOLHAS_MINIMAS).unwrap_or(2)),
            maximo: f64::from(u8::try_from(FOLHAS_MAXIMAS).unwrap_or(6)),
        });
    }
    opcional_nao_negativa(
        o,
        &c("fita.desconta_a_partir_de"),
        p.fita.desconta_a_partir_de,
    )?;
    let l = &p.limites;
    nao_negativa(
        o,
        &c("limites.distancia_minima_furo_borda"),
        l.distancia_minima_furo_borda,
    )?;
    nao_negativa(
        o,
        &c("limites.sobra_minima_furo_borda"),
        l.sobra_minima_furo_borda,
    )?;
    for (i, v) in l.vao_maximo_prateleira.iter().enumerate() {
        let campo = c(&format!("limites.vao_maximo_prateleira[{i}]"));
        nao_negativa(o, &format!("{campo}.espessura"), v.espessura)?;
        nao_negativa(o, &format!("{campo}.vao_maximo"), v.vao_maximo)?;
    }
    nao_negativa(
        o,
        &c("limites.largura_maxima_porta"),
        l.largura_maxima_porta,
    )?;
    opcional_nao_negativa(o, &c("limites.medida_minima_peca"), l.medida_minima_peca)?;
    positiva(
        o,
        &c("limites.espessura_minima_chapa"),
        l.espessura_minima_chapa,
    )?;
    if l.espessura_maxima_chapa < l.espessura_minima_chapa {
        return Err(Erro::MaximoMenorQueMinimo {
            objeto: o,
            campo: c("limites.espessura_maxima_chapa"),
        });
    }
    nao_negativa(
        o,
        &c("puxador.distancia_da_borda"),
        p.puxador.distancia_da_borda,
    )?;
    opcional_nao_negativa(
        o,
        &c("puxador.altura_maxima_porta"),
        p.puxador.altura_maxima_porta,
    )?;
    nao_negativa(o, &c("prateleira.lateral"), p.prateleira.lateral)?;
    nao_negativa(o, &c("prateleira.fundo"), p.prateleira.fundo)?;
    let g = &p.gaveta;
    nao_negativa(o, &c("gaveta.recuo_baixo"), g.recuo_baixo)?;
    nao_negativa(o, &c("gaveta.recuo_cima"), g.recuo_cima)?;
    nao_negativa(o, &c("gaveta.folga_vao"), g.folga_vao)?;
    nao_negativa(o, &c("gaveta.altura_minima"), g.altura_minima)
}

/// Se a árvore de vãos passa de [`PROFUNDIDADE_MAXIMA_VAOS`] níveis (`nivel` é o nível de
/// `v`, a raiz é 1). Para de descer ao passar do limite.
fn vaos_fundos_demais(v: &Vao, nivel: usize) -> bool {
    if nivel > PROFUNDIDADE_MAXIMA_VAOS {
        return true;
    }
    match &v.conteudo {
        Conteudo::Livre(_) => false,
        Conteudo::Dividido { partes, .. } => {
            partes.iter().any(|p| vaos_fundos_demais(&p.vao, nivel + 1))
        }
    }
}

fn tamanho(objeto: IdQualquer, campo: &str, t: &Tamanho) -> R {
    match t {
        Tamanho::Fixo(m) => nao_negativa(objeto, campo, *m),
        Tamanho::Proporcao(_) => Ok(()),
    }
}

impl Validador<'_> {
    fn niveis(&self) -> R {
        for (id, n) in self.d.niveis.iter() {
            let o = IdQualquer::de(id);
            finito(o, "elevacao", n.elevacao)?;
            obra_positiva(o, "pe_direito", n.pe_direito)?;
            referencias(self.d, o, "etiquetas", &n.etiquetas)?;
        }
        Ok(())
    }

    fn comodos(&self) -> R {
        let d = self.d;
        for (id, c) in d.comodos.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "nivel", c.nivel)?;
            if let Some(ambiente) = c.ambiente {
                referencia(d, o, "ambiente", ambiente)?;
            }
            contorno(o, "contorno", &c.contorno)?;
            if let Some(pe) = c.pe_direito {
                obra_positiva(o, "pe_direito", pe)?;
            }
            referencias(d, o, "etiquetas", &c.etiquetas)?;
            medidas_travadas(o, &c.medidas_travadas)?;
        }
        Ok(())
    }

    fn pisos(&self) -> R {
        let d = self.d;
        for (id, p) in d.pisos.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "comodo", p.comodo)?;
            if let Some(m) = p.material {
                referencia(d, o, "material", m)?;
            }
            obra(o, "espessura", p.espessura)?;
            if let Some(pontos) = &p.contorno {
                contorno(o, "contorno", pontos)?;
            }
            referencias(d, o, "etiquetas", &p.etiquetas)?;
        }
        Ok(())
    }

    fn forros(&self) -> R {
        let d = self.d;
        for (id, f) in d.forros.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "comodo", f.comodo)?;
            if let Some(m) = f.material {
                referencia(d, o, "material", m)?;
            }
            obra_positiva(o, "altura", f.altura)?;
            obra(o, "espessura", f.espessura)?;
            if let Some(pontos) = &f.contorno {
                contorno(o, "contorno", pontos)?;
            }
            referencias(d, o, "etiquetas", &f.etiquetas)?;
            // O comodo e o nivel dele já foram conferidos (cômodos antes de forros).
            if let Some(pe_direito) = VistaProjeto::de(d).pe_direito_efetivo(f.comodo)
                && f.altura + f.espessura > pe_direito
            {
                return Err(Erro::ForroAcimaDoPeDireito {
                    objeto: o,
                    altura: f.altura,
                    espessura: f.espessura,
                    pe_direito,
                });
            }
        }
        Ok(())
    }

    fn coberturas(&self) -> R {
        let d = self.d;
        for (id, c) in d.coberturas.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "nivel", c.nivel)?;
            contorno(o, "contorno", &c.contorno)?;
            finito(o, "beiral", c.beiral)?;
            if !(0.0..=2000.0).contains(&c.beiral) {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: "beiral".into(),
                    minimo: 0.0,
                    maximo: 2000.0,
                });
            }
            if let Some(p) = c.platibanda {
                finito(o, "platibanda", p)?;
                if !(100.0..=3000.0).contains(&p) {
                    return Err(Erro::ForaDaFaixa {
                        objeto: o,
                        campo: "platibanda".into(),
                        minimo: 100.0,
                        maximo: 3000.0,
                    });
                }
            }
            if let Some(m) = c.material {
                referencia(d, o, "material", m)?;
            }
            let n = c.contorno.len();
            for (i, agua) in c.aguas.iter().enumerate() {
                let (a, b) = agua.aresta_baixa;
                let consecutivos = a < n && b < n && ((a + 1) % n == b || (b + 1) % n == a);
                if !consecutivos {
                    return Err(Erro::ArestaDeAguaInvalida {
                        objeto: o,
                        campo: format!("aguas[{i}].aresta_baixa"),
                        a,
                        b,
                        pontos: n,
                    });
                }
                if let Some(caimento) = agua.caimento {
                    let campo = format!("aguas[{i}].caimento");
                    finito(o, &campo, caimento)?;
                    if !(5.0..=100.0).contains(&caimento) {
                        return Err(Erro::ForaDaFaixa {
                            objeto: o,
                            campo,
                            minimo: 5.0,
                            maximo: 100.0,
                        });
                    }
                }
            }
            referencias(d, o, "etiquetas", &c.etiquetas)?;
        }
        Ok(())
    }

    fn escadas(&self) -> R {
        use crate::construcao::CaminhoDaEscada;
        let d = self.d;
        for (id, e) in d.escadas.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "nivel_saida", e.nivel_saida)?;
            referencia(d, o, "nivel_chegada", e.nivel_chegada)?;
            if e.nivel_saida == e.nivel_chegada {
                return Err(Erro::NiveisDaEscadaInvalidos {
                    objeto: o,
                    motivo: "o nível de chegada precisa ser diferente do nível de saída",
                });
            }
            if let (Some(saida), Some(chegada)) = (
                d.niveis.obter(e.nivel_saida),
                d.niveis.obter(e.nivel_chegada),
            ) && chegada.elevacao <= saida.elevacao
            {
                return Err(Erro::NiveisDaEscadaInvalidos {
                    objeto: o,
                    motivo: "o nível de chegada precisa estar acima do nível de saída",
                });
            }
            finito(o, "largura", e.largura)?;
            if !(600.0..=5000.0).contains(&e.largura) {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: "largura".into(),
                    minimo: 600.0,
                    maximo: 5000.0,
                });
            }
            if !(2..=60).contains(&e.degraus) {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: "degraus".into(),
                    minimo: 2.0,
                    maximo: 60.0,
                });
            }
            let validar_ponto = |campo: &str, p: PontoPlanta| -> R {
                finito(o, campo, p.x)?;
                finito(o, campo, p.y)?;
                if p.x.abs() > COORDENADA_MAXIMA || p.y.abs() > COORDENADA_MAXIMA {
                    return Err(Erro::CoordenadaForaDoLimite {
                        objeto: o,
                        campo: campo.into(),
                    });
                }
                Ok(())
            };
            match e.caminho {
                CaminhoDaEscada::Reta { inicio, fim } => {
                    validar_ponto("caminho.inicio", inicio)?;
                    validar_ponto("caminho.fim", fim)?;
                }
                CaminhoDaEscada::EmL {
                    inicio,
                    canto,
                    fim,
                    patamar,
                } => {
                    validar_ponto("caminho.inicio", inicio)?;
                    validar_ponto("caminho.canto", canto)?;
                    validar_ponto("caminho.fim", fim)?;
                    finito(o, "caminho.patamar", patamar)?;
                    if !(600.0..=5000.0).contains(&patamar) {
                        return Err(Erro::ForaDaFaixa {
                            objeto: o,
                            campo: "caminho.patamar".into(),
                            minimo: 600.0,
                            maximo: 5000.0,
                        });
                    }
                }
                CaminhoDaEscada::EmU {
                    inicio,
                    canto1,
                    canto2,
                    fim,
                    patamar,
                } => {
                    validar_ponto("caminho.inicio", inicio)?;
                    validar_ponto("caminho.canto1", canto1)?;
                    validar_ponto("caminho.canto2", canto2)?;
                    validar_ponto("caminho.fim", fim)?;
                    finito(o, "caminho.patamar", patamar)?;
                    if !(600.0..=5000.0).contains(&patamar) {
                        return Err(Erro::ForaDaFaixa {
                            objeto: o,
                            campo: "caminho.patamar".into(),
                            minimo: 600.0,
                            maximo: 5000.0,
                        });
                    }
                }
            }
            if e.caminho.comprimento_util() <= 1e-6 {
                return Err(Erro::CaminhoDaEscadaSemComprimento { objeto: o });
            }
            referencias(d, o, "etiquetas", &e.etiquetas)?;
        }
        Ok(())
    }

    fn ambientes(&self) -> R {
        let proximo = self.d.meta.proximo_codigo_ambiente;
        if proximo == 0 {
            return Err(Erro::ContadorDeAmbientesZerado);
        }
        let mut codigos: HashSet<u32> = HashSet::new();
        for (id, a) in self.d.ambientes.iter() {
            let o = IdQualquer::de(id);
            if a.codigo != 0 {
                if a.codigo >= proximo {
                    return Err(Erro::CodigoDeAmbienteForaDoContador {
                        ambiente: id,
                        codigo: a.codigo,
                        proximo,
                    });
                }
                if !codigos.insert(a.codigo) {
                    return Err(Erro::CodigoDeAmbienteRepetido {
                        ambiente: id,
                        codigo: a.codigo,
                    });
                }
            }
            obra(o, "pe_direito", a.pe_direito)?;
            if let Some(nivel) = a.nivel {
                referencia(self.d, o, "nivel", nivel)?;
            }
            referencias(self.d, o, "etiquetas", &a.etiquetas)?;
        }
        Ok(())
    }

    fn pilares(&self) -> R {
        let d = self.d;
        for (id, p) in d.pilares.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "nivel", p.nivel)?;
            if let Some(a) = p.ambiente {
                referencia(d, o, "ambiente", a)?;
            }
            if let Some(m) = p.material {
                referencia(d, o, "material", m)?;
            }
            match p.perfil {
                PerfilPilar::Retangular {
                    centro,
                    largura,
                    profundidade,
                    angulo_graus,
                } => {
                    finitos(o, "perfil.centro", &[centro.x, centro.y])?;
                    obra_positiva(o, "perfil.largura", largura)?;
                    obra_positiva(o, "perfil.profundidade", profundidade)?;
                    finito(o, "perfil.angulo_graus", angulo_graus)?;
                }
                PerfilPilar::Circular { centro, raio } => {
                    finitos(o, "perfil.centro", &[centro.x, centro.y])?;
                    obra_positiva(o, "perfil.raio", raio)?;
                }
            }
            finito(o, "elevacao_base", p.elevacao_base)?;
            obra_positiva(o, "altura", p.altura)?;
            referencias(d, o, "etiquetas", &p.etiquetas)?;
        }
        Ok(())
    }

    fn vigas(&self) -> R {
        let d = self.d;
        for (id, v) in d.vigas.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "nivel", v.nivel)?;
            if let Some(a) = v.ambiente {
                referencia(d, o, "ambiente", a)?;
            }
            if let Some(m) = v.material {
                referencia(d, o, "material", m)?;
            }
            finitos(o, "inicio", &[v.inicio.x, v.inicio.y])?;
            finitos(o, "fim", &[v.fim.x, v.fim.y])?;
            let comp = (v.fim.x - v.inicio.x).hypot(v.fim.y - v.inicio.y);
            obra_positiva(o, "comprimento", comp)?;
            obra_positiva(o, "largura", v.largura)?;
            obra_positiva(o, "altura", v.altura)?;
            finito(o, "elevacao_base", v.elevacao_base)?;
            referencias(d, o, "etiquetas", &v.etiquetas)?;
        }
        Ok(())
    }

    fn lajes(&self) -> R {
        let d = self.d;
        for (id, l) in d.lajes.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "nivel", l.nivel)?;
            if let Some(a) = l.ambiente {
                referencia(d, o, "ambiente", a)?;
            }
            if let Some(m) = l.material {
                referencia(d, o, "material", m)?;
            }
            contorno(o, "contorno", &l.contorno)?;
            for (i, ab) in l.aberturas.iter().enumerate() {
                contorno(o, &format!("aberturas[{i}]"), ab)?;
                if !poligono_contido_em(ab, &l.contorno) {
                    return Err(Erro::AberturaForaDaLaje {
                        objeto: o,
                        indice: i,
                    });
                }
            }
            // Sem teto de vãos aqui: abrir arquivo não recusa vão demais (R1). O teto da criação e
            // da edição do usuário vale em `Projeto::transacao`.
            aberturas_nao_se_sobrepoem(o, &l.aberturas)?;
            finito(o, "elevacao_topo", l.elevacao_topo)?;
            obra_positiva(o, "espessura", l.espessura)?;
            referencias(d, o, "etiquetas", &l.etiquetas)?;
        }
        Ok(())
    }

    fn paredes(&self) -> R {
        let d = self.d;
        for (id, p) in d.paredes.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "ambiente", p.ambiente)?;
            if let Some(nivel) = p.nivel {
                referencia(d, o, "nivel", nivel)?;
            }
            finitos(o, "inicio", &[p.inicio.x, p.inicio.y])?;
            finitos(o, "fim", &[p.fim.x, p.fim.y])?;
            obra(o, "espessura", p.espessura)?;
            obra(o, "altura", p.altura)?;
            if let Some(m) = p.material_face_esquerda {
                referencia(d, o, "material_face_esquerda", m)?;
            }
            if let Some(m) = p.material_face_direita {
                referencia(d, o, "material_face_direita", m)?;
            }
            referencias(d, o, "etiquetas", &p.etiquetas)?;
        }
        Ok(())
    }

    fn pontos(&self) -> R {
        let d = self.d;
        for (id, pt) in d.pontos.iter() {
            let o = IdQualquer::de(id);
            let pe_direito_max = match pt.apoio {
                ApoioDoPonto::Parede {
                    parede, posicao, ..
                } => {
                    referencia(d, o, "apoio.parede", parede)?;
                    finito(o, "apoio.posicao", posicao)?;
                    let Some(p) = d.paredes.obter(parede) else {
                        continue;
                    };
                    let comp = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y);
                    if !(0.0..=comp + 1e-6).contains(&posicao) {
                        return Err(Erro::ForaDaFaixa {
                            objeto: o,
                            campo: "apoio.posicao".to_owned(),
                            minimo: 0.0,
                            maximo: comp,
                        });
                    }
                    p.altura
                }
                ApoioDoPonto::Forro { comodo, ponto } | ApoioDoPonto::Piso { comodo, ponto } => {
                    referencia(d, o, "apoio.comodo", comodo)?;
                    finito(o, "apoio.ponto.x", ponto.x)?;
                    finito(o, "apoio.ponto.y", ponto.y)?;
                    let Some(c) = d.comodos.obter(comodo) else {
                        continue;
                    };
                    if !ponto_no_poligono(ponto, &c.contorno) {
                        return Err(Erro::TextoInvalido {
                            objeto: o,
                            campo: "apoio.ponto".to_owned(),
                            motivo: "está fora do contorno do cômodo",
                        });
                    }
                    c.pe_direito
                        .or_else(|| d.niveis.obter(c.nivel).map(|n| n.pe_direito))
                        .unwrap_or(10_000.0)
                }
            };
            if let Some(h) = pt.altura {
                finito(o, "altura", h)?;
                if !(0.0..=pe_direito_max + 1e-6).contains(&h) {
                    return Err(Erro::ForaDaFaixa {
                        objeto: o,
                        campo: "altura".to_owned(),
                        minimo: 0.0,
                        maximo: pe_direito_max,
                    });
                }
            }
            if let Some(circ) = &pt.circuito {
                texto(o, "circuito", circ, 64, false, false)?;
            }
            if let Some(w) = pt.potencia_w {
                na_faixa(o, "potencia_w", f64::from(w), 1.0, 100_000.0)?;
            }
            conferir_comandos(o, &pt.comandos)?;
            if !pt.cano.is_empty() {
                if !matches!(pt.apoio, ApoioDoPonto::Parede { .. }) {
                    return Err(Erro::TextoInvalido {
                        objeto: o,
                        campo: "cano".to_owned(),
                        motivo: "só ponto de parede tem caminho da tubulação",
                    });
                }
                if let Some(motivo) = motivo_de_cano_invalido(&pt.cano) {
                    return Err(Erro::TextoInvalido {
                        objeto: o,
                        campo: "cano".to_owned(),
                        motivo,
                    });
                }
            }
            texto(o, "observacao", &pt.observacao, 500, false, true)?;
            referencias(d, o, "etiquetas", &pt.etiquetas)?;
        }
        Ok(())
    }

    fn eletrodutos(&self) -> R {
        let d = self.d;
        let mut pares = BTreeSet::new();
        for (id, e) in d.eletrodutos.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "a", e.a)?;
            referencia(d, o, "b", e.b)?;
            if e.a == e.b {
                return Err(Erro::TextoInvalido {
                    objeto: o,
                    campo: "b".to_owned(),
                    motivo: "o eletroduto liga um ponto a ele mesmo",
                });
            }
            finito(o, "flecha", e.flecha)?;
            if e.flecha.abs() > 100_000.0 {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: "flecha".to_owned(),
                    minimo: -100_000.0,
                    maximo: 100_000.0,
                });
            }
            let par = if e.a < e.b { (e.a, e.b) } else { (e.b, e.a) };
            if !pares.insert(par) {
                return Err(Erro::TextoInvalido {
                    objeto: o,
                    campo: "b".to_owned(),
                    motivo: "já existe um eletroduto entre esses dois pontos",
                });
            }
        }
        Ok(())
    }

    fn aberturas(&self) -> R {
        let d = self.d;
        for (id, a) in d.aberturas.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "parede", a.parede)?;
            obra(o, "posicao", a.posicao)?;
            obra(o, "largura", a.largura)?;
            obra(o, "altura", a.altura)?;
            obra(o, "peitoril", a.peitoril)?;
            if let Some(det) = &a.detalhe {
                if !(1..=8).contains(&det.folhas) {
                    return Err(Erro::ForaDaFaixa {
                        objeto: o,
                        campo: "detalhe.folhas".to_owned(),
                        minimo: 1.0,
                        maximo: 8.0,
                    });
                }
                if let Some(mat) = det.material {
                    referencia(d, o, "detalhe.material", mat)?;
                }
                if let Some(cod) = &det.codigo {
                    texto(o, "detalhe.codigo", cod, 10, true, false)?;
                }
            }
            referencias(d, o, "etiquetas", &a.etiquetas)?;
        }
        Ok(())
    }

    fn moveis(&self) -> R {
        let d = self.d;
        let proximo = d.meta.proximo_numero_movel;
        if proximo == 0 {
            return Err(Erro::ContadorDeMoveisZerado);
        }
        let mut numeros: HashSet<u32> = HashSet::new();
        for (id, m) in d.moveis.iter() {
            let o = IdQualquer::de(id);
            if m.numero != 0 {
                if m.numero >= proximo {
                    return Err(Erro::NumeroDeMovelForaDoContador {
                        movel: id,
                        numero: m.numero,
                        proximo,
                    });
                }
                if !numeros.insert(m.numero) {
                    return Err(Erro::NumeroDeMovelRepetido {
                        movel: id,
                        numero: m.numero,
                    });
                }
            }
            if m.proximo_numero_peca == 0 {
                return Err(Erro::ContadorDePecasZerado { movel: id });
            }
            referencia(d, o, "ambiente", m.ambiente)?;
            transformacao(o, "posicao", &m.posicao)?;
            if let Some(parede) = m.encostado_em {
                referencia(d, o, "encostado_em", parede)?;
                if d.paredes
                    .obter(parede)
                    .is_some_and(|p| p.ambiente != m.ambiente)
                {
                    return Err(Erro::ParedeDeOutroAmbiente { movel: id, parede });
                }
            }
            referencias(d, o, "etiquetas", &m.etiquetas)?;
            if let Some(bancada) = &m.bancada {
                referencia(d, o, "bancada.material", bancada.material)?;
                obra_positiva(o, "bancada.espessura_mm", bancada.espessura_mm)?;
                obra(o, "bancada.avanco_frontal_mm", bancada.avanco_frontal_mm)?;
            }
            if let Some(receita) = &m.receita {
                self.receita(id, receita)
                    .map_err(|e| e.prefixar_campo("receita"))?;
            }
            for (i, ajuste) in m.ajustes.iter().enumerate() {
                self.ajuste(id, i, &ajuste.alvo, &ajuste.mudanca)
                    .map_err(|e| e.prefixar_campo(&format!("ajustes[{i}]")))?;
            }
        }
        Ok(())
    }

    /// Os cantos da receita: um por par de trechos vizinhos; em U, o do meio passa nos dois e
    /// os lados são diferentes (F2a); a régua fica entre 0 e [`REGUA_MAXIMA_MM`].
    fn cantos(&self, movel: Id<Movel>, r: &Receita) -> R {
        match motivo_de_canto_invalido(r.trechos.len(), &r.cantos) {
            Some(motivo) => Err(Erro::CantoInvalido { movel, motivo }),
            None => Ok(()),
        }
    }

    fn receita(&self, movel: Id<Movel>, r: &Receita) -> R {
        let d = self.d;
        let o = IdQualquer::de(movel);
        if r.trechos.is_empty() {
            return Err(Erro::SemTrechos { movel });
        }
        if r.trechos.len() > TRECHOS_MAXIMOS {
            return Err(Erro::TrechosDemais {
                movel,
                quantidade: r.trechos.len(),
                maximo: TRECHOS_MAXIMOS,
            });
        }
        for (i, t) in r.trechos.iter().enumerate() {
            self.caixa(o, &t.caixa)
                .map_err(|e| e.prefixar_campo(&format!("trechos[{i}]")))?;
        }
        self.cantos(movel, r)?;

        // Profundidade antes de qualquer outra descida pela árvore.
        if r.trechos.iter().any(|t| vaos_fundos_demais(&t.interior, 1)) {
            return Err(Erro::VaosProfundosDemais {
                movel,
                maximo: PROFUNDIDADE_MAXIMA_VAOS,
            });
        }

        // Nós: únicos no móvel inteiro e menores que o contador.
        let mut vistos = HashSet::new();
        for no in r.nos() {
            if !vistos.insert(no) {
                return Err(Erro::NoRepetido { movel, no });
            }
            if no >= r.proximo_no {
                return Err(Erro::NoForaDoContador {
                    movel,
                    no,
                    proximo_no: r.proximo_no,
                });
            }
        }
        let todos_os_vaos: BTreeSet<u32> = r.nos_de_vao().into_iter().collect();
        for (t, trecho) in r.trechos.iter().enumerate() {
            let prefixo = format!("trechos[{t}]");
            self.vao(o, &trecho.interior)
                .map_err(|e| e.prefixar_campo(&format!("{prefixo}.interior")))?;
            self.cabideiros(movel, &trecho.interior)
                .map_err(|e| e.prefixar_campo(&format!("{prefixo}.interior")))?;

            let vaos: BTreeSet<u32> = trecho.nos_de_vao().into_iter().collect();
            for (i, f) in trecho.frentes.iter().enumerate() {
                if let Some(no) = f.cobre.iter().find(|n| !vaos.contains(n)) {
                    return Err(if todos_os_vaos.contains(no) {
                        Erro::FrenteCobreVaoDeOutroTrecho {
                            movel,
                            frente: f.no,
                            no: *no,
                            trecho: t,
                        }
                    } else {
                        Erro::NoDeVaoInexistente {
                            movel,
                            frente: f.no,
                            no: *no,
                        }
                    });
                }
                let campo = |nome: &str| format!("{prefixo}.frentes[{i}].{nome}");
                if let Some(item) = f.dobradica {
                    referencia(d, o, &campo("dobradica"), item)?;
                }
                if let Some(item) = f.puxador {
                    referencia(d, o, &campo("puxador"), item)?;
                }
                if let Some(item) = f.pistao {
                    referencia(d, o, &campo("pistao"), item)?;
                }
                if let Some(item) = f.ligacao {
                    if f.tipo != TipoFrente::PortaDeCanto {
                        return Err(Erro::LigacaoForaDaPortaDeCanto {
                            movel,
                            frente: f.no,
                        });
                    }
                    referencia(d, o, &campo("ligacao"), item)?;
                }
                self.correr(movel, f, &campo)?;
            }
        }

        self.tamponamentos(movel, r)?;
        self.arremates(movel, r)?;

        let p = &r.padrao;
        for (nome, item) in [
            ("padrao.itens.minifix", p.itens.minifix),
            ("padrao.itens.cavilha", p.itens.cavilha),
            ("padrao.itens.parafuso", p.itens.parafuso),
            (
                "padrao.itens.suporte_prateleira",
                p.itens.suporte_prateleira,
            ),
            ("padrao.itens.tubo_cabideiro", p.itens.tubo_cabideiro),
            ("padrao.itens.suporte_cabideiro", p.itens.suporte_cabideiro),
        ] {
            if let Some(item) = item {
                referencia(d, o, nome, item)?;
            }
        }
        padrao(o, p)
    }

    /// Os tamponamentos dos trechos: o material, se dado, é chapa; o avanço fica entre 0 e
    /// [`AVANCO_FRONTAL_MAXIMO_MM`]; o lado marcado tem que ser permitido pela regra do modelo
    /// ([`recusa_do_tamponamento`]: canto, inferior fora de suspenso e altura no canto).
    fn tamponamentos(&self, movel: Id<Movel>, r: &Receita) -> R {
        let d = self.d;
        for (t, trecho) in r.trechos.iter().enumerate() {
            let o = IdQualquer::de(movel);
            for lado in LadoDoTamponamento::TODOS {
                let Some(tamp) = trecho.acabamentos.do_lado(lado) else {
                    continue;
                };
                if let Some(recusa) = recusa_do_tamponamento(r, t, lado) {
                    return Err(recusa.para_erro(movel));
                }
                let campo = format!("acabamentos.tamponamento[{}]", lado.indice());
                if let Some(m) = tamp.material {
                    material(d, o, &format!("{campo}.material"), m, TipoEsperado::Chapa)
                        .map_err(|e| e.prefixar_campo(&format!("trechos[{t}]")))?;
                }
                if let Some(avanco) = tamp.avanco_frontal {
                    na_faixa(
                        o,
                        &format!("{campo}.avanco_frontal"),
                        avanco.mm(),
                        0.0,
                        AVANCO_FRONTAL_MAXIMO_MM,
                    )
                    .map_err(|e| e.prefixar_campo(&format!("trechos[{t}]")))?;
                }
            }
        }
        Ok(())
    }

    /// Os arremates dos trechos: o lado marcado tem que ser permitido pela regra do modelo
    /// ([`recusa_do_arremate`]: lado de canto e superior do que passa com o que para mais alto); a
    /// folga fica entre o mínimo e o máximo do lado (300 mm lateral, 600 mm superior), a sobra
    /// até 50 mm e o retorno até 150 mm; o material, se dado, é chapa.
    fn arremates(&self, movel: Id<Movel>, r: &Receita) -> R {
        let d = self.d;
        let espessura_de = |id: Id<Material>| {
            d.materiais
                .obter(id)
                .filter(|m| m.e_chapa())
                .and_then(|m| m.espessura())
        };
        for (t, trecho) in r.trechos.iter().enumerate() {
            let o = IdQualquer::de(movel);
            for lado in LadoDoArremate::TODOS {
                let Some(arremate) = trecho.acabamentos.arremate_do_lado(lado) else {
                    continue;
                };
                if let Some(recusa) = recusa_do_arremate(r, t, lado, &espessura_de) {
                    return Err(recusa.para_erro(movel));
                }
                let campo = format!("acabamentos.arremate[{}]", lado.indice());
                let maxima_folga = if lado == LadoDoArremate::Superior {
                    FOLGA_MAXIMA_DO_ARREMATE_SUPERIOR_MM
                } else {
                    FOLGA_MAXIMA_DO_ARREMATE_LATERAL_MM
                };
                let em_trecho = |e: Erro| e.prefixar_campo(&format!("trechos[{t}]"));
                na_faixa(
                    o,
                    &format!("{campo}.folga"),
                    arremate.folga.mm(),
                    FOLGA_MINIMA_DO_ARREMATE_MM,
                    maxima_folga,
                )
                .map_err(em_trecho)?;
                if let Some(sobra) = arremate.sobra {
                    na_faixa(
                        o,
                        &format!("{campo}.sobra"),
                        sobra.mm(),
                        0.0,
                        SOBRA_MAXIMA_DO_ARREMATE_MM,
                    )
                    .map_err(em_trecho)?;
                }
                if let Some(retorno) = arremate.retorno {
                    na_faixa(
                        o,
                        &format!("{campo}.retorno"),
                        retorno.mm(),
                        0.0,
                        RETORNO_MAXIMO_DO_ARREMATE_MM,
                    )
                    .map_err(em_trecho)?;
                }
                if let Some(m) = arremate.material {
                    material(d, o, &format!("{campo}.material"), m, TipoEsperado::Chapa)
                        .map_err(em_trecho)?;
                }
            }
        }
        Ok(())
    }

    /// Os dados de correr de uma frente: só a frente `Correr` os tem, e precisa deles; de 2 a 6
    /// folhas; trilho e roldanas existem no projeto e têm a regra certa; sem dobradiça nem pistão.
    fn correr(
        &self,
        movel: Id<Movel>,
        f: &crate::receita::Frente,
        campo: &dyn Fn(&str) -> String,
    ) -> R {
        let o = IdQualquer::de(movel);
        let frente = f.no;
        match (f.tipo, &f.correr) {
            (TipoFrente::Correr, None) => Err(Erro::CorrerSemFolhas { movel, frente }),
            (TipoFrente::Correr, Some(c)) => {
                if !(FOLHAS_MINIMAS..=FOLHAS_MAXIMAS).contains(&c.larguras.len()) {
                    return Err(Erro::FolhasForaDoLimite {
                        movel,
                        frente,
                        quantidade: c.larguras.len(),
                        minimo: FOLHAS_MINIMAS,
                        maximo: FOLHAS_MAXIMAS,
                    });
                }
                for (campo_ferragem, presente) in [
                    ("dobradica", f.dobradica.is_some()),
                    ("pistao", f.pistao.is_some()),
                ] {
                    if presente {
                        return Err(Erro::FerragemDeAbrirEmCorrer {
                            movel,
                            frente,
                            campo: campo_ferragem.to_owned(),
                        });
                    }
                }
                for (i, t) in c.larguras.iter().enumerate() {
                    tamanho(o, &campo(&format!("correr.larguras[{i}]")), t)?;
                }
                if let Some(item) = c.trilho {
                    referencia(self.d, o, &campo("correr.trilho"), item)?;
                    self.regra_do_item_de_correr(movel, frente, "trilho", "trilho", item, |r| {
                        matches!(r, RegraFuracao::Trilho(_))
                    })?;
                }
                if let Some(item) = c.roldanas {
                    referencia(self.d, o, &campo("correr.roldanas"), item)?;
                    self.regra_do_item_de_correr(
                        movel,
                        frente,
                        "roldanas",
                        "sem usinagem",
                        item,
                        |r| matches!(r, RegraFuracao::SemUsinagem),
                    )?;
                }
                Ok(())
            }
            (_, Some(_)) => Err(Erro::FolhasEmFrenteQueNaoCorre { movel, frente }),
            (_, None) => Ok(()),
        }
    }

    /// O item de trilho ou de roldanas de uma frente de correr tem a regra de furação que o
    /// serviço dele pede (a referência já foi conferida).
    ///
    /// **Decisão (segunda revisão do PR E, N-c):** diferente da dobradiça, da corrediça, do
    /// puxador e do pistão de regra errada (que o motor só relata como pendência `RegraErrada`),
    /// o trilho e as roldanas de regra errada são recusados aqui, e como a desserialização do
    /// projeto valida, um arquivo assim **não abre** em vez de mostrar a pendência. O risco é
    /// baixo: nenhuma tela muda a regra de um item que o projeto já tem (`trazer_item_do_catalogo`
    /// só insere). Alinhar a dobradiça e as demais a este caminho (ou o contrário) fica para
    /// outro PR, para não misturar com esta correção.
    fn regra_do_item_de_correr(
        &self,
        movel: Id<Movel>,
        frente: u32,
        campo: &str,
        esperada: &'static str,
        item: Id<crate::catalogo::ItemFerragem>,
        serve: fn(&RegraFuracao) -> bool,
    ) -> R {
        match self.d.itens_ferragem.obter(item) {
            Some(i) if !serve(&i.regra) => Err(Erro::ItemDeCorrerDeOutraRegra {
                movel,
                frente,
                campo: campo.to_owned(),
                esperada,
            }),
            _ => Ok(()),
        }
    }

    /// Medidas e materiais da caixa de um trecho (os campos saem como `caixa.largura` etc.).
    fn caixa(&self, o: IdQualquer, c: &Caixa) -> R {
        let d = self.d;
        nao_negativa(o, "caixa.largura", c.largura)?;
        nao_negativa(o, "caixa.altura", c.altura)?;
        nao_negativa(o, "caixa.profundidade", c.profundidade)?;
        material(
            d,
            o,
            "caixa.material_caixa",
            c.material_caixa,
            TipoEsperado::Chapa,
        )?;
        material(
            d,
            o,
            "caixa.material_fundo",
            c.material_fundo,
            TipoEsperado::Chapa,
        )?;
        material(
            d,
            o,
            "caixa.material_frente",
            c.material_frente,
            TipoEsperado::Chapa,
        )?;
        fita_opcional(d, o, "caixa.material_fita_caixa", c.material_fita_caixa)?;
        fita_opcional(d, o, "caixa.material_fita_frente", c.material_fita_frente)?;
        if let Tampo::Travessas { largura } = c.tampo {
            nao_negativa(o, "caixa.tampo.largura", largura)?;
        }
        base(o, "caixa.base", &c.base)
    }

    fn vao(&self, o: IdQualquer, v: &Vao) -> R {
        match &v.conteudo {
            Conteudo::Livre(itens) => {
                for (i, item) in itens.iter().enumerate() {
                    self.item(o, item)
                        .map_err(|e| e.prefixar_campo(&format!("itens[{i}]")))?;
                }
            }
            Conteudo::Dividido { partes, .. } => {
                for (i, parte) in partes.iter().enumerate() {
                    let prefixo = format!("partes[{i}]");
                    tamanho(o, "tamanho", &parte.tamanho)
                        .map_err(|e| e.prefixar_campo(&prefixo))?;
                    self.vao(o, &parte.vao)
                        .map_err(|e| e.prefixar_campo(&format!("{prefixo}.vao")))?;
                }
            }
        }
        Ok(())
    }

    fn item(&self, o: IdQualquer, item: &Item) -> R {
        match item {
            Item::PrateleiraFixa { altura, .. } => tamanho(o, "altura", altura),
            Item::PrateleirasRegulaveis { recuo, .. } => nao_negativa(o, "recuo", *recuo),
            Item::FerragemDeCanto { item, .. } => referencia(self.d, o, "item", *item),
            Item::Gaveteiro {
                frentes,
                corredica,
                puxador,
                construcao,
                ..
            } => {
                for (i, t) in frentes.iter().enumerate() {
                    tamanho(o, &format!("frentes[{i}]"), t)?;
                }
                referencia(self.d, o, "corredica", *corredica)?;
                if let Some(item) = puxador {
                    referencia(self.d, o, "puxador", *item)?;
                }
                self.construcao_do_gaveteiro(o, construcao)
            }
            Item::Cabideiro {
                distancia_topo: Some(distancia),
                ..
            } => {
                if *distancia <= Medida::ZERO || *distancia > DISTANCIA_DO_TOPO_MAXIMA_DO_CABIDEIRO
                {
                    return Err(Erro::ForaDaFaixa {
                        objeto: o,
                        campo: "distancia_topo".to_owned(),
                        minimo: 0.0,
                        maximo: DISTANCIA_DO_TOPO_MAXIMA_DO_CABIDEIRO.mm(),
                    });
                }
                Ok(())
            }
            Item::Cabideiro { .. } => Ok(()),
        }
    }

    /// Os cabideiros de um vão e de seus sub-vãos: o tubo e o suporte existem no projeto e têm
    /// a regra que o serviço pede, e o vão do cabideiro não tem mais nenhum item (outro
    /// cabideiro incluído). O `campo` das pendências é o do vão (`trechos[t].interior…`).
    fn cabideiros(&self, movel: Id<Movel>, v: &Vao) -> R {
        match &v.conteudo {
            Conteudo::Livre(itens) => {
                for item in itens {
                    if let Item::Cabideiro {
                        no, tubo, suporte, ..
                    } = item
                    {
                        self.cabideiro(movel, *no, *tubo, *suporte, itens.len())?;
                    }
                }
                Ok(())
            }
            Conteudo::Dividido { partes, .. } => {
                for parte in partes {
                    self.cabideiros(movel, &parte.vao)?;
                }
                Ok(())
            }
        }
    }

    fn cabideiro(
        &self,
        movel: Id<Movel>,
        no: u32,
        tubo: Id<crate::catalogo::ItemFerragem>,
        suporte: Option<Id<crate::catalogo::ItemFerragem>>,
        quantos_itens_no_vao: usize,
    ) -> R {
        let o = IdQualquer::de(movel);
        if quantos_itens_no_vao > 1 {
            return Err(Erro::CabideiroComOutroItem { movel, no });
        }
        referencia(self.d, o, "tubo", tubo)?;
        self.regra_de_cabideiro(movel, no, "tubo", "tubo de cabideiro", tubo, |r| {
            matches!(r, RegraFuracao::TuboCabideiro(_))
        })?;
        if let Some(suporte) = suporte {
            referencia(self.d, o, "suporte", suporte)?;
            self.regra_de_cabideiro(movel, no, "suporte", "suporte de cabideiro", suporte, |r| {
                matches!(r, RegraFuracao::SuporteCabideiro(_))
            })?;
        }
        Ok(())
    }

    /// O item do tubo ou do suporte de um cabideiro tem a regra que o serviço dele pede (a
    /// referência já foi conferida). Recusa a receita inteira: o motor não tem como gerar nada
    /// com um tubo de outra regra.
    fn regra_de_cabideiro(
        &self,
        movel: Id<Movel>,
        no: u32,
        campo: &str,
        esperada: &'static str,
        item: Id<crate::catalogo::ItemFerragem>,
        serve: fn(&RegraFuracao) -> bool,
    ) -> R {
        match self.d.itens_ferragem.obter(item) {
            Some(i) if !serve(&i.regra) => Err(Erro::ItemDeCabideiroDeOutraRegra {
                movel,
                no,
                campo: campo.to_owned(),
                esperada,
            }),
            _ => Ok(()),
        }
    }

    /// Sobrescritas de um gaveteiro: medidas entre zero e
    /// [`MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO`], altura mínima maior que zero, materiais
    /// existentes e de chapa.
    fn construcao_do_gaveteiro(&self, o: IdQualquer, c: &ConstrucaoDoGaveteiro) -> R {
        let campo = |nome: &str| format!("construcao.{nome}");
        for (nome, id) in [
            ("material_caixa", c.material_caixa),
            ("material_fundo", c.material_fundo),
        ] {
            if let Some(id) = id {
                material(self.d, o, &campo(nome), id, TipoEsperado::Chapa)?;
            }
        }
        for (nome, valor) in [
            ("recuo_baixo", c.recuo_baixo),
            ("recuo_cima", c.recuo_cima),
            ("folga_vao", c.folga_vao),
            ("altura_minima", c.altura_minima),
            ("folga_entre_frentes", c.folga_entre_frentes),
            ("recuo_frontal", c.recuo_frontal),
        ] {
            let Some(valor) = valor else { continue };
            nao_negativa(o, &campo(nome), valor)?;
            if valor > MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: campo(nome),
                    minimo: 0.0,
                    maximo: MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO.mm(),
                });
            }
        }
        if let Some(h) = c.altura_minima {
            positiva(o, &campo("altura_minima"), h)?;
        }
        Ok(())
    }

    fn ajuste(&self, movel: Id<Movel>, indice: usize, alvo: &Alvo, mudanca: &Mudanca) -> R {
        let d = self.d;
        let o = IdQualquer::de(movel);
        let incompativel = |nome: &'static str, alvo: &'static str| {
            Err(Erro::AjusteIncompativel {
                movel,
                indice,
                mudanca: nome,
                alvo,
            })
        };
        match (alvo, mudanca) {
            (_, Mudanca::Deslocar { .. } | Mudanca::Suprimir | Mudanca::Nota(_)) => Ok(()),
            (Alvo::Chapa(_), Mudanca::Material(m)) => {
                material(d, o, "mudanca", *m, TipoEsperado::Chapa)
            }
            (Alvo::Chapa(_), Mudanca::Veio(_)) => Ok(()),
            (Alvo::Chapa(_), Mudanca::Fita { fita, .. }) => {
                fita_opcional(d, o, "mudanca.fita", *fita)
            }
            (Alvo::Chapa(_), Mudanca::Medida { valor, .. }) => match valor {
                Valor::Fixar(m) => nao_negativa(o, "mudanca.valor", *m),
                Valor::Somar(_) => Ok(()),
            },
            (Alvo::Chapa(_), Mudanca::UsinagemExtra(u)) => {
                if u.origem() != OrigemUsinagem::Manual {
                    return Err(Erro::UsinagemExtraNaoManual {
                        objeto: o,
                        campo: "mudanca.origem".to_owned(),
                    });
                }
                usinagem(d, o, u, None).map_err(|e| e.prefixar_campo("mudanca"))
            }
            (Alvo::Ferragem(_), Mudanca::TrocarItem(item)) => referencia(d, o, "mudanca", *item),
            (Alvo::Ferragem(_), Mudanca::Reposicionar(_)) => Ok(()),
            (Alvo::Ferragem(_), Mudanca::Material(_)) => incompativel("material", "ferragem"),
            (Alvo::Ferragem(_), Mudanca::Veio(_)) => incompativel("veio", "ferragem"),
            (Alvo::Ferragem(_), Mudanca::Fita { .. }) => incompativel("fita", "ferragem"),
            (Alvo::Ferragem(_), Mudanca::Medida { .. }) => incompativel("medida", "ferragem"),
            (Alvo::Ferragem(_), Mudanca::UsinagemExtra(_)) => {
                incompativel("usinagem extra", "ferragem")
            }
            (Alvo::Chapa(_), Mudanca::TrocarItem(_)) => incompativel("trocar item", "chapa"),
            (Alvo::Chapa(_), Mudanca::Reposicionar(_)) => incompativel("reposicionar", "chapa"),
        }
    }

    fn chapas(&self) -> R {
        let d = self.d;
        let mut chaves: HashSet<(Id<Movel>, &Chave)> = HashSet::new();
        let mut numeros: HashSet<(Id<Movel>, u32)> = HashSet::new();
        for (id, c) in d.chapas.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "movel", c.movel)?;
            if c.numero != 0 {
                // O móvel existe (a referência acabou de ser conferida).
                let proximo = d.moveis.obter(c.movel).map_or(1, |m| m.proximo_numero_peca);
                if c.numero >= proximo {
                    return Err(Erro::NumeroDePecaForaDoContador {
                        chapa: id,
                        numero: c.numero,
                        proximo,
                    });
                }
                if !numeros.insert((c.movel, c.numero)) {
                    return Err(Erro::NumeroDePecaRepetido {
                        chapa: id,
                        numero: c.numero,
                    });
                }
            }
            gerada_em_movel_com_receita(d, o, c.chave().is_some(), c.movel)?;
            if let Some(chave) = c.chave()
                && !chaves.insert((c.movel, chave))
            {
                return Err(Erro::ChaveRepetida {
                    movel: c.movel,
                    objeto: o,
                    chave: Alvo::Chapa(chave.clone()),
                });
            }
            nao_negativa(o, "comprimento", c.comprimento)?;
            nao_negativa(o, "largura", c.largura)?;
            nao_negativa(o, "espessura", c.espessura)?;
            material(d, o, "material", c.material, TipoEsperado::Chapa)?;
            for (borda, fita) in c.fitas.iter() {
                let campo = match borda {
                    crate::usinagem::Borda::C1 => "fitas.c1",
                    crate::usinagem::Borda::C2 => "fitas.c2",
                    crate::usinagem::Borda::L1 => "fitas.l1",
                    crate::usinagem::Borda::L2 => "fitas.l2",
                };
                fita_opcional(d, o, campo, fita)?;
            }
            for (i, u) in c.usinagens.iter().enumerate() {
                usinagem(d, o, u, Some(id))
                    .map_err(|e| e.prefixar_campo(&format!("usinagens[{i}]")))?;
            }
            transformacao(o, "posicao", &c.posicao)?;
            referencias(d, o, "etiquetas", &c.etiquetas)?;
        }
        Ok(())
    }

    fn ferragens(&self) -> R {
        let d = self.d;
        let mut chaves: HashSet<(Id<Movel>, &ChaveFerragem)> = HashSet::new();
        for (id, f) in d.ferragens.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "movel", f.movel)?;
            gerada_em_movel_com_receita(d, o, f.chave().is_some(), f.movel)?;
            referencia(d, o, "item", f.item)?;
            if let Some(chave) = f.chave()
                && !chaves.insert((f.movel, chave))
            {
                return Err(Erro::ChaveRepetida {
                    movel: f.movel,
                    objeto: o,
                    chave: Alvo::Ferragem(chave.clone()),
                });
            }
            referencias(d, o, "chapas", &f.chapas)?;
            if let Some(a) = f.afastamento {
                nao_negativa(o, "afastamento", a)?;
            }
            if let Some(c) = f.comprimento_nominal {
                nao_negativa(o, "comprimento_nominal", c)?;
            }
            referencias(d, o, "etiquetas", &f.etiquetas)?;
        }
        Ok(())
    }

    fn malhas(&self) -> R {
        let d = self.d;
        for (id, m) in d.malhas.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "ambiente", m.ambiente)?;
            referencia(d, o, "recurso", m.recurso)?;
            if let Some(orig) = m.recurso_original {
                referencia(d, o, "recurso_original", orig)?;
                if orig == m.recurso {
                    return Err(Erro::RecursoOriginalIgualAoRecurso { objeto: o });
                }
            }
            transformacao(o, "posicao", &m.posicao)?;
            if let Some(u) = m.mm_por_unidade {
                if !u.is_finite() {
                    return Err(Erro::NumeroInvalido {
                        objeto: o,
                        campo: "mm_por_unidade".to_owned(),
                    });
                }
                if !(MM_POR_UNIDADE_MINIMO..=MM_POR_UNIDADE_MAXIMO).contains(&u) {
                    return Err(Erro::ForaDaFaixa {
                        objeto: o,
                        campo: "mm_por_unidade".to_owned(),
                        minimo: MM_POR_UNIDADE_MINIMO,
                        maximo: MM_POR_UNIDADE_MAXIMO,
                    });
                }
            }
            partes_ocultas(o, m)?;
            quarentena_e_laudo(o, m)?;
            if let Some(receita) = &m.parametrico {
                receita_parametrica(o, receita)?;
            }
            if let Some(dicas) = &m.dicas {
                obra(o, "dicas.comprimento", dicas.comprimento)?;
                obra(o, "dicas.largura", dicas.largura)?;
                obra(o, "dicas.espessura", dicas.espessura)?;
            }
            referencias(d, o, "etiquetas", &m.etiquetas)?;
        }
        Ok(())
    }

    /// Os modelos livres: referências, posição, nome e formato em todos; o tamanho da geometria
    /// (elementos, bytes JSON) e a profundidade só nos tocados (ver [`ModeloLivreTocado`]). A
    /// geometria em si (se o núcleo a aceita) é do `modelo_livre`, não daqui.
    fn modelos_livres(&self) -> R {
        let d = self.d;
        // Com a soma conferida (transação que tocou geometria), cada objeto conta uma vez: o dos
        // tocados sai da própria conferência, e o dos outros entra só na soma.
        let conferir_soma = self.soma && self.livres.as_ref().is_some_and(|t| !t.is_empty());
        let mut total = 0usize;
        let mut depois_dos_tocados: HashMap<Id<ObjetoLivre>, usize> = HashMap::new();
        for (id, m) in d.modelos_livres.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "ambiente", m.ambiente)?;
            transformacao(o, "posicao", &m.posicao)?;
            texto(o, "nome", &m.nome, MAX_CARACTERES_DO_NOME, true, false)?;
            referencias(d, o, "etiquetas", &m.etiquetas)?;
            if m.geometria.formato != FORMATO_GEOMETRIA_LIVRE {
                return Err(Erro::FormatoDeGeometriaDesconhecido {
                    objeto: o,
                    formato: m.geometria.formato,
                    esperado: FORMATO_GEOMETRIA_LIVRE,
                });
            }
            if self.livres.as_ref().is_some_and(|t| !t.contains_key(&id)) {
                if conferir_soma {
                    total = total.saturating_add(m.geometria.bytes_json());
                }
                continue;
            }
            // Seção com o nome do cabeçalho (`formato`) ou valor simples que é objeto JSON: o
            // núcleo não a lê de volta igual (a leitura vira tabela), e o salvar recusaria.
            for (nome, secao) in &m.geometria.secoes {
                let objeto_como_valor =
                    matches!(secao, Secao::Valor(v) if v.texto().starts_with('{'));
                if nome == "formato" || objeto_como_valor {
                    return Err(Erro::SecaoDeGeometriaInvalida {
                        objeto: o,
                        secao: nome.clone(),
                    });
                }
            }
            let elementos = m.geometria.elementos();
            if elementos > MAX_ELEMENTOS_DO_MODELO_LIVRE {
                return Err(Erro::GeometriaComElementosDemais {
                    objeto: o,
                    quantidade: elementos,
                    maximo: MAX_ELEMENTOS_DO_MODELO_LIVRE,
                });
            }
            let bytes = m.geometria.bytes_json();
            if bytes > MAX_BYTES_DO_MODELO_LIVRE {
                return Err(Erro::GeometriaComBytesDemais {
                    objeto: o,
                    bytes,
                    maximo: MAX_BYTES_DO_MODELO_LIVRE,
                });
            }
            total = total.saturating_add(bytes);
            depois_dos_tocados.insert(id, bytes);
            if m.geometria.passa_da_profundidade() {
                return Err(Erro::GeometriaComProfundidadeDemais {
                    objeto: o,
                    maximo: MAX_PROFUNDIDADE_DO_MODELO_LIVRE,
                });
            }
        }
        if conferir_soma {
            self.soma_dos_modelos_livres(total, &depois_dos_tocados)?;
        }
        Ok(())
    }

    /// A soma dos bytes JSON de todos os modelos livres (`total`), na validação de uma transação que
    /// tocou geometria: recusa só se a transação **aumenta** a soma e ela passa de
    /// [`MAX_BYTES_DOS_MODELOS_LIVRES`]. `depois_dos_tocados` é o tamanho de cada tocado agora (o que
    /// some não está nele). Na validação completa (abrir) não há conta: um projeto que já passa do teto
    /// abre, e só não cresce mais.
    fn soma_dos_modelos_livres(
        &self,
        total: usize,
        depois_dos_tocados: &HashMap<Id<ObjetoLivre>, usize>,
    ) -> R {
        let Some(tocados) = self.livres.as_ref() else {
            return Ok(());
        };
        let mut aumento: i128 = 0;
        for (id, antes) in tocados {
            let depois = depois_dos_tocados.get(id).copied().unwrap_or(0);
            aumento += depois as i128 - *antes as i128;
        }
        if aumento > 0 && total > MAX_BYTES_DOS_MODELOS_LIVRES {
            return Err(Erro::SomaDeModelosLivresDemais {
                bytes: total,
                maximo: MAX_BYTES_DOS_MODELOS_LIVRES,
            });
        }
        Ok(())
    }

    fn materiais(&self) -> R {
        let d = self.d;
        for (id, m) in d.materiais.iter() {
            let o = IdQualquer::de(id);
            match &m.tipo {
                TipoMaterial::Chapa {
                    espessura,
                    comprimento,
                    largura,
                    refilo,
                    ..
                } => {
                    nao_negativa(o, "tipo.espessura", *espessura)?;
                    nao_negativa(o, "tipo.comprimento", *comprimento)?;
                    nao_negativa(o, "tipo.largura", *largura)?;
                    nao_negativa(o, "tipo.refilo", *refilo)?;
                }
                TipoMaterial::Fita {
                    largura, espessura, ..
                } => {
                    nao_negativa(o, "tipo.largura", *largura)?;
                    nao_negativa(o, "tipo.espessura", *espessura)?;
                }
                TipoMaterial::Outro => {}
            }
            if let Some(textura) = m.textura {
                imagem_do_material(d, o, "textura", textura)?;
            }
            if let Some(aparencia) = &m.aparencia {
                aparencia_do_material(o, aparencia)?;
                if let Some(mapas) = &aparencia.mapas {
                    if let Some(relevo) = mapas.relevo {
                        imagem_do_material(d, o, "aparencia.mapas.relevo", relevo)?;
                    }
                    if let Some(rugosidade) = mapas.rugosidade {
                        imagem_do_material(d, o, "aparencia.mapas.rugosidade", rugosidade)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn itens_ferragem(&self) -> R {
        for (id, item) in self.d.itens_ferragem.iter() {
            if item.pecas_por_unidade == 0 {
                return Err(Erro::PecasPorUnidadeZero {
                    objeto: IdQualquer::de(id),
                });
            }
            regra(IdQualquer::de(id), &item.regra)?;
            forma_da_ferragem(IdQualquer::de(id), &item.forma)?;
        }
        Ok(())
    }

    fn recursos(&self) -> R {
        let mut vistos: HashMap<&str, Id<crate::malha::Recurso>> = HashMap::new();
        for (id, r) in self.d.recursos.iter() {
            if let Some(primeiro) = vistos.insert(r.hash.as_str(), id) {
                return Err(Erro::RecursoRepetido {
                    objeto: IdQualquer::de(id),
                    igual_a: primeiro,
                });
            }
        }
        Ok(())
    }

    /// Vistas nomeadas (etapa 6A). As referências a parede, móvel, ambiente e nível **não** são
    /// conferidas de propósito: a vista cuja parede foi apagada sai vazia, com aviso, e volta a
    /// sair inteira se a parede voltar (desfazer). Ver o módulo `vista`.
    fn vistas(&self) -> R {
        let d = self.d;
        if d.vistas.len() > MAX_VISTAS {
            return Err(Erro::ListaGrandeDemais {
                objeto: IdQualquer::meta(),
                campo: "vistas".to_owned(),
                maximo: MAX_VISTAS,
            });
        }
        for (id, v) in d.vistas.iter() {
            let o = IdQualquer::de(id);
            texto(o, "nome", &v.nome, MAX_CARACTERES_DO_NOME, true, false)?;
            if let TipoDaVista::PaginacaoDePiso {
                largura_mm,
                altura_mm,
                ..
            } = &v.tipo
            {
                for (campo, medida) in [
                    ("tipo.largura_mm", largura_mm),
                    ("tipo.altura_mm", altura_mm),
                ] {
                    if !(medida.is_finite()
                        && (MODULO_MINIMO_MM..=MODULO_MAXIMO_MM).contains(medida))
                    {
                        return Err(Erro::NumeroInvalido {
                            objeto: o,
                            campo: campo.to_owned(),
                        });
                    }
                }
            }
            if let TipoDaVista::Corte { de, ate, .. } = &v.tipo {
                for (campo, p) in [("tipo.de", de), ("tipo.ate", ate)] {
                    finitos(o, campo, &[p.x, p.y])?;
                    if p.x.abs() > COORDENADA_MAXIMA || p.y.abs() > COORDENADA_MAXIMA {
                        return Err(Erro::CoordenadaForaDoLimite {
                            objeto: o,
                            campo: campo.to_owned(),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Pranchas (etapa 6A): nome, número único, formato, margens, carimbo.
    fn pranchas(&self) -> R {
        let d = self.d;
        if d.pranchas.len() > MAX_PRANCHAS {
            return Err(Erro::ListaGrandeDemais {
                objeto: IdQualquer::meta(),
                campo: "pranchas".to_owned(),
                maximo: MAX_PRANCHAS,
            });
        }
        let mut numeros: HashSet<u32> = HashSet::new();
        for (id, p) in d.pranchas.iter() {
            let o = IdQualquer::de(id);
            texto(o, "nome", &p.nome, MAX_CARACTERES_DO_NOME, true, false)?;
            if p.numero == 0 {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: "numero".to_owned(),
                    minimo: 1.0,
                    maximo: f64::from(u32::MAX),
                });
            }
            if !numeros.insert(p.numero) {
                return Err(Erro::ElementoRepetido {
                    objeto: o,
                    campo: "numero".to_owned(),
                });
            }
            formato_da_prancha(o, &p.formato)?;
            margens_da_prancha(o, p)?;
            carimbo(o, &p.carimbo)?;
            if let Some(penas) = &p.tabela_de_penas {
                texto(
                    o,
                    "tabela_de_penas",
                    penas,
                    MAX_CARACTERES_DO_NOME,
                    true,
                    false,
                )?;
            }
        }
        Ok(())
    }

    fn desenhos(&self) -> R {
        let d = self.d;
        let mut donos: HashMap<crate::apresentacao::DonoDesenho, Id<Desenho2D>> = HashMap::new();
        for (id, desenho) in d.desenhos.iter() {
            match desenho.dono {
                crate::apresentacao::DonoDesenho::Projeto => {}
                crate::apresentacao::DonoDesenho::Ambiente { ambiente } => {
                    referencia(d, IdQualquer::de(id), "dono.ambiente", ambiente)?;
                }
                crate::apresentacao::DonoDesenho::Vista { vista } => {
                    referencia(d, IdQualquer::de(id), "dono.vista", vista)?;
                    if let Some(primeiro) = donos.insert(desenho.dono, id) {
                        return Err(Erro::DonoComDesenhoRepetido {
                            desenho: id,
                            igual_a: primeiro,
                        });
                    }
                }
                crate::apresentacao::DonoDesenho::Prancha { prancha } => {
                    referencia(d, IdQualquer::de(id), "dono.prancha", prancha)?;
                    if let Some(primeiro) = donos.insert(desenho.dono, id) {
                        return Err(Erro::DonoComDesenhoRepetido {
                            desenho: id,
                            igual_a: primeiro,
                        });
                    }
                }
            }
            match &self.tocados {
                None => documento_2d(id, &desenho.documento)?,
                Some(tocados) => match tocados.get(&id) {
                    Some(Some(a)) => documento_incremental(id, &desenho.documento, &a.documento)?,
                    Some(None) => documento_2d(id, &desenho.documento)?,
                    None => {}
                },
            }
        }
        Ok(())
    }

    fn cenas(&self) -> R {
        let d = self.d;
        for (id, c) in d.cenas.iter() {
            let o = IdQualquer::de(id);
            if let Some(ambiente) = c.ambiente {
                referencia(d, o, "ambiente", ambiente)?;
            }
            referencias(d, o, "etiquetas_visiveis", &c.etiquetas_visiveis)?;
            let cam = &c.camera;
            finitos(o, "camera.posicao", &cam.posicao)?;
            finitos(o, "camera.alvo", &cam.alvo)?;
            finitos(o, "camera.cima", &cam.cima)?;
            let projecao = match cam.projecao {
                crate::apresentacao::Projecao::Perspectiva { campo_de_visao } => campo_de_visao,
                crate::apresentacao::Projecao::Ortogonal { altura } => altura,
            };
            finito(o, "camera.projecao", projecao)?;
        }
        Ok(())
    }

    fn avisos(&self) -> R {
        let d = self.d;
        for (id, a) in d.avisos_aceitos.iter() {
            let o = IdQualquer::de(id);
            for (i, r) in a.objetos.iter().enumerate() {
                let campo = format!("objetos[{i}]");
                match *r {
                    crate::aviso::RefObjeto::Chapa(c) => referencia(d, o, &campo, c)?,
                    crate::aviso::RefObjeto::Ferragem(f) => referencia(d, o, &campo, f)?,
                    crate::aviso::RefObjeto::Movel(m) => referencia(d, o, &campo, m)?,
                }
            }
        }
        Ok(())
    }
}

/// A camada atual: a `0` é `None`; senão tem de existir e não estar congelada (C5).
fn camada_atual_valida(id: Id<Desenho2D>, doc: &Documento2D) -> R {
    let Some(nome) = &doc.camada_atual else {
        return Ok(());
    };
    let invalida = |motivo| Erro::CamadaAtualInvalida {
        desenho: id,
        nome: nome.clone(),
        motivo,
    };
    if mesmo_nome(nome, "0") {
        return Err(invalida(MotivoCamadaAtual::ZeroExplicita));
    }
    match doc.camada(nome) {
        None => Err(invalida(MotivoCamadaAtual::Inexistente)),
        Some(c) if c.congelada => Err(invalida(MotivoCamadaAtual::Congelada)),
        Some(_) => Ok(()),
    }
}

/// Integridade do documento de um desenho 2D: números finitos (senão o JSON não volta),
/// identificadores de entidade únicos no desenho todo, e as referências por identificador (a
/// ponta de uma cota ligada, o contorno que recorta uma janela) apontando para uma entidade
/// da mesma lista (modelo ou a mesma folha), que é o que o DXF permite.
pub(crate) fn documento_2d(id: Id<Desenho2D>, doc: &Documento2D) -> R {
    if let Some(caminho) = doc.primeiro_numero_invalido() {
        return Err(Erro::NumeroInvalido {
            objeto: IdQualquer::de(id),
            campo: format!("documento.{caminho}"),
        });
    }
    camada_atual_valida(id, doc)?;
    let mut vistos: HashSet<Id<Entidade2D>> = HashSet::new();
    for lista in doc.listas() {
        for e in lista {
            if !vistos.insert(e.id) {
                return Err(Erro::EntidadeRepetida {
                    desenho: id,
                    entidade: e.id,
                });
            }
        }
    }
    let confere = |lista: &[Entidade2D], onde: String| -> R {
        let na_lista: HashSet<Id<Entidade2D>> = lista.iter().map(|e| e.id).collect();
        for (i, e) in lista.iter().enumerate() {
            let invalida = |campo: String, entidade| Erro::ReferenciaDeDesenhoInvalida {
                desenho: id,
                campo,
                entidade,
            };
            match &e.forma {
                Forma2D::Cota(c) => {
                    for (k, l) in c.ligacoes.iter().enumerate() {
                        if let Some(alvo) = l.entidade
                            && !na_lista.contains(&alvo)
                        {
                            return Err(invalida(
                                format!("documento.{onde}[{i}].ligacoes[{k}].entidade"),
                                alvo,
                            ));
                        }
                    }
                }
                Forma2D::Janela(j) => {
                    if let Some(alvo) = j.contorno
                        && !na_lista.contains(&alvo)
                    {
                        return Err(invalida(format!("documento.{onde}[{i}].contorno"), alvo));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    };
    confere(&doc.modelo, "modelo".to_owned())?;
    for (f, folha) in doc.folhas.iter().enumerate() {
        confere(&folha.entidades, format!("folhas[{f}].entidades"))?;
    }
    Ok(())
}

/// Chapa ou ferragem com chave (gerada pela receita) só em móvel que tem receita.
fn gerada_em_movel_com_receita(d: &Dados, o: IdQualquer, gerada: bool, movel: Id<Movel>) -> R {
    if gerada && d.moveis.obter(movel).is_some_and(|m| m.receita.is_none()) {
        Err(Erro::GeradaEmMovelLivre { objeto: o, movel })
    } else {
        Ok(())
    }
}

fn base(o: IdQualquer, campo: &str, b: &Base) -> R {
    match *b {
        Base::Pes {
            altura,
            recuo_rodape,
        } => {
            nao_negativa(o, &format!("{campo}.altura"), altura)?;
            nao_negativa(o, &format!("{campo}.recuo_rodape"), recuo_rodape)
        }
        Base::Rodape { altura, recuo } => {
            nao_negativa(o, &format!("{campo}.altura"), altura)?;
            nao_negativa(o, &format!("{campo}.recuo"), recuo)
        }
        Base::Chao | Base::Suspenso => Ok(()),
    }
}

// ---------------------------------------------------------------------------------------------
// Validação incremental do documento de um desenho 2D (etapa 4A).
//
// Parte da invariante de que o desenho **era válido antes** da transação (todo `Projeto` é) e
// confere só o que a diferença `dif` pode ter quebrado, com as mesmas regras e as mesmas
// mensagens de `documento_2d`:
//
// 1. números finitos: os campos soltos, as tabelas que mudaram e as entidades (e blocos) que
//    entraram ou mudaram;
// 2. a camada atual (barato: olha uma camada);
// 3. identificadores únicos: só as entidades **inseridas** podem repetir um `Id`; cada uma é
//    procurada no desenho todo (uma passada pelas listas, só quando há inserção);
// 4. referências (ligação de cota, contorno de janela) na mesma lista: as das entidades
//    inseridas ou alteradas, e as das que apontam para uma entidade removida da lista. O que
//    não mudou continua válido.
//
// Mover uma entidade que não é cota nem janela custa só o item 1 para ela e o item 2.
// ---------------------------------------------------------------------------------------------

/// O que uma lista de entidades ganhou e perdeu, com as posições na lista de depois.
struct MudancaDeLista<'a> {
    inseridas: Vec<(usize, &'a Entidade2D)>,
    alteradas: Vec<(usize, &'a Entidade2D)>,
    removidas: Vec<Id<Entidade2D>>,
}

impl<'a> MudancaDeLista<'a> {
    fn da_diferenca(d: &'a DiferencaLista<Entidade2D>) -> Self {
        MudancaDeLista {
            inseridas: d.inseridos.iter().map(|i| (i.em, &i.valor)).collect(),
            alteradas: d
                .alterados
                .iter()
                .map(|a| (a.em, &a.delta.depois))
                .collect(),
            removidas: d.removidos.iter().map(|r| r.valor.id).collect(),
        }
    }

    /// Uma lista que entrou inteira (bloco ou folha novos).
    fn lista_nova(lista: &'a [Entidade2D]) -> Self {
        MudancaDeLista {
            inseridas: lista.iter().enumerate().collect(),
            alteradas: Vec::new(),
            removidas: Vec::new(),
        }
    }

    /// As entidades inseridas e alteradas, na ordem da lista.
    fn novas(&self) -> Vec<(usize, &'a Entidade2D)> {
        let mut todas: Vec<_> = self
            .inseridas
            .iter()
            .chain(&self.alteradas)
            .copied()
            .collect();
        todas.sort_by_key(|x| x.0);
        todas
    }
}

/// Mudança de cada folha que entrou ou mudou, pela posição dela na lista de depois.
fn mudancas_das_folhas(
    d: &DiferencaLista<crate::desenho2d::Folha>,
) -> Vec<(usize, MudancaDeLista<'_>)> {
    let mut v: Vec<_> = d
        .inseridos
        .iter()
        .map(|i| (i.em, MudancaDeLista::lista_nova(&i.valor.entidades)))
        .chain(
            d.alterados
                .iter()
                .map(|a| (a.em, MudancaDeLista::da_diferenca(&a.delta.entidades))),
        )
        .collect();
    v.sort_by_key(|x| x.0);
    v
}

/// Mudança de cada bloco que entrou ou mudou: posição, se o ponto base é novo e as entidades.
fn mudancas_dos_blocos(
    d: &DiferencaLista<crate::desenho2d::Bloco>,
) -> Vec<(usize, bool, MudancaDeLista<'_>)> {
    let mut v: Vec<_> = d
        .inseridos
        .iter()
        .map(|i| (i.em, true, MudancaDeLista::lista_nova(&i.valor.entidades)))
        .chain(d.alterados.iter().map(|a| {
            (
                a.em,
                a.delta.ponto_base.is_some(),
                MudancaDeLista::da_diferenca(&a.delta.entidades),
            )
        }))
        .collect();
    v.sort_by_key(|x| x.0);
    v
}

/// Conjunto de identificadores de entidade: lista simples enquanto é pequeno (mais rápido que
/// o hash numa passada por 100 mil entidades), tabela hash quando cresce.
enum ConjuntoDeIds {
    Pequeno(Vec<Id<Entidade2D>>),
    Grande(HashSet<Id<Entidade2D>>),
}

impl ConjuntoDeIds {
    const LIMITE: usize = 8;

    fn de(ids: impl IntoIterator<Item = Id<Entidade2D>>) -> Self {
        let ids: Vec<_> = ids.into_iter().collect();
        if ids.len() <= Self::LIMITE {
            ConjuntoDeIds::Pequeno(ids)
        } else {
            ConjuntoDeIds::Grande(ids.into_iter().collect())
        }
    }

    fn contem(&self, id: Id<Entidade2D>) -> bool {
        match self {
            ConjuntoDeIds::Pequeno(v) => v.contains(&id),
            ConjuntoDeIds::Grande(h) => h.contains(&id),
        }
    }

    fn e_vazio(&self) -> bool {
        match self {
            ConjuntoDeIds::Pequeno(v) => v.is_empty(),
            ConjuntoDeIds::Grande(h) => h.is_empty(),
        }
    }
}

/// As referências por identificador de uma entidade: `(k, alvo)`, com `k` o índice da ligação
/// da cota (ou `usize::MAX` para o contorno da janela).
fn referencias_da_entidade(e: &Entidade2D) -> Vec<(usize, Id<Entidade2D>)> {
    match &e.forma {
        Forma2D::Cota(c) => c
            .ligacoes
            .iter()
            .enumerate()
            .filter_map(|(k, l)| l.entidade.map(|alvo| (k, alvo)))
            .collect(),
        Forma2D::Janela(j) => j
            .contorno
            .map(|alvo| (usize::MAX, alvo))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

/// Como [`documento_2d`], mas só o que a diferença `dif` (já aplicada em `doc`) pode ter
/// quebrado. Ver o comentário do bloco acima.
pub(crate) fn documento_incremental(
    id: Id<Desenho2D>,
    doc: &Documento2D,
    dif: &DiferencaDocumento,
) -> R {
    let modelo = MudancaDeLista::da_diferenca(&dif.modelo);
    let blocos = mudancas_dos_blocos(&dif.blocos);
    let folhas = mudancas_das_folhas(&dif.folhas);

    // 1. Números finitos, na mesma ordem de `primeiro_numero_invalido`.
    let invalido = (|| {
        if let Some(c) = doc.escalar_invalido() {
            return Some(c);
        }
        if !dif.tipos_linha.e_vazia()
            && let Some(c) = doc.tipo_linha_invalido()
        {
            return Some(c);
        }
        if !dif.estilos_texto.e_vazia()
            && let Some(c) = doc.estilo_texto_invalido()
        {
            return Some(c);
        }
        for (i, ponto_base_novo, m) in &blocos {
            if *ponto_base_novo && doc.blocos.get(*i).is_some_and(|b| !b.ponto_base.finito()) {
                return Some(format!("blocos[{i}].ponto_base"));
            }
            if let Some((j, _)) = m.novas().into_iter().find(|(_, e)| e.finito().is_some()) {
                return Some(format!("blocos[{i}].entidades[{j}]"));
            }
        }
        if let Some((j, _)) = modelo
            .novas()
            .into_iter()
            .find(|(_, e)| e.finito().is_some())
        {
            return Some(format!("modelo[{j}]"));
        }
        for (i, m) in &folhas {
            if let Some((j, _)) = m.novas().into_iter().find(|(_, e)| e.finito().is_some()) {
                return Some(format!("folhas[{i}].entidades[{j}]"));
            }
        }
        None
    })();
    if let Some(caminho) = invalido {
        return Err(Erro::NumeroInvalido {
            objeto: IdQualquer::de(id),
            campo: format!("documento.{caminho}"),
        });
    }

    // 2. A camada atual.
    camada_atual_valida(id, doc)?;

    // 3. Identificadores únicos: cada entidade inserida aparece uma vez só no desenho todo.
    let novos = ConjuntoDeIds::de(
        modelo
            .inseridas
            .iter()
            .map(|x| x.1.id)
            .chain(
                blocos
                    .iter()
                    .flat_map(|b| b.2.inseridas.iter().map(|x| x.1.id)),
            )
            .chain(
                folhas
                    .iter()
                    .flat_map(|f| f.1.inseridas.iter().map(|x| x.1.id)),
            ),
    );
    if !novos.e_vazio() {
        let mut vistos: HashSet<Id<Entidade2D>> = HashSet::new();
        for lista in doc.listas() {
            for e in lista {
                if novos.contem(e.id) && !vistos.insert(e.id) {
                    return Err(Erro::EntidadeRepetida {
                        desenho: id,
                        entidade: e.id,
                    });
                }
            }
        }
    }

    // 4. Referências na mesma lista.
    referencias_da_lista(id, &doc.modelo, "modelo", &modelo)?;
    for (f, m) in &folhas {
        if let Some(folha) = doc.folhas.get(*f) {
            referencias_da_lista(id, &folha.entidades, &format!("folhas[{f}].entidades"), m)?;
        }
    }
    Ok(())
}

/// As referências por identificador das entidades da lista apontam para uma entidade da mesma
/// lista? Confere as das entidades novas ou alteradas e as de quem apontava para uma removida.
fn referencias_da_lista(
    id: Id<Desenho2D>,
    lista: &[Entidade2D],
    onde: &str,
    mudanca: &MudancaDeLista<'_>,
) -> R {
    // (posição, k, alvo)
    let mut a_conferir: Vec<(usize, usize, Id<Entidade2D>)> = Vec::new();
    for (pos, e) in mudanca.novas() {
        for (k, alvo) in referencias_da_entidade(e) {
            a_conferir.push((pos, k, alvo));
        }
    }
    let removidas = ConjuntoDeIds::de(mudanca.removidas.iter().copied());
    if !removidas.e_vazio() {
        for (pos, e) in lista.iter().enumerate() {
            for (k, alvo) in referencias_da_entidade(e) {
                if removidas.contem(alvo) {
                    a_conferir.push((pos, k, alvo));
                }
            }
        }
    }
    if a_conferir.is_empty() {
        return Ok(());
    }
    // Quais alvos estão na lista.
    let alvos = ConjuntoDeIds::de(a_conferir.iter().map(|x| x.2));
    let mut presentes: HashSet<Id<Entidade2D>> = HashSet::new();
    for e in lista {
        if alvos.contem(e.id) {
            presentes.insert(e.id);
        }
    }
    a_conferir.sort_by_key(|x| (x.0, x.1));
    if let Some(&(pos, k, alvo)) = a_conferir.iter().find(|x| !presentes.contains(&x.2)) {
        let campo = if k == usize::MAX {
            format!("documento.{onde}[{pos}].contorno")
        } else {
            format!("documento.{onde}[{pos}].ligacoes[{k}].entidade")
        };
        return Err(Erro::ReferenciaDeDesenhoInvalida {
            desenho: id,
            campo,
            entidade: alvo,
        });
    }
    Ok(())
}

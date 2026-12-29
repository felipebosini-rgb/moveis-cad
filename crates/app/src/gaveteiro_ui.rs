//! O painel "Gaveteiro" da bandeja direita: o que ele mostra e o que cada controle faz.
//!
//! Toda a regra (valores efetivos e do padrão, medidas das caixas, recusas, desfazer) mora no
//! pacote `editor` (`Sessao::painel_do_gaveteiro` e as ações de `sessao/gaveteiro.rs`); aqui se
//! monta o **texto** a partir do [`PainelDoGaveteiro`] e se traduz cada clique numa chamada da
//! [`Sessao`]. Cada controle é uma ação (um passo de desfazer). O que não toca na janela fica em
//! funções puras, com teste; o espelho na interface está no fim do arquivo.
//!
//! # Como abre
//!
//! O painel guarda **qual** gaveteiro mostra ([`GaveteiroRef`]) e toma o lugar dos painéis da
//! peça e do móvel até fechar (Esc ou "Fechar"). Três caminhos o abrem:
//!
//! 1. o duplo clique numa frente ou peça de gaveta na elevação de edição
//!    ([`crate::edicao_movel_ui::EstadoDaElevacao::gaveteiro_pedido`]);
//! 2. o botão "Medidas da gaveta…" do painel da peça, quando a seleção é de um gaveteiro só;
//! 3. o botão da linha do gaveteiro no painel do móvel ([`crate::movel_ui::Acao::AbrirGaveteiro`]).
//!
//! Ele se fecha sozinho quando o gaveteiro some (desfazer, remover) ou a seleção sai do móvel.
//!
//! # A prévia 3D
//!
//! Uma imagem pequena, desenhada fora da janela por um `Renderizador` do `vista3d` que usa o
//! **mesmo dispositivo wgpu** do Slint (o da importação faz igual): só as peças do gaveteiro,
//! vistas de frente, da direita e de cima, com a gaveta de cima **puxada**
//! ([`FRACAO_PUXADA`] do comprimento da corrediça) **só na prévia**; nada disso toca no projeto.
//! O caminho de dados ([`previa`]) é puro e testado sem GPU; sem GPU a janela diz "prévia
//! indisponível".

use std::sync::Arc;

use catalogo::CatalogoDaEmpresa;
use editor::{
    GaveteiroRef, MaterialDaGaveta, MedidaDoGaveteiro, PainelDoGaveteiro, QualSobrescrita,
    ResultadoDoGaveteiro, Sessao, movel::MaterialDoMovel,
};
use modelo::{Id, ItemFerragem, Material, Medida, Movel, Papel, Projeto, RegraFuracao, Tamanho};
use vista3d::{CameraVista, CenaVista, ReferenciaObjeto, camera_isometrica_para};

use crate::formato;
use crate::movel_ui::{self, Acao, detalhe_da_gaveta, medida_em_mm};

/// Quantas opções de material cada lista mostra (as obrigatórias, o material efetivo e o do
/// padrão, sempre aparecem).
const MAXIMO_DE_MATERIAIS: usize = 12;
/// Quantas ferragens cada lista mostra (a escolhida sempre aparece).
const MAXIMO_DE_FERRAGENS: usize = 12;

/// A fração do comprimento da corrediça que a gaveta de cima aparece puxada na prévia.
pub const FRACAO_PUXADA: f64 = 0.6;

// ------------------------------------------------------------------------------------------
// Os textos do painel.
// ------------------------------------------------------------------------------------------

/// De onde vem a ferragem de uma opção das listas de corrediça e puxador.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrigemDaFerragem {
    /// "Sem puxador".
    Nenhum,
    /// Um item que o projeto já tem.
    Projeto(Id<ItemFerragem>),
    /// Um item do catálogo da empresa que ainda não está no projeto (a escolha o traz).
    Catalogo(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcaoDeFerragem {
    pub texto: String,
    pub detalhe: String,
    pub ativo: bool,
    pub origem: OrigemDaFerragem,
}

/// As ferragens que servem (`serve`: a regra de furação certa) como opções: as do projeto e,
/// depois, as do catálogo que o projeto ainda não tem (mesmo código). Em ordem de nome. A atual
/// vem marcada. Com `com_nenhum`, a primeira opção é "Sem puxador".
pub fn opcoes_de_ferragem(
    projeto: &Projeto,
    catalogo: &CatalogoDaEmpresa,
    serve: fn(&RegraFuracao) -> bool,
    atual: Option<Id<ItemFerragem>>,
    com_nenhum: bool,
) -> Vec<OpcaoDeFerragem> {
    let mut do_projeto: Vec<(&ItemFerragem, Id<ItemFerragem>)> = projeto
        .itens_ferragem()
        .iter()
        .filter(|(_, i)| serve(&i.regra))
        .map(|(id, i)| (i, id))
        .collect();
    do_projeto.sort_by_cached_key(|(i, id)| (i.nome.to_lowercase(), i.codigo.clone(), *id));
    let mut do_catalogo: Vec<&ItemFerragem> = catalogo
        .itens
        .iter()
        .filter(|i| serve(&i.regra))
        .filter(|i| !do_projeto.iter().any(|(p, _)| p.codigo == i.codigo))
        .collect();
    do_catalogo.sort_by_cached_key(|i| (i.nome.to_lowercase(), i.codigo.clone()));

    let mut opcoes = Vec::new();
    if com_nenhum {
        opcoes.push(OpcaoDeFerragem {
            texto: "Sem puxador".into(),
            detalhe: String::new(),
            ativo: atual.is_none(),
            origem: OrigemDaFerragem::Nenhum,
        });
    }
    opcoes.extend(do_projeto.into_iter().map(|(i, id)| OpcaoDeFerragem {
        texto: i.nome.clone(),
        detalhe: i.codigo.clone(),
        ativo: atual == Some(id),
        origem: OrigemDaFerragem::Projeto(id),
    }));
    opcoes.extend(do_catalogo.into_iter().map(|i| OpcaoDeFerragem {
        texto: i.nome.clone(),
        detalhe: format!("{} · catálogo", i.codigo),
        ativo: false,
        origem: OrigemDaFerragem::Catalogo(i.codigo.clone()),
    }));
    // Passa do máximo: ficam as primeiras e a atual.
    if opcoes.len() > MAXIMO_DE_FERRAGENS {
        let atual_i = opcoes.iter().position(|o| o.ativo);
        let mut i = 0;
        opcoes.retain(|o| {
            i += 1;
            i <= MAXIMO_DE_FERRAGENS || (o.ativo && atual_i.is_some())
        });
    }
    opcoes
}

fn e_corredica(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::CorredicaTelescopica(_))
}

fn e_puxador(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Puxador(_))
}

/// As opções de corrediça do painel.
pub fn opcoes_de_corredica(
    projeto: &Projeto,
    catalogo: &CatalogoDaEmpresa,
    painel: &PainelDoGaveteiro,
) -> Vec<OpcaoDeFerragem> {
    opcoes_de_ferragem(
        projeto,
        catalogo,
        e_corredica,
        Some(painel.corredica),
        false,
    )
}

/// As opções de puxador do painel (a primeira é "Sem puxador").
pub fn opcoes_de_puxador(
    projeto: &Projeto,
    catalogo: &CatalogoDaEmpresa,
    painel: &PainelDoGaveteiro,
) -> Vec<OpcaoDeFerragem> {
    opcoes_de_ferragem(projeto, catalogo, e_puxador, painel.puxador, true)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcaoDeMaterial {
    pub texto: String,
    pub detalhe: String,
    pub ativo: bool,
}

/// Os materiais que a lista da caixa (ou do fundo) mostra, em ordem de nome: o efetivo e o do
/// padrão sempre aparecem, e o resto completa até [`MAXIMO_DE_MATERIAIS`]. O índice de cada
/// opção da tela é a posição **nesta lista** ([`escolher_material`] usa a mesma conta).
pub fn materiais_mostrados(
    painel: &PainelDoGaveteiro,
    qual: MaterialDaGaveta,
) -> Vec<&MaterialDoMovel> {
    let item = &painel.materiais_da_gaveta[indice_do_material(qual)];
    let obrigatorio = |id: Id<Material>| item.efetivo.id == id || item.do_padrao.id == id;
    let mut escolhidos: Vec<bool> = painel.materiais.iter().map(|m| obrigatorio(m.id)).collect();
    let mut vagas = MAXIMO_DE_MATERIAIS.saturating_sub(escolhidos.iter().filter(|e| **e).count());
    for e in escolhidos.iter_mut().filter(|e| !**e) {
        if vagas == 0 {
            break;
        }
        *e = true;
        vagas -= 1;
    }
    painel
        .materiais
        .iter()
        .zip(escolhidos)
        .filter_map(|(m, e)| e.then_some(m))
        .collect()
}

const fn indice_do_material(qual: MaterialDaGaveta) -> usize {
    match qual {
        MaterialDaGaveta::Caixa => 0,
        MaterialDaGaveta::Fundo => 1,
    }
}

/// Os dois materiais, na ordem da tela.
pub const MATERIAIS: [MaterialDaGaveta; 2] = [MaterialDaGaveta::Caixa, MaterialDaGaveta::Fundo];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialDaTela {
    pub rotulo: &'static str,
    pub atual: String,
    /// "padrão do trecho: MDF Branco 6 mm".
    pub padrao: String,
    pub sobrescrito: bool,
    pub opcoes: Vec<OpcaoDeMaterial>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CampoDaTela {
    pub rotulo: &'static str,
    pub dica: &'static str,
    /// O valor que o motor usa, como se digita.
    pub valor: String,
    /// "padrão do móvel: 20 mm".
    pub padrao: String,
    pub sobrescrito: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrenteDaTela {
    pub rotulo: String,
    pub valor: String,
    pub detalhe: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDeMedidas {
    pub gaveta: String,
    pub largura: String,
    pub altura: String,
    pub comprimento: String,
    /// "15 / 6": a espessura da lateral e a do fundo.
    pub espessuras: String,
}

/// O painel como a tela o desenha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextosDoGaveteiro {
    pub titulo: String,
    pub quantidade: String,
    pub dica_da_quantidade: String,
    pub frentes: Vec<FrenteDaTela>,
    pub corredicas: Vec<OpcaoDeFerragem>,
    pub puxadores: Vec<OpcaoDeFerragem>,
    pub materiais: [MaterialDaTela; 2],
    pub campos: Vec<CampoDaTela>,
    pub tem_sobrescrita: bool,
    pub tabela: Vec<LinhaDeMedidas>,
    pub corredica_comprimento: String,
    pub avisos: Vec<String>,
}

fn medida_com_unidade(m: Medida) -> String {
    format!("{} mm", formato::mm(m.mm()))
}

/// O texto do material para "padrão do trecho: ...".
fn material_em_texto(m: &MaterialDoMovel) -> String {
    match m.espessura_mm {
        Some(e) => format!("{} · {} mm", m.nome, formato::mm(e)),
        None => m.nome.clone(),
    }
}

/// Os textos do painel a partir dos dados do editor. `geradas` são as alturas das frentes que o
/// motor gerou (para o campo avisar quando a peça saiu com outra medida da pedida).
pub fn textos(
    painel: &PainelDoGaveteiro,
    geradas: &[Option<Medida>],
    corredicas: Vec<OpcaoDeFerragem>,
    puxadores: Vec<OpcaoDeFerragem>,
) -> TextosDoGaveteiro {
    let frentes = painel
        .alturas
        .iter()
        .enumerate()
        .map(|(i, altura)| FrenteDaTela {
            rotulo: format!("Altura da gaveta {}", i + 1),
            valor: match altura {
                Tamanho::Fixo(m) => medida_em_mm(*m),
                Tamanho::Proporcao(p) => format!("{p}x"),
            },
            detalhe: detalhe_da_gaveta(altura, geradas.get(i).copied().flatten()),
        })
        .collect();
    let materiais = MATERIAIS.map(|qual| {
        let m = &painel.materiais_da_gaveta[indice_do_material(qual)];
        MaterialDaTela {
            rotulo: match qual {
                MaterialDaGaveta::Caixa => "Caixa (laterais, contrafrente e traseira)",
                MaterialDaGaveta::Fundo => "Fundo",
            },
            atual: material_em_texto(&m.efetivo),
            padrao: format!("padrão do trecho: {}", material_em_texto(&m.do_padrao)),
            sobrescrito: m.sobrescrito,
            opcoes: materiais_mostrados(painel, qual)
                .into_iter()
                .map(|o| OpcaoDeMaterial {
                    texto: o.nome.clone(),
                    detalhe: o
                        .espessura_mm
                        .map_or_else(String::new, |e| format!("{} mm", formato::mm(e))),
                    ativo: o.id == m.efetivo.id,
                })
                .collect(),
        }
    });
    let campos = painel
        .campos
        .iter()
        .map(|c| CampoDaTela {
            rotulo: nome_do_campo(c.qual),
            dica: c.qual.dica(),
            valor: medida_em_mm(c.valor_efetivo),
            padrao: format!("padrão: {}", medida_com_unidade(c.valor_do_padrao)),
            sobrescrito: c.sobrescrito,
        })
        .collect();
    let tabela = painel
        .gavetas
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let gaveta = format!("Gaveta {}", i + 1);
            match g {
                Some(g) => LinhaDeMedidas {
                    gaveta,
                    largura: formato::mm(g.largura_externa.mm()),
                    altura: formato::mm(g.altura_lateral.mm()),
                    comprimento: formato::mm(g.comprimento.mm()),
                    espessuras: format!(
                        "{} / {}",
                        formato::mm(g.espessura_lateral.mm()),
                        formato::mm(g.espessura_fundo.mm())
                    ),
                },
                None => LinhaDeMedidas {
                    gaveta,
                    largura: "sem caixa".into(),
                    altura: "–".into(),
                    comprimento: "–".into(),
                    espessuras: "–".into(),
                },
            }
        })
        .collect();
    let n = painel.quantidade;
    TextosDoGaveteiro {
        titulo: painel.titulo.clone(),
        quantidade: n.to_string(),
        dica_da_quantidade: "1 a 12. Mudar a quantidade refaz as frentes com alturas iguais; \
                             a altura de cada gaveta pode ser mm ou proporção (ex. 2x)."
            .to_owned(),
        frentes,
        corredicas,
        puxadores,
        materiais,
        campos,
        tem_sobrescrita: painel.tem_sobrescrita,
        tabela,
        corredica_comprimento: match painel.corredica_comprimento {
            Some(c) => format!("Corrediça de {} (a de cada gaveta).", medida_com_unidade(c)),
            None => "Corrediça: o motor não a colocou (veja os avisos).".to_owned(),
        },
        avisos: painel.avisos.clone(),
    }
}

/// O rótulo do campo na tela: o nome da medida com a inicial maiúscula.
fn nome_do_campo(qual: MedidaDoGaveteiro) -> &'static str {
    match qual {
        MedidaDoGaveteiro::RecuoBaixo => "Recuo de baixo",
        MedidaDoGaveteiro::RecuoCima => "Recuo de cima",
        MedidaDoGaveteiro::FolgaDoVao => "Folga do vão",
        MedidaDoGaveteiro::AlturaMinima => "Altura mínima da caixa",
        MedidaDoGaveteiro::FolgaEntreFrentes => "Folga entre as frentes",
        MedidaDoGaveteiro::RecuoFrontal => "Recuo frontal",
    }
}

// ------------------------------------------------------------------------------------------
// As ações do painel (cada uma, um passo de desfazer).
// ------------------------------------------------------------------------------------------

fn pendencias(r: ResultadoDoGaveteiro) -> Vec<String> {
    r.resultado
        .pendencias()
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Enter no campo "Quantidade": de 1 a 12.
pub fn mudar_quantidade(
    sessao: &mut Sessao,
    g: GaveteiroRef,
    texto: &str,
) -> Result<Vec<String>, String> {
    let gavetas = texto
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|n| (1..=12).contains(n))
        .ok_or("Informe um número inteiro de 1 a 12.")?;
    sessao
        .mudar_quantidade_do_gaveteiro(g, gavetas)
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// Enter na altura da frente de número `indice`: mm ou proporção ("2x"), como no painel do móvel
/// (a mesma regra e a mesma edição).
pub fn mudar_altura_da_frente(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    g: GaveteiroRef,
    vao: u32,
    indice: usize,
    texto: &str,
) -> Result<Vec<String>, String> {
    let acao = Acao::AlturaFrenteGaveta {
        vao,
        item: g.item,
        indice,
    };
    movel_ui::executar_campo(sessao, catalogo, g.movel, &acao, texto)
}

/// Enter num campo de medida (o `indice` é a posição em [`MedidaDoGaveteiro::TODAS`]).
pub fn aplicar_campo(
    sessao: &mut Sessao,
    g: GaveteiroRef,
    indice: usize,
    texto: &str,
) -> Result<Vec<String>, String> {
    let qual = *MedidaDoGaveteiro::TODAS
        .get(indice)
        .ok_or("Esse campo não existe.")?;
    sessao
        .aplicar_campo_do_gaveteiro(g, qual, texto)
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// O botão "padrão" de um campo de medida.
pub fn campo_ao_padrao(
    sessao: &mut Sessao,
    g: GaveteiroRef,
    indice: usize,
) -> Result<Vec<String>, String> {
    let qual = *MedidaDoGaveteiro::TODAS
        .get(indice)
        .ok_or("Esse campo não existe.")?;
    sessao
        .voltar_ao_padrao_do_gaveteiro(g, Some(QualSobrescrita::Medida(qual)))
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// O botão "padrão" de um dos materiais (0 caixa, 1 fundo).
pub fn material_ao_padrao(
    sessao: &mut Sessao,
    g: GaveteiroRef,
    qual: usize,
) -> Result<Vec<String>, String> {
    let qual = *MATERIAIS.get(qual).ok_or("Esse material não existe.")?;
    sessao
        .voltar_ao_padrao_do_gaveteiro(g, Some(QualSobrescrita::Material(qual)))
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// "Voltar tudo ao padrão".
pub fn tudo_ao_padrao(sessao: &mut Sessao, g: GaveteiroRef) -> Result<Vec<String>, String> {
    sessao
        .voltar_ao_padrao_do_gaveteiro(g, None)
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// Escolhe o material da caixa (`qual` 0) ou do fundo (1): o `indice` é o da lista mostrada.
pub fn escolher_material(
    sessao: &mut Sessao,
    g: GaveteiroRef,
    painel: &PainelDoGaveteiro,
    qual: usize,
    indice: usize,
) -> Result<Vec<String>, String> {
    let qual = *MATERIAIS.get(qual).ok_or("Esse material não existe.")?;
    let id = materiais_mostrados(painel, qual)
        .get(indice)
        .map(|m| m.id)
        .ok_or("Esse material não vale mais; tente de novo.")?;
    sessao
        .trocar_material_da_gaveta(g, qual, id)
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// O item de ferragem da opção, trazendo-o do catálogo se for de lá.
pub(crate) fn ferragem_da_opcao(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    origem: &OrigemDaFerragem,
) -> Result<Option<Id<ItemFerragem>>, String> {
    match origem {
        OrigemDaFerragem::Nenhum => Ok(None),
        OrigemDaFerragem::Projeto(id) => Ok(Some(*id)),
        OrigemDaFerragem::Catalogo(codigo) => sessao
            .trazer_item_do_catalogo(catalogo, codigo)
            .map(Some)
            .map_err(|e| e.to_string()),
    }
}

/// Escolhe a corrediça da lista (a cópia do catálogo só fica no projeto se a edição passar).
pub fn escolher_corredica(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    g: GaveteiroRef,
    opcao: &OpcaoDeFerragem,
) -> Result<Vec<String>, String> {
    sessao.desfazendo_copias_se_falhar(|s| {
        let id = ferragem_da_opcao(s, catalogo, &opcao.origem)?
            .ok_or("Uma gaveta precisa de corrediça.".to_owned())?;
        s.trocar_corredica_do_gaveteiro(g, id)
            .map(pendencias)
            .map_err(|e| e.to_string())
    })
}

/// Escolhe o puxador da lista ("Sem puxador" tira).
pub fn escolher_puxador(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    g: GaveteiroRef,
    opcao: &OpcaoDeFerragem,
) -> Result<Vec<String>, String> {
    sessao.desfazendo_copias_se_falhar(|s| {
        let id = ferragem_da_opcao(s, catalogo, &opcao.origem)?;
        s.trocar_puxador_do_gaveteiro(g, id)
            .map(pendencias)
            .map_err(|e| e.to_string())
    })
}

// ------------------------------------------------------------------------------------------
// A prévia 3D: o caminho de dados (sem GPU).
// ------------------------------------------------------------------------------------------

/// A gaveta de cima puxada: qual (de 0) e quanto, em mm, para a frente do móvel (−Y dele).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puxada {
    pub gaveta: usize,
    pub distancia_mm: f64,
}

/// A cena da prévia: só as peças do gaveteiro, no **sistema do próprio móvel** (a frente em −Y,
/// seja qual for a posição dele na obra), com os ids renumerados, e a gaveta de cima já
/// deslocada.
#[derive(Clone, Debug)]
pub struct PreviaDoGaveteiro {
    pub cena: CenaVista,
    pub puxada: Option<Puxada>,
}

/// A gaveta (de 0) de uma peça de caixa de gaveta ou de frente de gaveta.
fn gaveta_da_peca(papel: &Papel, indice: u16) -> Option<usize> {
    match papel {
        Papel::FrenteGaveta
        | Papel::FundoGaveta
        | Papel::ContrafrenteGaveta
        | Papel::TraseiraGaveta => Some(usize::from(indice)),
        // Duas laterais por gaveta: 2·i e 2·i + 1 (ver o motor).
        Papel::LateralGaveta => Some(usize::from(indice) / 2),
        _ => None,
    }
}

/// Quanto a gaveta de cima sai na prévia: [`FRACAO_PUXADA`] do comprimento da corrediça (se o
/// motor não a colocou, o da caixa da primeira gaveta, que é igual). `None` sem nenhum dos dois.
pub fn distancia_da_puxada(painel: &PainelDoGaveteiro) -> Option<f64> {
    let comprimento = painel.corredica_comprimento.or_else(|| {
        painel
            .gavetas
            .first()
            .copied()
            .flatten()
            .map(|g| g.comprimento)
    })?;
    Some(comprimento.mm() * FRACAO_PUXADA)
}

/// A cena da prévia a partir da cena da obra (`obra`). `sem_frentes` tira as frentes de gaveta.
/// `None` se nenhuma peça do gaveteiro foi gerada.
pub fn previa(
    projeto: &Projeto,
    obra: &CenaVista,
    painel: &PainelDoGaveteiro,
    sem_frentes: bool,
) -> Option<PreviaDoGaveteiro> {
    let movel = projeto.obter(painel.movel)?;
    let trecho = u8::try_from(painel.trecho).ok()?;
    // Da peça da cena à gaveta dela, se é peça deste gaveteiro.
    let gaveta_do_objeto = |referencia: &ReferenciaObjeto| -> Option<(usize, bool)> {
        let ReferenciaObjeto::Chapa { chapa, movel: m } = referencia else {
            return None;
        };
        if *m != painel.movel {
            return None;
        }
        let k = projeto.obter(*chapa)?.chave()?;
        if k.no != painel.item || k.trecho != trecho {
            return None;
        }
        Some((
            gaveta_da_peca(&k.papel, k.indice)?,
            k.papel == Papel::FrenteGaveta,
        ))
    };
    let mut cena = obra
        .filtrada(|o| {
            gaveta_do_objeto(&o.referencia).is_some_and(|(_, e_frente)| !(sem_frentes && e_frente))
        })
        .transformada(&projeto.posicao_do_movel_na_obra(movel).inversa());
    if cena.objetos.is_empty() {
        return None;
    }
    // A cena filtrada renumerou os ids: acha os da gaveta de cima pela referência.
    let puxada = distancia_da_puxada(painel).map(|distancia_mm| Puxada {
        gaveta: 0,
        distancia_mm,
    });
    if let Some(p) = puxada {
        let ids: Vec<u32> = cena
            .objetos
            .iter()
            .filter(|o| gaveta_do_objeto(&o.referencia).is_some_and(|(g, _)| g == p.gaveta))
            .map(|o| o.id)
            .collect();
        cena.deslocar_objetos(&ids, [0.0, -p.distancia_mm, 0.0]);
    }
    Some(PreviaDoGaveteiro { cena, puxada })
}

/// A frase sobre a prévia: a gaveta puxada é só um jeito de ver (o projeto não muda).
pub fn nota_da_puxada(p: Puxada, sem_frentes: bool) -> String {
    format!(
        "Gaveta {} puxada {} só na prévia{}",
        p.gaveta + 1,
        medida_com_unidade(
            Medida::de_mm(p.distancia_mm)
                .unwrap_or(Medida::ZERO)
                .arredondar_decimo()
        ),
        if sem_frentes { "; frentes ocultas" } else { "" }
    )
}

/// A câmera da prévia: de frente, da direita e de cima (a isométrica do editor, no sistema do
/// móvel), enquadrando todas as peças, inclusive a gaveta puxada.
pub fn camera_da_previa(cena: &CenaVista, aspecto: f64) -> CameraVista {
    camera_isometrica_para(
        cena.objetos
            .iter()
            .flat_map(|o| o.malha.posicoes.iter().copied()),
        aspecto,
    )
}

// ------------------------------------------------------------------------------------------
// A ligação com a janela (Slint).
// ------------------------------------------------------------------------------------------

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use vista3d::{ModoVista, OpcoesDesenho, Renderizador};

use crate::arquivo_ui::Ctx;
use crate::{
    CampoGaveteiroUi, Estado, FrenteGaveteiroUi, GaveteiroUi, Janela, LinhaMedidasGaveteiroUi,
    MaterialGaveteiroUi, OpcaoGaveteiroUi,
};

/// A prévia que a janela mostra: a cena, e se o `Renderizador` já a tem.
#[derive(Default)]
struct EstadoDaPrevia {
    cena: Option<Arc<CenaVista>>,
    /// Sobe a cada cena nova.
    versao: u64,
    /// A versão que o renderizador tem.
    no_renderizador: u64,
    /// O tamanho (px) da última imagem desenhada.
    tamanho: Option<(u32, u32)>,
    render: Option<Renderizador>,
}

/// O que a bandeja guarda do painel do gaveteiro entre um quadro e outro.
#[derive(Default)]
pub struct EstadoDoGaveteiro {
    aberto: Option<GaveteiroRef>,
    /// O gaveteiro que a seleção dizia quando o painel abriu (ou da última mudança da seleção):
    /// a janela só acompanha a seleção quando ela **muda** em relação a isto. Assim o botão
    /// "Medidas…" da linha de um gaveteiro abre aquele, mesmo com peças de outro selecionadas.
    seguindo: Option<GaveteiroRef>,
    painel: Option<PainelDoGaveteiro>,
    corredicas: Vec<OpcaoDeFerragem>,
    puxadores: Vec<OpcaoDeFerragem>,
    /// Para que versão do projeto, gaveteiro e geração o painel foi montado.
    chave: Option<(u64, GaveteiroRef, u64)>,
    /// Sobe a cada clique ou recusa: força montar o painel de novo.
    geracao: u64,
    erro: String,
    pendencias: Vec<String>,
    sem_frentes: bool,
    previa: EstadoDaPrevia,
}

impl EstadoDoGaveteiro {
    /// Abre o painel deste gaveteiro (a mensagem do anterior some). `da_selecao` é o que a
    /// seleção diz agora ([`Sessao::gaveteiro_da_selecao`]).
    pub fn abrir(&mut self, g: GaveteiroRef, da_selecao: Option<GaveteiroRef>) {
        self.seguindo = da_selecao;
        if self.aberto != Some(g) {
            self.erro.clear();
            self.pendencias.clear();
            self.sem_frentes = false;
        }
        self.aberto = Some(g);
        self.geracao += 1;
    }

    /// Acompanha a seleção: se ela passou a outro gaveteiro desde a última vez, abre esse. Uma
    /// seleção que não mudou não troca o gaveteiro aberto. Devolve o gaveteiro aberto.
    fn acompanhar_selecao(&mut self, da_selecao: Option<GaveteiroRef>) -> Option<GaveteiroRef> {
        // Com o painel fechado, a seleção sozinha não abre nada (quem abre é o botão).
        self.aberto?;
        if da_selecao != self.seguindo {
            self.seguindo = da_selecao;
            if let Some(outro) = da_selecao
                && self.aberto != Some(outro)
            {
                self.abrir(outro, da_selecao);
            }
        }
        self.aberto
    }

    /// Fecha o painel e volta ao da peça ou do móvel.
    pub fn fechar(&mut self) {
        self.aberto = None;
        self.seguindo = None;
        self.painel = None;
        self.chave = None;
        self.erro.clear();
        self.pendencias.clear();
        self.previa.cena = None;
    }

    /// Mostra ou oculta as frentes na prévia.
    pub fn alternar_frentes(&mut self) {
        self.sem_frentes = !self.sem_frentes;
        self.geracao += 1;
    }

    pub fn esta_aberto(&self) -> bool {
        self.aberto.is_some()
    }

    /// Pede para montar o painel de novo (a janela volta ao valor real). Não apaga erro nem
    /// pendências.
    pub fn refazer(&mut self) {
        self.geracao += 1;
    }

    /// A geração atual, para o teste de `arquivo_ui` conferir que `refazer` sobe.
    #[cfg(test)]
    pub(crate) fn geracao(&self) -> u64 {
        self.geracao
    }

    fn registrar(&mut self, resultado: Result<Vec<String>, String>) {
        self.geracao += 1;
        match resultado {
            Ok(p) => {
                self.erro.clear();
                self.pendencias = p;
            }
            Err(e) => {
                self.erro = e;
                self.pendencias.clear();
            }
        }
    }
}

/// A seleção só tem o móvel `movel` ou chapas dele (e alguma coisa).
fn selecao_e_do_movel(sessao: &Sessao, movel: Id<Movel>) -> bool {
    let projeto = sessao.projeto();
    let mut algum = false;
    for item in sessao.selecao().itens() {
        algum = true;
        let dono = match item {
            editor::Item::Movel(m) => Some(m),
            editor::Item::Chapa(c) => projeto.obter(c).map(|c| c.movel),
            editor::Item::Decoracao(_)
            | editor::Item::ModeloLivre(_)
            | editor::Item::Luminaria(_)
            | editor::Item::Pilar(_)
            | editor::Item::Viga(_)
            | editor::Item::Laje(_)
            | editor::Item::Escada(_)
            | editor::Item::Cobertura(_)
            | editor::Item::Ponto(_)
            | editor::Item::Eletroduto(_)
            | editor::Item::Abertura(_)
            | editor::Item::Parede(_) => None,
        };
        if dono != Some(movel) {
            return false;
        }
    }
    algum
}

fn lista<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn lista_de_textos(v: &[String]) -> ModelRc<SharedString> {
    lista(v.iter().map(|t| SharedString::from(t.as_str())).collect())
}

fn opcoes_da_tela<'a>(
    v: impl IntoIterator<Item = (&'a str, &'a str, bool)>,
) -> ModelRc<OpcaoGaveteiroUi> {
    lista(
        v.into_iter()
            .map(|(texto, detalhe, ativo)| OpcaoGaveteiroUi {
                texto: texto.into(),
                detalhe: detalhe.into(),
                ativo,
            })
            .collect(),
    )
}

/// As alturas das frentes que o motor gerou, do vão do gaveteiro (para o aviso do campo).
fn alturas_geradas(sessao: &Sessao, painel: &PainelDoGaveteiro) -> Vec<Option<Medida>> {
    sessao
        .parametros_do_movel(painel.movel)
        .and_then(|p| p.vaos.into_iter().find(|v| v.no == painel.vao))
        .map(|v| v.alturas_geradas)
        .unwrap_or_default()
}

/// Copia o painel do gaveteiro para a janela (só refaz o que mudou) e mantém a prévia.
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let ui = app.global::<GaveteiroUi>();
    // O botão "Medidas da gaveta…" do painel da peça.
    ui.set_pode_abrir(e.projeto.sessao.gaveteiro_da_selecao().is_some());

    let Some(aberto) = e.gaveteiro.aberto else {
        ui.set_ativo(false);
        return;
    };
    // A seleção saiu do móvel: fecha. Passou a outro gaveteiro do mesmo móvel: acompanha (só se
    // ela mudou desde a abertura: o botão de uma linha do painel do móvel abre aquele gaveteiro).
    if !selecao_e_do_movel(&e.projeto.sessao, aberto.movel) {
        e.gaveteiro.fechar();
        ui.set_ativo(false);
        return;
    }
    let Some(g) = e
        .gaveteiro
        .acompanhar_selecao(e.projeto.sessao.gaveteiro_da_selecao())
    else {
        ui.set_ativo(false);
        return;
    };
    let chave = (e.projeto.sessao.versao_do_projeto(), g, e.gaveteiro.geracao);
    if e.gaveteiro.chave == Some(chave) {
        return;
    }
    e.gaveteiro.chave = Some(chave);
    let Some(painel) = e.projeto.sessao.painel_do_gaveteiro(g) else {
        // O gaveteiro sumiu (desfazer, remover).
        e.gaveteiro.fechar();
        ui.set_ativo(false);
        return;
    };
    let projeto = e.projeto.sessao.projeto();
    let corredicas = opcoes_de_corredica(projeto, e.catalogo.catalogo(), &painel);
    let puxadores = opcoes_de_puxador(projeto, e.catalogo.catalogo(), &painel);
    let geradas = alturas_geradas(&e.projeto.sessao, &painel);
    let t = textos(&painel, &geradas, corredicas.clone(), puxadores.clone());

    ui.set_ativo(true);
    ui.set_versao(e.gaveteiro.geracao as i32);
    ui.set_titulo(t.titulo.as_str().into());
    ui.set_quantidade(t.quantidade.as_str().into());
    ui.set_dica_quantidade(t.dica_da_quantidade.as_str().into());
    ui.set_frentes(lista(
        t.frentes
            .iter()
            .map(|f| FrenteGaveteiroUi {
                rotulo: f.rotulo.as_str().into(),
                valor: f.valor.as_str().into(),
                detalhe: f.detalhe.as_str().into(),
            })
            .collect(),
    ));
    let da_tela = |v: &[OpcaoDeFerragem]| {
        opcoes_da_tela(
            v.iter()
                .map(|o| (o.texto.as_str(), o.detalhe.as_str(), o.ativo)),
        )
    };
    ui.set_corredicas(da_tela(&t.corredicas));
    ui.set_puxadores(da_tela(&t.puxadores));
    ui.set_materiais(lista(
        t.materiais
            .iter()
            .map(|m| MaterialGaveteiroUi {
                rotulo: m.rotulo.into(),
                atual: m.atual.as_str().into(),
                padrao: m.padrao.as_str().into(),
                sobrescrito: m.sobrescrito,
                opcoes: opcoes_da_tela(
                    m.opcoes
                        .iter()
                        .map(|o| (o.texto.as_str(), o.detalhe.as_str(), o.ativo)),
                ),
            })
            .collect(),
    ));
    ui.set_campos(lista(
        t.campos
            .iter()
            .map(|c| CampoGaveteiroUi {
                rotulo: c.rotulo.into(),
                dica: c.dica.into(),
                valor: c.valor.as_str().into(),
                padrao: c.padrao.as_str().into(),
                sobrescrito: c.sobrescrito,
            })
            .collect(),
    ));
    ui.set_tem_sobrescrita(t.tem_sobrescrita);
    ui.set_tabela(lista(
        t.tabela
            .iter()
            .map(|l| LinhaMedidasGaveteiroUi {
                gaveta: l.gaveta.as_str().into(),
                largura: l.largura.as_str().into(),
                altura: l.altura.as_str().into(),
                comprimento: l.comprimento.as_str().into(),
                espessuras: l.espessuras.as_str().into(),
            })
            .collect(),
    ));
    ui.set_corredica_comprimento(t.corredica_comprimento.as_str().into());
    ui.set_avisos(lista_de_textos(&t.avisos));
    ui.set_erro(e.gaveteiro.erro.as_str().into());
    ui.set_pendencias(lista_de_textos(&e.gaveteiro.pendencias));
    ui.set_sem_frentes(e.gaveteiro.sem_frentes);

    // A cena da prévia muda a cada mudança do projeto ou das frentes.
    let obra = e.projeto.sessao.cena_da_obra();
    let nova = previa(
        e.projeto.sessao.projeto(),
        &obra,
        &painel,
        e.gaveteiro.sem_frentes,
    );
    ui.set_nota_previa(
        nova.as_ref()
            .and_then(|p| p.puxada)
            .map_or_else(String::new, |p| nota_da_puxada(p, e.gaveteiro.sem_frentes))
            .into(),
    );
    e.gaveteiro.previa.cena = nova.map(|p| Arc::new(p.cena));
    e.gaveteiro.previa.versao += 1;
    e.gaveteiro.corredicas = corredicas;
    e.gaveteiro.puxadores = puxadores;
    e.gaveteiro.painel = Some(painel);
}

/// Desenha a prévia do gaveteiro (o `Renderizador` próprio, no dispositivo do Slint), se o
/// painel está aberto e algo mudou. Sem GPU, a janela diz "prévia indisponível".
pub fn desenhar_previa(app: &Janela, e: &mut Estado) {
    let ui = app.global::<GaveteiroUi>();
    if !e.gaveteiro.esta_aberto() {
        return;
    }
    let (largura, altura) = (
        ui.get_previa_largura().max(0) as u32,
        ui.get_previa_altura().max(0) as u32,
    );
    if largura == 0 || altura == 0 {
        return;
    }
    let Some((device, queue)) = e.imagem.gpu.clone() else {
        ui.set_previa_disponivel(false);
        return;
    };
    let previa = &mut e.gaveteiro.previa;
    let Some(cena) = previa.cena.clone() else {
        // Nenhuma peça gerada para mostrar.
        ui.set_previa_disponivel(false);
        return;
    };
    if previa.no_renderizador == previa.versao && previa.tamanho == Some((largura, altura)) {
        return;
    }
    // O renderizador nasce na primeira prévia (a maioria das sessões nunca abre este painel).
    let render = previa
        .render
        .get_or_insert_with(|| Renderizador::novo(&device, &queue));
    let camera = camera_da_previa(&cena, f64::from(largura) / f64::from(altura));
    render.definir_cena(cena, camera.alvo);
    let textura = render.desenhar(
        &camera,
        &OpcoesDesenho {
            modo: ModoVista::SombreadoComArestas,
            ..OpcoesDesenho::default()
        },
        largura,
        altura,
    );
    match slint::Image::try_from(textura) {
        Ok(imagem) => {
            ui.set_previa(imagem);
            ui.set_previa_disponivel(true);
        }
        Err(_) => ui.set_previa_disponivel(false),
    }
    previa.no_renderizador = previa.versao;
    previa.tamanho = Some((largura, altura));
}

/// A GPU do Slint foi embora: o renderizador da prévia vai junto.
pub fn soltar_gpu(e: &mut Estado) {
    e.gaveteiro.previa.render = None;
    e.gaveteiro.previa.tamanho = None;
    e.gaveteiro.previa.no_renderizador = 0;
}

/// Liga os callbacks do painel.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<GaveteiroUi>();

    /// Roda `f` sobre o gaveteiro mostrado e guarda o resultado para a próxima montagem.
    fn rodar(
        ctx: &Ctx,
        f: impl FnOnce(&mut Estado, GaveteiroRef, &PainelDoGaveteiro) -> Result<Vec<String>, String>,
    ) {
        ctx.com_estado_e_janela(|app, e| {
            let (Some(g), Some(painel)) = (e.gaveteiro.aberto, e.gaveteiro.painel.clone()) else {
                return;
            };
            let resultado = f(e, g, &painel);
            e.gaveteiro.registrar(resultado);
            crate::redesenhar(app, e);
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_abrir_da_selecao(move || {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(g) = e.projeto.sessao.gaveteiro_da_selecao() {
                    e.gaveteiro.abrir(g, Some(g));
                    crate::redesenhar(app, e);
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.gaveteiro.fechar();
                crate::redesenhar(app, e);
                app.invoke_focar_vista();
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_quantidade_aceita(move |texto| {
            rodar(&ctx, |e, g, _| {
                mudar_quantidade(&mut e.projeto.sessao, g, texto.as_str())
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_frente_aceita(move |i, texto| {
            rodar(&ctx, |e, g, painel| {
                let i = usize::try_from(i).map_err(|_| "Gaveta desconhecida.".to_owned())?;
                mudar_altura_da_frente(
                    &mut e.projeto.sessao,
                    e.catalogo.catalogo(),
                    g,
                    painel.vao,
                    i,
                    texto.as_str(),
                )
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_corredica_escolhida(move |i| {
            rodar(&ctx, |e, g, _| {
                let opcao = usize::try_from(i)
                    .ok()
                    .and_then(|i| e.gaveteiro.corredicas.get(i))
                    .cloned()
                    .ok_or("Essa corrediça não vale mais; tente de novo.")?;
                escolher_corredica(&mut e.projeto.sessao, e.catalogo.catalogo(), g, &opcao)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_puxador_escolhido(move |i| {
            rodar(&ctx, |e, g, _| {
                let opcao = usize::try_from(i)
                    .ok()
                    .and_then(|i| e.gaveteiro.puxadores.get(i))
                    .cloned()
                    .ok_or("Esse puxador não vale mais; tente de novo.")?;
                escolher_puxador(&mut e.projeto.sessao, e.catalogo.catalogo(), g, &opcao)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_material_escolhido(move |q, i| {
            rodar(&ctx, |e, g, painel| {
                let q = usize::try_from(q).map_err(|_| "Material desconhecido.".to_owned())?;
                let i = usize::try_from(i).map_err(|_| "Material desconhecido.".to_owned())?;
                escolher_material(&mut e.projeto.sessao, g, painel, q, i)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_material_padrao(move |q| {
            rodar(&ctx, |e, g, _| {
                let q = usize::try_from(q).map_err(|_| "Material desconhecido.".to_owned())?;
                material_ao_padrao(&mut e.projeto.sessao, g, q)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_campo_aceito(move |i, texto| {
            rodar(&ctx, |e, g, _| {
                let i = usize::try_from(i).map_err(|_| "Campo desconhecido.".to_owned())?;
                aplicar_campo(&mut e.projeto.sessao, g, i, texto.as_str())
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_campo_padrao(move |i| {
            rodar(&ctx, |e, g, _| {
                let i = usize::try_from(i).map_err(|_| "Campo desconhecido.".to_owned())?;
                campo_ao_padrao(&mut e.projeto.sessao, g, i)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_tudo_padrao(move || {
            rodar(&ctx, |e, g, _| tudo_ao_padrao(&mut e.projeto.sessao, g));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_alternar_frentes(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.gaveteiro.alternar_frentes();
                crate::redesenhar(app, e);
            });
        });
    }
}

/// Sessões de teste com gaveteiro, para os testes daqui e da elevação.
#[cfg(test)]
pub(crate) mod fixtura {
    use super::*;
    use editor::{PedidoDeInsercao, PontoDePartida};
    use modelo::{RegraCorredicaTelescopica, TipoMaterial};

    fn chapa(codigo: &str, nome: &str, espessura_mm: i32) -> Material {
        Material {
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_decimos(espessura_mm * 10),
                comprimento: Medida::de_decimos(27500),
                largura: Medida::de_decimos(18500),
                tem_veio: false,
                refilo: Medida::ZERO,
            },
            cor: Some([200, 200, 200]),
            textura: None,
            aparencia: None,
        }
    }

    fn fita(codigo: &str) -> Material {
        Material {
            nome: "Fita branca".into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Fita {
                largura: Medida::de_decimos(220),
                espessura: Medida::de_um(450),
                combina_com: None,
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    pub fn item(codigo: &str, nome: &str, regra: RegraFuracao) -> ItemFerragem {
        ItemFerragem {
            forma: Default::default(),
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            tipo: "ferragem".into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra,
            conferido_em: None,
        }
    }

    /// O catálogo: duas corrediças (uma que nunca cabe), dois puxadores e três chapas.
    pub fn catalogo() -> CatalogoDaEmpresa {
        let longa = RegraCorredicaTelescopica {
            comprimento_minimo: Medida::de_mm(900.0).unwrap(),
            comprimento_maximo: Medida::de_mm(900.0).unwrap(),
            ..RegraCorredicaTelescopica::default()
        };
        CatalogoDaEmpresa {
            materiais: vec![
                chapa("MDF-B18", "MDF Branco 18", 18),
                chapa("MDF-B06", "MDF Branco 6", 6),
                chapa("MDF-M18", "MDF Madeirado 18", 18),
                fita("FITA-B"),
            ],
            itens: vec![
                item("MINIFIX", "Minifix", RegraFuracao::minifix()),
                item("CAVILHA", "Cavilha", RegraFuracao::cavilha()),
                item("SUPORTE", "Suporte", RegraFuracao::suporte_prateleira()),
                item("DOB-35", "Dobradiça 35", RegraFuracao::dobradica_caneco()),
                item("PUX-128", "Puxador 128", RegraFuracao::puxador()),
                item("PUX-160", "Puxador 160", RegraFuracao::puxador()),
                item(
                    "COR-45",
                    "Corrediça 45",
                    RegraFuracao::corredica_telescopica(),
                ),
                item(
                    "COR-LONGA",
                    "Corrediça longa",
                    RegraFuracao::CorredicaTelescopica(longa),
                ),
                item("PIS-80", "Pistão 80", RegraFuracao::pistao()),
                item("TRILHO", "Trilho", RegraFuracao::trilho()),
                item("TRILHO-B", "Trilho B", RegraFuracao::trilho()),
                item("ROLDANA", "Roldanas", RegraFuracao::sem_usinagem()),
            ],
            ..CatalogoDaEmpresa::default()
        }
    }

    /// Uma sessão com um balcão gaveteiro de 3 gavetas e o gaveteiro dele.
    pub fn sessao_com_gaveteiro() -> (Sessao, Id<Movel>, GaveteiroRef) {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(
                &PedidoDeInsercao {
                    partida: PontoDePartida::Gaveteiro,
                    nome: None,
                    ambiente: None,
                    material_caixa: "MDF-B18".into(),
                    material_fundo: "MDF-B06".into(),
                    material_frente: "MDF-M18".into(),
                    fita_caixa: Some("FITA-B".into()),
                    fita_frente: Some("FITA-B".into()),
                    minifix: Some("MINIFIX".into()),
                    cavilha: Some("CAVILHA".into()),
                    parafuso: None,
                    suporte_prateleira: Some("SUPORTE".into()),
                    dobradica: Some("DOB-35".into()),
                    puxador: Some("PUX-128".into()),
                    pistao: Some("PIS-80".into()),
                    corredica: Some("COR-45".into()),
                    trilho: None,
                    ligacao: None,
                    ferragem_de_canto: None,
                    roldanas: None,
                    larguras: [None; 3],
                },
                &catalogo(),
            )
            .unwrap();
        (s, m, GaveteiroRef { movel: m, item: 1 })
    }
}

#[cfg(test)]
mod testes {
    use super::fixtura::*;
    use super::*;
    use modelo::Chapa;

    fn painel(s: &mut Sessao, g: GaveteiroRef) -> PainelDoGaveteiro {
        s.painel_do_gaveteiro(g).unwrap()
    }

    fn textos_de(s: &mut Sessao, g: GaveteiroRef) -> TextosDoGaveteiro {
        let p = painel(s, g);
        let c = catalogo();
        let geradas = alturas_geradas(s, &p);
        let cor = opcoes_de_corredica(s.projeto(), &c, &p);
        let pux = opcoes_de_puxador(s.projeto(), &c, &p);
        textos(&p, &geradas, cor, pux)
    }

    #[test]
    fn refazer_sobe_a_geracao_sem_apagar_erro_nem_pendencias() {
        let mut e = EstadoDoGaveteiro::default();
        e.registrar(Ok(vec!["pendencia".to_string()]));
        e.erro = "recusa".to_string();
        let g = e.geracao;
        e.refazer();
        assert_eq!(e.geracao, g + 1);
        assert_eq!(e.erro, "recusa");
        assert_eq!(e.pendencias, vec!["pendencia".to_string()]);
    }

    #[test]
    fn os_textos_mostram_quantidade_frentes_tabela_e_corredica() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        let t = textos_de(&mut s, g);
        assert_eq!(t.titulo, "Gaveteiro de 3 gavetas, vão 0");
        assert_eq!(t.quantidade, "3");
        assert_eq!(t.frentes.len(), 3);
        assert_eq!(t.frentes[0].rotulo, "Altura da gaveta 1");
        assert_eq!(t.frentes[0].valor, "1x");
        assert_eq!(t.frentes[0].detalhe, "mm ou proporção (ex. 2x)");
        // A tabela vem das peças geradas: uma linha por gaveta, com a espessura da lateral e a
        // do fundo (18 e 6 mm).
        assert_eq!(t.tabela.len(), 3);
        assert_eq!(t.tabela[0].gaveta, "Gaveta 1");
        assert_eq!(t.tabela[0].espessuras, "18 / 6");
        assert!(!t.tabela[0].largura.is_empty() && t.tabela[0].largura != "sem caixa");
        assert!(t.corredica_comprimento.starts_with("Corrediça de "));
        assert!(t.corredica_comprimento.ends_with(" mm (a de cada gaveta)."));
        assert!(t.avisos.is_empty() && !t.tem_sobrescrita);
        // Os seis campos, nenhum sobrescrito: o padrão é o próprio valor.
        assert_eq!(t.campos.len(), 6);
        for c in &t.campos {
            assert!(!c.sobrescrito, "{}", c.rotulo);
            assert!(c.padrao.starts_with("padrão: "), "{}", c.padrao);
        }
        assert_eq!(t.campos[0].rotulo, "Recuo de baixo");
        // Materiais: a caixa em 18 mm e o fundo em 6 mm, do trecho.
        assert_eq!(t.materiais[0].atual, "MDF Branco 18 · 18 mm");
        assert_eq!(t.materiais[1].atual, "MDF Branco 6 · 6 mm");
        assert!(t.materiais.iter().all(|m| !m.sobrescrito));
        assert!(t.materiais[0].opcoes.iter().filter(|o| o.ativo).count() == 1);
    }

    #[test]
    fn campo_sobrescrito_mostra_a_marca_o_padrao_e_o_botao_volta() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        let antes = textos_de(&mut s, g);
        let padrao = antes.campos[5].valor.clone();
        // Recuo frontal (o sexto campo).
        let p = aplicar_campo(&mut s, g, 5, "30").unwrap();
        assert!(p.is_empty(), "{p:?}");
        let t = textos_de(&mut s, g);
        assert!(t.campos[5].sobrescrito && t.tem_sobrescrita);
        assert_eq!(t.campos[5].valor, "30");
        assert_eq!(t.campos[5].padrao, format!("padrão: {padrao} mm"));
        assert!(!t.campos[4].sobrescrito);
        // O comprimento da caixa e o da corrediça mudam (a tabela lê as peças geradas).
        assert_ne!(t.tabela[0].comprimento, antes.tabela[0].comprimento);
        assert_ne!(t.corredica_comprimento, antes.corredica_comprimento);
        // O botão "padrão" do campo volta só ele; um passo de desfazer cada.
        campo_ao_padrao(&mut s, g, 5).unwrap();
        assert_eq!(textos_de(&mut s, g), antes);
        // "Voltar tudo ao padrão" tira todas.
        aplicar_campo(&mut s, g, 0, "30").unwrap();
        aplicar_campo(&mut s, g, 2, "9").unwrap();
        tudo_ao_padrao(&mut s, g).unwrap();
        assert_eq!(textos_de(&mut s, g), antes);
    }

    #[test]
    fn recusas_viram_a_frase_e_nao_mudam_nada() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        let antes = textos_de(&mut s, g);
        let passos = s.historico().passos_desfazer();
        for (i, texto, trecho) in [
            (0, "-3", "não pode ser negativo"),
            (3, "0", "maior que zero"),
            (0, "abc", ""),
            // Nenhuma caixa de gaveta chega a 500 mm de altura: a gaveta deixaria de sair.
            (3, "500", "deixaria o gaveteiro sem gerar"),
        ] {
            let e = aplicar_campo(&mut s, g, i, texto).unwrap_err();
            assert!(e.contains(trecho), "{texto:?}: {e}");
        }
        assert!(aplicar_campo(&mut s, g, 9, "1").is_err());
        assert_eq!(s.historico().passos_desfazer(), passos);
        assert_eq!(textos_de(&mut s, g), antes);
    }

    #[test]
    fn quantidade_e_altura_das_frentes_usam_as_edicoes_do_painel_do_movel() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        for ruim in ["0", "13", "-1", "abc", "", "2,5"] {
            let e = mudar_quantidade(&mut s, g, ruim).unwrap_err();
            assert!(e.contains("1 a 12"), "{ruim:?}: {e}");
        }
        // Doze gavetas não cabem num balcão de 720 mm.
        let e = mudar_quantidade(&mut s, g, "12").unwrap_err();
        assert!(e.contains("no máximo"), "{e}");
        mudar_quantidade(&mut s, g, " 4 ").unwrap();
        let t = textos_de(&mut s, g);
        assert_eq!((t.quantidade.as_str(), t.frentes.len()), ("4", 4));
        assert_eq!(t.tabela.len(), 4);
        // Altura da frente: proporção e mm, como no painel do móvel.
        let vao = painel(&mut s, g).vao;
        mudar_altura_da_frente(&mut s, &catalogo(), g, vao, 1, "2x").unwrap();
        let t = textos_de(&mut s, g);
        assert_eq!(t.frentes[1].valor, "2x");
        let e = mudar_altura_da_frente(&mut s, &catalogo(), g, vao, 1, "0").unwrap_err();
        assert!(e.contains("maior que zero"), "{e}");
        let e = mudar_altura_da_frente(&mut s, &catalogo(), g, vao, 9, "2x").unwrap_err();
        assert!(e.contains("não tem a gaveta 10"), "{e}");
    }

    #[test]
    fn as_listas_de_ferragem_juntam_projeto_e_catalogo_sem_repetir() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        let p = painel(&mut s, g);
        let c = catalogo();
        let corredicas = opcoes_de_corredica(s.projeto(), &c, &p);
        // A do projeto (ativa) e a longa do catálogo; a COR-45 não repete.
        assert_eq!(corredicas.len(), 2);
        assert!(
            corredicas[0].ativo && matches!(corredicas[0].origem, OrigemDaFerragem::Projeto(_))
        );
        assert_eq!(
            corredicas[1].origem,
            OrigemDaFerragem::Catalogo("COR-LONGA".into())
        );
        assert_eq!(corredicas[1].detalhe, "COR-LONGA · catálogo");
        let puxadores = opcoes_de_puxador(s.projeto(), &c, &p);
        assert_eq!(puxadores[0].origem, OrigemDaFerragem::Nenhum);
        assert!(!puxadores[0].ativo && puxadores[1].ativo);
        assert_eq!(puxadores.len(), 3);
    }

    #[test]
    fn escolher_puxador_do_catalogo_traz_a_copia_e_sem_puxador_tira() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        let c = catalogo();
        let p = painel(&mut s, g);
        let opcoes = opcoes_de_puxador(s.projeto(), &c, &p);
        let do_catalogo = opcoes
            .iter()
            .find(|o| o.origem == OrigemDaFerragem::Catalogo("PUX-160".into()))
            .unwrap();
        escolher_puxador(&mut s, &c, g, do_catalogo).unwrap();
        let novo = painel(&mut s, g).puxador.unwrap();
        assert_eq!(s.projeto().obter(novo).unwrap().codigo, "PUX-160");
        escolher_puxador(&mut s, &c, g, &opcoes[0]).unwrap();
        assert_eq!(painel(&mut s, g).puxador, None);
        // Desfaz o "sem puxador" e a troca.
        s.desfazer().unwrap();
        assert_eq!(painel(&mut s, g).puxador, Some(novo));
    }

    #[test]
    fn corredica_que_nao_cabe_e_recusada_e_a_copia_do_catalogo_nao_fica() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        let c = catalogo();
        let p = painel(&mut s, g);
        let opcoes = opcoes_de_corredica(s.projeto(), &c, &p);
        let longa = opcoes
            .iter()
            .find(|o| o.origem == OrigemDaFerragem::Catalogo("COR-LONGA".into()))
            .unwrap();
        let itens = s.projeto().itens_ferragem().iter().count();
        let passos = s.historico().passos_desfazer();
        let e = escolher_corredica(&mut s, &c, g, longa).unwrap_err();
        assert!(e.contains("deixaria o gaveteiro sem gerar"), "{e}");
        assert_eq!(s.projeto().itens_ferragem().iter().count(), itens);
        assert_eq!(s.historico().passos_desfazer(), passos);
        // Sem corrediça não existe.
        let nenhuma = OpcaoDeFerragem {
            origem: OrigemDaFerragem::Nenhum,
            ..longa.clone()
        };
        assert!(escolher_corredica(&mut s, &c, g, &nenhuma).is_err());
    }

    #[test]
    fn material_da_caixa_muda_a_espessura_da_tabela_e_o_botao_padrao_volta() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        // Um material de 6 mm para a caixa: escolhe pela lista mostrada.
        let p = painel(&mut s, g);
        let mostrados = materiais_mostrados(&p, MaterialDaGaveta::Caixa);
        let i = mostrados
            .iter()
            .position(|m| m.nome == "MDF Branco 6")
            .unwrap();
        escolher_material(&mut s, g, &p, 0, i).unwrap();
        let t = textos_de(&mut s, g);
        assert!(t.materiais[0].sobrescrito);
        assert_eq!(t.tabela[0].espessuras, "6 / 6");
        assert!(t.materiais[0].padrao.contains("MDF Branco 18"));
        material_ao_padrao(&mut s, g, 0).unwrap();
        let t = textos_de(&mut s, g);
        assert!(!t.materiais[0].sobrescrito);
        assert_eq!(t.tabela[0].espessuras, "18 / 6");
        // Índices fora da lista não valem.
        let p = painel(&mut s, g);
        assert!(escolher_material(&mut s, g, &p, 0, 99).is_err());
        assert!(escolher_material(&mut s, g, &p, 5, 0).is_err());
        assert!(material_ao_padrao(&mut s, g, 5).is_err());
    }

    // ---- a prévia 3D

    fn chapa_do_objeto(s: &Sessao, o: &vista3d::ObjetoVista) -> Id<Chapa> {
        let ReferenciaObjeto::Chapa { chapa, .. } = o.referencia else {
            panic!("a prévia só tem chapas");
        };
        assert!(s.projeto().obter(chapa).is_some());
        chapa
    }

    #[test]
    fn a_previa_so_tem_as_pecas_do_gaveteiro_com_ids_renumerados() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        let p = painel(&mut s, g);
        let obra = s.cena_da_obra();
        assert!(obra.objetos.len() > 3 * 6, "a obra tem o móvel inteiro");
        let pr = previa(s.projeto(), &obra, &p, false).unwrap();
        // Por gaveta: a frente, duas laterais, contrafrente, traseira e fundo.
        assert_eq!(pr.cena.objetos.len(), 3 * 6);
        let ids: Vec<u32> = pr.cena.objetos.iter().map(|o| o.id).collect();
        assert_eq!(ids, (1..=18).collect::<Vec<u32>>());
        for o in &pr.cena.objetos {
            let k = s
                .projeto()
                .obter(chapa_do_objeto(&s, o))
                .unwrap()
                .chave()
                .unwrap()
                .clone();
            assert!(gaveta_da_peca(&k.papel, k.indice).is_some(), "{k:?}");
        }
        // As frentes saem com "Sem frentes"; as caixas ficam.
        let sem = previa(s.projeto(), &obra, &p, true).unwrap();
        assert_eq!(sem.cena.objetos.len(), 3 * 5);
        assert!(sem.cena.objetos.iter().all(|o| {
            let c = s.projeto().obter(chapa_do_objeto(&s, o)).unwrap();
            c.chave().unwrap().papel != Papel::FrenteGaveta
        }));
        let ids: Vec<u32> = sem.cena.objetos.iter().map(|o| o.id).collect();
        assert_eq!(ids, (1..=15).collect::<Vec<u32>>());
    }

    #[test]
    fn a_gaveta_de_cima_sai_60_por_cento_da_corredica_so_na_previa() {
        let (mut s, m, g) = sessao_com_gaveteiro();
        let p = painel(&mut s, g);
        let obra = s.cena_da_obra();
        let projeto_antes = s.projeto().clone();
        let pr = previa(s.projeto(), &obra, &p, false).unwrap();
        let comprimento = p.corredica_comprimento.unwrap().mm();
        let puxada = pr.puxada.unwrap();
        assert_eq!(puxada.gaveta, 0);
        assert!((puxada.distancia_mm - comprimento * FRACAO_PUXADA).abs() < 1e-9);
        assert!(nota_da_puxada(puxada, false).starts_with("Gaveta 1 puxada "));
        assert!(nota_da_puxada(puxada, true).ends_with("frentes ocultas"));
        // A cena sem puxar (mesmas peças, no sistema do móvel) para comparar a posição em Y.
        let movel = s.projeto().obter(m).unwrap();
        let parada = obra
            .filtrada(|o| {
                matches!(o.referencia, ReferenciaObjeto::Chapa { chapa, .. }
                    if s.projeto().obter(chapa).and_then(Chapa::chave)
                        .is_some_and(|k| k.no == g.item && gaveta_da_peca(&k.papel, k.indice).is_some()))
            })
            .transformada(&s.projeto().posicao_do_movel_na_obra(movel).inversa());
        let mut puxadas = 0;
        for (o, antes) in pr.cena.objetos.iter().zip(&parada.objetos) {
            let c = s.projeto().obter(chapa_do_objeto(&s, o)).unwrap();
            let k = c.chave().unwrap();
            let dy = o.caixa.min[1] - antes.caixa.min[1];
            let (dx, dz) = (
                o.caixa.min[0] - antes.caixa.min[0],
                o.caixa.min[2] - antes.caixa.min[2],
            );
            assert!(dx.abs() < 1e-6 && dz.abs() < 1e-6);
            if gaveta_da_peca(&k.papel, k.indice) == Some(0) {
                // Para a frente do móvel (−Y).
                assert!((dy + puxada.distancia_mm).abs() < 1e-6, "{k:?}: {dy}");
                puxadas += 1;
            } else {
                assert!(dy.abs() < 1e-6, "{k:?}: {dy}");
            }
        }
        assert_eq!(puxadas, 6);
        // O projeto não mudou: a gaveta puxada é só da prévia.
        assert_eq!(*s.projeto(), projeto_antes);
    }

    #[test]
    fn a_previa_num_piso_elevado_e_igual_a_do_terreo() {
        // I2: a cena da obra põe o gaveteiro na cota do piso do ambiente, e a prévia volta pela
        // posição dele na obra. A prévia é no sistema do móvel, então sai igual nos dois pisos (se
        // a volta ignorasse a cota, sairia 2800 mm deslocada em Z).
        let (mut s, _, g) = sessao_com_gaveteiro();
        let p = painel(&mut s, g);
        let obra_terreo = s.cena_da_obra();
        let no_terreo = previa(s.projeto(), &obra_terreo, &p, false).unwrap();
        s.criar_nivel(editor::DadosDeNivel {
            nome: "Piso 1".into(),
            elevacao: 2800.0,
            pe_direito: 2700.0,
        })
        .expect("nível");
        let obra_piso = s.cena_da_obra();
        let no_piso = previa(s.projeto(), &obra_piso, &p, false).unwrap();
        assert_eq!(no_terreo.cena.objetos.len(), no_piso.cena.objetos.len());
        for (a, b) in no_terreo.cena.objetos.iter().zip(&no_piso.cena.objetos) {
            assert_eq!(a.id, b.id);
            for k in 0..3 {
                assert!(
                    (a.caixa.min[k] - b.caixa.min[k]).abs() < 1e-6
                        && (a.caixa.max[k] - b.caixa.max[k]).abs() < 1e-6,
                    "{}: a prévia mudou no eixo {k}",
                    a.nome
                );
            }
            assert!(
                (a.caixa.min[2] - b.caixa.min[2]).abs() < 1e-6
                    && (a.caixa.max[2] - b.caixa.max[2]).abs() < 1e-6,
                "{}: a prévia saiu deslocada em Z",
                a.nome
            );
        }
    }

    #[test]
    fn a_previa_fica_no_sistema_do_movel_mesmo_com_o_movel_girado_e_fora_de_lugar() {
        let (mut s, m, g) = sessao_com_gaveteiro();
        let p = painel(&mut s, g);
        let mut projeto = s.projeto().clone();
        let girada = modelo::Transformacao::translacao(5000.0, 3000.0, 0.0)
            .compor(&modelo::Transformacao::rotacao_z(90.0));
        projeto
            .transacao("girar", |tx| {
                tx.alterar(m, |mv| mv.posicao = girada)?;
                Ok(())
            })
            .unwrap();
        let obra_girada = CenaVista::montar(&projeto, &vista3d::CenasImportadas::new());
        let obra_reta = s.cena_da_obra();
        let a = previa(&projeto, &obra_girada, &p, false).unwrap();
        let b = previa(s.projeto(), &obra_reta, &p, false).unwrap();
        assert_eq!(a.cena.objetos.len(), b.cena.objetos.len());
        for (x, y) in a.cena.objetos.iter().zip(&b.cena.objetos) {
            for k in 0..3 {
                assert!((x.caixa.min[k] - y.caixa.min[k]).abs() < 1e-6);
                assert!((x.caixa.max[k] - y.caixa.max[k]).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn a_camera_da_previa_enquadra_a_gaveta_puxada_de_frente_direita_e_cima() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        let p = painel(&mut s, g);
        let obra = s.cena_da_obra();
        let pr = previa(s.projeto(), &obra, &p, false).unwrap();
        let cam = camera_da_previa(&pr.cena, 320.0 / 240.0);
        // O olho está na frente (−Y), à direita (+X) e em cima (+Z) do alvo.
        assert!(
            cam.olho[0] > cam.alvo[0] && cam.olho[1] < cam.alvo[1] && cam.olho[2] > cam.alvo[2]
        );
        // Todos os cantos da cena aparecem dentro da imagem.
        for o in &pr.cena.objetos {
            for c in o.caixa.cantos() {
                let (x, y, _) = cam.projetar(c, 320.0, 240.0).unwrap();
                assert!(
                    (0.0..=320.0).contains(&x) && (0.0..=240.0).contains(&y),
                    "{x} {y}"
                );
            }
        }
    }

    #[test]
    fn sem_peca_gerada_nao_ha_previa() {
        let (mut s, _, g) = sessao_com_gaveteiro();
        let p = painel(&mut s, g);
        let vazia = CenaVista::vazia();
        assert!(previa(s.projeto(), &vazia, &p, false).is_none());
    }

    #[test]
    fn o_estado_abre_fecha_e_a_selecao_de_outro_movel_o_fecha() {
        let (mut s, m, g) = sessao_com_gaveteiro();
        let mut e = EstadoDoGaveteiro::default();
        assert!(!e.esta_aberto());
        e.abrir(g, None);
        assert!(e.esta_aberto());
        e.alternar_frentes();
        assert!(e.sem_frentes);
        // Abrir outro gaveteiro zera as frentes ocultas e a mensagem.
        e.registrar(Err("recusado".into()));
        e.abrir(GaveteiroRef { movel: m, item: 99 }, None);
        assert!(e.erro.is_empty() && !e.sem_frentes);
        e.fechar();
        assert!(!e.esta_aberto() && e.painel.is_none());
        // A seleção só vale se é do móvel.
        let frente = s
            .projeto()
            .chapas_do_movel(m)
            .find(|(_, c)| c.papel == Papel::FrenteGaveta)
            .map(|(id, _)| id)
            .unwrap();
        s.selecionar_chapa(m, frente);
        assert!(selecao_e_do_movel(&s, m));
        assert_eq!(s.gaveteiro_da_selecao(), Some(g));
        s.tecla_esc();
        s.tecla_esc();
        assert!(
            !selecao_e_do_movel(&s, m),
            "sem seleção não há o que mostrar"
        );
    }

    /// Dois gaveteiros no mesmo móvel: a seleção está numa frente de A e a pessoa clica
    /// "Medidas…" na linha de B. O painel fica em B enquanto a seleção não muda, e só vai para
    /// outro gaveteiro quando a seleção passa a outro.
    #[test]
    fn medidas_da_linha_de_b_abre_b_mesmo_com_a_selecionado() {
        let (mut s, m, a) = sessao_com_gaveteiro();
        let b = GaveteiroRef { movel: m, item: 77 };
        let frente = s
            .projeto()
            .chapas_do_movel(m)
            .find(|(_, c)| c.papel == Papel::FrenteGaveta)
            .map(|(id, _)| id)
            .unwrap();
        s.selecionar_chapa(m, frente);
        assert_eq!(s.gaveteiro_da_selecao(), Some(a));

        let mut e = EstadoDoGaveteiro::default();
        // O botão da linha de B (a seleção segue em A).
        e.abrir(b, s.gaveteiro_da_selecao());
        for _ in 0..3 {
            assert_eq!(e.acompanhar_selecao(s.gaveteiro_da_selecao()), Some(b));
        }
        // A seleção passa a outro gaveteiro: acompanha.
        e.acompanhar_selecao(Some(GaveteiroRef { movel: m, item: 5 }));
        assert_eq!(e.aberto, Some(GaveteiroRef { movel: m, item: 5 }));
        // Voltar a A (mudou em relação ao último) também acompanha.
        assert_eq!(e.acompanhar_selecao(Some(a)), Some(a));
        // Sem gaveteiro na seleção, nada muda; fechado, a seleção não abre nada.
        assert_eq!(e.acompanhar_selecao(None), Some(a));
        e.fechar();
        assert_eq!(e.acompanhar_selecao(Some(a)), None);
    }
}

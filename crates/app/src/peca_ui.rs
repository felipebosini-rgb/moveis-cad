//! O painel "Peça selecionada" da bandeja direita: o que ele mostra e o que cada botão faz.
//!
//! Toda a regra (profundidade e recuos, material, ajustes, desfazer) mora no pacote `editor`
//! (`Sessao::pecas_do_painel` e as ações de `sessao/peca.rs`); aqui se monta o **texto** a
//! partir do [`PainelDaPeca`] e se traduz cada clique numa chamada da [`Sessao`]. Cada botão é
//! uma ação (um passo de desfazer); o Slint só devolve o número do botão. O que não toca na
//! janela fica em funções puras, com teste; o espelho na interface está no fim do arquivo.
//!
//! Com várias peças selecionadas, o Enter num campo e o clique no material aplicam a **todas**
//! as peças da receita selecionadas, num passo só (a seleção não guarda a ordem de escolha: não
//! há "primeira" peça). "Aplicar às selecionadas (N)" **repete** o que a pessoa fez por último:
//! o campo digitado e ainda não aplicado (com o texto dele) ou, não havendo, o último material
//! escolhido ou o último campo em que deu Enter. Esse "último" vale só enquanto o projeto não
//! muda por fora do painel (um desfazer, por exemplo, o esquece).

use editor::{
    CampoDaPeca, Comum, ErroEdicao, Item, PainelDaPeca, PedidoDoPainel, ResultadoDaPeca, Sessao,
    movel::MaterialDoMovel, peca::TEXTO_DA_ESPESSURA,
};
use modelo::{Id, Material, Movel};

use crate::formato;
use crate::movel_ui::medida_em_mm;

/// Quantas chapas do catálogo do projeto a lista de materiais mostra (além das que precisam
/// aparecer: o material atual e o calculado das peças).
const MAXIMO_DE_MATERIAIS: usize = 12;

/// Os materiais que a lista mostra, em ordem de nome: o atual e o calculado das peças
/// selecionadas sempre aparecem, e o resto completa até [`MAXIMO_DE_MATERIAIS`]. O índice de
/// cada opção da tela é a posição **nesta lista** (`trocar_material` usa a mesma conta).
pub fn materiais_mostrados(painel: &PainelDaPeca) -> Vec<&MaterialDoMovel> {
    let obrigatorio = |id: Id<Material>| {
        painel
            .pecas
            .iter()
            .any(|p| p.material == id || p.material_calculado == Some(id))
    };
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

/// Os três campos de medida, na ordem da tela.
pub const CAMPOS: [CampoDaPeca; 3] = [
    CampoDaPeca::Profundidade,
    CampoDaPeca::RecuoFrontal,
    CampoDaPeca::RecuoDoFundo,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcaoDeMaterial {
    pub texto: String,
    pub detalhe: String,
    pub ativo: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CampoDaTela {
    pub rotulo: &'static str,
    pub valor: String,
    /// As peças escolhidas têm valores diferentes: o campo fica vazio e diz "varia".
    pub vazio: bool,
    /// Nenhuma das peças tem o campo: ele some e a dica diz por quê.
    pub oculto: bool,
}

/// O painel como a tela o desenha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextosDaPeca {
    pub titulo: String,
    pub medidas: String,
    pub fora_da_receita: String,
    pub materiais: Vec<OpcaoDeMaterial>,
    pub material_atual: String,
    pub copiado: String,
    pub pode_colar: bool,
    pub espessura: String,
    pub aviso_de_espessura: String,
    pub campos: [CampoDaTela; 3],
    pub dica_dos_campos: String,
    pub nota_de_varias: String,
    pub texto_de_aplicar: String,
    pub varias: bool,
    pub ajustes: Vec<String>,
    pub tem_ajuste: bool,
    pub texto_de_voltar: String,
}

fn campo(rotulo: &'static str, comum: Comum<modelo::Medida>) -> CampoDaTela {
    match comum {
        Comum::Igual(m) => CampoDaTela {
            rotulo,
            valor: medida_em_mm(m),
            vazio: false,
            oculto: false,
        },
        Comum::Diverge => CampoDaTela {
            rotulo,
            valor: String::new(),
            vazio: true,
            oculto: false,
        },
        Comum::NaoSeAplica => CampoDaTela {
            rotulo,
            valor: String::new(),
            vazio: false,
            oculto: true,
        },
    }
}

/// Os textos do painel a partir dos dados do editor.
pub fn textos(painel: &PainelDaPeca) -> TextosDaPeca {
    let principal = painel.principal();
    let uma = painel.quantas() == 1;
    let campos = [
        campo("Profundidade", painel.profundidade),
        campo("Recuo frontal", painel.recuo_frontal),
        campo("Recuo do fundo", painel.recuo_do_fundo),
    ];
    let sem_campos = campos.iter().all(|c| c.oculto);
    let dica_dos_campos = if sem_campos {
        let motivo = painel
            .pecas
            .iter()
            .find_map(|p| p.motivo_sem_profundidade)
            .unwrap_or("a peça não tem medida ao longo da profundidade do móvel");
        format!("Profundidade e recuos ocultos: {motivo}.")
    } else {
        "mm. Aceita 720, 72cm ou 0,72m; Enter aplica.".to_owned()
    };
    let material_atual = match painel.material {
        Comum::Igual(_) => principal.nome_do_material.clone(),
        _ => "materiais diferentes".to_owned(),
    };
    let atual = match painel.material {
        Comum::Igual(id) => Some(id),
        _ => None,
    };
    let espessura = match painel.espessura {
        Comum::Igual(m) => format!("{} mm", formato::mm(m.mm())),
        _ => "varia".to_owned(),
    };
    TextosDaPeca {
        titulo: painel.titulo.clone(),
        medidas: if uma {
            format!(
                "{} × {} × {} mm",
                formato::mm(principal.comprimento.mm()),
                formato::mm(principal.largura.mm()),
                formato::mm(principal.espessura.mm())
            )
        } else {
            String::new()
        },
        fora_da_receita: match painel.fora_da_receita {
            0 => String::new(),
            1 => "Mais 1 chapa escolhida não vem da receita: este painel não a edita.".to_owned(),
            n => {
                format!("Mais {n} chapas escolhidas não vêm da receita: este painel não as edita.")
            }
        },
        materiais: materiais_mostrados(painel)
            .into_iter()
            .map(|m| OpcaoDeMaterial {
                texto: m.nome.clone(),
                detalhe: m
                    .espessura_mm
                    .map_or_else(String::new, |e| format!("{} mm", formato::mm(e))),
                ativo: atual == Some(m.id),
            })
            .collect(),
        material_atual,
        copiado: painel
            .material_copiado
            .as_ref()
            .map_or_else(String::new, |m| m.nome.clone()),
        pode_colar: painel.material_copiado.is_some(),
        espessura,
        aviso_de_espessura: painel
            .aviso_de_espessura
            .map_or_else(String::new, |a| format!("Atenção: {a}.")),
        campos,
        dica_dos_campos,
        nota_de_varias: if uma {
            String::new()
        } else {
            format!(
                "Enter e a lista de materiais valem para as {} peças selecionadas, num passo \
                 só; \"Aplicar às selecionadas\" repete o último valor ou material escolhido.",
                painel.quantas()
            )
        },
        texto_de_aplicar: painel.texto_de_aplicar_as_selecionadas(),
        varias: !uma,
        ajustes: painel.ajustes().iter().map(|a| a.frase.clone()).collect(),
        tem_ajuste: painel.tem_ajuste,
        texto_de_voltar: if uma {
            "Voltar ao calculado".to_owned()
        } else {
            "Voltar ao calculado das selecionadas".to_owned()
        },
    }
}

/// O que uma ação do painel deixa para a mensagem da tela: o aviso (peças puladas, espessura) e
/// as pendências do motor (dobradiça descartada, por exemplo).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resposta {
    pub aviso: Option<String>,
    pub pendencias: Vec<String>,
}

impl From<ResultadoDaPeca> for Resposta {
    fn from(r: ResultadoDaPeca) -> Self {
        Self {
            aviso: r.aviso,
            pendencias: r
                .resultado
                .pendencias()
                .iter()
                .map(ToString::to_string)
                .collect(),
        }
    }
}

impl From<editor::ResultadoDaEdicao> for Resposta {
    fn from(r: editor::ResultadoDaEdicao) -> Self {
        Self {
            aviso: None,
            pendencias: r.pendencias().iter().map(ToString::to_string).collect(),
        }
    }
}

fn frase(e: ErroEdicao) -> String {
    e.to_string()
}

/// Troca o material de todas as peças selecionadas (o `indice` é o da lista mostrada).
pub fn trocar_material(
    sessao: &mut Sessao,
    painel: &PainelDaPeca,
    indice: usize,
) -> Result<(Resposta, PedidoDoPainel), String> {
    let id = materiais_mostrados(painel)
        .get(indice)
        .map(|m| m.id)
        .ok_or("Esse material não vale mais; tente de novo.")?;
    let pedido = PedidoDoPainel::Material(id);
    sessao
        .trocar_material_da_peca(id)
        .map(|r| (r.into(), pedido))
        .map_err(frase)
}

/// Enter num dos três campos: grava em todas as peças selecionadas, num passo só.
pub fn aplicar_campo(
    sessao: &mut Sessao,
    campo: usize,
    texto: &str,
) -> Result<(Resposta, PedidoDoPainel), String> {
    let campo = *CAMPOS.get(campo).ok_or("Esse campo não existe.")?;
    sessao
        .aplicar_no_painel_da_peca(campo, texto)
        .map(|r| (r.into(), PedidoDoPainel::Campo(campo, texto.to_owned())))
        .map_err(frase)
}

/// "Aplicar às selecionadas (N)": o campo digitado (`digitado >= 0`, com o `texto`) ou, sem ele,
/// o `ultimo` pedido; sem nenhum dos dois, a frase que diz o que fazer.
pub fn aplicar_as_selecionadas(
    sessao: &mut Sessao,
    digitado: i32,
    texto: &str,
    ultimo: Option<&PedidoDoPainel>,
) -> Result<Resposta, String> {
    let pedido = match usize::try_from(digitado).ok().and_then(|i| CAMPOS.get(i)) {
        Some(campo) => PedidoDoPainel::Campo(*campo, texto.to_owned()),
        None => ultimo.cloned().ok_or(
            "Escolha um material ou digite um valor num campo antes de aplicar às selecionadas.",
        )?,
    };
    sessao
        .aplicar_as_selecionadas_do_painel(pedido)
        .map(Resposta::from)
        .map_err(frase)
}

/// "Desfazer este ajuste": a linha `indice` da lista "Ajustes nesta peça".
pub fn desfazer_ajuste(
    sessao: &mut Sessao,
    painel: &PainelDaPeca,
    indice: usize,
) -> Result<Resposta, String> {
    let ajuste = painel
        .ajustes()
        .get(indice)
        .ok_or("Esse ajuste não vale mais; tente de novo.")?;
    sessao
        .desfazer_ajuste(ajuste)
        .map(Resposta::from)
        .map_err(frase)
}

/// "Voltar ao calculado": da peça, ou das selecionadas quando são várias.
pub fn voltar_ao_calculado(sessao: &mut Sessao, varias: bool) -> Result<Resposta, String> {
    if varias {
        sessao.voltar_ao_calculado_das_selecionadas()
    } else {
        sessao.voltar_ao_calculado()
    }
    .map(Resposta::from)
    .map_err(frase)
}

/// "Copiar material": guarda na sessão o material das peças selecionadas (só vale se é comum).
pub fn copiar_material(sessao: &mut Sessao) -> Result<Resposta, String> {
    sessao
        .copiar_material_da_peca()
        .map(|_| Resposta::default())
        .map_err(frase)
}

/// "Colar material": o copiado em todas as peças selecionadas.
pub fn colar_material(sessao: &mut Sessao) -> Result<Resposta, String> {
    sessao.colar_material().map(Resposta::from).map_err(frase)
}

/// Apaga os ajustes órfãos do móvel (o botão do painel do móvel).
pub fn apagar_orfaos(sessao: &mut Sessao, movel: Id<Movel>) -> Result<Vec<String>, String> {
    sessao
        .apagar_ajustes_orfaos(movel)
        .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
        .map_err(frase)
}

// ------------------------------------------------------------------------------------------
// A ligação com a janela (Slint).
// ------------------------------------------------------------------------------------------

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{CampoPecaUi, Estado, Janela, OpcaoPecaUi, PecaUi};

/// O que a bandeja guarda do painel da peça entre um quadro e outro.
#[derive(Default)]
pub struct EstadoDaPeca {
    painel: Option<PainelDaPeca>,
    /// Para que versão do projeto, seleção e geração o painel foi montado.
    chave: Option<(u64, Vec<Item>, u64)>,
    /// Sobe a cada clique ou recusa: força montar o painel de novo.
    geracao: u64,
    erro: String,
    aviso: String,
    pendencias: Vec<String>,
    /// O último material ou campo aplicado, para "Aplicar às selecionadas".
    ultimo: Option<PedidoDoPainel>,
    /// A versão do projeto logo depois da última ação do painel: se ela muda por fora (um
    /// desfazer, outra edição), o `ultimo` não vale mais.
    versao_do_ultimo: u64,
    /// A seleção que o painel mostrou por último.
    selecao: Vec<Item>,
}

impl EstadoDaPeca {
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

    /// Troca de seleção: a mensagem e o último pedido da peça anterior somem.
    fn selecionar(&mut self, selecao: Vec<Item>) {
        if self.selecao != selecao {
            self.selecao = selecao;
            self.geracao += 1;
            self.erro.clear();
            self.aviso.clear();
            self.pendencias.clear();
            self.ultimo = None;
        }
    }

    /// O `ultimo` só vale se o projeto continua como a última ação do painel o deixou.
    fn conferir_versao(&mut self, versao: u64) {
        if self.ultimo.is_some() && self.versao_do_ultimo != versao {
            self.ultimo = None;
        }
    }

    fn registrar(&mut self, resultado: Result<Resposta, String>) {
        self.geracao += 1;
        match resultado {
            Ok(r) => {
                self.erro.clear();
                self.aviso = r.aviso.unwrap_or_default();
                self.pendencias = r.pendencias;
            }
            Err(e) => {
                self.erro = e;
                self.aviso.clear();
                self.pendencias.clear();
            }
        }
    }
}

fn lista<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

/// Copia o painel da peça para a janela (só refaz o que mudou).
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let selecao: Vec<Item> = e.projeto.sessao.selecao().itens().collect();
    e.painel_peca.selecionar(selecao.clone());
    e.painel_peca
        .conferir_versao(e.projeto.sessao.versao_do_projeto());
    let ui = app.global::<PecaUi>();
    let chave = (
        e.projeto.sessao.versao_do_projeto(),
        selecao,
        e.painel_peca.geracao,
    );
    if e.painel_peca.chave.as_ref() == Some(&chave) {
        return;
    }
    e.painel_peca.chave = Some(chave);
    let Some(painel) = e.projeto.sessao.pecas_do_painel() else {
        e.painel_peca.painel = None;
        ui.set_ativo(false);
        return;
    };
    let t = textos(&painel);
    ui.set_ativo(true);
    ui.set_versao(e.painel_peca.geracao as i32);
    ui.set_digitado(-1);
    ui.set_texto_digitado("".into());
    ui.set_titulo(t.titulo.as_str().into());
    ui.set_medidas(t.medidas.as_str().into());
    ui.set_fora_da_receita(t.fora_da_receita.as_str().into());
    ui.set_materiais(lista(
        t.materiais
            .iter()
            .map(|m| OpcaoPecaUi {
                texto: m.texto.as_str().into(),
                detalhe: m.detalhe.as_str().into(),
                ativo: m.ativo,
            })
            .collect(),
    ));
    ui.set_material_atual(t.material_atual.as_str().into());
    ui.set_copiado(t.copiado.as_str().into());
    ui.set_pode_colar(t.pode_colar);
    ui.set_espessura(t.espessura.as_str().into());
    ui.set_texto_espessura(TEXTO_DA_ESPESSURA.into());
    ui.set_aviso_espessura(t.aviso_de_espessura.as_str().into());
    ui.set_campos(lista(
        t.campos
            .iter()
            .map(|c| CampoPecaUi {
                rotulo: c.rotulo.into(),
                valor: c.valor.as_str().into(),
                vazio: c.vazio,
                oculto: c.oculto,
            })
            .collect(),
    ));
    ui.set_dica_dos_campos(t.dica_dos_campos.as_str().into());
    ui.set_nota_varias(t.nota_de_varias.as_str().into());
    ui.set_texto_aplicar(t.texto_de_aplicar.as_str().into());
    ui.set_varias(t.varias);
    ui.set_ajustes(lista(
        t.ajustes
            .iter()
            .map(|a| SharedString::from(a.as_str()))
            .collect(),
    ));
    ui.set_tem_ajuste(t.tem_ajuste);
    ui.set_texto_voltar(t.texto_de_voltar.as_str().into());
    ui.set_erro(e.painel_peca.erro.as_str().into());
    ui.set_aviso(e.painel_peca.aviso.as_str().into());
    ui.set_pendencias(lista(
        e.painel_peca
            .pendencias
            .iter()
            .map(|p| SharedString::from(p.as_str()))
            .collect(),
    ));
    e.painel_peca.painel = Some(painel);
}

/// Liga os callbacks do painel.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<PecaUi>();

    /// Roda `f` sobre o painel mostrado e guarda o resultado para a próxima montagem.
    fn rodar(ctx: &Ctx, f: impl FnOnce(&mut Estado, &PainelDaPeca) -> Result<Resposta, String>) {
        ctx.com_estado_e_janela(|app, e| {
            let Some(painel) = e.painel_peca.painel.clone() else {
                return;
            };
            let resultado = f(e, &painel);
            e.painel_peca.registrar(resultado);
            e.painel_peca.versao_do_ultimo = e.projeto.sessao.versao_do_projeto();
            crate::redesenhar(app, e);
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_material(move |i| {
            rodar(&ctx, |e, painel| {
                let i = usize::try_from(i).map_err(|_| "Material desconhecido.".to_owned())?;
                let (resposta, pedido) = trocar_material(&mut e.projeto.sessao, painel, i)?;
                e.painel_peca.ultimo = Some(pedido);
                Ok(resposta)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_copiar(move || {
            rodar(&ctx, |e, _| copiar_material(&mut e.projeto.sessao));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_colar(move || {
            rodar(&ctx, |e, _| colar_material(&mut e.projeto.sessao));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_campo(move |i, texto| {
            rodar(&ctx, |e, _| {
                let i = usize::try_from(i).map_err(|_| "Campo desconhecido.".to_owned())?;
                let (resposta, pedido) = aplicar_campo(&mut e.projeto.sessao, i, texto.as_str())?;
                e.painel_peca.ultimo = Some(pedido);
                Ok(resposta)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_selecionadas(move |digitado, texto| {
            rodar(&ctx, |e, _| {
                aplicar_as_selecionadas(
                    &mut e.projeto.sessao,
                    digitado,
                    texto.as_str(),
                    e.painel_peca.ultimo.as_ref(),
                )
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_desfazer(move |i| {
            rodar(&ctx, |e, painel| {
                let i = usize::try_from(i).map_err(|_| "Ajuste desconhecido.".to_owned())?;
                desfazer_ajuste(&mut e.projeto.sessao, painel, i)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_voltar(move || {
            rodar(&ctx, |e, painel| {
                voltar_ao_calculado(&mut e.projeto.sessao, painel.quantas() > 1)
            });
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use catalogo::CatalogoDaEmpresa;
    use editor::{ModoSelecao, PedidoDeInsercao, PontoDePartida};
    use modelo::{Chapa, ItemFerragem, Material, Medida, Papel, RegraFuracao, TipoMaterial};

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

    fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
        ItemFerragem {
            forma: Default::default(),
            nome: codigo.into(),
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

    fn catalogo() -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![
                chapa("MDF-B18", "MDF Branco 18", 18),
                chapa("MDF-B06", "MDF Branco 6", 6),
                chapa("MDF-M18", "MDF Madeirado 18", 18),
                fita("FITA-B"),
            ],
            itens: vec![
                item("MINIFIX", RegraFuracao::minifix()),
                item("CAVILHA", RegraFuracao::cavilha()),
                item("SUPORTE", RegraFuracao::suporte_prateleira()),
                item("DOB-35", RegraFuracao::dobradica_caneco()),
                item("PUX-128", RegraFuracao::puxador()),
                item("COR-45", RegraFuracao::corredica_telescopica()),
                item("PIS-80", RegraFuracao::pistao()),
            ],
            ..CatalogoDaEmpresa::default()
        }
    }

    fn com_balcao() -> (Sessao, Id<Movel>) {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(
                &PedidoDeInsercao {
                    partida: PontoDePartida::Balcao,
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
        (s, m)
    }

    fn da_peca(s: &Sessao, m: Id<Movel>, papel: Papel) -> Id<Chapa> {
        s.projeto()
            .chapas_do_movel(m)
            .find(|(_, c)| c.chave().is_some_and(|k| k.papel == papel))
            .map(|(id, _)| id)
            .unwrap_or_else(|| panic!("sem a peça {papel:?}"))
    }

    fn selecionar(s: &mut Sessao, m: Id<Movel>, papeis: &[Papel]) {
        let ids: Vec<_> = papeis.iter().map(|p| da_peca(s, m, p.clone())).collect();
        s.selecionar_chapas(m, &ids, ModoSelecao::Substituir);
    }

    #[test]
    fn uma_lateral_mostra_nome_medidas_material_e_os_tres_campos() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::LateralEsquerda]);
        let t = textos(&s.pecas_do_painel().unwrap());
        assert_eq!(t.titulo, "Lateral esquerda");
        assert!(t.medidas.ends_with(" × 18 mm"), "{}", t.medidas);
        assert_eq!(t.material_atual, "MDF Branco 18");
        // Só as chapas do catálogo; a opção do material atual vem marcada.
        assert_eq!(t.materiais.len(), 3);
        let ativas: Vec<_> = t.materiais.iter().filter(|o| o.ativo).collect();
        assert_eq!(ativas.len(), 1);
        assert_eq!(ativas[0].texto, "MDF Branco 18");
        assert_eq!(t.espessura, "18 mm");
        assert!(t.campos.iter().all(|c| !c.oculto && !c.vazio));
        assert_eq!(t.campos[0].valor, "560");
        assert_eq!(t.campos[1].valor, "0");
        assert!(!t.varias && t.ajustes.is_empty() && !t.tem_ajuste);
        assert!(!t.pode_colar && t.copiado.is_empty());
    }

    #[test]
    fn peca_sem_extensao_em_y_oculta_os_campos_e_diz_por_que() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::Fundo]);
        let t = textos(&s.pecas_do_painel().unwrap());
        assert!(t.campos.iter().all(|c| c.oculto));
        assert!(
            t.dica_dos_campos
                .starts_with("Profundidade e recuos ocultos")
        );
    }

    #[test]
    fn enter_no_campo_grava_o_ajuste_e_o_botao_desfaz_so_ele() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::LateralEsquerda]);
        let (resposta, pedido) = aplicar_campo(&mut s, 0, "50cm").unwrap();
        // O que o motor descartou por causa da nova medida chega como frases (aqui, a travessa
        // e as dobradiças que deixam de caber); a tela as mostra, não as engole.
        assert!(resposta.pendencias.iter().all(|p| !p.is_empty()));
        assert_eq!(
            pedido,
            PedidoDoPainel::Campo(CampoDaPeca::Profundidade, "50cm".into())
        );
        let painel = s.pecas_do_painel().unwrap();
        let t = textos(&painel);
        assert_eq!(t.campos[0].valor, "500");
        assert!(t.tem_ajuste);
        assert!(!t.ajustes.is_empty());
        assert!(s.pode_desfazer());
        // Desfazer este ajuste: a lista esvazia e a profundidade volta.
        desfazer_ajuste(&mut s, &painel, 0).unwrap();
        let t = textos(&s.pecas_do_painel().unwrap());
        assert!(t.ajustes.is_empty() && !t.tem_ajuste);
        assert_eq!(t.campos[0].valor, "560");
        // Sem ajuste, "Voltar ao calculado" é recusado com a frase do editor.
        assert!(voltar_ao_calculado(&mut s, false).is_err());
    }

    #[test]
    fn voltar_ao_calculado_tira_todos_os_ajustes_da_peca() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::LateralEsquerda]);
        aplicar_campo(&mut s, 0, "500").unwrap();
        aplicar_campo(&mut s, 1, "20").unwrap();
        assert!(textos(&s.pecas_do_painel().unwrap()).tem_ajuste);
        voltar_ao_calculado(&mut s, false).unwrap();
        let t = textos(&s.pecas_do_painel().unwrap());
        assert!(!t.tem_ajuste && t.ajustes.is_empty());
        assert_eq!(t.campos[0].valor, "560");
    }

    #[test]
    fn recusa_do_editor_vira_frase_e_nao_muda_nada() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::LateralEsquerda]);
        let erro = aplicar_campo(&mut s, 0, "0").unwrap_err();
        assert!(!erro.is_empty());
        let erro = aplicar_campo(&mut s, 0, "abc").unwrap_err();
        assert!(!erro.is_empty());
        assert!(aplicar_campo(&mut s, 7, "10").is_err());
        assert!(!textos(&s.pecas_do_painel().unwrap()).tem_ajuste);
    }

    #[test]
    fn varias_pecas_titulo_aplicar_e_recuo_numa_porta_e_pulado() {
        let (mut s, m) = com_balcao();
        selecionar(
            &mut s,
            m,
            &[Papel::LateralEsquerda, Papel::LateralDireita, Papel::Porta],
        );
        let painel = s.pecas_do_painel().unwrap();
        let t = textos(&painel);
        assert_eq!(t.titulo, "3 peças");
        assert_eq!(t.texto_de_aplicar, "Aplicar às selecionadas (3)");
        assert!(t.varias && t.medidas.is_empty() && !t.nota_de_varias.is_empty());
        assert!(t.campos.iter().all(|c| !c.oculto));
        assert_eq!(t.texto_de_voltar, "Voltar ao calculado das selecionadas");
        // Sem campo digitado nem pedido anterior: a frase diz o que fazer.
        let erro = aplicar_as_selecionadas(&mut s, -1, "", None).unwrap_err();
        assert!(erro.contains("Escolha um material"), "{erro}");
        // Campo digitado: vale nas duas laterais e a porta é pulada, relatada no aviso.
        let resposta = aplicar_as_selecionadas(&mut s, 1, "20", None).unwrap();
        let aviso = resposta.aviso.expect("a porta foi pulada");
        assert!(aviso.contains("1 de 3 peças"), "{aviso}");
        assert!(aviso.contains("recuo frontal"), "{aviso}");
        let t = textos(&s.pecas_do_painel().unwrap());
        assert!(t.tem_ajuste);
        // Um passo só desfaz as duas laterais.
        s.desfazer();
        assert!(!textos(&s.pecas_do_painel().unwrap()).tem_ajuste);
    }

    #[test]
    fn material_com_duas_selecionadas_muda_as_duas_num_passo() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::LateralEsquerda, Papel::LateralDireita]);
        let painel = s.pecas_do_painel().unwrap();
        let indice = materiais_mostrados(&painel)
            .iter()
            .position(|x| x.nome == "MDF Madeirado 18")
            .unwrap();
        trocar_material(&mut s, &painel, indice).unwrap();
        let t = textos(&s.pecas_do_painel().unwrap());
        assert_eq!(t.material_atual, "MDF Madeirado 18");
        assert!(t.nota_de_varias.contains("valem para as 2 peças"));
        // Um desfazer volta as duas.
        s.desfazer();
        let t = textos(&s.pecas_do_painel().unwrap());
        assert_eq!(t.material_atual, "MDF Branco 18");
    }

    #[test]
    fn aplicar_sem_digitar_repete_o_ultimo_material_escolhido() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::LateralEsquerda]);
        let painel = s.pecas_do_painel().unwrap();
        let indice = materiais_mostrados(&painel)
            .iter()
            .position(|x| x.nome == "MDF Madeirado 18")
            .unwrap();
        let (_, pedido) = trocar_material(&mut s, &painel, indice).unwrap();
        // Outra seleção: o último pedido é reaplicado nas duas, num passo só.
        selecionar(&mut s, m, &[Papel::LateralEsquerda, Papel::LateralDireita]);
        let t = textos(&s.pecas_do_painel().unwrap());
        assert_eq!(t.material_atual, "materiais diferentes");
        assert!(t.materiais.iter().all(|o| !o.ativo));
        aplicar_as_selecionadas(&mut s, -1, "", Some(&pedido)).unwrap();
        let t = textos(&s.pecas_do_painel().unwrap());
        assert_eq!(t.material_atual, "MDF Madeirado 18");
    }

    #[test]
    fn a_lista_de_materiais_vem_por_nome_e_sempre_traz_o_atual_e_o_calculado() {
        let (s0, m) = com_balcao();
        // Muitas chapas no projeto: a lista passa de 12.
        let mut p = s0.projeto().clone();
        p.transacao("chapas", |tx| {
            for i in 1..=15 {
                tx.inserir(chapa(&format!("Z{i:02}"), &format!("Zeta {i:02}"), 18));
            }
            Ok(())
        })
        .unwrap();
        let mut s = Sessao::com_projeto(p);
        selecionar(&mut s, m, &[Papel::LateralEsquerda]);
        // O material atual é o último por nome; o calculado é o primeiro (MDF Branco 18).
        let ultimo = s
            .projeto()
            .materiais()
            .iter()
            .find(|(_, x)| x.nome == "Zeta 15")
            .map(|(id, _)| id)
            .unwrap();
        s.trocar_material_da_peca(ultimo).unwrap();
        let painel = s.pecas_do_painel().unwrap();
        assert!(painel.materiais.len() > MAXIMO_DE_MATERIAIS);
        let mostrados = materiais_mostrados(&painel);
        assert_eq!(mostrados.len(), MAXIMO_DE_MATERIAIS);
        let nomes: Vec<&str> = mostrados.iter().map(|x| x.nome.as_str()).collect();
        assert!(nomes.contains(&"Zeta 15"), "{nomes:?}");
        assert!(nomes.contains(&"MDF Branco 18"), "{nomes:?}");
        let mut ordenados = nomes.clone();
        ordenados.sort_unstable();
        assert_eq!(nomes, ordenados);
        let t = textos(&painel);
        assert_eq!(t.materiais.len(), MAXIMO_DE_MATERIAIS);
        assert_eq!(t.materiais.iter().filter(|o| o.ativo).count(), 1);
        // O índice da tela é o da lista mostrada: clicar no calculado volta o material.
        let i = nomes.iter().position(|n| *n == "MDF Branco 18").unwrap();
        trocar_material(&mut s, &painel, i).unwrap();
        assert_eq!(
            textos(&s.pecas_do_painel().unwrap()).material_atual,
            "MDF Branco 18"
        );
    }

    #[test]
    fn copiar_e_colar_material() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::LateralEsquerda]);
        assert!(colar_material(&mut s).is_err());
        let painel = s.pecas_do_painel().unwrap();
        let indice = painel
            .materiais
            .iter()
            .position(|x| x.nome == "MDF Madeirado 18")
            .unwrap();
        trocar_material(&mut s, &painel, indice).unwrap();
        copiar_material(&mut s).unwrap();
        let t = textos(&s.pecas_do_painel().unwrap());
        assert_eq!(t.copiado, "MDF Madeirado 18");
        assert!(t.pode_colar);
        selecionar(&mut s, m, &[Papel::LateralDireita]);
        colar_material(&mut s).unwrap();
        assert_eq!(
            textos(&s.pecas_do_painel().unwrap()).material_atual,
            "MDF Madeirado 18"
        );
    }

    #[test]
    fn material_de_outra_espessura_traz_o_aviso_de_espessura() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::LateralEsquerda]);
        let painel = s.pecas_do_painel().unwrap();
        let indice = painel
            .materiais
            .iter()
            .position(|x| x.nome == "MDF Branco 6")
            .unwrap();
        let (resposta, _) = trocar_material(&mut s, &painel, indice).unwrap();
        assert!(resposta.aviso.is_some());
        let t = textos(&s.pecas_do_painel().unwrap());
        assert_eq!(t.espessura, "6 mm");
        assert!(
            t.aviso_de_espessura
                .starts_with("Atenção: as peças vizinhas")
        );
    }

    fn resposta_com_aviso() -> Resposta {
        Resposta {
            aviso: Some("2 de 5 peças".into()),
            pendencias: vec!["dobradiça descartada".into()],
        }
    }

    #[test]
    fn refazer_sobe_a_geracao_sem_apagar_erro_nem_pendencias() {
        let mut e = EstadoDaPeca::default();
        e.registrar(Ok(resposta_com_aviso()));
        e.erro = "recusado".to_string();
        let g = e.geracao;
        e.refazer();
        assert_eq!(e.geracao, g + 1);
        assert_eq!(e.erro, "recusado");
        assert_eq!(e.aviso, "2 de 5 peças");
        assert_eq!(e.pendencias.len(), 1);
    }

    #[test]
    fn o_estado_limpa_mensagem_e_pedido_ao_trocar_de_selecao() {
        let (s, m) = com_balcao();
        let esquerda = da_peca(&s, m, Papel::LateralEsquerda);
        let direita = da_peca(&s, m, Papel::LateralDireita);
        let mut e = EstadoDaPeca::default();
        e.selecionar(vec![Item::Chapa(esquerda)]);
        e.registrar(Err("recusado".into()));
        e.ultimo = Some(PedidoDoPainel::Campo(CampoDaPeca::RecuoFrontal, "1".into()));
        assert_eq!(e.erro, "recusado");
        e.registrar(Ok(resposta_com_aviso()));
        assert!(e.erro.is_empty());
        assert_eq!((e.aviso.as_str(), e.pendencias.len()), ("2 de 5 peças", 1));
        // A mesma seleção: nada muda.
        let g = e.geracao;
        e.selecionar(vec![Item::Chapa(esquerda)]);
        assert_eq!(e.geracao, g);
        assert!(e.ultimo.is_some() && !e.aviso.is_empty());
        // Outra seleção: a mensagem e o último pedido da peça anterior somem.
        e.selecionar(vec![Item::Chapa(direita)]);
        assert_eq!(e.geracao, g + 1);
        assert!(e.erro.is_empty() && e.aviso.is_empty() && e.pendencias.is_empty());
        assert!(e.ultimo.is_none());
    }

    #[test]
    fn o_ultimo_pedido_nao_sobrevive_ao_desfazer() {
        let (mut s, m) = com_balcao();
        selecionar(&mut s, m, &[Papel::LateralEsquerda, Papel::LateralDireita]);
        let mut e = EstadoDaPeca::default();
        let (_, pedido) = aplicar_campo(&mut s, 0, "500").unwrap();
        e.ultimo = Some(pedido);
        e.versao_do_ultimo = s.versao_do_projeto();
        // Nada mudou por fora: o pedido vale.
        e.conferir_versao(s.versao_do_projeto());
        assert!(e.ultimo.is_some());
        // Um desfazer: o 500 desfeito não é reaplicado por "Aplicar às selecionadas".
        s.desfazer();
        e.conferir_versao(s.versao_do_projeto());
        assert!(e.ultimo.is_none());
        assert!(aplicar_as_selecionadas(&mut s, -1, "", e.ultimo.as_ref()).is_err());
    }

    #[test]
    fn apagar_orfaos_sem_orfao_e_recusado() {
        let (mut s, m) = com_balcao();
        assert!(s.ajustes_orfaos_do_movel(m).is_empty());
        assert!(apagar_orfaos(&mut s, m).is_err());
    }
}

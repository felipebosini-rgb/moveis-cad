//! Passo 1 do cálculo: a receita gera as chapas da caixa, do interior e das frentes, cada uma
//! com sua chave estável, e as intenções de ferragem.

use std::collections::{BTreeMap, BTreeSet};

use modelo::{
    Base, BordasComFita, BordasDePainel, Chapa, Chave, Conteudo, Fitas, Fundo, Id, Item, Material,
    Medida, Movel, Origem, Receita, Trecho, Vao, Veio,
};

use crate::catalogo::{Catalogo, dados_chapa};
use crate::geometria::{Aabb, ChapaNoEspaco, Direcao, Eixo, Faixas, Orientacao};
use crate::medidas::{arredondar, metade};
use crate::motor::ErroGeracao;
use crate::motor::arremate;
use crate::motor::canto;
use crate::motor::conflitos::{self, Ignorado};
use crate::motor::correr::PlanoDeCorrer;
use crate::motor::intencao::Intencao;
use crate::motor::interior::{GeometriaDoVao, VaoGeo};
use crate::motor::tamponamento;
use crate::pendencia::{CodigoPendencia, Pendencia};

/// Chapa gerada e o que o motor precisa lembrar dela.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Peca {
    pub chapa: Chapa,
    pub orientacao: Orientacao,
    /// Eixo do móvel em que corre o veio padrão.
    pub eixo_veio: Eixo,
}

/// Medidas da caixa já arredondadas a 0,1 mm.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Medidas {
    pub l: Medida,
    pub a: Medida,
    pub p: Medida,
    /// Espessuras da caixa, do fundo e das frentes.
    pub e: Medida,
    pub ef: Medida,
    pub efr: Medida,
    /// Altura da base (pés ou rodapé): `z` em que a caixa começa.
    pub zb: Medida,
    /// Profundidade das peças da caixa (sem o fundo sobreposto).
    pub pc: Medida,
    /// Face da frente do fundo: profundidade interna.
    pub yf: Medida,
}

/// Como as bordas de uma peça recebem fita.
#[derive(Clone)]
pub(crate) enum Fita {
    Regra(BordasComFita, Option<Id<Material>>),
    /// Peça em pé sem borda de frente (rodapé, peças da caixa da gaveta): bordas pela regra
    /// de painel ("cima" é a borda de normal +Z; as "pontas", as de normal horizontal).
    Painel(BordasDePainel, Option<Id<Material>>),
    /// Fita nas faces dadas (direções do trecho, traduzidas pela orientação da peça). Para
    /// o que não cabe numa regra: o tamponamento, que não tem a traseira e as pontas que
    /// encostam em outra peça.
    Faces(Vec<Direcao>, Option<Id<Material>>),
    Nenhuma,
}

pub(crate) struct Construcao<'a> {
    pub movel: Id<Movel>,
    pub receita: &'a Receita,
    /// O trecho que esta construção gera, a posição dele na receita (a do `trecho` das chaves)
    /// e onde ele começa em X (a soma das larguras dos anteriores).
    pub trecho: &'a Trecho,
    pub indice: u8,
    pub deslocamento_x: Medida,
    pub catalogo: &'a dyn Catalogo,
    pub m: Medidas,
    pub pecas: BTreeMap<Chave, Peca>,
    pub vaos: BTreeMap<u32, VaoGeo>,
    pub intencoes: Vec<Intencao>,
    pub pendencias: Vec<Pendencia>,
    /// Vão com gaveteiro → índice da frente que empresta sobreposição e puxador a ele (a
    /// primeira que cobre exatamente o vão; frente `Aberto` não empresta).
    pub emprestimos: BTreeMap<u32, usize>,
    /// Vãos cobertos por frente embutida: o interior deles recua a espessura da frente.
    pub embutidas: BTreeSet<u32>,
    /// Itens e frentes que não são gerados por conflito na receita (ver
    /// [`conflitos`](crate::motor::conflitos)).
    pub ignorados: BTreeSet<Ignorado>,
    /// Frentes de correr aceitas (pelo nó da frente): o vão das portas e a regra do trilho
    /// (ver [`correr`](crate::motor::correr)).
    pub correr: BTreeMap<u32, PlanoDeCorrer>,
    /// Vão das portas de correr → onde o interior dele começa em Y (o trilho e a folga).
    pub recuos: BTreeMap<u32, Medida>,
    /// Quanto o tampo (inteiro) e a base do trecho avançam para a frente (Y negativo) para
    /// receber o trilho das portas de correr por fora (zero sem elas).
    pub avanco_frontal: Medida,
    /// Frentes de correr cujo recuo do interior e avanço do tampo e da base **não valem**
    /// (a segunda passada de [`construir_trecho`], porque as folhas não saíram na primeira).
    pub sem_efeito: BTreeSet<u32>,
    /// Frentes de correr aceitas cujas folhas não foram geradas (folha estreita demais, altura
    /// que não cabe).
    pub correr_sem_folhas: BTreeSet<u32>,
}

pub(crate) fn espessura(
    c: &dyn Catalogo,
    campo: &'static str,
    id: Id<Material>,
) -> Result<Medida, ErroGeracao> {
    if c.material(id).is_none() {
        return Err(ErroGeracao::MaterialAusente {
            campo,
            material: id,
        });
    }
    let (e, _) = dados_chapa(c, id).ok_or(ErroGeracao::MaterialNaoEChapa {
        campo,
        material: id,
    })?;
    if e <= Medida::ZERO || !e.e_multiplo_de_decimo() {
        return Err(ErroGeracao::EspessuraInvalida {
            campo,
            espessura: e,
        });
    }
    Ok(e)
}

/// Altura da base (pés ou rodapé), onde a caixa começa: zero em chão e suspenso. É também a
/// base de comparação do canto aberto (ver [`canto`](crate::motor::canto)).
pub(crate) fn altura_da_base(base: &Base) -> Medida {
    base.altura_da_base()
}

impl Medidas {
    fn de(r: &Receita, t: &Trecho, c: &dyn Catalogo) -> Result<Self, ErroGeracao> {
        let cx = &t.caixa;
        let e = espessura(c, "caixa.material_caixa", cx.material_caixa)?;
        let ef = espessura(c, "caixa.material_fundo", cx.material_fundo)?;
        let efr = espessura(c, "caixa.material_frente", cx.material_frente)?;
        let p = arredondar(cx.profundidade);
        let zb = altura_da_base(&cx.base);
        let (pc, yf) = match r.padrao.fundo {
            Fundo::Rasgo {
                recuo,
                folga_largura,
                ..
            } => {
                let largura_rasgo = ef + folga_largura;
                let centro = p - arredondar(recuo) - metade(largura_rasgo);
                (p, arredondar(centro - metade(ef)))
            }
            Fundo::Sobreposto => (p - ef, p - ef),
            // Sem chapa atrás: o vão interno vai até a traseira da caixa.
            Fundo::SemFundo => (p, p),
        };
        Ok(Medidas {
            l: arredondar(cx.largura),
            a: arredondar(cx.altura),
            p,
            e,
            ef,
            efr,
            zb,
            pc,
            yf,
        })
    }
}

/// Bordas que levam fita por uma regra, traduzidas pela orientação da peça: "frente" é a
/// borda com normal −Y, "traseira" a borda com normal +Y.
/// Bordas de um painel em pé pela regra de painel.
fn bordas_de_painel(g: &ChapaNoEspaco, regra: BordasDePainel) -> Vec<modelo::Borda> {
    modelo::Borda::TODAS
        .into_iter()
        .filter(|b| {
            let n = g.normal_da_face(b.face());
            let cima = n == Direcao::MAIS_Z;
            let ponta = n.eixo != Eixo::Z;
            match regra {
                BordasDePainel::Nenhuma => false,
                BordasDePainel::SoCima => cima,
                BordasDePainel::CimaEPontas => cima || ponta,
                BordasDePainel::Todas => true,
            }
        })
        .collect()
}

fn bordas_por_regra(g: &ChapaNoEspaco, regra: BordasComFita) -> Vec<modelo::Borda> {
    let borda = |d: Direcao| g.face_com_normal(d).borda();
    match regra {
        BordasComFita::Nenhuma => Vec::new(),
        BordasComFita::SoFrente => borda(Direcao::MENOS_Y).into_iter().collect(),
        BordasComFita::TodasMenosTraseira => {
            let traseira = borda(Direcao::MAIS_Y);
            modelo::Borda::TODAS
                .into_iter()
                .filter(|b| Some(*b) != traseira)
                .collect()
        }
        BordasComFita::Todas => modelo::Borda::TODAS.to_vec(),
    }
}

/// Veio padrão: ao longo do eixo `eixo_veio` do móvel, se o material tiver veio.
pub(crate) fn veio_padrao(o: &Orientacao, eixo_veio: Eixo, tem_veio: bool) -> Veio {
    if !tem_veio {
        Veio::Indiferente
    } else if o.x.eixo == eixo_veio {
        Veio::Comprimento
    } else if o.y.eixo == eixo_veio {
        Veio::Largura
    } else {
        Veio::Indiferente
    }
}

impl<'a> Construcao<'a> {
    pub(crate) fn pendencia(&mut self, codigo: CodigoPendencia, chave: Option<Chave>, msg: String) {
        let p = Pendencia::nova(codigo, chave, msg);
        if !self.pendencias.contains(&p) {
            self.pendencias.push(p);
        }
    }

    /// Cria a peça que ocupa as faixas `(x, y, z)` com a orientação dada. Medida zero ou
    /// negativa vira pendência e a peça não é gerada (devolve `false`).
    ///
    /// Recebe as faixas, e não um `Aabb`, de propósito: a caixa é montada aqui dentro **sem
    /// pôr as faixas em ordem**. Uma faixa invertida (vão menor que as folgas, por exemplo)
    /// fica com extensão negativa e é recusada; com `Aabb::de_faixas`, que ordena, ela
    /// viraria uma peça válida em outro lugar e a trava nunca dispararia (foi assim que uma
    /// lateral de gaveta atravessou uma frente).
    pub(crate) fn nova_peca(
        &mut self,
        chave: Chave,
        material: Id<Material>,
        (x, y, z): Faixas,
        orientacao: Orientacao,
        fita: Fita,
        eixo_veio: Eixo,
    ) -> bool {
        // As faixas vêm no sistema do trecho (desde o F2a o trecho sai reto, sem deslocamento).
        let caixa = Aabb {
            min: [x.0 + self.deslocamento_x, y.0, z.0],
            max: [x.1 + self.deslocamento_x, y.1, z.1],
        };
        if Eixo::TODOS
            .iter()
            .any(|e| caixa.extensao(*e) <= Medida::ZERO)
        {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave.clone()),
                format!(
                    "a peça sairia com medida zero ou negativa ({} × {} × {}); não foi gerada",
                    caixa.extensao(Eixo::X),
                    caixa.extensao(Eixo::Y),
                    caixa.extensao(Eixo::Z)
                ),
            );
            return false;
        }
        let g = ChapaNoEspaco::em_caixa(&caixa, orientacao);
        let mut fitas = Fitas::default();
        match fita {
            Fita::Regra(regra, f) => {
                for b in bordas_por_regra(&g, regra) {
                    fitas.definir(b, f);
                }
            }
            Fita::Painel(regra, f) => {
                for b in bordas_de_painel(&g, regra) {
                    fitas.definir(b, f);
                }
            }
            Fita::Faces(faces, f) => {
                for d in faces {
                    if let Some(b) = g.face_com_normal(d).borda() {
                        fitas.definir(b, f);
                    }
                }
            }
            Fita::Nenhuma => {}
        }
        let tem_veio = dados_chapa(self.catalogo, material).is_some_and(|(_, v)| v);
        let chapa = Chapa {
            numero: 0,
            movel: self.movel,
            nome: None,
            origem: Origem::Gerada {
                chave: chave.clone(),
            },
            papel: chave.papel.clone(),
            comprimento: g.dimensoes.comprimento,
            largura: g.dimensoes.largura,
            espessura: g.dimensoes.espessura,
            material,
            veio: veio_padrao(&orientacao, eixo_veio, tem_veio),
            fitas,
            usinagens: Vec::new(),
            posicao: g.transformacao(),
            etiquetas: Vec::new(),
        };
        self.pecas.insert(
            chave,
            Peca {
                chapa,
                orientacao,
                eixo_veio,
            },
        );
        true
    }
}

pub(crate) fn coletar_gaveteiros(
    v: &Vao,
    ignorados: &BTreeSet<Ignorado>,
    saida: &mut BTreeSet<u32>,
) {
    match &v.conteudo {
        Conteudo::Livre(itens) => {
            if itens.iter().any(|i| {
                matches!(i, Item::Gaveteiro { .. }) && !ignorados.contains(&Ignorado::Item(i.no()))
            }) {
                saida.insert(v.no);
            }
        }
        Conteudo::Dividido { partes, .. } => {
            for parte in partes {
                coletar_gaveteiros(&parte.vao, ignorados, saida);
            }
        }
    }
}

/// Passo 1: monta as peças e as intenções de ferragem a partir da receita, trecho a trecho. Cada
/// trecho sai reto, na origem dele; o canto é que o posiciona depois (ver `motor::canto`).
///
/// Depois de construir todos os trechos e antes de juntar as peças, o canto aberto ajusta as
/// prateleiras do trecho que passa (a prateleira de canto, F2c; ver
/// [`canto::prateleiras_de_canto`]).
pub(crate) fn construir(
    movel: Id<Movel>,
    receita: &Receita,
    catalogo: &dyn Catalogo,
) -> Result<Montagem, ErroGeracao> {
    let mut construcoes = Vec::with_capacity(receita.trechos.len());
    for (i, trecho) in receita.trechos.iter().enumerate() {
        // Cada trecho sai reto, na origem (F2a): o canto o gira e o posiciona no fim.
        let deslocamento_x = Medida::ZERO;
        let c = construir_trecho(movel, receita, trecho, i, deslocamento_x, catalogo)
            .map_err(|erro| erro_do_trecho(receita, i, erro))?;
        construcoes.push(c);
    }
    // O tamponamento (motor 11) depois de todos: a emenda de canto usa o trecho que passa.
    tamponamento::tamponamentos(&mut construcoes, receita);
    // O arremate (motor 13) logo depois: precisa das faces de fora e do avanço do tamponamento.
    arremate::arremates(&mut construcoes, receita);
    canto::prateleiras_de_canto(catalogo, &mut construcoes, receita);
    canto::portas_de_canto(catalogo, &mut construcoes, receita);
    let mut giros = BTreeMap::new();
    canto::portas_diagonais(catalogo, &mut construcoes, receita, &mut giros);

    let mut base = Montagem {
        giros,
        ..Montagem::default()
    };
    for (i, c) in construcoes.into_iter().enumerate() {
        // Cada trecho sai reto, na origem (F2a): o deslocamento em X é zero.
        let deslocamento_x = Medida::ZERO;
        base.vaos
            .extend(c.vaos.iter().map(|(no, g)| GeometriaDoVao {
                no: *no,
                trecho: i,
                livre: matches!(
                    achar_vao(&c.trecho.interior, *no).map(|v| &v.conteudo),
                    Some(Conteudo::Livre(_))
                ),
                x: (g.x.0 + deslocamento_x, g.x.1 + deslocamento_x),
                y: g.y,
                z: g.z,
                espessura: c.m.e,
            }));
        base.pecas.extend(c.pecas);
        base.intencoes.extend(c.intencoes);
        for p in c.pendencias {
            if !base.pendencias.contains(&p) {
                base.pendencias.push(p);
            }
        }
    }
    Ok(base)
}

/// Com mais de um trecho, o erro diz qual trecho falhou ([`ErroGeracao::NoTrecho`]); com um, é o
/// de sempre.
fn erro_do_trecho(receita: &Receita, indice: usize, erro: ErroGeracao) -> ErroGeracao {
    if receita.trechos.len() > 1 {
        ErroGeracao::NoTrecho {
            trecho: indice,
            erro: Box::new(erro),
        }
    } else {
        erro
    }
}

/// O vão de número `no` na árvore de vãos, se ela o tem.
fn achar_vao(vao: &Vao, no: u32) -> Option<&Vao> {
    if vao.no == no {
        return Some(vao);
    }
    match &vao.conteudo {
        Conteudo::Livre(_) => None,
        Conteudo::Dividido { partes, .. } => partes.iter().find_map(|p| achar_vao(&p.vao, no)),
    }
}

/// O que a construção de todos os trechos devolve.
#[derive(Default)]
pub(crate) struct Montagem {
    pub vaos: Vec<GeometriaDoVao>,
    pub pecas: BTreeMap<Chave, Peca>,
    pub intencoes: Vec<Intencao>,
    pub pendencias: Vec<Pendencia>,
    /// Peças que saem em quadro virtual e giram para o plano do canto diagonal (onda 3, 2.6): a
    /// transformação final completa (a do trecho com o giro), que substitui a do trecho.
    pub giros: BTreeMap<Chave, modelo::Transformacao>,
}

/// Constrói o trecho. Frente de correr cujas folhas não saem (largura ou altura que não cabe)
/// não pode deixar rastro: o recuo do interior e o avanço do tampo e da base só se sabem
/// desnecessários depois de calculados os vãos, então, nesse caso, o trecho é construído de
/// novo com esse recuo e esse avanço desligados (as pendências saem as da segunda construção).
fn construir_trecho<'a>(
    movel: Id<Movel>,
    receita: &'a Receita,
    trecho: &'a Trecho,
    indice: usize,
    deslocamento_x: Medida,
    catalogo: &'a dyn Catalogo,
) -> Result<Construcao<'a>, ErroGeracao> {
    let primeira = construir_trecho_sem(
        movel,
        receita,
        trecho,
        indice,
        deslocamento_x,
        catalogo,
        BTreeSet::new(),
    )?;
    if primeira.correr_sem_folhas.is_empty() {
        return Ok(primeira);
    }
    let sem_efeito = primeira.correr_sem_folhas.clone();
    construir_trecho_sem(
        movel,
        receita,
        trecho,
        indice,
        deslocamento_x,
        catalogo,
        sem_efeito,
    )
}

fn construir_trecho_sem<'a>(
    movel: Id<Movel>,
    receita: &'a Receita,
    trecho: &'a Trecho,
    indice: usize,
    deslocamento_x: Medida,
    catalogo: &'a dyn Catalogo,
    sem_efeito: BTreeSet<u32>,
) -> Result<Construcao<'a>, ErroGeracao> {
    let m = Medidas::de(receita, trecho, catalogo)?;
    let lista_conflitos = conflitos::conflitos_do_trecho(trecho);
    let ignorados: BTreeSet<Ignorado> = lista_conflitos.iter().map(|c| c.ignorado).collect();
    let mut com_gaveteiro = BTreeSet::new();
    coletar_gaveteiros(&trecho.interior, &ignorados, &mut com_gaveteiro);
    let frentes_validas = || {
        trecho
            .frentes
            .iter()
            .enumerate()
            .filter(|(_, f)| !ignorados.contains(&Ignorado::Frente(f.no)))
    };
    // Frente `Aberto` não gera peça e não empresta sobreposição nem puxador (como em
    // `conflitos`): quem empresta é a primeira frente que não seja `Aberto`.
    let mut emprestimos = BTreeMap::new();
    for (i, f) in frentes_validas() {
        if !matches!(
            f.tipo,
            modelo::TipoFrente::Aberto
                | modelo::TipoFrente::Correr
                | modelo::TipoFrente::PortaDeCanto
        ) && let [no] = f.cobre.as_slice()
            && com_gaveteiro.contains(no)
        {
            emprestimos.entry(*no).or_insert(i);
        }
    }
    let embutidas = frentes_validas()
        .filter(|(_, f)| {
            f.sobreposicao == modelo::Sobreposicao::Embutida
                && !matches!(
                    f.tipo,
                    modelo::TipoFrente::Aberto
                        | modelo::TipoFrente::Correr
                        | modelo::TipoFrente::PortaDeCanto
                )
        })
        .flat_map(|(_, f)| f.cobre.iter().copied())
        .collect();
    let mut c = Construcao {
        movel,
        receita,
        trecho,
        indice: u8::try_from(indice).unwrap_or(u8::MAX),
        deslocamento_x,
        catalogo,
        m,
        pecas: BTreeMap::new(),
        vaos: BTreeMap::new(),
        intencoes: Vec::new(),
        pendencias: Vec::new(),
        emprestimos,
        embutidas,
        ignorados,
        correr: BTreeMap::new(),
        recuos: BTreeMap::new(),
        avanco_frontal: Medida::ZERO,
        sem_efeito,
        correr_sem_folhas: BTreeSet::new(),
    };
    for conflito in lista_conflitos {
        c.pendencia(
            CodigoPendencia::ReceitaEmConflito,
            None,
            format!("{}; não foi gerado", conflito.mensagem),
        );
    }
    c.preparar_correr();
    let raiz = c.caixa();
    if let Some(g) = raiz {
        c.vao(&trecho.interior, g);
    }
    c.regua();
    c.frentes();
    Ok(c)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::catalogo::CatalogoMapa;
    use crate::medidas::{dmm, mm};
    use crate::motor::orientacoes as ori;
    use crate::pontos_de_partida::{FerragensPartida, MateriaisPartida, balcao};
    use modelo::{Papel, TipoMaterial};
    use uuid::Uuid;

    #[test]
    fn faixa_invertida_nao_vira_peca() {
        let chapa = Id::<Material>::de_uuid(Uuid::from_u128(1));
        let catalogo = CatalogoMapa {
            materiais: [(
                chapa,
                Material {
                    nome: "MDF 15".into(),
                    codigo: "MDF15".into(),
                    revisao: 1,
                    codigos_externos: BTreeMap::new(),
                    tipo: TipoMaterial::Chapa {
                        espessura: mm(15),
                        comprimento: mm(2750),
                        largura: mm(1850),
                        tem_veio: false,
                        refilo: mm(10),
                    },
                    cor: None,
                    textura: None,
                    aparencia: None,
                },
            )]
            .into_iter()
            .collect(),
            itens: BTreeMap::new(),
        };
        let materiais = MateriaisPartida {
            caixa: chapa,
            fundo: chapa,
            frente: chapa,
            fita_caixa: None,
            fita_frente: None,
        };
        let receita = balcao(&materiais, &FerragensPartida::default());
        let movel = Id::<Movel>::de_uuid(Uuid::from_u128(2));
        let mut c = construir_trecho(
            movel,
            &receita,
            &receita.trechos[0],
            0,
            Medida::ZERO,
            &catalogo,
        )
        .expect("construção");
        c.pecas.clear();
        c.pendencias.clear();

        // x de 16,5 a 14,9: a faixa que o gaveteiro calculava no vão de 1,4 mm.
        let (x, y, z) = ((dmm(165), dmm(149)), (mm(0), mm(18)), (mm(100), mm(300)));
        let chave = Chave::nova(7, Papel::FrenteGaveta, 0);
        let ok = c.nova_peca(
            chave.clone(),
            chapa,
            (x, y, z),
            ori::FRENTE,
            Fita::Nenhuma,
            Eixo::Z,
        );
        assert!(!ok);
        assert!(c.pecas.is_empty());
        assert_eq!(c.pendencias.len(), 1);
        assert_eq!(c.pendencias[0].codigo, CodigoPendencia::MedidaImpossivel);
    }
}

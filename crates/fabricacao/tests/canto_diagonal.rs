//! Borda inclinada do canto diagonal na fabricação (onda 3, PR 2): a lista de corte, o orçamento e
//! a etiqueta levam a fita e o comprimento das arestas que o chanfro cria na borda da peça.
//!
//! O projeto é o caso principal do `chapas` (A de 900 com porta à esquerda, B de 340 vazio, canto
//! à direita), gerado pelo motor com `recalcular_movel`. A fixture repete, em pequeno, o catálogo e
//! as receitas de `crates/chapas/tests/comum` (os helpers de teste de um crate não são visíveis no
//! outro).

use chapas::pontos_de_partida::{FerragensPartida, MateriaisPartida};
use chapas::{IdsSequenciais, recalcular_movel};
use fabricacao::perfil::{
    CampoColuna, Coluna, DescontoFita, FitaComo, MomentoDaUsinagem, SobraEm, SobraSaiEm,
};
use fabricacao::{
    BordaInclinada, Nivel, PecaFabricacao, Perfil, escrever_lista, escrever_orcamento,
    ferragens_do_projeto, pecas_do_projeto, perfis_de_fabrica, verificar,
};
use modelo::*;

mod comum;

const MDF15: u128 = 10;
const MDF6: u128 = 11;
const MDF18: u128 = 12;
const FITA: u128 = 13;
const MINIFIX: u128 = 20;
const CAVILHA: u128 = 21;
const PARAFUSO: u128 = 22;
const DOBRADICA: u128 = 23;
const CORREDICA: u128 = 24;
const SUPORTE: u128 = 25;
const PUXADOR: u128 = 26;
const PISTAO: u128 = 29;
const TRILHO: u128 = 31;
const ROLDANAS: u128 = 32;
const AMBIENTE: u128 = 30;
const MOVEL: u128 = 40;

fn id<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

fn chapa_mat(nome: &str, codigo: &str, espessura: f64, tem_veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: mm(espessura),
            comprimento: mm(2750.0),
            largura: mm(1850.0),
            tem_veio,
            refilo: mm(10.0),
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(nome: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: nome.into(),
        codigo: nome.to_uppercase(),
        revisao: 1,
        tipo: nome.into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

/// O catálogo, com a fita branca na espessura dada (mm).
fn materiais_com_fita(espessura_fita: f64) -> Vec<(Id<Material>, Material)> {
    vec![
        (id(MDF15), chapa_mat("MDF branco 15", "MDF15", 15.0, false)),
        (id(MDF6), chapa_mat("MDF branco 6", "MDF6", 6.0, false)),
        (id(MDF18), chapa_mat("MDF carvalho 18", "MDF18", 18.0, true)),
        (
            id(FITA),
            Material {
                nome: "Fita branca 22 × 1".into(),
                codigo: "FT22".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Fita {
                    largura: mm(22.0),
                    espessura: mm(espessura_fita),
                    combina_com: None,
                },
                cor: None,
                textura: None,
                aparencia: None,
            },
        ),
    ]
}

fn itens() -> Vec<(Id<ItemFerragem>, ItemFerragem)> {
    vec![
        (id(MINIFIX), item("minifix", RegraFuracao::minifix())),
        (id(CAVILHA), item("cavilha", RegraFuracao::cavilha())),
        (
            id(PARAFUSO),
            item("parafuso", RegraFuracao::parafuso_montagem()),
        ),
        (
            id(DOBRADICA),
            item("dobradica", RegraFuracao::dobradica_caneco()),
        ),
        (
            id(CORREDICA),
            item("corredica", RegraFuracao::corredica_telescopica()),
        ),
        (
            id(SUPORTE),
            item("suporte", RegraFuracao::suporte_prateleira()),
        ),
        (id(PUXADOR), item("puxador", RegraFuracao::puxador())),
        (id(PISTAO), item("pistao", RegraFuracao::pistao())),
        (
            id(TRILHO),
            ItemFerragem {
                forma: Default::default(),
                pecas_por_unidade: 2,
                ..item("trilho", RegraFuracao::trilho())
            },
        ),
        (id(ROLDANAS), item("roldanas", RegraFuracao::sem_usinagem())),
    ]
}

fn materiais_f2c() -> MateriaisPartida {
    MateriaisPartida {
        caixa: id(MDF18),
        fundo: id(MDF6),
        frente: id(MDF18),
        fita_caixa: Some(id(FITA)),
        fita_frente: Some(id(FITA)),
    }
}

fn ferragens_partida() -> FerragensPartida {
    FerragensPartida {
        minifix: Some(id(MINIFIX)),
        cavilha: Some(id(CAVILHA)),
        parafuso: Some(id(PARAFUSO)),
        suporte_prateleira: Some(id(SUPORTE)),
        dobradica: Some(id(DOBRADICA)),
        puxador: Some(id(PUXADOR)),
        pistao: Some(id(PISTAO)),
        trilho: Some(id(TRILHO)),
        roldanas: Some(id(ROLDANAS)),
        ligacao: None,
        ferragem_de_canto: None,
    }
}

fn molde() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_f2c(), &ferragens_partida())
}

fn trecho(largura: f64, base: Base, raiz: Vao, frentes: Vec<Frente>) -> Trecho {
    let mut t = molde().trechos.remove(0);
    t.caixa.largura = mm(largura);
    t.caixa.altura = mm(720.0);
    t.caixa.profundidade = mm(560.0);
    t.caixa.base = base;
    t.caixa.tampo = Tampo::Inteiro;
    t.interior = raiz;
    t.frentes = frentes;
    t
}

fn livre(no: u32, itens: Vec<Item>) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Livre(itens),
    }
}

fn prateleiras(no: u32, quantidade: u8) -> Item {
    Item::PrateleirasRegulaveis {
        no,
        quantidade,
        recuo: mm(20.0),
    }
}

fn porta(lado: LadoPorta) -> Frente {
    Frente {
        no: 30,
        cobre: vec![10],
        tipo: TipoFrente::Porta { lado },
        sobreposicao: Sobreposicao::Total,
        dobradica: Some(id(DOBRADICA)),
        puxador: Some(id(PUXADOR)),
        pistao: None,
        ligacao: None,
        correr: None,
    }
}

fn base_pes() -> Base {
    Base::Pes {
        altura: mm(100.0),
        recuo_rodape: mm(50.0),
    }
}

/// A em L com canto diagonal: A de `a_largura` (com porta de `porta_de_a`, se houver) e B de
/// `b_largura` vazio, virada à `virada`.
fn receita_em_l(
    virada: Lado,
    a_largura: f64,
    b_largura: f64,
    porta_de_a: Option<LadoPorta>,
) -> Receita {
    let frentes = porta_de_a.map(|l| vec![porta(l)]).unwrap_or_default();
    let a = trecho(
        a_largura,
        base_pes(),
        livre(10, vec![prateleiras(11, 1)]),
        frentes,
    );
    let b = trecho(b_largura, base_pes(), livre(20, vec![]), vec![]);
    let mut r = molde();
    r.trechos = vec![a, b];
    r.cantos = vec![Canto {
        virada,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Diagonal,
        regua: mm(0.0),
    }];
    r.proximo_no = 1000;
    r
}

/// O caso principal do `chapas`: A 900 com `Porta { Esquerda }`, B 340 vazio, `Direita`.
fn caso_principal() -> Receita {
    receita_em_l(Lado::Direita, 900.0, 340.0, Some(LadoPorta::Esquerda))
}

/// Projeto com o catálogo, um ambiente e um móvel com a receita, recalculado pelo motor.
fn projeto_recalculado(receita: Receita) -> Projeto {
    projeto_com_fita(receita, 1.0)
}

/// Como `projeto_recalculado`, com a fita branca na espessura `espessura_fita` (mm).
fn projeto_com_fita(receita: Receita, espessura_fita: f64) -> Projeto {
    let mut p = Projeto::novo("teste");
    p.transacao("montar", |tx| {
        for (i, m) in materiais_com_fita(espessura_fita) {
            tx.inserir_com_id(i, m)?;
        }
        for (i, it) in itens() {
            tx.inserir_com_id(i, it)?;
        }
        tx.inserir_com_id(
            id(AMBIENTE),
            Ambiente {
                codigo: 1,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            },
        )?;
        tx.inserir_com_id(
            id(MOVEL),
            Movel {
                proximo_numero_peca: 1,
                ambiente: id(AMBIENTE),
                nome: "Móvel".into(),
                posicao: Transformacao::identidade(),
                receita: Some(receita),
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            },
        )?;
        Ok(())
    })
    .expect("montar projeto");
    let mut ids = IdsSequenciais::novo(1);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
    p
}

/// As peças do caso principal, geradas pelo motor e em coordenadas de corte.
fn pecas_do_caso(projeto: &Projeto) -> Vec<PecaFabricacao> {
    pecas_do_projeto(projeto, &perfil_de_fabrica())
}

fn perfil_de_fabrica() -> Perfil {
    perfis_de_fabrica().remove(0)
}

/// A peça de um papel e um trecho (ver `Chave`).
fn peca_de(pecas: &[PecaFabricacao], papel: Papel, trecho: u8) -> &PecaFabricacao {
    pecas
        .iter()
        .find(|p| {
            p.chave
                .as_ref()
                .is_some_and(|c| c.papel == papel && c.trecho == trecho)
        })
        .unwrap_or_else(|| panic!("sem a peça {papel:?} do trecho {trecho}"))
}

/// As linhas do orçamento, cada uma em seus campos (sem BOM e sem o fim de linha).
fn linhas_do_orcamento(pecas: &[PecaFabricacao], projeto: &Projeto) -> Vec<Vec<String>> {
    let perfil = perfil_de_fabrica();
    let bytes = escrever_orcamento(projeto, pecas, &ferragens_do_projeto(projeto, &perfil));
    let texto = String::from_utf8(bytes).expect("utf-8");
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    texto
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .map(|l| l.split(';').map(str::to_owned).collect())
        .collect()
}

/// A linha do orçamento de uma peça, pelo nome (`Nome` é o campo 1).
fn linha_de<'a>(linhas: &'a [Vec<String>], nome: &str) -> &'a Vec<String> {
    linhas
        .iter()
        .find(|l| l.get(1).is_some_and(|n| n == nome))
        .unwrap_or_else(|| panic!("sem linha {nome}"))
}

/// Hipotenusa de um chanfro de catetos iguais a `cateto` mm, arredondada a 0,1 mm (a medida que o
/// orçamento escreve).
fn hipotenusa_arredondada(cateto: f64) -> Medida {
    mm((cateto * 2f64.sqrt() * 10.0).round() / 10.0)
}

#[test]
fn base_e_tampo_de_b_levam_a_fita_e_a_hipotenusa_de_322_raiz_de_2() {
    let projeto = projeto_recalculado(caso_principal());
    let pecas = pecas_do_caso(&projeto);
    // Base e tampo de B: o trapézio do canto diagonal, com catetos de 322 mm (a hipotenusa é o
    // chanfro). 322 × √2 = 455,376 mm, que sai como 455,4 mm.
    // A fita branca tem 1 mm e o padrão desconta fita de 1 mm para cima: a borda inclinada também.
    let esperado = vec![BordaInclinada {
        material: id(FITA),
        comprimento: hipotenusa_arredondada(322.0),
        descontada: mm(1.0),
    }];
    assert_eq!(esperado[0].comprimento, mm(455.4));
    for papel in [Papel::Base, Papel::Tampo] {
        let p = peca_de(&pecas, papel.clone(), 1);
        assert_eq!(p.bordas_inclinadas, esperado, "{:?}", p.nome);
    }
}

#[test]
fn prateleira_de_canto_leva_a_fita_da_diagonal() {
    let projeto = projeto_recalculado(caso_principal());
    let pecas = pecas_do_caso(&projeto);
    // A prateleira de canto de A: o chanfro tem catetos de 330,284 mm, e a hipotenusa dá 467,1 mm.
    let prateleira = peca_de(&pecas, Papel::PrateleiraRegulavel, 0);
    let esperado = BordaInclinada {
        material: id(FITA),
        comprimento: mm(467.1),
        descontada: mm(1.0),
    };
    assert_eq!(prateleira.bordas_inclinadas, vec![esperado]);
}

#[test]
fn peca_sem_canto_nao_tem_borda_inclinada() {
    let projeto = projeto_recalculado(caso_principal());
    let pecas = pecas_do_caso(&projeto);
    for p in &pecas {
        let do_canto = matches!(
            p.chave.as_ref().map(|c| (&c.papel, c.trecho)),
            Some((Papel::Base | Papel::Tampo | Papel::PrateleiraRegulavel, 1))
                | Some((Papel::PrateleiraRegulavel, 0))
        );
        assert_eq!(!p.bordas_inclinadas.is_empty(), do_canto, "{}", p.nome);
    }
}

#[test]
fn orcamento_leva_a_fita_e_o_comprimento_da_borda_inclinada() {
    let projeto = projeto_recalculado(caso_principal());
    let pecas = pecas_do_caso(&projeto);
    let linhas = linhas_do_orcamento(&pecas, &projeto);
    // As duas colunas novas são as últimas do cabeçalho.
    assert_eq!(
        linhas[0][linhas[0].len() - 2..],
        ["Fita da borda inclinada", "Comprimento da borda inclinada"],
        "{:?}",
        linhas[0]
    );
    assert_eq!(linhas[0].len(), 20);
    for nome in ["Base B", "Tampo B"] {
        let l = linha_de(&linhas, nome);
        assert_eq!(l.len(), 20, "{l:?}");
        assert_eq!(l[18], "Fita branca 22 × 1", "{nome}");
        assert_eq!(l[19], "455,4", "{nome}");
    }
    let prateleira = linha_de(&linhas, "Prateleira regulável A");
    assert_eq!(prateleira[18], "Fita branca 22 × 1");
    assert_eq!(prateleira[19], "467,1");
    // Peça sem borda inclinada: as duas colunas vazias.
    let lateral = linha_de(&linhas, "Lateral esquerda A");
    assert_eq!((lateral[18].as_str(), lateral[19].as_str()), ("", ""));
}

/// O campo novo se grava e se lê pelo nome `borda_inclinada` no perfil, como os outros campos.
#[test]
fn campo_borda_inclinada_tem_o_nome_do_perfil() {
    let json = serde_json::to_string(&CampoColuna::BordaInclinada).expect("gravar");
    assert_eq!(json, "\"borda_inclinada\"");
    let volta: CampoColuna = serde_json::from_str(&json).expect("ler");
    assert_eq!(volta, CampoColuna::BordaInclinada);
}

#[test]
fn lista_do_perfil_so_leva_a_coluna_se_o_perfil_pede() {
    let projeto = projeto_recalculado(caso_principal());
    let pecas = pecas_do_caso(&projeto);
    let mut perfil = perfil_de_fabrica();
    let padrao = String::from_utf8(escrever_lista(
        &projeto,
        &perfil,
        &pecas,
        &ferragens_do_projeto(&projeto, &perfil),
    ))
    .expect("utf-8");
    assert!(!padrao.contains("inclinada"), "{padrao}");

    perfil.lista.fita_como = FitaComo::Nome;
    perfil.lista.colunas.push(Coluna {
        campo: CampoColuna::BordaInclinada,
        titulo: "Borda inclinada".to_owned(),
        texto: None,
    });
    let lista = String::from_utf8(escrever_lista(
        &projeto,
        &perfil,
        &pecas,
        &ferragens_do_projeto(&projeto, &perfil),
    ))
    .expect("utf-8");
    let base_b = lista
        .split("\r\n")
        .find(|l| l.contains(";Base B;"))
        .unwrap_or_else(|| panic!("sem a linha da Base B: {lista}"));
    assert!(base_b.ends_with(";Fita branca 22 × 1 455,4"), "{base_b}");
    let prateleira = lista
        .split("\r\n")
        .find(|l| l.contains(";Prateleira regulável A;"))
        .unwrap_or_else(|| panic!("sem a linha da prateleira: {lista}"));
    assert!(
        prateleira.ends_with(";Fita branca 22 × 1 467,1"),
        "{prateleira}"
    );
}

#[test]
fn peca_com_fitas_inclinadas_de_dois_materiais_avisa_e_o_orcamento_conta_a_maior() {
    let projeto = projeto_recalculado(caso_principal());
    let pecas = pecas_do_caso(&projeto);
    // Duas fitas inclinadas: 455,4 mm de fita branca e 500 mm de MDF carvalho como fita (de maior
    // comprimento). O orçamento leva a de 500 mm, e o FB016 diz qual.
    let mut base = peca_de(&pecas, Papel::Base, 1).clone();
    base.bordas_inclinadas.push(BordaInclinada {
        material: id(MDF18),
        comprimento: mm(500.0),
        descontada: Medida::ZERO,
    });
    let avisos: Vec<_> = verificar(&projeto, &perfil_de_fabrica(), std::slice::from_ref(&base))
        .into_iter()
        .filter(|v| v.codigo == "FB016")
        .collect();
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(avisos[0].nivel, Nivel::Aviso);
    assert!(
        avisos[0]
            .mensagem
            .contains("o orçamento conta só a de MDF carvalho 18"),
        "{}",
        avisos[0].mensagem
    );
    let linhas = linhas_do_orcamento(std::slice::from_ref(&base), &projeto);
    let l = linha_de(&linhas, "Base B");
    assert_eq!((l[18].as_str(), l[19].as_str()), ("MDF carvalho 18", "500"));

    // Com uma fita inclinada só, não há FB016 nas peças do caso.
    let normais: Vec<_> = verificar(&projeto, &perfil_de_fabrica(), &pecas)
        .into_iter()
        .filter(|v| v.codigo == "FB016")
        .collect();
    assert!(normais.is_empty(), "{normais:?}");
}

#[test]
fn chave_de_igualdade_separa_peca_com_e_sem_borda_inclinada() {
    let projeto = projeto_recalculado(caso_principal());
    let pecas = pecas_do_caso(&projeto);
    let com = peca_de(&pecas, Papel::Base, 1).clone();
    let mut sem = com.clone();
    sem.bordas_inclinadas.clear();
    // Duas iguais com borda: um grupo de quantidade 2.
    let juntas = linhas_do_orcamento(&[com.clone(), com.clone()], &projeto);
    assert_eq!(
        juntas
            .iter()
            .filter(|l| l.get(1).is_some_and(|n| n == "Base B"))
            .count(),
        1
    );
    assert_eq!(linha_de(&juntas, "Base B")[2], "2");
    // Uma com borda e outra sem: dois grupos, cada um de quantidade 1.
    let separadas = linhas_do_orcamento(&[com, sem], &projeto);
    let grupos: Vec<_> = separadas
        .iter()
        .filter(|l| l.get(1).is_some_and(|n| n == "Base B"))
        .collect();
    assert_eq!(grupos.len(), 2, "{separadas:?}");
    assert!(grupos.iter().all(|l| l[2] == "1"), "{grupos:?}");
}

/// Dois pontos iguais dentro de 1,5 µm (o DXF escreve 3 casas em mm).
fn mesmo_ponto(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 0.0015 && (a.1 - b.1).abs() < 0.0015
}

/// Os vértices do recorte do DXF principal da peça (na ordem do contorno).
fn vertices_do_recorte_da_peca(perfil: &Perfil, peca: &PecaFabricacao) -> Vec<(f64, f64)> {
    let bytes = fabricacao::para_testes::dxf_da_peca(perfil, peca)
        .expect("dxf")
        .principal;
    let dxf = comum::leitor_dxf::ler(&bytes);
    let recortes = dxf.da_camada("RECORTE");
    assert_eq!(recortes.len(), 1, "um recorte no DXF de {}", peca.nome);
    recortes[0].vertices.clone()
}

/// No DXF da base de B, a hipotenusa (o chanfro, com a fita de 1 mm) fica 1 mm para dentro da
/// peça: o recorte é o da peça sem a fita, deslocado pela espessura da fita. Sem aviso FB017,
/// porque o desconto cabe no canto.
#[test]
fn dxf_da_base_de_b_desloca_a_hipotenusa_pela_fita_antes_da_fita() {
    let projeto = projeto_recalculado(caso_principal());
    let pecas = pecas_do_caso(&projeto);
    let base = peca_de(&pecas, Papel::Base, 1);
    let mut perfil = perfil_de_fabrica();
    perfil.usinagem.momento = MomentoDaUsinagem::AntesDaFita;
    let mut sem_desconto = base.clone();
    for b in &mut sem_desconto.bordas_inclinadas {
        b.descontada = Medida::ZERO;
    }
    let com_fita = vertices_do_recorte_da_peca(&perfil, base);
    let sem = vertices_do_recorte_da_peca(&perfil, &sem_desconto);
    // A hipotenusa (322, 322) → (0, 0) anda 1 mm para fora (a reta x - y = 0 vira y = x + √2) e o
    // recorte é cortado pela borda da chapa em x = 0: aparecem os vértices (322, 322 + √2) e
    // (0, √2). Os catetos ficam como estão.
    let r2 = 2f64.sqrt();
    assert!(
        com_fita
            .iter()
            .any(|&p| mesmo_ponto(p, (322.0, 322.0 + r2))),
        "{com_fita:?}"
    );
    assert!(
        com_fita.iter().any(|&p| mesmo_ponto(p, (0.0, r2))),
        "{com_fita:?}"
    );
    assert_eq!(sem.len(), 3, "sem a fita, o triângulo: {sem:?}");
    assert_ne!(com_fita, sem, "o desconto da fita move a hipotenusa");
    let aviso_fb017 = verificar(&projeto, &perfil, &pecas)
        .iter()
        .any(|v| v.codigo == "FB017");
    assert!(!aviso_fb017, "o desconto cabe no canto: sem FB017");
}

// ---- IMP-1: a regra da fita na borda inclinada, do projeto ao DXF ----

/// Perfil de fábrica com o limite de desconto da fita dado (`None` = o padrão da empresa, 1 mm).
fn perfil_com_limite(limite: Option<f64>) -> Perfil {
    let mut p = perfil_de_fabrica();
    if let Some(l) = limite {
        p.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(mm(l));
    }
    p
}

/// O que a regra do perfil tira da medida de corte de uma fita de `espessura` (mm): ela mesma se
/// alcança o limite (1 mm no padrão da empresa), senão zero. A borda inclinada segue esta regra.
fn desconto_esperado(espessura: f64, limite: Option<f64>) -> f64 {
    if espessura >= limite.unwrap_or(1.0) {
        espessura
    } else {
        0.0
    }
}

/// Distância de `p` à reta `a`–`b`, positiva do lado oposto ao de `recorte` (o ponto do recorte
/// sem o desconto): o lado da peça, que é o que sobra depois de tirar o recorte da chapa.
fn distancia_para_a_peca(a: (f64, f64), b: (f64, f64), recorte: (f64, f64), p: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let lado = |q: (f64, f64)| ((q.0 - a.0) * dy - (q.1 - a.1) * dx) / dx.hypot(dy);
    -lado(p) * lado(recorte).signum()
}

/// Com o desconto `d`, o recorte tem dois vértices seguidos sobre a hipotenusa do recorte sem
/// fita (o lado mais comprido do polígono convexo, o chanfro), deslocada `d` para dentro da peça
/// (para o lado oposto ao recorte).
fn tem_hipotenusa_deslocada_para_dentro(com: &[(f64, f64)], sem: &[(f64, f64)], d: f64) -> bool {
    let n = sem.len();
    assert!(n >= 3, "a peça sem fita é um polígono: {sem:?}");
    let comprimento = |a: (f64, f64), b: (f64, f64)| (b.0 - a.0).hypot(b.1 - a.1);
    let (a, b) = (0..n)
        .map(|i| (sem[i], sem[(i + 1) % n]))
        .max_by(|x, y| comprimento(x.0, x.1).total_cmp(&comprimento(y.0, y.1)))
        .expect("um lado");
    let no_recorte = (
        sem.iter().map(|p| p.0).sum::<f64>() / n as f64,
        sem.iter().map(|p| p.1).sum::<f64>() / n as f64,
    );
    let m = com.len();
    (0..m).any(|k| {
        let (p, q) = (com[k], com[(k + 1) % m]);
        (distancia_para_a_peca(a, b, no_recorte, p) - d).abs() < 0.0015
            && (distancia_para_a_peca(a, b, no_recorte, q) - d).abs() < 0.0015
    })
}

/// A borda inclinada do canto de B (base e tampo) com fita de `espessura` mm, o perfil com
/// `limite` e a sobra `(mm, onde, saida)`: o desconto de `BordaInclinada` é o da regra, e o DXF
/// tem a hipotenusa deslocada por esse desconto, dentro da peça (ou igual ao recorte sem fita, se
/// a regra não desconta). As bordas retas com fita seguem a mesma regra.
#[test]
fn borda_inclinada_segue_a_regra_da_fita_no_projeto_e_no_dxf() {
    let sobras = [
        (0.0, SobraEm::Sempre, SobraSaiEm::BordasL2C2),
        (10.0, SobraEm::Sempre, SobraSaiEm::BordasL2C2),
        (10.0, SobraEm::SoBordasComFita, SobraSaiEm::BordasComFita),
        (10.0, SobraEm::Sempre, SobraSaiEm::Dividida),
    ];
    let espessuras = [0.45, 1.0, 2.0];
    let limites = [None, Some(0.4), Some(2.0)];
    // A base e o tampo com fita nas quatro bordas: as duas retas que encostam na diagonal são as
    // bordas retas vizinhas que a regra do perfil também desconta.
    let mut receita = caso_principal();
    receita.padrao.fita.caixa = BordasComFita::Todas;
    let mut com_desconto = 0;
    for (sobra, em, sai_em) in sobras {
        for espessura in espessuras {
            for limite in limites {
                let contexto = format!(
                    "fita {espessura} mm, limite {limite:?}, sobra {sobra} mm {em:?} {sai_em:?}"
                );
                let projeto = projeto_com_fita(receita.clone(), espessura);
                let mut perfil = perfil_com_limite(limite);
                perfil.medidas.sobra_esquadrejar = mm(sobra);
                perfil.medidas.sobra_em = em;
                perfil.medidas.sobra_sai_em = sai_em;
                let pecas = pecas_do_projeto(&projeto, &perfil);
                let desconto = desconto_esperado(espessura, limite);
                if desconto > 0.0 {
                    com_desconto += 1;
                }
                for papel in [Papel::Base, Papel::Tampo] {
                    let base = peca_de(&pecas, papel.clone(), 1);
                    let retas: Vec<_> = [
                        &base.fitas.c1,
                        &base.fitas.c2,
                        &base.fitas.l1,
                        &base.fitas.l2,
                    ]
                    .into_iter()
                    .flatten()
                    .collect();
                    assert!(!retas.is_empty(), "{contexto}: a peça tem fita reta");
                    for fita in retas {
                        assert_eq!(
                            fita.descontada,
                            mm(desconto_esperado(espessura, limite)),
                            "{contexto}"
                        );
                    }
                    assert_eq!(base.bordas_inclinadas.len(), 1, "{contexto}");
                    assert_eq!(
                        base.bordas_inclinadas[0].descontada,
                        mm(desconto),
                        "{contexto}"
                    );

                    let mut sem_desconto = base.clone();
                    for b in &mut sem_desconto.bordas_inclinadas {
                        b.descontada = Medida::ZERO;
                    }
                    let com = vertices_do_recorte_da_peca(&perfil, base);
                    let sem = vertices_do_recorte_da_peca(&perfil, &sem_desconto);
                    if desconto == 0.0 {
                        assert_eq!(com, sem, "{contexto}: sem desconto, o recorte é o de antes");
                    } else {
                        assert_ne!(com, sem, "{contexto}: o desconto move a hipotenusa");
                        assert!(
                            tem_hipotenusa_deslocada_para_dentro(&com, &sem, desconto),
                            "{contexto}: {com:?}"
                        );
                    }
                }
            }
        }
    }
    assert!(com_desconto > 0, "algum caso com desconto");
}

/// MEN-2: o corte que só o desconto da fita inclinada causa (a hipotenusa anda para dentro da
/// peça) não é "passa pela fita", nem na base nem no tampo de B, que não têm fita reta. A
/// observação é do que já passava do contorno de corte antes do desconto.
#[test]
fn desconto_da_inclinada_sem_fita_reta_nao_diz_que_passa_pela_fita() {
    let projeto = projeto_recalculado(caso_principal());
    let pecas = pecas_do_caso(&projeto);
    let mut perfil = perfil_de_fabrica();
    perfil.usinagem.momento = MomentoDaUsinagem::AntesDaFita;
    for papel in [Papel::Base, Papel::Tampo] {
        let peca = peca_de(&pecas, papel.clone(), 1);
        let saida = fabricacao::para_testes::dxf_da_peca(&perfil, peca).expect("dxf");
        assert!(
            !saida
                .observacoes
                .iter()
                .any(|o| o.contains("passa pela fita")),
            "{papel:?}: {:?}",
            saida.observacoes
        );
        // O corte continua certo: a hipotenusa anda para dentro da peça.
        let mut sem_desconto = peca.clone();
        for b in &mut sem_desconto.bordas_inclinadas {
            b.descontada = Medida::ZERO;
        }
        assert_ne!(
            vertices_do_recorte_da_peca(&perfil, peca),
            vertices_do_recorte_da_peca(&perfil, &sem_desconto)
        );
    }
}

#[test]
fn canto_diagonal_do_motor_direita_e_esquerda_saem_limpos_com_fresa_de_6_para_tudo() {
    // Os dois cantos diagonais do motor com a fresa de 6 para tudo e as brocas usuais: saem sem
    // defeito. Antes o FB021 falso (R1) impedia qualquer trajetória deles.
    let perfil = comum::perfil_usual_do_motor();
    for (nome, receita) in [
        ("direita", caso_principal()),
        (
            "esquerda",
            receita_em_l(Lado::Esquerda, 1000.0, 400.0, None),
        ),
    ] {
        comum::simulador_de_revisao::exige_limpo_com_celula(
            &format!("canto diagonal {nome}, fresa de 6 para tudo"),
            &conferido(projeto_recalculado(receita)),
            &perfil,
            0.5,
        );
    }
}

/// Com as ferragens conferidas, como a exportação pede (sem isso sai o FB009 da regra de furação).
fn conferido(mut p: Projeto) -> Projeto {
    p.transacao("conferir", |tx| {
        tx.numerar_moveis_sem_numero();
        for (i, _) in itens() {
            tx.alterar(i, |it: &mut ItemFerragem| {
                it.conferido_em = Some(Conferencia {
                    data: "2026-01-01".into(),
                    por: "teste".into(),
                })
            })?;
        }
        Ok(())
    })
    .unwrap();
    p
}

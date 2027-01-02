//! Inserir pela elevação (PR B): ferramentas, vão sob o mouse, peça-fantasma, campos com medida
//! digitada, limites, Ctrl+clique com lote atômico, distribuir igual e o trecho B. Cada ação é
//! **um passo de desfazer**; a recusada **não muda nada**.

use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use chapas::{GeometriaDoVao, geometria_dos_vaos};
use editor::edicao_movel::insercao::{FerramentaDaElevacao, Lado, VaoNaElevacao};
use editor::selecao::Item;
use editor::{EdicaoDoMovel, ErroEdicao, Modificadores, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Conteudo, Id, ItemFerragem, Material, Medida, Movel, Papel, Parte, Receita, RegraFuracao,
    Sentido, Tamanho, TipoMaterial, Vao,
};

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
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
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B15", "MDF Branco 15", 15, false),
            chapa("MDF-B25", "MDF Branco 25", 25, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("PIS-80", RegraFuracao::pistao()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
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
    }
}

/// Uma sessão vazia com um balcão inserido.
fn com_balcao() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    com_balcao_de("MDF-B18")
}

/// O mesmo, com a chapa da caixa do código dado (a espessura é a do material).
fn com_balcao_de(caixa: &str) -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let mut p = pedido(PontoDePartida::Balcao);
    p.material_caixa = caixa.into();
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    (s, m, c)
}

const CTRL: Modificadores = Modificadores {
    shift: false,
    ctrl: true,
    alt: false,
};

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

fn receita(s: &Sessao, m: Id<Movel>) -> Receita {
    s.projeto().obter(m).unwrap().receita.clone().unwrap()
}

fn passos(s: &Sessao) -> usize {
    s.historico().passos_desfazer()
}

/// O balcão aberto na edição, sem as prateleiras reguláveis de fábrica (a prateleira fixa
/// recusa o vão que as tem), com a ferramenta escolhida.
fn editando(ferramenta: FerramentaDaElevacao) -> (Sessao, Id<Movel>) {
    let (mut s, m, _) = com_balcao();
    s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
        .unwrap();
    assert!(s.entrar_na_edicao_do_movel());
    assert!(s.escolher_ferramenta_da_elevacao(ferramenta));
    (s, m)
}

fn vaos(s: &mut Sessao) -> Vec<VaoNaElevacao> {
    s.vaos_da_elevacao().expect("vãos").to_vec()
}

fn centro(v: &VaoNaElevacao) -> (f64, f64) {
    ((v.min.0 + v.max.0) / 2.0, (v.min.1 + v.max.1) / 2.0)
}

/// A geometria do motor (sistema do móvel) do vão `no`.
fn geo(s: &Sessao, m: Id<Movel>, no: u32) -> GeometriaDoVao {
    geometria_dos_vaos(&receita(s, m), s.projeto())
        .unwrap()
        .into_iter()
        .find(|g| g.no == no)
        .unwrap_or_else(|| panic!("sem o vão {no}"))
}

/// Como [`caixas`], mas no sistema RETO do trecho (é onde estão os vãos da geometria).
fn caixas_no_trecho_reto(
    s: &Sessao,
    m: Id<Movel>,
    papel: Papel,
    trecho: usize,
) -> Vec<([f64; 3], [f64; 3])> {
    let inversa = receita(s, m).transformacao_do_trecho(trecho).inversa();
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| {
            c.papel == papel && c.chave().is_some_and(|k| usize::from(k.trecho) == trecho)
        })
        .map(|(_, c)| {
            let mut reta = c.clone();
            reta.posicao = inversa.compor(&reta.posicao);
            let b = caixa_envolvente(&reta).unwrap();
            (
                [b.min[0].mm(), b.min[1].mm(), b.min[2].mm()],
                [b.max[0].mm(), b.max[1].mm(), b.max[2].mm()],
            )
        })
        .collect()
}

/// A caixa envolvente (min, max) das chapas do papel, em mm, no sistema do móvel; só as do
/// trecho dado.
fn caixas(s: &Sessao, m: Id<Movel>, papel: Papel, trecho: usize) -> Vec<([f64; 3], [f64; 3])> {
    let mut v: Vec<_> = s
        .projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| {
            c.papel == papel && c.chave().is_some_and(|k| usize::from(k.trecho) == trecho)
        })
        .map(|(_, c)| {
            let b = caixa_envolvente(c).unwrap();
            (
                [b.min[0].mm(), b.min[1].mm(), b.min[2].mm()],
                [b.max[0].mm(), b.max[1].mm(), b.max[2].mm()],
            )
        })
        .collect();
    v.sort_by(|a, b| a.0[2].total_cmp(&b.0[2]).then(a.0[0].total_cmp(&b.0[0])));
    v
}

fn divisao(r: &Receita) -> (Sentido, Vec<(Tamanho, u32)>) {
    match &r.trechos[0].interior.conteudo {
        Conteudo::Dividido { sentido, partes } => (
            *sentido,
            partes.iter().map(|p| (p.tamanho, p.vao.no)).collect(),
        ),
        outro => panic!("vão não dividido: {outro:?}"),
    }
}

fn parte(r: &Receita, no: u32) -> &Parte {
    fn procurar(v: &Vao, no: u32) -> Option<&Parte> {
        match &v.conteudo {
            Conteudo::Livre(_) => None,
            Conteudo::Dividido { partes, .. } => partes
                .iter()
                .find(|p| p.vao.no == no)
                .or_else(|| partes.iter().find_map(|p| procurar(&p.vao, no))),
        }
    }
    r.trechos
        .iter()
        .find_map(|t| procurar(&t.interior, no))
        .expect("parte")
}

// ------------------------------------------------------------------ a faixa e o mouse

#[test]
fn a_faixa_comeca_em_selecionar_e_so_aceita_inserir_com_a_edicao_aberta_num_movel_de_receita() {
    let (mut s, m, _) = com_balcao();
    assert_eq!(s.ferramenta_da_elevacao(), FerramentaDaElevacao::Selecionar);
    // Sem edição aberta não há faixa.
    assert!(!s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Vertical));
    assert!(s.vaos_da_elevacao().is_none());
    assert!(s.campos_da_elevacao().is_none());
    assert!(s.realce_de_insercao().esta_vazio());
    assert!(s.entrar_na_edicao_do_movel());
    assert!(s.pode_inserir_pela_elevacao());
    for f in FerramentaDaElevacao::TODAS {
        assert!(s.escolher_ferramenta_da_elevacao(f));
        assert_eq!(s.ferramenta_da_elevacao(), f);
    }
    // Voltar a Selecionar zera a mensagem da dica.
    assert!(s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Selecionar));
    assert_eq!(s.mensagem(), "");
    // Móvel livre (sem receita, só chapas soltas, manuais): só Selecionar.
    let mut p = s.projeto().clone();
    let chapas: Vec<_> = p.chapas_do_movel(m).map(|(id, _)| id).collect();
    let ferragens: Vec<_> = p.ferragens_do_movel(m).map(|(id, _)| id).collect();
    p.transacao("livre", |tx| {
        for f in &ferragens {
            tx.remover_ferragem_em_cascata(*f)?;
        }
        for c in &chapas {
            tx.alterar(*c, |c: &mut modelo::Chapa| {
                c.origem = modelo::Origem::Manual
            })?;
        }
        tx.alterar(m, |mv: &mut Movel| mv.receita = None)
    })
    .unwrap();
    let mut livre = Sessao::com_projeto(p);
    livre.selecionar_chapa(m, chapas[0]);
    livre.tecla_esc();
    assert!(livre.entrar_na_edicao_do_movel());
    assert!(!livre.pode_inserir_pela_elevacao());
    assert!(!livre.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Prateleira));
    assert!(livre.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Selecionar));
    assert!(livre.vaos_da_elevacao().is_none());
}

#[test]
fn com_a_ferramenta_de_inserir_o_clique_nao_escolhe_chapa_e_selecionar_continua_como_no_pr_a() {
    let (mut s, _) = editando(FerramentaDaElevacao::Vertical);
    let f = s.frontal_de_edicao().unwrap();
    let p = f.pecas.iter().find(|p| !p.frente).unwrap();
    let ponto = ((p.min.0 + p.max.0) / 2.0, (p.min.1 + p.max.1) / 2.0);
    s.mover_na_elevacao(Some((-500.0, -500.0)), 0.0);
    s.clicar_na_elevacao((-500.0, -500.0), 1.0, Modificadores::default());
    assert!(s.selecao().e_vazia());
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Selecionar);
    s.clicar_na_elevacao(ponto, 1.0, Modificadores::default());
    assert_eq!(s.selecao().len(), 1, "Selecionar escolhe a chapa");
}

#[test]
fn o_mouse_realca_o_vao_sob_o_cursor_e_a_peca_fantasma_segue_o_cursor() {
    let (mut s, _) = editando(FerramentaDaElevacao::Prateleira);
    let v = vaos(&mut s).remove(0);
    // Sem o mouse sobre um vão não há realce nem fantasma.
    assert!(s.realce_de_insercao().esta_vazio());
    let ponto = (v.min.0 + 100.0, v.min.1 + 300.0);
    s.mover_na_elevacao_em(Some(ponto), 0.0, 0);
    let r = s.realce_de_insercao();
    assert_eq!(r.sob_o_mouse, Some(v.retangulo()));
    let f = r.fantasma.expect("fantasma");
    assert!(f.valido);
    assert_eq!(f.no, v.no);
    // O cursor é o meio da chapa de 18: 300 - 9 = 291 livres embaixo.
    assert_eq!(
        f.retangulo,
        ((v.min.0, v.min.1 + 291.0), (v.max.0, v.min.1 + 309.0))
    );
    let c = s.campos_da_elevacao().unwrap();
    assert_eq!(c.rotulos, Some(("Abaixo", "Acima")));
    assert_eq!(c.textos.0, "291");
    assert_eq!(
        c.textos.1,
        mm(v.altura.mm() - 18.0 - 291.0).mm().to_string()
    );
    assert!(c.valido);
    assert_eq!(c.digitando, None);
    // A cada passo do mouse o fantasma anda.
    s.mover_na_elevacao_em(Some((ponto.0, ponto.1 + 100.0)), 0.0, 100);
    assert_eq!(s.campos_da_elevacao().unwrap().textos.0, "391");
    // O mouse ficou parado ali e sai da elevação: o realce e o fantasma somem, os campos ficam
    // com o vão e a posição em que ele parou (a medida digitada vale nele) e o desenho
    // contorna, tracejado, o vão fixado.
    s.mover_na_elevacao_em(None, 0.0, 1000);
    let r = s.realce_de_insercao();
    assert!(r.sob_o_mouse.is_none() && r.fantasma.is_none() && r.escolhidos.is_empty());
    assert_eq!(r.alvo_fixado, Some(v.retangulo()));
    assert_eq!(s.campos_da_elevacao().unwrap().textos.0, "391");
    // Sobre uma chapa (fora do vão), sem vão: o alvo anterior fica, sem realce.
    s.mover_na_elevacao(Some((v.min.0 - 500.0, v.min.1)), 0.0);
    assert!(s.realce_de_insercao().sob_o_mouse.is_none());
    // Vertical: rótulos Esquerda/Direita e a chapa em pé.
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Vertical);
    s.mover_na_elevacao(Some((v.min.0 + 200.0, v.min.1 + 50.0)), 0.0);
    let c = s.campos_da_elevacao().unwrap();
    assert_eq!(c.rotulos, Some(("Esquerda", "Direita")));
    assert_eq!(c.textos.0, "191");
    let f = s.realce_de_insercao().fantasma.unwrap();
    assert_eq!(
        f.retangulo,
        ((v.min.0 + 191.0, v.min.1), (v.min.0 + 209.0, v.max.1))
    );
    // Selecionar não realça nada.
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Selecionar);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    assert!(s.realce_de_insercao().esta_vazio());
    assert!(s.campos_da_elevacao().is_none());
}

#[test]
fn os_vaos_ficam_em_cache_ate_o_projeto_mudar() {
    let (mut s, m) = editando(FerramentaDaElevacao::Prateleira);
    let a = s.vaos_da_elevacao().unwrap();
    let b = s.vaos_da_elevacao().unwrap();
    assert!(std::sync::Arc::ptr_eq(&a, &b));
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: 0,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .unwrap();
    let c = s.vaos_da_elevacao().unwrap();
    assert!(!std::sync::Arc::ptr_eq(&a, &c));
    // O vão dividido sai da lista; entram as duas partes.
    assert_eq!(c.len(), 2);
    assert!(c.iter().all(|v| v.no != 0));
}

// ------------------------------------------------------------------ prateleira

#[test]
fn prateleira_pelo_clique_fica_na_posicao_do_cursor_arredondada_a_1_mm() {
    let (mut s, m) = editando(FerramentaDaElevacao::Prateleira);
    let v = vaos(&mut s).remove(0);
    let g = geo(&s, m, 0);
    for (dy, livre) in [(300.4, 291.0), (300.6, 292.0)] {
        let (mut s, m) = editando(FerramentaDaElevacao::Prateleira);
        let antes = passos(&s);
        let ponto = (v.min.0 + 100.0, v.min.1 + dy);
        s.mover_na_elevacao(Some(ponto), 0.0);
        s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
        assert_eq!(passos(&s), antes + 1, "um passo de desfazer");
        let prateleiras = caixas(&s, m, Papel::PrateleiraFixa, 0);
        assert_eq!(prateleiras.len(), 1);
        let (min, max) = prateleiras[0];
        // O vão livre embaixo dela é exatamente o da medida (decisão F6).
        assert_eq!(min[2], g.z.0.mm() + livre);
        assert_eq!(max[2] - min[2], 18.0);
        assert!(s.mensagem().contains("prateleira fixa"), "{}", s.mensagem());
        // Desfazer volta ao que era.
        s.desfazer().unwrap();
        assert!(caixas(&s, m, Papel::PrateleiraFixa, 0).is_empty());
    }
    // A mesma conta pelo campo: digitar o vão livre embaixo e Enter.
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.digitar_na_elevacao(Lado::Primeiro, "300").unwrap();
    let c = s.campos_da_elevacao().unwrap();
    assert_eq!(c.digitando, Some(Lado::Primeiro));
    assert_eq!(c.textos.0, "300");
    let acima = v.altura.mm() - 18.0 - 300.0;
    assert_eq!(c.textos.1, mm(acima).mm().to_string());
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "300").unwrap();
    assert_eq!(
        caixas(&s, m, Papel::PrateleiraFixa, 0)[0].0[2],
        g.z.0.mm() + 300.0
    );
}

#[test]
fn prateleira_digitando_o_acima_ajusta_o_abaixo() {
    let (mut s, m) = editando(FerramentaDaElevacao::Prateleira);
    let v = vaos(&mut s).remove(0);
    let g = geo(&s, m, 0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.digitar_na_elevacao(Lado::Segundo, "100").unwrap();
    let c = s.campos_da_elevacao().unwrap();
    assert_eq!(c.digitando, Some(Lado::Segundo));
    assert_eq!(c.textos.1, "100");
    let abaixo = v.altura.mm() - 18.0 - 100.0;
    assert_eq!(c.textos.0, mm(abaixo).mm().to_string());
    // O fantasma foi para lá, mesmo sem o mouse sobre o vão.
    s.mover_na_elevacao(None, 0.0);
    let f = s.realce_de_insercao().fantasma.expect("fantasma digitado");
    assert!(f.valido);
    s.aplicar_campo_da_elevacao(Lado::Segundo, "100").unwrap();
    let (min, max) = caixas(&s, m, Papel::PrateleiraFixa, 0)[0];
    assert_eq!(max[2], g.z.1.mm() - 100.0, "100 mm livres em cima");
    assert_eq!(min[2], g.z.0.mm() + abaixo);
    // O mouse que volta a andar descarta a medida digitada.
    let (mut s2, _) = editando(FerramentaDaElevacao::Prateleira);
    let v2 = vaos(&mut s2).remove(0);
    s2.mover_na_elevacao(Some(centro(&v2)), 0.0);
    s2.digitar_na_elevacao(Lado::Primeiro, "50").unwrap();
    s2.mover_na_elevacao(Some((v2.min.0 + 10.0, v2.min.1 + 200.0)), 0.0);
    assert_eq!(s2.campos_da_elevacao().unwrap().digitando, None);
    assert_eq!(s2.campos_da_elevacao().unwrap().textos.0, "191");
}

#[test]
fn texto_que_nao_e_medida_e_recusado_sem_mudar_nada() {
    let (mut s, _) = editando(FerramentaDaElevacao::Prateleira);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    let antes = s.projeto().clone();
    let n = passos(&s);
    for texto in ["abc", "0", "-5", "1.200"] {
        let e = s
            .aplicar_campo_da_elevacao(Lado::Primeiro, texto)
            .unwrap_err();
        assert!(matches!(e, ErroEdicao::MedidaDigitada(_)), "{texto}: {e:?}");
        assert!(
            s.mensagem().starts_with("Não foi possível"),
            "{}",
            s.mensagem()
        );
    }
    assert_eq!(*s.projeto(), antes);
    assert_eq!(passos(&s), n);
    // Digitar (sem Enter) texto ruim deixa o que havia; vazio esquece.
    s.digitar_na_elevacao(Lado::Primeiro, "200").unwrap();
    assert!(s.digitar_na_elevacao(Lado::Primeiro, "20x").is_err());
    assert_eq!(s.campos_da_elevacao().unwrap().textos.0, "200");
    s.digitar_na_elevacao(Lado::Primeiro, "  ").unwrap();
    assert_eq!(s.campos_da_elevacao().unwrap().digitando, None);
    // Sem vão alvo (o mouse nunca esteve sobre um) o Enter diz o que falta.
    let (mut vazio, _) = editando(FerramentaDaElevacao::Prateleira);
    let e = vazio
        .aplicar_campo_da_elevacao(Lado::Primeiro, "200")
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::SemAlvo(_)), "{e:?}");
    // Distribuir não tem campo.
    let (mut d, _) = editando(FerramentaDaElevacao::Distribuir);
    let e = d
        .aplicar_campo_da_elevacao(Lado::Primeiro, "200")
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::SemAlvo(_)), "{e:?}");
}

// ------------------------------------------------------------------ vertical e horizontal

#[test]
fn vertical_divide_o_vao_com_a_esquerda_fixa_na_medida_livre_digitada() {
    let (mut s, m) = editando(FerramentaDaElevacao::Vertical);
    let v = vaos(&mut s).remove(0);
    let g = geo(&s, m, 0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    let antes = passos(&s);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "250").unwrap();
    assert_eq!(passos(&s), antes + 1);
    let r = receita(&s, m);
    let (sentido, partes) = divisao(&r);
    assert_eq!(sentido, Sentido::Vertical);
    assert_eq!(partes.len(), 2);
    assert_eq!(partes[0].0, Tamanho::Fixo(mm(250.0)));
    assert_eq!(partes[1].0, Tamanho::Proporcao(1));
    // A divisória está a 250 mm livres da lateral e tem a espessura da chapa.
    let (min, max) = caixas(&s, m, Papel::Divisoria, 0)[0];
    assert_eq!(min[0], g.x.0.mm() + 250.0);
    assert_eq!(max[0] - min[0], 18.0);
    assert!(s.mensagem().contains("Dividir vão"), "{}", s.mensagem());
    // O vão da esquerda tem exatamente 250 livres.
    let g1 = geo(&s, m, partes[0].1);
    assert_eq!(g1.x.1 - g1.x.0, mm(250.0));
    s.desfazer().unwrap();
    assert!(caixas(&s, m, Papel::Divisoria, 0).is_empty());
    // Os vãos da elevação acompanham o desfazer e o refazer.
    assert_eq!(vaos(&mut s).len(), 1);
    s.refazer().unwrap();
    assert_eq!(caixas(&s, m, Papel::Divisoria, 0).len(), 1);
    assert_eq!(vaos(&mut s).len(), 2);
}

#[test]
fn vertical_digitando_a_direita_e_com_decimal() {
    let (mut s, m) = editando(FerramentaDaElevacao::Vertical);
    let v = vaos(&mut s).remove(0);
    let g = geo(&s, m, 0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    // 100 livres à direita; a esquerda é o que sobra.
    s.aplicar_campo_da_elevacao(Lado::Segundo, "100").unwrap();
    let (min, max) = caixas(&s, m, Papel::Divisoria, 0)[0];
    assert_eq!(max[0] + 100.0, g.x.1.mm());
    assert_eq!(max[0] - min[0], 18.0);
    // Decimal digitado (a vírgula é do português): 250,5 fica 250,5.
    let (mut s, m) = editando(FerramentaDaElevacao::Vertical);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "250,5")
        .unwrap();
    let (_, partes) = divisao(&receita(&s, m));
    assert_eq!(partes[0].0, Tamanho::Fixo(mm(250.5)));
    // Mais casas que o motor usa (0,1 mm) são arredondadas: o campo e a peça concordam.
    let (mut s, m) = editando(FerramentaDaElevacao::Vertical);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "250,04")
        .unwrap();
    let (_, partes) = divisao(&receita(&s, m));
    assert_eq!(partes[0].0, Tamanho::Fixo(mm(250.0)));
}

#[test]
fn horizontal_divide_o_vao_com_a_parte_de_baixo_fixa() {
    let (mut s, m) = editando(FerramentaDaElevacao::Horizontal);
    let v = vaos(&mut s).remove(0);
    let g = geo(&s, m, 0);
    // Pelo clique, a 300 mm do piso do vão: 291 livres embaixo.
    let ponto = (v.min.0 + 50.0, v.min.1 + 300.0);
    s.mover_na_elevacao(Some(ponto), 0.0);
    let antes = passos(&s);
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert_eq!(passos(&s), antes + 1);
    let r = receita(&s, m);
    let (sentido, partes) = divisao(&r);
    assert_eq!(sentido, Sentido::Horizontal);
    // As partes da horizontal vão de cima para baixo: a de baixo (a última) é a fixa.
    assert_eq!(partes[0].0, Tamanho::Proporcao(1));
    assert_eq!(partes[1].0, Tamanho::Fixo(mm(291.0)));
    let (min, max) = caixas(&s, m, Papel::Divisoria, 0)[0];
    assert_eq!(min[2], g.z.0.mm() + 291.0);
    assert_eq!(max[2], g.z.0.mm() + 309.0);
    let embaixo = geo(&s, m, partes[1].1);
    assert_eq!(embaixo.z.1 - embaixo.z.0, mm(291.0));
    // Digitando o Acima: 100 livres no vão de cima.
    let (mut s, m) = editando(FerramentaDaElevacao::Horizontal);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.aplicar_campo_da_elevacao(Lado::Segundo, "100").unwrap();
    let (_, partes) = divisao(&receita(&s, m));
    let em_cima = geo(&s, m, partes[0].1);
    assert_eq!(em_cima.z.1 - em_cima.z.0, mm(100.0));
}

#[test]
fn dividir_um_vao_com_itens_vertical_deixa_na_esquerda_e_horizontal_leva_as_reguláveis_para_baixo()
{
    // O balcão de fábrica tem a prateleira regulável (nó 1) no vão.
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Vertical);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    let antes = passos(&s);
    let r = s.aplicar_campo_da_elevacao(Lado::Primeiro, "300").unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(passos(&s), antes + 1);
    let r = receita(&s, m);
    let (_, partes) = divisao(&r);
    let Conteudo::Livre(esquerda) = &parte(&r, partes[0].1).vao.conteudo else {
        panic!()
    };
    assert_eq!(esquerda.len(), 1, "a prateleira ficou na parte da esquerda");
    let Conteudo::Livre(direita) = &parte(&r, partes[1].1).vao.conteudo else {
        panic!()
    };
    assert!(direita.is_empty());
    // Horizontal: as prateleiras reguláveis (mesma quantidade) vão para a parte de baixo, a
    // última, que é a fixa.
    let (mut s, m, _) = com_balcao();
    let quantas = match &receita(&s, m).trechos[0].interior.conteudo {
        Conteudo::Livre(itens) => match &itens[0] {
            modelo::Item::PrateleirasRegulaveis { quantidade, .. } => *quantidade,
            outro => panic!("{outro:?}"),
        },
        outro => panic!("{outro:?}"),
    };
    s.entrar_na_edicao_do_movel();
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Horizontal);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "300").unwrap();
    let r = receita(&s, m);
    let (_, partes) = divisao(&r);
    let Conteudo::Livre(em_cima) = &parte(&r, partes[0].1).vao.conteudo else {
        panic!()
    };
    assert!(
        em_cima.is_empty(),
        "nada fica na parte de cima: {em_cima:?}"
    );
    let Conteudo::Livre(embaixo) = &parte(&r, partes[1].1).vao.conteudo else {
        panic!()
    };
    assert!(
        matches!(
            embaixo[..],
            [modelo::Item::PrateleirasRegulaveis { quantidade, .. }] if quantidade == quantas
        ),
        "{embaixo:?}"
    );
    // O DividirVao do painel segue como era: tudo na primeira parte (a de cima).
    let (mut s, m, _) = com_balcao();
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: 0,
            sentido: Sentido::Horizontal,
            partes: 2,
        },
    )
    .unwrap();
    let r = receita(&s, m);
    let (_, partes) = divisao(&r);
    let Conteudo::Livre(primeira) = &parte(&r, partes[0].1).vao.conteudo else {
        panic!()
    };
    assert_eq!(primeira.len(), 1);
}

// ------------------------------------------------------------------ limites

#[test]
fn medida_fora_dos_limites_e_recusada_com_frase_clara_sem_mudar_nada() {
    for ferramenta in [
        FerramentaDaElevacao::Prateleira,
        FerramentaDaElevacao::Horizontal,
        FerramentaDaElevacao::Vertical,
    ] {
        let (mut s, m) = editando(ferramenta);
        let v = vaos(&mut s).remove(0);
        s.mover_na_elevacao(Some(centro(&v)), 0.0);
        let antes = s.projeto().clone();
        let n = passos(&s);
        let extensao = if ferramenta == FerramentaDaElevacao::Vertical {
            v.largura.mm()
        } else {
            v.altura.mm()
        };
        let (rotulo_1, rotulo_2) = ferramenta.rotulos().unwrap();
        // Pouco no primeiro campo, pouco no segundo (a chapa não cabe) e além do vão.
        for (lado, texto, rotulo) in [
            (Lado::Primeiro, "5".to_owned(), rotulo_1),
            (Lado::Segundo, "5".to_owned(), rotulo_2),
            (Lado::Primeiro, (extensao - 10.0).to_string(), rotulo_2),
            (Lado::Primeiro, "99999".to_owned(), rotulo_2),
        ] {
            let e = s.aplicar_campo_da_elevacao(lado, &texto).unwrap_err();
            assert!(
                matches!(e, ErroEdicao::ForaDosLimites(_)),
                "{ferramenta:?} {texto}: {e:?}"
            );
            let frase = e.to_string();
            assert!(frase.contains(&format!("\"{rotulo}\"")), "{frase}");
            assert!(frase.contains("10 mm"), "o limite aparece: {frase}");
            assert!(
                s.mensagem().starts_with("Não foi possível"),
                "{}",
                s.mensagem()
            );
            assert_eq!(*s.projeto(), antes, "a recusa não muda o projeto");
            assert_eq!(passos(&s), n);
        }
        // O que está no limite passa: 10 mm livres do outro lado, nada menos.
        let limite = extensao - 18.0 - 10.0;
        s.aplicar_campo_da_elevacao(Lado::Primeiro, &limite.to_string())
            .unwrap();
        assert_eq!(passos(&s), n + 1);
        let _ = m;
    }
}

#[test]
fn o_fantasma_fora_dos_limites_fica_invalido_e_a_dica_diz_o_porque() {
    let (mut s, _) = editando(FerramentaDaElevacao::Prateleira);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some((v.min.0 + 10.0, v.min.1 + 3.0)), 0.0);
    let f = s.realce_de_insercao().fantasma.unwrap();
    assert!(!f.valido);
    let c = s.campos_da_elevacao().unwrap();
    assert!(!c.valido);
    assert!(c.dica.starts_with("A prateleira"), "{}", c.dica);
    assert!(c.dica.contains("\"Abaixo\""), "{}", c.dica);
    // Clicar ali é recusado, e a mensagem é a frase.
    let antes = s.projeto().clone();
    s.clicar_na_elevacao(
        (v.min.0 + 10.0, v.min.1 + 3.0),
        0.0,
        Modificadores::default(),
    );
    assert_eq!(*s.projeto(), antes);
    assert!(s.mensagem().contains("Abaixo"), "{}", s.mensagem());
}

#[test]
fn dividir_em_posicao_dada_confere_os_limites_tambem_pela_edicao_direta() {
    let (mut s, m, _) = com_balcao();
    let antes = s.projeto().clone();
    let n = passos(&s);
    for (sentido, medida) in [
        (Sentido::Vertical, mm(5.0)),
        (Sentido::Vertical, mm(790.0)),
        (Sentido::Horizontal, mm(9999.0)),
    ] {
        let e = s
            .editar_movel(
                m,
                EdicaoDoMovel::DividirVaoEm {
                    no: 0,
                    sentido,
                    parte_fixa: medida,
                },
            )
            .unwrap_err();
        assert!(matches!(e, ErroEdicao::ForaDosLimites(_)), "{e:?}");
    }
    // Zero e negativa são medidas inválidas; vão que não existe e vão dividido.
    for medida in [Medida::ZERO, mm(-3.0)] {
        assert!(matches!(
            s.editar_movel(
                m,
                EdicaoDoMovel::DividirVaoEm {
                    no: 0,
                    sentido: Sentido::Vertical,
                    parte_fixa: medida
                }
            )
            .unwrap_err(),
            ErroEdicao::MedidaInvalida(_)
        ));
    }
    assert_eq!(
        s.editar_movel(
            m,
            EdicaoDoMovel::DividirVaoEm {
                no: 99,
                sentido: Sentido::Vertical,
                parte_fixa: mm(100.0)
            }
        )
        .unwrap_err(),
        ErroEdicao::VaoInexistente(99)
    );
    assert_eq!(*s.projeto(), antes);
    assert_eq!(passos(&s), n);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: 0,
            sentido: Sentido::Vertical,
            parte_fixa: mm(300.0),
        },
    )
    .unwrap();
    assert_eq!(
        s.editar_movel(
            m,
            EdicaoDoMovel::DividirVaoEm {
                no: 0,
                sentido: Sentido::Vertical,
                parte_fixa: mm(300.0)
            }
        )
        .unwrap_err(),
        ErroEdicao::VaoDividido(0)
    );
}

// ------------------------------------------------------------------ distribuir igual

/// O balcão dividido em 3 partes verticais (nós 2, 3, 4), a primeira fixa em 100 e a segunda
/// em 200: desiguais de propósito.
fn com_tres_partes(ferramenta: FerramentaDaElevacao) -> (Sessao, Id<Movel>) {
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: 0,
            sentido: Sentido::Vertical,
            partes: 3,
        },
    )
    .unwrap();
    let nos: Vec<u32> = divisao(&receita(&s, m)).1.iter().map(|p| p.1).collect();
    s.editar_movel(
        m,
        EdicaoDoMovel::TamanhoDaParte {
            no: nos[0],
            tamanho: Tamanho::Fixo(mm(100.0)),
        },
    )
    .unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::TamanhoDaParte {
            no: nos[1],
            tamanho: Tamanho::Fixo(mm(200.0)),
        },
    )
    .unwrap();
    assert!(s.escolher_ferramenta_da_elevacao(ferramenta));
    (s, m)
}

#[test]
fn distribuir_igual_deixa_todas_as_partes_irmas_em_proporcao_1_num_passo_so() {
    let (mut s, m) = com_tres_partes(FerramentaDaElevacao::Distribuir);
    let v = vaos(&mut s);
    assert_eq!(v.len(), 3);
    let n = passos(&s);
    // Clica na parte do meio (a de 200): as três ficam proporcionais iguais.
    s.mover_na_elevacao(Some(centro(&v[1])), 0.0);
    s.clicar_na_elevacao(centro(&v[1]), 0.0, Modificadores::default());
    assert_eq!(passos(&s), n + 1);
    let (_, partes) = divisao(&receita(&s, m));
    assert!(
        partes.iter().all(|p| p.0 == Tamanho::Proporcao(1)),
        "{partes:?}"
    );
    let v = vaos(&mut s);
    let larguras: Vec<f64> = v.iter().map(|x| x.largura.mm()).collect();
    assert!(
        larguras.windows(2).all(|w| (w[0] - w[1]).abs() <= 0.1),
        "{larguras:?}"
    );
    assert!(s.mensagem().contains("Distribuir"), "{}", s.mensagem());
    s.desfazer().unwrap();
    let (_, antes) = divisao(&receita(&s, m));
    assert_eq!(antes[0].0, Tamanho::Fixo(mm(100.0)));
    assert_eq!(antes[1].0, Tamanho::Fixo(mm(200.0)));
}

#[test]
fn distribuir_igual_em_vao_sem_divisao_avisa_e_nao_muda_nada() {
    let (mut s, m) = editando(FerramentaDaElevacao::Distribuir);
    let v = vaos(&mut s).remove(0);
    let antes = s.projeto().clone();
    let n = passos(&s);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.clicar_na_elevacao(centro(&v), 0.0, Modificadores::default());
    assert_eq!(*s.projeto(), antes);
    assert_eq!(passos(&s), n);
    assert!(
        s.mensagem().contains("não faz parte de uma divisão"),
        "{}",
        s.mensagem()
    );
    // Pela edição direta também.
    assert_eq!(
        s.editar_movel(m, EdicaoDoMovel::DistribuirIgual { no: 0 })
            .unwrap_err(),
        ErroEdicao::SemDivisao(0)
    );
    assert_eq!(
        s.editar_movel(m, EdicaoDoMovel::DistribuirIgual { no: 77 })
            .unwrap_err(),
        ErroEdicao::VaoInexistente(77)
    );
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn distribuir_age_so_na_divisao_do_vao_clicado() {
    // Divisão dentro de uma parte: distribuir numa das de dentro não mexe na de fora.
    let (mut s, m) = com_tres_partes(FerramentaDaElevacao::Selecionar);
    let (_, fora) = divisao(&receita(&s, m));
    let terceira = fora[2].1;
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: terceira,
            sentido: Sentido::Horizontal,
            partes: 2,
        },
    )
    .unwrap();
    let filhos: Vec<u32> = match &parte(&receita(&s, m), terceira).vao.conteudo {
        Conteudo::Dividido { partes, .. } => partes.iter().map(|p| p.vao.no).collect(),
        outro => panic!("{outro:?}"),
    };
    s.editar_movel(
        m,
        EdicaoDoMovel::TamanhoDaParte {
            no: filhos[0],
            tamanho: Tamanho::Fixo(mm(150.0)),
        },
    )
    .unwrap();
    s.editar_movel(m, EdicaoDoMovel::DistribuirIgual { no: filhos[1] })
        .unwrap();
    let r = receita(&s, m);
    assert_eq!(parte(&r, filhos[0]).tamanho, Tamanho::Proporcao(1));
    assert_eq!(parte(&r, filhos[1]).tamanho, Tamanho::Proporcao(1));
    // As de fora seguem desiguais.
    assert_eq!(parte(&r, fora[0].1).tamanho, Tamanho::Fixo(mm(100.0)));
    assert_eq!(parte(&r, fora[1].1).tamanho, Tamanho::Fixo(mm(200.0)));
}

// ------------------------------------------------------------------ Ctrl+clique e lote

/// O balcão dividido em duas partes (sem itens): dois vãos lado a lado, nós 2 e 3.
fn com_dois_vaos(ferramenta: FerramentaDaElevacao) -> (Sessao, Id<Movel>, Vec<VaoNaElevacao>) {
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: 0,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .unwrap();
    assert!(s.escolher_ferramenta_da_elevacao(ferramenta));
    let v = vaos(&mut s);
    assert_eq!(v.len(), 2);
    (s, m, v)
}

#[test]
fn ctrl_clique_junta_vaos_e_aplicar_as_selecionadas_e_um_passo_so() {
    let (mut s, m, v) = com_dois_vaos(FerramentaDaElevacao::Prateleira);
    let n = passos(&s);
    for x in &v {
        s.mover_na_elevacao(Some(centro(x)), 0.0);
        s.clicar_na_elevacao(centro(x), 0.0, CTRL);
    }
    // O Ctrl+clique só escolhe: nada mudou e os dois estão realçados.
    assert_eq!(passos(&s), n);
    let r = s.realce_de_insercao();
    assert_eq!(r.escolhidos.len(), 2);
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 2);
    // Ctrl+clique de novo tira.
    s.clicar_na_elevacao(centro(&v[1]), 0.0, CTRL);
    assert_eq!(s.realce_de_insercao().escolhidos.len(), 1);
    s.clicar_na_elevacao(centro(&v[1]), 0.0, CTRL);
    // A medida dos campos: 200 livres embaixo em cada um.
    s.digitar_na_elevacao(Lado::Primeiro, "200").unwrap();
    let resultado = s.aplicar_as_selecionadas_da_elevacao().unwrap();
    assert!(
        resultado.pendencias().is_empty(),
        "{:?}",
        resultado.pendencias()
    );
    assert_eq!(passos(&s), n + 1, "o lote é um passo de desfazer só");
    let prateleiras = caixas(&s, m, Papel::PrateleiraFixa, 0);
    assert_eq!(prateleiras.len(), 2);
    let piso = geo(&s, m, v[0].no).z.0.mm();
    assert!(
        prateleiras.iter().all(|(min, _)| min[2] == piso + 200.0),
        "{prateleiras:?}"
    );
    assert!(s.mensagem().contains("2 vãos"), "{}", s.mensagem());
    // A escolha e a medida digitada foram consumidas.
    assert!(s.realce_de_insercao().escolhidos.is_empty());
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 0);
    // Um desfazer só volta os dois.
    s.desfazer().unwrap();
    assert!(caixas(&s, m, Papel::PrateleiraFixa, 0).is_empty());
    assert_eq!(passos(&s), n);
    s.refazer().unwrap();
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 0).len(), 2);
}

#[test]
fn o_lote_e_atomico_se_um_vao_recusa_nenhum_muda() {
    let (mut s, m, v) = com_dois_vaos(FerramentaDaElevacao::Prateleira);
    // O vão da direita ganha prateleiras reguláveis: a fixa recusa nele.
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: v[1].no,
            quantidade: 2,
        },
    )
    .unwrap();
    for x in &v {
        s.mover_na_elevacao(Some(centro(x)), 0.0);
        s.clicar_na_elevacao(centro(x), 0.0, CTRL);
    }
    s.digitar_na_elevacao(Lado::Primeiro, "200").unwrap();
    let antes = s.projeto().clone();
    let n = passos(&s);
    let e = s.aplicar_as_selecionadas_da_elevacao().unwrap_err();
    assert!(matches!(e, ErroEdicao::VaoOcupado { .. }), "{e:?}");
    assert_eq!(*s.projeto(), antes, "nada mudou, nem no vão que aceitava");
    assert_eq!(passos(&s), n);
    assert!(caixas(&s, m, Papel::PrateleiraFixa, 0).is_empty());
    // A escolha continua (a pessoa tira o vão problemático e tenta de novo).
    assert_eq!(s.realce_de_insercao().escolhidos.len(), 2);
}

#[test]
fn o_lote_recusa_por_limite_citando_o_vao_e_sem_mudar_nada() {
    // Dois vãos de alturas diferentes: o de cima, baixinho, não comporta 400 livres.
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: 0,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .unwrap();
    let (_, partes) = divisao(&receita(&s, m));
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: partes[1].1,
            sentido: Sentido::Horizontal,
            parte_fixa: mm(300.0),
        },
    )
    .unwrap();
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Prateleira);
    let todos = vaos(&mut s);
    assert_eq!(todos.len(), 3);
    // O de baixo da direita tem 300 de altura; os outros, o vão inteiro.
    let baixo = todos
        .iter()
        .find(|x| (x.altura.mm() - 300.0).abs() < 0.01)
        .unwrap()
        .clone();
    let inteiro = todos
        .iter()
        .find(|x| x.altura.mm() > 500.0)
        .unwrap()
        .clone();
    for x in [&inteiro, &baixo] {
        s.mover_na_elevacao(Some(centro(x)), 0.0);
        s.clicar_na_elevacao(centro(x), 0.0, CTRL);
    }
    s.digitar_na_elevacao(Lado::Primeiro, "400").unwrap();
    let antes = s.projeto().clone();
    let n = passos(&s);
    let e = s.aplicar_as_selecionadas_da_elevacao().unwrap_err();
    let frase = e.to_string();
    assert!(matches!(e, ErroEdicao::ForaDosLimites(_)), "{e:?}");
    assert!(
        frase.contains("vão escolhido") && frase.contains("nada foi mudado"),
        "{frase}"
    );
    assert_eq!(*s.projeto(), antes);
    assert_eq!(passos(&s), n);
    // Sem nenhum vão escolhido o botão diz o que falta.
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Vertical);
    let e = s.aplicar_as_selecionadas_da_elevacao().unwrap_err();
    assert!(matches!(e, ErroEdicao::SemAlvo(_)), "{e:?}");
    assert!(s.mensagem().contains("Ctrl+clique"), "{}", s.mensagem());
}

#[test]
fn lote_de_dividir_e_de_distribuir_e_um_passo_so() {
    // Dividir os dois vãos na vertical, cada um com 150 livres à esquerda.
    let (mut s, m, v) = com_dois_vaos(FerramentaDaElevacao::Vertical);
    let n = passos(&s);
    for x in &v {
        s.mover_na_elevacao(Some(centro(x)), 0.0);
        s.clicar_na_elevacao(centro(x), 0.0, CTRL);
    }
    s.digitar_na_elevacao(Lado::Primeiro, "150").unwrap();
    s.aplicar_as_selecionadas_da_elevacao().unwrap();
    assert_eq!(passos(&s), n + 1);
    assert_eq!(
        caixas(&s, m, Papel::Divisoria, 0).len(),
        3,
        "a do meio e uma em cada parte"
    );
    assert_eq!(vaos(&mut s).len(), 4);
    // Distribuir nos vãos de cada parte da divisão de fora: um lote com a mesma divisão duas
    // vezes é inofensivo.
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Distribuir);
    let todos = vaos(&mut s);
    let n = passos(&s);
    for x in &todos[..2] {
        s.mover_na_elevacao(Some(centro(x)), 0.0);
        s.clicar_na_elevacao(centro(x), 0.0, CTRL);
    }
    s.aplicar_as_selecionadas_da_elevacao().unwrap();
    assert_eq!(passos(&s), n + 1);
    let r = receita(&s, m);
    let (_, fora) = divisao(&r);
    assert!(
        fora.iter().all(|p| p.0 == Tamanho::Proporcao(1)),
        "{fora:?}"
    );
}

#[test]
fn enter_com_vaos_escolhidos_aplica_neles_e_sem_escolha_no_vao_realcado() {
    let (mut s, m, v) = com_dois_vaos(FerramentaDaElevacao::Prateleira);
    // Sem escolha: só o vão realçado (o último sob o mouse).
    s.mover_na_elevacao(Some(centro(&v[1])), 0.0);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "200").unwrap();
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 0).len(), 1);
    // Com escolha: o Enter vale nos escolhidos (o realçado fora da escolha não entra).
    let (mut s, m, v) = com_dois_vaos(FerramentaDaElevacao::Horizontal);
    s.mover_na_elevacao(Some(centro(&v[0])), 0.0);
    s.clicar_na_elevacao(centro(&v[0]), 0.0, CTRL);
    s.clicar_na_elevacao(centro(&v[1]), 0.0, CTRL);
    s.mover_na_elevacao(Some(centro(&v[0])), 0.0);
    let n = passos(&s);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "200").unwrap();
    assert_eq!(passos(&s), n + 1);
    assert_eq!(caixas(&s, m, Papel::Divisoria, 0).len(), 3);
}

#[test]
fn trocar_de_ferramenta_ou_de_trecho_descarta_a_escolha_de_vaos() {
    let (mut s, _, v) = com_dois_vaos(FerramentaDaElevacao::Prateleira);
    s.mover_na_elevacao(Some(centro(&v[0])), 0.0);
    s.clicar_na_elevacao(centro(&v[0]), 0.0, CTRL);
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 1);
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Vertical);
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 0);
    assert!(s.realce_de_insercao().esta_vazio());
}

// ------------------------------------------------------------------ Esc

#[test]
fn esc_com_ferramenta_ativa_volta_a_selecionar_depois_limpa_as_chapas_e_depois_sai() {
    let (mut s, _) = editando(FerramentaDaElevacao::Selecionar);
    let f = s.frontal_de_edicao().unwrap();
    let p = f.pecas.iter().find(|p| !p.frente).unwrap().clone();
    s.clicar_na_elevacao(
        ((p.min.0 + p.max.0) / 2.0, (p.min.1 + p.max.1) / 2.0),
        1.0,
        Modificadores::default(),
    );
    assert_eq!(s.selecao().len(), 1);
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Prateleira);
    // 1º Esc: a ferramenta; a chapa continua escolhida.
    s.tecla_esc();
    assert_eq!(s.ferramenta_da_elevacao(), FerramentaDaElevacao::Selecionar);
    assert!(s.edicao_do_movel().is_some());
    assert_eq!(s.selecao().len(), 1);
    // 2º: a seleção. 3º: sai da edição.
    s.tecla_esc();
    assert!(s.edicao_do_movel().is_some());
    assert!(s.selecao().itens().all(|i| !matches!(i, Item::Chapa(_))));
    s.tecla_esc();
    assert!(s.edicao_do_movel().is_none());
}

// ------------------------------------------------------------------ lote pela edição direta

#[test]
fn lote_direto_vazio_ou_com_erro_nao_muda_nada_e_o_nome_do_passo_diz_quantos() {
    let (mut s, m, _) = com_balcao();
    let antes = s.projeto().clone();
    assert!(matches!(
        s.editar_movel(m, EdicaoDoMovel::Lote(vec![])).unwrap_err(),
        ErroEdicao::MedidaInvalida(_)
    ));
    let e = s
        .editar_movel(
            m,
            EdicaoDoMovel::Lote(vec![
                EdicaoDoMovel::DividirVaoEm {
                    no: 0,
                    sentido: Sentido::Vertical,
                    parte_fixa: mm(300.0),
                },
                EdicaoDoMovel::DividirVaoEm {
                    no: 0,
                    sentido: Sentido::Vertical,
                    parte_fixa: mm(300.0),
                },
            ]),
        )
        .unwrap_err();
    assert_eq!(
        e,
        ErroEdicao::VaoDividido(0),
        "a segunda vê o que a primeira fez"
    );
    assert_eq!(*s.projeto(), antes);
    let n = passos(&s);
    // A divisão cria os nós `proximo` (esquerda) e `proximo + 1` (direita): a segunda edição
    // divide a da direita, que só existe depois da primeira.
    let proximo = receita(&s, m).proximo_no;
    s.editar_movel(
        m,
        EdicaoDoMovel::Lote(vec![
            EdicaoDoMovel::DividirVaoEm {
                no: 0,
                sentido: Sentido::Vertical,
                parte_fixa: mm(300.0),
            },
            EdicaoDoMovel::DividirVaoEm {
                no: proximo + 1,
                sentido: Sentido::Horizontal,
                parte_fixa: mm(300.0),
            },
        ]),
    )
    .unwrap();
    assert_eq!(passos(&s), n + 1);
    assert!(s.mensagem().contains("Mudar 2 vãos de"), "{}", s.mensagem());
}

// ------------------------------------------------------------------ trecho B

/// O mesmo balcão de dois trechos (A de 800 e B de 600) dos testes do móvel.
fn com_dois_trechos() -> (Sessao, Id<Movel>) {
    let (s, m, _) = com_balcao();
    let mut p = s.projeto().clone();
    p.transacao("segundo trecho", |tx| {
        tx.alterar(m, |mv| {
            let r = mv.receita.as_mut().unwrap();
            let base = r.proximo_no;
            let mut t = r.trechos[0].clone();
            t.caixa.largura = Medida::de_decimos(6000);
            t.interior.no = base;
            t.interior.conteudo = Conteudo::Livre(vec![]);
            t.frentes[0].no = base + 1;
            t.frentes[0].cobre = vec![base];
            r.trechos.push(t);
            r.cantos.push(modelo::Canto {
                virada: modelo::Lado::Direita,
                passa: modelo::Passa::Primeiro,
                tipo: modelo::TipoDeCanto::Cego,
                regua: modelo::Medida::ZERO,
            });
            r.proximo_no = base + 2;
            // O A também sem prateleira regulável, para aceitar a fixa.
            r.trechos[0].interior.conteudo = Conteudo::Livre(vec![]);
        })
    })
    .unwrap();
    chapas::recalcular_movel(&mut p, m, &mut chapas::IdsAleatorios).unwrap();
    p.validar().unwrap();
    let mut s = Sessao::com_projeto(p);
    // Um clique numa chapa dele e Esc: sobra o móvel selecionado (nível raiz).
    let chapa = s.projeto().chapas_do_movel(m).next().unwrap().0;
    s.selecionar_chapa(m, chapa);
    s.tecla_esc();
    (s, m)
}

#[test]
fn no_trecho_b_so_os_vaos_do_b_e_a_acao_vale_no_b_sem_mexer_no_a() {
    let (mut s, m) = com_dois_trechos();
    assert!(s.entrar_na_edicao_do_movel());
    assert!(s.escolher_trecho_da_elevacao(1));
    assert!(s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Prateleira));
    let v = vaos(&mut s);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].trecho, 1);
    assert_eq!(v[0].largura, mm(600.0 - 36.0));
    // O desenho do B começa no canto dele: o vão está dentro da frontal do B.
    let f = s.frontal_de_edicao().unwrap();
    let caixa = editor::edicao_movel::visao::VisaoDaElevacao::caixa_da_frontal(&f).unwrap();
    assert!(v[0].min.0 >= caixa.0.0 && v[0].max.0 <= caixa.1.0);
    // As chapas do A, antes: nada pode mudar nelas.
    let a_antes = caixas(&s, m, Papel::LateralEsquerda, 0);
    let divisorias_a = caixas(&s, m, Papel::Divisoria, 0);
    let projeto_a_antes: Vec<_> = s
        .projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.chave().is_some_and(|k| k.trecho == 0))
        .map(|(id, c)| (id, c.clone()))
        .collect();
    let n = passos(&s);
    let ponto = (v[0].min.0 + 100.0, v[0].min.1 + 300.0);
    s.mover_na_elevacao(Some(ponto), 0.0);
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert_eq!(passos(&s), n + 1);
    let no_b = caixas(&s, m, Papel::PrateleiraFixa, 1);
    assert_eq!(no_b.len(), 1);
    assert!(caixas(&s, m, Papel::PrateleiraFixa, 0).is_empty());
    let g = geo(&s, m, v[0].no);
    assert_eq!(g.trecho, 1);
    assert_eq!(no_b[0].0[2], g.z.0.mm() + 291.0);
    // A prateleira está dentro do B (x entre as laterais dele).
    let no_b_reto = caixas_no_trecho_reto(&s, m, Papel::PrateleiraFixa, 1);
    assert!(no_b_reto[0].0[0] >= g.x.0.mm() - 0.01 && no_b_reto[0].1[0] <= g.x.1.mm() + 0.01);
    // No L o B fica na frente do A (Y negativo), não ao lado: a prateleira está no lado de fora
    // da caixa do A, na frente dele.
    assert!(
        no_b[0].1[1] <= 0.01,
        "a prateleira do B fica na frente do A"
    );
    assert_eq!(caixas(&s, m, Papel::LateralEsquerda, 0), a_antes);
    assert_eq!(caixas(&s, m, Papel::Divisoria, 0), divisorias_a);
    let projeto_a_depois: Vec<_> = s
        .projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.chave().is_some_and(|k| k.trecho == 0))
        .map(|(id, c)| (id, c.clone()))
        .collect();
    assert_eq!(
        projeto_a_antes, projeto_a_depois,
        "o trecho A ficou intacto"
    );
    // Vertical no B, pelo campo: 200 livres à esquerda, a partir da lateral do B.
    let (mut s, m) = com_dois_trechos();
    s.entrar_na_edicao_do_movel();
    s.escolher_trecho_da_elevacao(1);
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Vertical);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "200").unwrap();
    // No sistema reto do B: a lateral dele tem 18 mm, e os 200 livres saem daí.
    let div = caixas_no_trecho_reto(&s, m, Papel::Divisoria, 1);
    assert_eq!(div.len(), 1);
    assert_eq!(div[0].0[0], 18.0 + 200.0);
    assert!(caixas(&s, m, Papel::Divisoria, 0).is_empty());
    let r = receita(&s, m);
    assert!(
        matches!(r.trechos[0].interior.conteudo, Conteudo::Livre(_)),
        "o A não foi dividido"
    );
    assert!(matches!(
        r.trechos[1].interior.conteudo,
        Conteudo::Dividido { .. }
    ));
}

#[test]
fn o_vao_do_trecho_a_nao_e_alvo_na_aba_do_b_e_trocar_de_aba_zera_a_escolha() {
    let (mut s, _) = com_dois_trechos();
    assert!(s.entrar_na_edicao_do_movel());
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Prateleira);
    let a = vaos(&mut s).remove(0);
    assert_eq!(a.trecho, 0);
    s.mover_na_elevacao(Some(centro(&a)), 0.0);
    s.clicar_na_elevacao(centro(&a), 0.0, CTRL);
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 1);
    s.escolher_trecho_da_elevacao(1);
    assert_eq!(
        s.campos_da_elevacao().unwrap().escolhidos,
        0,
        "a escolha era do trecho A"
    );
    let b = vaos(&mut s).remove(0);
    assert_eq!(b.trecho, 1);
    // O ponto que era do A cai fora do vão do B (a origem do desenho é a do B).
    let antes = s.projeto().clone();
    s.clicar_na_elevacao(
        (a.min.0 + 700.0, a.min.1 + 100.0),
        0.0,
        Modificadores::default(),
    );
    assert_eq!(*s.projeto(), antes);
}

// ------------------------------------------------------------------ desenho

#[test]
fn o_desenho_poe_o_vao_os_escolhidos_e_o_fantasma_por_cima_sem_refazer_as_estaticas() {
    use editor::edicao_movel::desenho::{
        COR_DO_FANTASMA, COR_DO_FANTASMA_RECUSADO, COR_DO_REALCE, COR_DO_VAO, ConversorDaElevacao,
    };
    use editor::edicao_movel::visao::VisaoDaElevacao;
    let (mut s, _, v) = com_dois_vaos(FerramentaDaElevacao::Prateleira);
    let f = s.frontal_de_edicao().unwrap();
    let mut visao = VisaoDaElevacao::nova();
    visao.definir_area(800.0, 600.0);
    visao.enquadrar(&f);
    let mut conv = ConversorDaElevacao::novo();
    // Sem nada para inserir a cena é a de sempre: nenhuma camada dinâmica.
    let (cena, _) = conv.converter_com_insercao(&f, &[], &Default::default(), &visao, 1.0);
    assert!(cena.dinamica.is_empty());
    let geracao = cena.geracao;

    // O vão sob o mouse e a peça-fantasma válida; um vão escolhido com Ctrl+clique.
    s.mover_na_elevacao(Some((v[0].min.0 + 50.0, v[0].min.1 + 300.0)), 0.0);
    s.clicar_na_elevacao(centro(&v[1]), 0.0, CTRL);
    s.mover_na_elevacao(Some((v[0].min.0 + 50.0, v[0].min.1 + 300.0)), 0.0);
    let ins = s.realce_de_insercao();
    let (cena, _) = conv.converter_com_insercao(&f, &[], &ins, &visao, 1.0);
    assert_eq!(
        cena.geracao, geracao,
        "o realce não refaz as camadas estáticas"
    );
    assert_eq!(cena.dinamica.len(), 1);
    let c = &cena.dinamica[0];
    // Três retângulos: o vão sob o mouse, o escolhido e a peça-fantasma (2 triângulos e 4
    // segmentos cada).
    assert_eq!(c.triangulos.len(), 6);
    assert_eq!(c.segmentos.len(), 12);
    assert!(c.segmentos.iter().any(|x| x.cor == COR_DO_VAO));
    assert!(c.segmentos.iter().any(|x| x.cor == COR_DO_FANTASMA));
    assert!(
        c.segmentos
            .iter()
            .all(|x| x.cor != COR_DO_FANTASMA_RECUSADO)
    );
    // A peça-fantasma é a última: fica por cima.
    assert_eq!(c.segmentos.last().unwrap().cor, COR_DO_FANTASMA);
    // O escolhido tem o contorno mais grosso que o do vão sob o mouse.
    let largura = |cor: [u8; 4]| {
        c.segmentos
            .iter()
            .filter(|x| x.cor == cor)
            .map(|x| x.largura_px)
            .fold(0.0f32, f32::max)
    };
    let grossos = c.segmentos.iter().filter(|x| x.cor == COR_DO_VAO);
    assert!(
        grossos
            .clone()
            .any(|x| x.largura_px > largura(COR_DO_FANTASMA))
    );

    // Fantasma fora dos limites: outra cor.
    s.mover_na_elevacao(Some((v[0].min.0 + 50.0, v[0].min.1 + 3.0)), 0.0);
    let (cena, _) = conv.converter_com_insercao(&f, &[], &s.realce_de_insercao(), &visao, 1.0);
    let c = &cena.dinamica[0];
    assert!(
        c.segmentos
            .iter()
            .any(|x| x.cor == COR_DO_FANTASMA_RECUSADO)
    );
    assert!(c.segmentos.iter().all(|x| x.cor != COR_DO_FANTASMA));

    // Com chapa realçada também: duas camadas, a das chapas primeiro.
    let (cena, _) = conv.converter_com_insercao(
        &f,
        &[f.pecas.last().unwrap().chapa],
        &s.realce_de_insercao(),
        &visao,
        1.0,
    );
    assert_eq!(cena.dinamica.len(), 2);
    assert!(
        cena.dinamica[0]
            .segmentos
            .iter()
            .all(|x| x.cor == COR_DO_REALCE)
    );
    assert!(
        cena.dinamica[1]
            .segmentos
            .iter()
            .all(|x| x.cor != COR_DO_REALCE)
    );
}

// ------------------------------------------------------------------ dividir vão com itens (O1)

/// Todas as chapas do móvel do papel dado, em qualquer trecho, em mm absolutos (no sistema do
/// móvel): é o que o motor gerou, e o que a divisão não pode mexer.
fn todas_as_caixas(s: &Sessao, m: Id<Movel>, papel: Papel) -> Vec<([f64; 3], [f64; 3])> {
    let mut v = caixas(s, m, papel.clone(), 0);
    v.extend(caixas(s, m, papel, 1));
    v
}

/// O balcão de `caixa` sem as reguláveis e com duas prateleiras fixas no vão 0, com 200 e 500
/// livres embaixo.
fn com_duas_prateleiras_fixas(caixa: &str) -> (Sessao, Id<Movel>) {
    let (mut s, m, _) = com_balcao_de(caixa);
    s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
        .unwrap();
    for livre in [200.0, 500.0] {
        s.editar_movel(
            m,
            EdicaoDoMovel::PrateleiraFixa {
                no: 0,
                altura: mm(livre),
            },
        )
        .unwrap();
    }
    (s, m)
}

#[test]
fn horizontal_leva_cada_prateleira_fixa_para_a_parte_onde_ela_esta_na_mesma_posicao_absoluta() {
    // Espessuras de 15, 18 e 25 mm: a conta da altura refeita usa a da chapa da caixa.
    for (caixa, e) in [("MDF-B15", 15.0), ("MDF-B18", 18.0), ("MDF-B25", 25.0)] {
        let (mut s, m) = com_duas_prateleiras_fixas(caixa);
        let antes = todas_as_caixas(&s, m, Papel::PrateleiraFixa);
        assert_eq!(antes.len(), 2);
        let piso = geo(&s, m, 0).z.0.mm();
        assert_eq!(antes[0].0[2], piso + 200.0, "{caixa}");
        assert_eq!(antes[1].0[2], piso + 500.0, "{caixa}");
        let n = passos(&s);
        // Divisória com 350 livres embaixo: uma prateleira abaixo dela, outra acima.
        let r = s
            .editar_movel(
                m,
                EdicaoDoMovel::DividirVaoEm {
                    no: 0,
                    sentido: Sentido::Horizontal,
                    parte_fixa: mm(350.0),
                },
            )
            .unwrap();
        assert!(r.pendencias().is_empty(), "{caixa}: {:?}", r.pendencias());
        assert_eq!(passos(&s), n + 1);
        // As duas prateleiras estão exatamente onde estavam, em coordenadas absolutas.
        assert_eq!(
            todas_as_caixas(&s, m, Papel::PrateleiraFixa),
            antes,
            "{caixa}: a prateleira mudou de lugar"
        );
        // A divisória está onde se pediu.
        let (dmin, dmax) = caixas(&s, m, Papel::Divisoria, 0)[0];
        assert_eq!(
            (dmin[2], dmax[2]),
            (piso + 350.0, piso + 350.0 + e),
            "{caixa}"
        );
        // Na receita: a de baixo (200) na parte de baixo com a mesma altura; a de cima com a
        // altura refeita a partir do piso novo (500 + e - (350 + e) = 150 livres... mais e).
        let rc = receita(&s, m);
        let (_, partes) = divisao(&rc);
        let Conteudo::Livre(em_cima) = &parte(&rc, partes[0].1).vao.conteudo else {
            panic!()
        };
        let Conteudo::Livre(embaixo) = &parte(&rc, partes[1].1).vao.conteudo else {
            panic!()
        };
        let alturas = |itens: &[modelo::Item]| -> Vec<Tamanho> {
            itens
                .iter()
                .map(|i| match i {
                    modelo::Item::PrateleiraFixa { altura, .. } => *altura,
                    outro => panic!("{outro:?}"),
                })
                .collect()
        };
        assert_eq!(
            alturas(embaixo),
            vec![Tamanho::Fixo(mm(200.0 + e))],
            "{caixa}"
        );
        assert_eq!(
            alturas(em_cima),
            vec![Tamanho::Fixo(mm(500.0 + e - (350.0 + e)))],
            "{caixa}"
        );
        // O desfazer volta tudo ao que era, e o refazer também.
        s.desfazer().unwrap();
        assert_eq!(todas_as_caixas(&s, m, Papel::PrateleiraFixa), antes);
        s.refazer().unwrap();
        assert_eq!(todas_as_caixas(&s, m, Papel::PrateleiraFixa), antes);
    }
}

#[test]
fn horizontal_no_trecho_b_com_espessura_diferente_da_do_a_mantem_as_prateleiras() {
    let (mut s, m) = com_dois_trechos();
    // O trecho B com chapa de 25 mm (o A segue com 18).
    let c = catalogo();
    let mat = s
        .trazer_material_do_catalogo(&c, "MDF-B25", None)
        .unwrap()
        .0;
    s.editar_movel(
        m,
        EdicaoDoMovel::Material {
            trecho: 1,
            papel: editor::PapelDoMaterial::Caixa,
            material: mat,
        },
    )
    .unwrap();
    let no_b = receita(&s, m).trechos[1].interior.no;
    for livre in [150.0, 450.0] {
        s.editar_movel(
            m,
            EdicaoDoMovel::PrateleiraFixa {
                no: no_b,
                altura: mm(livre),
            },
        )
        .unwrap();
    }
    let antes_b = caixas(&s, m, Papel::PrateleiraFixa, 1);
    assert_eq!(antes_b.len(), 2);
    let divisorias_a = caixas(&s, m, Papel::Divisoria, 0);
    let piso = geo(&s, m, no_b).z.0.mm();
    assert_eq!(antes_b[0].1[2] - antes_b[0].0[2], 25.0, "chapa de 25 mm");
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: no_b,
            sentido: Sentido::Horizontal,
            parte_fixa: mm(300.0),
        },
    )
    .unwrap();
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 1), antes_b);
    let (dmin, dmax) = caixas(&s, m, Papel::Divisoria, 1)[0];
    assert_eq!((dmin[2], dmax[2]), (piso + 300.0, piso + 325.0));
    assert_eq!(
        caixas(&s, m, Papel::Divisoria, 0),
        divisorias_a,
        "o A não mudou"
    );
}

#[test]
fn horizontal_recusa_a_divisoria_que_corta_ou_encosta_numa_prateleira_fixa() {
    for (caixa, e) in [("MDF-B15", 15.0), ("MDF-B18", 18.0), ("MDF-B25", 25.0)] {
        let (mut s, m) = com_duas_prateleiras_fixas(caixa);
        // Prateleira de baixo: de 200 a 200 + e; a de cima de 500 a 500 + e.
        let antes = s.projeto().clone();
        let n = passos(&s);
        for fixa in [
            // Cruza a de baixo, em cima dela, quase encostada (9 mm) por cima e por baixo.
            200.0,
            200.0 + e / 2.0,
            200.0 + e + 9.0,
            200.0 - e - 9.0,
            // E a de cima.
            500.0,
            500.0 - e - 9.0,
            500.0 + e + 9.0,
        ] {
            let e = s
                .editar_movel(
                    m,
                    EdicaoDoMovel::DividirVaoEm {
                        no: 0,
                        sentido: Sentido::Horizontal,
                        parte_fixa: mm(fixa),
                    },
                )
                .unwrap_err();
            assert!(
                matches!(e, ErroEdicao::ForaDosLimites(_)),
                "{caixa} {fixa}: {e:?}"
            );
            assert!(e.to_string().contains("prateleira fixa do nó"), "{e}");
            assert_eq!(
                *s.projeto(),
                antes,
                "{caixa} {fixa}: a recusa não muda nada"
            );
            assert_eq!(passos(&s), n);
        }
        // Com 10 mm de folga exatos, passa (por baixo da de baixo e entre as duas).
        for fixa in [200.0 - e - 10.0, 200.0 + e + 10.0] {
            let (mut s, m) = com_duas_prateleiras_fixas(caixa);
            let antes = todas_as_caixas(&s, m, Papel::PrateleiraFixa);
            s.editar_movel(
                m,
                EdicaoDoMovel::DividirVaoEm {
                    no: 0,
                    sentido: Sentido::Horizontal,
                    parte_fixa: mm(fixa),
                },
            )
            .unwrap();
            assert_eq!(
                todas_as_caixas(&s, m, Papel::PrateleiraFixa),
                antes,
                "{caixa} {fixa}"
            );
        }
    }
}

#[test]
fn vertical_deixa_as_prateleiras_fixas_na_esquerda_na_mesma_altura() {
    let (mut s, m) = com_duas_prateleiras_fixas("MDF-B25");
    let antes = todas_as_caixas(&s, m, Papel::PrateleiraFixa);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: 0,
            sentido: Sentido::Vertical,
            parte_fixa: mm(300.0),
        },
    )
    .unwrap();
    let depois = todas_as_caixas(&s, m, Papel::PrateleiraFixa);
    assert_eq!(depois.len(), 2);
    for (a, d) in antes.iter().zip(&depois) {
        // A altura (z) e a profundidade (y) são as mesmas; a prateleira só encolheu na largura.
        assert_eq!(
            (a.0[1], a.0[2], a.1[1], a.1[2]),
            (d.0[1], d.0[2], d.1[1], d.1[2])
        );
        assert_eq!(a.0[0], d.0[0], "continua colada na lateral esquerda");
        assert!(d.1[0] < a.1[0]);
    }
    let rc = receita(&s, m);
    let (_, partes) = divisao(&rc);
    let Conteudo::Livre(esquerda) = &parte(&rc, partes[0].1).vao.conteudo else {
        panic!()
    };
    assert_eq!(esquerda.len(), 2);
    let Conteudo::Livre(direita) = &parte(&rc, partes[1].1).vao.conteudo else {
        panic!()
    };
    assert!(direita.is_empty());
}

#[test]
fn vao_com_gaveteiro_recusa_vertical_e_horizontal_sem_mudar_nada_e_o_fantasma_fica_vermelho() {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &c)
        .unwrap();
    let antes = s.projeto().clone();
    let n = passos(&s);
    for sentido in [Sentido::Vertical, Sentido::Horizontal] {
        let e = s
            .editar_movel(
                m,
                EdicaoDoMovel::DividirVaoEm {
                    no: 0,
                    sentido,
                    parte_fixa: mm(200.0),
                },
            )
            .unwrap_err();
        assert!(matches!(e, ErroEdicao::VaoOcupado { no: 0, .. }), "{e:?}");
        assert!(
            e.to_string()
                .contains("tem gaveteiro; tire-o antes de dividir"),
            "{e}"
        );
        assert!(
            s.mensagem().contains("tire-o antes de dividir"),
            "{}",
            s.mensagem()
        );
        assert_eq!(*s.projeto(), antes);
        assert_eq!(passos(&s), n);
    }
    // Pela elevação: o fantasma fica vermelho e o clique e o Enter recusam.
    assert!(s.entrar_na_edicao_do_movel());
    for f in [
        FerramentaDaElevacao::Vertical,
        FerramentaDaElevacao::Horizontal,
    ] {
        assert!(s.escolher_ferramenta_da_elevacao(f));
        let v = vaos(&mut s).remove(0);
        s.mover_na_elevacao(Some(centro(&v)), 0.0);
        let fantasma = s.realce_de_insercao().fantasma.unwrap();
        assert!(!fantasma.valido, "{f:?}");
        let campos = s.campos_da_elevacao().unwrap();
        assert!(
            !campos.valido && campos.dica.contains("gaveteiro"),
            "{}",
            campos.dica
        );
        s.clicar_na_elevacao(centro(&v), 0.0, Modificadores::default());
        assert_eq!(*s.projeto(), antes, "{f:?}");
        assert!(s.aplicar_campo_da_elevacao(Lado::Primeiro, "200").is_err());
        assert_eq!(passos(&s), n);
    }
}

#[test]
fn horizontal_recusa_prateleira_fixa_proporcional_pois_a_posicao_nao_se_confere() {
    let (s, m) = com_duas_prateleiras_fixas("MDF-B18");
    let mut p = s.projeto().clone();
    p.transacao("proporcional", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            let r = mv.receita.as_mut().unwrap();
            if let Conteudo::Livre(itens) = &mut r.trechos[0].interior.conteudo {
                itens.clear();
                itens.push(modelo::Item::PrateleiraFixa {
                    no: 3,
                    altura: Tamanho::Proporcao(1),
                });
            }
        })
    })
    .unwrap();
    let mut s = Sessao::com_projeto(p);
    let antes = s.projeto().clone();
    let e = s
        .editar_movel(
            m,
            EdicaoDoMovel::DividirVaoEm {
                no: 0,
                sentido: Sentido::Horizontal,
                parte_fixa: mm(300.0),
            },
        )
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::VaoOcupado { no: 0, .. }), "{e:?}");
    assert!(e.to_string().contains("proporcional"), "{e}");
    assert_eq!(*s.projeto(), antes);
}

// ------------------------------------------------------------------ o lote só de vãos (I1)

#[test]
fn o_lote_recusa_edicao_que_nao_e_de_vao_sem_pular_as_conferencias() {
    let (mut s, m, _) = com_balcao();
    // Fora do lote, a largura de 10 mm e a altura de 99999 mm são recusadas pelos limites.
    for e in [
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: Some(mm(10.0)),
            altura: None,
            profundidade: None,
        },
        EdicaoDoMovel::AlturaTotal {
            trecho: 0,
            altura: mm(99999.0),
        },
    ] {
        assert!(matches!(
            s.editar_movel(m, e).unwrap_err(),
            ErroEdicao::ForaDosLimites(_)
        ));
    }
    let antes = s.projeto().clone();
    let n = passos(&s);
    let divide = || EdicaoDoMovel::DividirVaoEm {
        no: 0,
        sentido: Sentido::Vertical,
        parte_fixa: mm(300.0),
    };
    // Dentro do lote, qualquer uma que não seja de vão é recusada, antes de mudar qualquer
    // coisa, e a frase diz qual (a posição, de 1).
    let intrusas = [
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: Some(mm(10.0)),
            altura: None,
            profundidade: None,
        },
        EdicaoDoMovel::AlturaTotal {
            trecho: 0,
            altura: mm(99999.0),
        },
        EdicaoDoMovel::Nome("outro".into()),
        EdicaoDoMovel::Recalcular,
        EdicaoDoMovel::Lote(vec![divide()]),
        EdicaoDoMovel::Lote(vec![]),
    ];
    for intrusa in intrusas {
        for (lote, posicao) in [
            (vec![divide(), intrusa.clone()], 2),
            (vec![intrusa.clone(), divide()], 1),
        ] {
            let e = s.editar_movel(m, EdicaoDoMovel::Lote(lote)).unwrap_err();
            if matches!(intrusa, EdicaoDoMovel::Lote(_)) {
                assert_eq!(e, ErroEdicao::LoteDentroDeLote { posicao }, "{intrusa:?}");
                assert!(
                    e.to_string().contains(&format!(
                        "a edição {posicao} do lote é um lote dentro de outro"
                    )),
                    "{e}"
                );
            } else {
                assert_eq!(e, ErroEdicao::LoteSoDeVaos { posicao }, "{intrusa:?}");
                assert!(e.to_string().contains("só aceita edições de vão"), "{e}");
            }
            assert_eq!(*s.projeto(), antes, "{intrusa:?}");
            assert_eq!(passos(&s), n);
        }
    }
    // O lote só de vãos segue valendo, num passo só.
    s.editar_movel(m, EdicaoDoMovel::Lote(vec![divide()]))
        .unwrap();
    assert_eq!(passos(&s), n + 1);
    // Uma edição só no lote: "Mudar 1 vão", no singular.
    assert!(s.mensagem().contains("Mudar 1 vão de"), "{}", s.mensagem());
    assert!(!s.mensagem().contains("1 vãos"), "{}", s.mensagem());
}

#[test]
fn o_lote_confere_cada_posicao_contra_o_que_as_edicoes_anteriores_fizeram() {
    // Horizontal com 200 livres embaixo: a parte de baixo é fixa (200). Distribuir igual a
    // deixa com a metade do vão; a prateleira a 250 livres só cabe no vão que o
    // DistribuirIgual do mesmo lote produz.
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: 0,
            sentido: Sentido::Horizontal,
            parte_fixa: mm(200.0),
        },
    )
    .unwrap();
    let (_, partes) = divisao(&receita(&s, m));
    let embaixo = partes[1].1;
    let n = passos(&s);
    // Sozinha, a 250 livres, não cabe no vão de 200.
    assert!(matches!(
        s.editar_movel(
            m,
            EdicaoDoMovel::Lote(vec![EdicaoDoMovel::PrateleiraFixa {
                no: embaixo,
                altura: mm(250.0)
            }])
        )
        .unwrap_err(),
        ErroEdicao::ForaDosLimites(_)
    ));
    assert_eq!(passos(&s), n);
    s.editar_movel(
        m,
        EdicaoDoMovel::Lote(vec![
            EdicaoDoMovel::DistribuirIgual { no: embaixo },
            EdicaoDoMovel::PrateleiraFixa {
                no: embaixo,
                altura: mm(250.0),
            },
        ]),
    )
    .unwrap();
    assert_eq!(passos(&s), n + 1);
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 0).len(), 1);
    // E ao contrário: a segunda é recusada contra o vão que a primeira deixou (sem espaço para
    // 100 livres a mais), sem mudar nada.
    let antes = s.projeto().clone();
    let (_, partes) = divisao(&receita(&s, m));
    let e = s
        .editar_movel(
            m,
            EdicaoDoMovel::Lote(vec![
                EdicaoDoMovel::TamanhoDaParte {
                    no: partes[1].1,
                    tamanho: Tamanho::Fixo(mm(100.0)),
                },
                EdicaoDoMovel::PrateleiraFixa {
                    no: partes[1].1,
                    altura: mm(250.0),
                },
            ]),
        )
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::ForaDosLimites(_)), "{e:?}");
    assert_eq!(*s.projeto(), antes);
}

// ------------------------------------------------------------------ prateleira sobre prateleira (I3)

#[test]
fn prateleira_sobre_outra_fixa_e_recusada_e_o_fantasma_fica_vermelho() {
    let (mut s, m) = editando(FerramentaDaElevacao::Prateleira);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "300").unwrap();
    let n = passos(&s);
    let antes = s.projeto().clone();
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 0).len(), 1);
    // A prateleira existente ocupa de 300 a 318 (a chapa de 18).
    let v = vaos(&mut s).remove(0);
    for (livre, vermelho) in [
        (300.0, true),
        (305.0, true),
        (290.0, true),
        (318.0, true),
        (327.0, true),  // folga de 9 mm por cima
        (273.0, true),  // folga de 9 mm por baixo
        (328.0, false), // 10 mm: vale
        (272.0, false),
    ] {
        // O cursor no meio da chapa: livre + 9.
        s.mover_na_elevacao(Some((v.min.0 + 100.0, v.min.1 + livre + 9.0)), 0.0);
        let fantasma = s.realce_de_insercao().fantasma.unwrap();
        assert_eq!(fantasma.valido, !vermelho, "{livre}");
        let campos = s.campos_da_elevacao().unwrap();
        assert_eq!(campos.valido, !vermelho, "{livre}");
        if vermelho {
            assert!(
                campos.dica.contains("prateleira fixa do nó"),
                "{}",
                campos.dica
            );
            // O clique é recusado com a mesma frase e nada muda.
            s.clicar_na_elevacao(
                (v.min.0 + 100.0, v.min.1 + livre + 9.0),
                0.0,
                Modificadores::default(),
            );
            assert!(
                s.mensagem().contains("prateleira fixa do nó"),
                "{}",
                s.mensagem()
            );
            assert_eq!(*s.projeto(), antes, "{livre}");
            assert_eq!(passos(&s), n);
        }
    }
    // O campo digitado também: 305 livres cruza; 400 vale.
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    let e = s
        .aplicar_campo_da_elevacao(Lado::Primeiro, "305")
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::ForaDosLimites(_)), "{e:?}");
    assert_eq!(*s.projeto(), antes);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "400").unwrap();
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 0).len(), 2);
}

#[test]
fn prateleira_sobre_outra_dentro_de_um_lote_recusa_o_lote_inteiro() {
    let (mut s, m, v) = com_dois_vaos(FerramentaDaElevacao::Prateleira);
    // Uma prateleira fixa no vão da esquerda, a 300 livres.
    s.editar_movel(
        m,
        EdicaoDoMovel::PrateleiraFixa {
            no: v[0].no,
            altura: mm(300.0),
        },
    )
    .unwrap();
    let v = vaos(&mut s);
    for x in &v {
        s.mover_na_elevacao(Some(centro(x)), 0.0);
        s.clicar_na_elevacao(centro(x), 0.0, CTRL);
    }
    s.digitar_na_elevacao(Lado::Primeiro, "305").unwrap();
    let antes = s.projeto().clone();
    let n = passos(&s);
    let e = s.aplicar_as_selecionadas_da_elevacao().unwrap_err();
    assert!(matches!(e, ErroEdicao::ForaDosLimites(_)), "{e:?}");
    assert!(e.to_string().contains("vão escolhido 1 de 2"), "{e}");
    assert!(e.to_string().contains("prateleira fixa do nó"), "{e}");
    assert_eq!(*s.projeto(), antes, "nem no vão que aceitaria");
    assert_eq!(passos(&s), n);
    // Direto, sem passar pela elevação: o lote também confere.
    let e = s
        .editar_movel(
            m,
            EdicaoDoMovel::Lote(vec![EdicaoDoMovel::PrateleiraFixa {
                no: v[0].no,
                altura: mm(305.0),
            }]),
        )
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::ForaDosLimites(_)), "{e:?}");
}

// ------------------------------------------------------------------ o outro eixo (I4)

#[test]
fn vao_estreito_ou_baixo_demais_recusa_a_chapa_no_outro_eixo() {
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    // Um vão de 20 mm de largura (a esquerda da divisória vertical).
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: 0,
            sentido: Sentido::Vertical,
            parte_fixa: mm(20.0),
        },
    )
    .unwrap();
    let (_, partes) = divisao(&receita(&s, m));
    let estreito = partes[0].1;
    let antes = s.projeto().clone();
    let n = passos(&s);
    assert_eq!(
        geo(&s, m, estreito).x.1 - geo(&s, m, estreito).x.0,
        mm(20.0)
    );
    // Prateleira e horizontal: a chapa teria 20 mm de comprimento. Pela edição direta, em lote
    // e pela elevação.
    let diretas = [
        EdicaoDoMovel::DividirVaoEm {
            no: estreito,
            sentido: Sentido::Horizontal,
            parte_fixa: mm(300.0),
        },
        EdicaoDoMovel::Lote(vec![EdicaoDoMovel::PrateleiraFixa {
            no: estreito,
            altura: mm(300.0),
        }]),
        EdicaoDoMovel::Lote(vec![EdicaoDoMovel::DividirVaoEm {
            no: estreito,
            sentido: Sentido::Horizontal,
            parte_fixa: mm(300.0),
        }]),
    ];
    for e in diretas {
        let erro = s.editar_movel(m, e.clone()).unwrap_err();
        assert!(
            matches!(erro, ErroEdicao::ForaDosLimites(_)),
            "{e:?}: {erro:?}"
        );
        let frase = erro.to_string();
        assert!(
            frase.contains("20 mm de largura") && frase.contains("50 mm"),
            "{frase}"
        );
        assert_eq!(*s.projeto(), antes);
        assert_eq!(passos(&s), n);
    }
    for f in [
        FerramentaDaElevacao::Prateleira,
        FerramentaDaElevacao::Horizontal,
    ] {
        assert!(s.escolher_ferramenta_da_elevacao(f));
        let v = vaos(&mut s).into_iter().find(|x| x.no == estreito).unwrap();
        s.mover_na_elevacao(Some(centro(&v)), 0.0);
        assert!(!s.realce_de_insercao().fantasma.unwrap().valido, "{f:?}");
        s.clicar_na_elevacao(centro(&v), 0.0, Modificadores::default());
        assert!(
            s.mensagem().contains("20 mm de largura"),
            "{}",
            s.mensagem()
        );
        assert_eq!(*s.projeto(), antes);
    }
    // Vão baixo demais para a divisória vertical: 30 mm de altura (sem as reguláveis de
    // fábrica, que não cabem em 30 mm).
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: 0,
            sentido: Sentido::Horizontal,
            parte_fixa: mm(30.0),
        },
    )
    .unwrap();
    let (_, partes) = divisao(&receita(&s, m));
    let antes = s.projeto().clone();
    let erro = s
        .editar_movel(
            m,
            EdicaoDoMovel::DividirVaoEm {
                no: partes[1].1,
                sentido: Sentido::Vertical,
                parte_fixa: mm(200.0),
            },
        )
        .unwrap_err();
    assert!(erro.to_string().contains("30 mm de altura"), "{erro}");
    assert_eq!(*s.projeto(), antes);
}

// ------------------------------------------------------------------ medida arredondada e frases (N4)

#[test]
fn a_posicao_e_conferida_depois_de_arredondar_a_0_1_mm() {
    // 9,96 mm arredonda a 10 mm (o limite) e vale; 9,94 arredonda a 9,9 e não. (Vão sem itens:
    // com eles a parte da esquerda precisaria de 50 mm.)
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    let antes = s.projeto().clone();
    let e = s
        .editar_movel(
            m,
            EdicaoDoMovel::DividirVaoEm {
                no: 0,
                sentido: Sentido::Vertical,
                parte_fixa: mm(9.94),
            },
        )
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::ForaDosLimites(_)), "{e:?}");
    assert!(e.to_string().contains("9,9 mm"), "{e}");
    assert_eq!(*s.projeto(), antes);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: 0,
            sentido: Sentido::Vertical,
            parte_fixa: mm(9.96),
        },
    )
    .unwrap();
    let (_, partes) = divisao(&receita(&s, m));
    assert_eq!(partes[0].0, Tamanho::Fixo(mm(10.0)));
}

#[test]
fn numero_absurdo_nos_campos_vira_frase_de_fora_do_vao() {
    let (mut s, _) = editando(FerramentaDaElevacao::Prateleira);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    for lado in [Lado::Primeiro, Lado::Segundo] {
        let e = s.aplicar_campo_da_elevacao(lado, "2147483").unwrap_err();
        let frase = e.to_string();
        assert!(frase.contains("fora do vão"), "{frase}");
        assert!(
            !frase.contains("2146") && !frase.contains("2147"),
            "{frase}"
        );
    }
}

// ------------------------------------------------------------------ o alvo dos campos (I2)

/// Um balcão com a divisória horizontal a 400 livres: o vão de baixo (a parte fixa) e o de cima,
/// com a ferramenta de prateleira.
fn com_vao_de_baixo_e_de_cima() -> (Sessao, Id<Movel>, VaoNaElevacao, VaoNaElevacao) {
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: 0,
            sentido: Sentido::Horizontal,
            parte_fixa: mm(400.0),
        },
    )
    .unwrap();
    assert!(s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Prateleira));
    let mut v = vaos(&mut s);
    assert_eq!(v.len(), 2);
    // No desenho o `v` cresce para cima: o de baixo é o de menor `min.1`.
    v.sort_by(|a, b| a.min.1.total_cmp(&b.min.1));
    let (baixo, cima) = (v.remove(0), v.remove(0));
    (s, m, baixo, cima)
}

/// Os nós dos vãos que têm prateleira fixa, depois de uma ação.
fn vaos_com_prateleira(s: &Sessao, m: Id<Movel>) -> Vec<u32> {
    fn colher(v: &modelo::Vao, saida: &mut Vec<u32>) {
        match &v.conteudo {
            Conteudo::Livre(itens) => {
                if itens
                    .iter()
                    .any(|i| matches!(i, modelo::Item::PrateleiraFixa { .. }))
                {
                    saida.push(v.no);
                }
            }
            Conteudo::Dividido { partes, .. } => partes.iter().for_each(|p| colher(&p.vao, saida)),
        }
    }
    let mut saida = Vec::new();
    colher(&receita(s, m).trechos[0].interior, &mut saida);
    saida
}

#[test]
fn o_caminho_do_mouse_ate_os_campos_nao_troca_o_vao_alvo() {
    let (mut s, m, baixo, cima) = com_vao_de_baixo_e_de_cima();
    // A pessoa pára o mouse sobre o vão de baixo (olha o fantasma), depois sobe até os campos
    // (que ficam acima do desenho), passando pelo vão de cima, e sai da elevação.
    let ponto = (baixo.min.0 + 100.0, baixo.min.1 + 150.0);
    s.mover_na_elevacao_em(Some(ponto), 0.0, 0);
    let mut t = 600;
    let mut y = ponto.1;
    while y < cima.max.1 + 30.0 {
        y += 40.0;
        t += 8;
        s.mover_na_elevacao_em(Some((ponto.0, y)), 0.0, t);
    }
    // Passou pelo vão de cima: ele esteve realçado, mas não é o alvo.
    s.mover_na_elevacao_em(None, 0.0, t + 8);
    let r = s.realce_de_insercao();
    assert!(r.sob_o_mouse.is_none() && r.fantasma.is_none());
    // Só o vão de baixo (o fixado) está contornado, não o de cima que o mouse atravessou.
    assert_eq!(r.alvo_fixado, Some(baixo.retangulo()));
    // Os campos mostram as medidas do vão de baixo, onde o mouse parou (150 do piso).
    let campos = s.campos_da_elevacao().unwrap();
    assert_eq!(campos.textos.0, "141", "{campos:?}");
    // Digitar e Enter aplicam no vão de baixo, não no de cima.
    s.digitar_na_elevacao(Lado::Primeiro, "100").unwrap();
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "100").unwrap();
    assert_eq!(vaos_com_prateleira(&s, m), vec![baixo.no]);
}

#[test]
fn sem_ter_parado_nem_clicado_o_enter_nao_adivinha_o_vao() {
    let (mut s, m, baixo, cima) = com_vao_de_baixo_e_de_cima();
    // O mouse só atravessa: entra pelo vão de baixo, passa pelo de cima e sai, tudo em 30 ms.
    s.mover_na_elevacao_em(Some(centro(&baixo)), 0.0, 0);
    s.mover_na_elevacao_em(Some(centro(&cima)), 0.0, 15);
    s.mover_na_elevacao_em(None, 0.0, 30);
    let antes = s.projeto().clone();
    let e = s
        .aplicar_campo_da_elevacao(Lado::Primeiro, "100")
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::SemAlvo(_)), "{e:?}");
    // A frase diz a regra real: clicar, ou parar o mouse antes de digitar (passar não basta).
    assert!(
        s.mensagem()
            .contains("clique num vão ou pare o mouse sobre ele antes de digitar"),
        "{}",
        s.mensagem()
    );
    assert!(!s.mensagem().contains("passe o mouse"), "{}", s.mensagem());
    assert_eq!(*s.projeto(), antes);
    let _ = m;
}

#[test]
fn o_clique_fixa_o_vao_mesmo_quando_a_medida_e_recusada() {
    let (mut s, m, baixo, cima) = com_vao_de_baixo_e_de_cima();
    // Clique no vão de baixo a 5 mm do piso: recusado (menos que 10 de folga), mas fixa o vão.
    let ponto = (baixo.min.0 + 100.0, baixo.min.1 + 5.0);
    s.mover_na_elevacao_em(Some(ponto), 0.0, 0);
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert!(
        s.mensagem().starts_with("Não foi possível"),
        "{}",
        s.mensagem()
    );
    // Passa rápido pelo vão de cima e sai.
    s.mover_na_elevacao_em(Some(centro(&cima)), 0.0, 5);
    s.mover_na_elevacao_em(None, 0.0, 10);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "100").unwrap();
    assert_eq!(vaos_com_prateleira(&s, m), vec![baixo.no]);
}

#[test]
fn comecar_a_digitar_com_o_vao_realcado_fixa_ele() {
    let (mut s, m, baixo, cima) = com_vao_de_baixo_e_de_cima();
    // O mouse chega ao vão de baixo e a pessoa digita sem parar o mouse (campo com o foco).
    s.mover_na_elevacao_em(Some(centro(&baixo)), 0.0, 0);
    s.digitar_na_elevacao(Lado::Primeiro, "5").unwrap();
    // O mouse segue para o vão de cima e sai, rápido: o alvo continua o de baixo.
    s.mover_na_elevacao_em(Some(centro(&cima)), 0.0, 5);
    s.mover_na_elevacao_em(None, 0.0, 10);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "100").unwrap();
    assert_eq!(vaos_com_prateleira(&s, m), vec![baixo.no]);
}

// ------------------------------------------------------------------ desfazer limpa a escolha (N1)

#[test]
fn desfazer_refazer_e_o_painel_esquecem_os_vaos_escolhidos_e_o_alvo() {
    let (mut s, m, v) = com_dois_vaos(FerramentaDaElevacao::Prateleira);
    s.mover_na_elevacao_em(Some(centro(&v[0])), 0.0, 0);
    s.clicar_na_elevacao(centro(&v[0]), 0.0, CTRL);
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 1);
    // Desfazer a divisão: o número de nó escolhido não existe mais.
    s.desfazer().unwrap();
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 0);
    assert!(s.realce_de_insercao().escolhidos.is_empty());
    // Refazer (os mesmos números de nó voltam): a escolha de antes não volta com eles.
    let unico = centro(&vaos(&mut s)[0]);
    s.mover_na_elevacao_em(Some(unico), 0.0, 0);
    s.clicar_na_elevacao(unico, 0.0, CTRL);
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 1);
    s.refazer().unwrap();
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 0);
    // O alvo fixado também: o Enter depois do desfazer não age num vão que mudou de dono.
    let v = vaos(&mut s);
    s.mover_na_elevacao_em(Some(centro(&v[0])), 0.0, 0);
    s.clicar_na_elevacao(centro(&v[0]), 0.0, Modificadores::default());
    s.desfazer().unwrap();
    s.mover_na_elevacao_em(None, 0.0, 10);
    let antes = s.projeto().clone();
    assert!(s.aplicar_campo_da_elevacao(Lado::Primeiro, "100").is_err());
    assert_eq!(*s.projeto(), antes);
    // Uma edição pelo painel (a mesma versão que desfazer) também esquece.
    let v = vaos(&mut s);
    s.mover_na_elevacao_em(Some(centro(&v[0])), 0.0, 0);
    s.clicar_na_elevacao(centro(&v[0]), 0.0, CTRL);
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 1);
    s.editar_movel(m, EdicaoDoMovel::Nome("Outro nome".into()))
        .unwrap();
    assert_eq!(s.campos_da_elevacao().unwrap().escolhidos, 0);
}

// ------------------------------------------------------------------ o motor falha (N5)

#[test]
fn se_o_motor_nao_gera_o_movel_as_ferramentas_dizem_por_que_param() {
    let (s, m) = editando(FerramentaDaElevacao::Prateleira);
    // A chapa da caixa passa a ter 18,05 mm (fora do múltiplo de 0,1 mm): o motor não gera nada.
    let caixa = receita(&s, m).trechos[0].caixa.material_caixa;
    let mut p = s.projeto().clone();
    p.transacao("espessura fora do múltiplo", |tx| {
        tx.alterar(caixa, |x: &mut Material| {
            if let TipoMaterial::Chapa { espessura, .. } = &mut x.tipo {
                *espessura = Medida::de_um(18_050);
            }
        })
    })
    .unwrap();
    let mut s = Sessao::com_projeto(p);
    let chapa = s.projeto().chapas_do_movel(m).next().unwrap().0;
    s.selecionar_chapa(m, chapa);
    s.tecla_esc();
    assert!(s.entrar_na_edicao_do_movel());
    assert!(s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Prateleira));
    assert!(s.vaos_da_elevacao().is_none());
    let frase = s.erro_dos_vaos_da_elevacao().unwrap();
    assert!(
        frase.contains("não foi possível calcular os vãos"),
        "{frase}"
    );
    // A faixa mostra o porquê.
    let campos = s.campos_da_elevacao().unwrap();
    assert!(!campos.valido);
    assert!(
        campos.dica.starts_with("Não foi possível calcular os vãos"),
        "{}",
        campos.dica
    );
    // O clique, o Enter e o lote dizem na mensagem em vez de não fazer nada.
    for acao in 0..3 {
        // Trocar de ferramenta põe a dica na mensagem: o que vier depois é da ação.
        s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Distribuir);
        s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Prateleira);
        assert!(!s.mensagem().contains("não foi possível calcular"));
        match acao {
            0 => s.clicar_na_elevacao((50.0, 50.0), 5.0, Modificadores::default()),
            1 => {
                assert!(s.aplicar_campo_da_elevacao(Lado::Primeiro, "100").is_err());
            }
            _ => {
                assert!(s.aplicar_as_selecionadas_da_elevacao().is_err());
            }
        }
        assert!(
            s.mensagem().contains("não foi possível calcular os vãos"),
            "{acao}: {}",
            s.mensagem()
        );
    }
}

// ------------------------------------------------------------------ lote: onde ficam as divisórias (N6)

#[test]
fn o_lote_poe_cada_divisoria_na_posicao_pedida_com_chapas_de_15_18_e_25() {
    for (caixa, e) in [("MDF-B15", 15.0), ("MDF-B18", 18.0), ("MDF-B25", 25.0)] {
        for ferramenta in [
            FerramentaDaElevacao::Horizontal,
            FerramentaDaElevacao::Vertical,
        ] {
            // O balcão dividido em dois vãos lado a lado, cada um com 150 livres na medida.
            let (mut s, m, _) = com_balcao_de(caixa);
            s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
                .unwrap();
            s.editar_movel(
                m,
                EdicaoDoMovel::DividirVao {
                    no: 0,
                    sentido: Sentido::Vertical,
                    partes: 2,
                },
            )
            .unwrap();
            assert!(s.entrar_na_edicao_do_movel());
            assert!(s.escolher_ferramenta_da_elevacao(ferramenta));
            let v = vaos(&mut s);
            assert_eq!(v.len(), 2);
            let geos: Vec<_> = v.iter().map(|x| geo(&s, m, x.no)).collect();
            let divisorias_antes = caixas(&s, m, Papel::Divisoria, 0).len();
            let n = passos(&s);
            for x in &v {
                s.mover_na_elevacao(Some(centro(x)), 0.0);
                s.clicar_na_elevacao(centro(x), 0.0, CTRL);
            }
            s.digitar_na_elevacao(Lado::Primeiro, "150").unwrap();
            let r = s.aplicar_as_selecionadas_da_elevacao().unwrap();
            assert!(r.pendencias().is_empty(), "{caixa}: {:?}", r.pendencias());
            assert_eq!(passos(&s), n + 1, "{caixa} {ferramenta:?}");
            // As novas divisórias (todas menos a que já havia) estão onde o campo disse, a
            // partir do piso (ou da lateral) de cada vão, com a espessura da chapa.
            let todas = caixas(&s, m, Papel::Divisoria, 0);
            assert_eq!(todas.len(), divisorias_antes + 2, "{caixa} {ferramenta:?}");
            for g in &geos {
                let (inicio, eixo) = if ferramenta == FerramentaDaElevacao::Vertical {
                    (g.x.0.mm() + 150.0, 0)
                } else {
                    (g.z.0.mm() + 150.0, 2)
                };
                let achada = todas
                    .iter()
                    .find(|(min, _)| {
                        min[eixo] == inicio && min[0] >= g.x.0.mm() - 0.01 && min[0] <= g.x.1.mm()
                    })
                    .unwrap_or_else(|| {
                        panic!("{caixa} {ferramenta:?}: sem divisória em {inicio}: {todas:?}")
                    });
                assert_eq!(achada.1[eixo], inicio + e, "{caixa} {ferramenta:?}");
            }
        }
    }
}

// ------------------------------------------------------------------ para onde vão os itens (O2)

/// Uma torre de chapa de 18 mm, com as 4 prateleiras reguláveis de fábrica no vão da caixa.
fn torre_com_regulaveis() -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Torre), &catalogo())
        .unwrap();
    assert!(s.entrar_na_edicao_do_movel());
    (s, m)
}

fn dividir_em(no: u32, sentido: Sentido, mm_: f64) -> EdicaoDoMovel {
    EdicaoDoMovel::DividirVaoEm {
        no,
        sentido,
        parte_fixa: mm(mm_),
    }
}

/// A recusa deixa o projeto igual e os passos como estavam, e a frase está na mensagem.
fn recusada_sem_mudar_nada(s: &mut Sessao, m: Id<Movel>, edicao: EdicaoDoMovel, trecho: &str) {
    let antes = s.projeto().clone();
    let n = passos(s);
    let e = s.editar_movel(m, edicao).unwrap_err();
    assert!(matches!(e, ErroEdicao::ForaDosLimites(_)), "{e:?}");
    assert!(e.to_string().contains(trecho), "{e}");
    assert!(s.mensagem().contains(trecho), "{}", s.mensagem());
    assert_eq!(*s.projeto(), antes, "a recusa não muda nada");
    assert_eq!(passos(s), n);
}

#[test]
fn horizontal_recusa_as_regulaveis_que_nao_cabem_na_parte_de_baixo() {
    let (mut s, m) = torre_com_regulaveis();
    // 4 chapas de 18 e 5 espaços de 10 (a folga mínima, igual à da prateleira da elevação): 122.
    for fixa in [10.0, 40.0, 100.0, 121.9] {
        recusada_sem_mudar_nada(
            &mut s,
            m,
            dividir_em(0, Sentido::Horizontal, fixa),
            "as 4 prateleiras reguláveis não cabem nos",
        );
    }
    recusada_sem_mudar_nada(
        &mut s,
        m,
        dividir_em(0, Sentido::Horizontal, 100.0),
        "tire-as ou deixe mais espaço embaixo",
    );
    // Dentro de um lote também (o lote inteiro cai).
    recusada_sem_mudar_nada(
        &mut s,
        m,
        EdicaoDoMovel::Lote(vec![dividir_em(0, Sentido::Horizontal, 100.0)]),
        "prateleiras reguláveis não cabem nos",
    );
    // Com 122 cabem, sem pendência do motor (e é o piso do que a elevação aceita).
    let antes = receita(&s, m);
    let r = s
        .editar_movel(m, dividir_em(0, Sentido::Horizontal, 122.0))
        .unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_ne!(receita(&s, m), antes);
    let regulaveis = caixas(&s, m, Papel::PrateleiraRegulavel, 0);
    assert_eq!(regulaveis.len(), 4);
    // Os espaços entre elas (e entre a de baixo e a divisória, que fica 122 acima do piso) são
    // os 10 mm da folga mínima.
    for par in regulaveis.windows(2) {
        let folga = par[1].0[2] - par[0].1[2];
        assert!((folga - 10.0).abs() < 0.05, "{folga}: {regulaveis:?}");
    }
}

#[test]
fn a_regulavel_unica_usa_a_frase_no_singular() {
    let (mut s, m, _) = com_balcao();
    recusada_sem_mudar_nada(
        &mut s,
        m,
        dividir_em(0, Sentido::Horizontal, 30.0),
        "a prateleira regulável não cabe nos 30 mm de baixo",
    );
    // 18 + 2 · 10 = 38.
    s.editar_movel(m, dividir_em(0, Sentido::Horizontal, 38.0))
        .unwrap();
}

#[test]
fn horizontal_com_regulaveis_deixa_o_fantasma_vermelho_e_o_clique_e_o_enter_recusam() {
    let (mut s, m) = torre_com_regulaveis();
    assert!(s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Horizontal));
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.digitar_na_elevacao(Lado::Primeiro, "100").unwrap();
    let fantasma = s.realce_de_insercao().fantasma.unwrap();
    assert!(!fantasma.valido);
    let campos = s.campos_da_elevacao().unwrap();
    assert!(
        !campos.valido && campos.dica.contains("prateleiras reguláveis não cabem"),
        "{}",
        campos.dica
    );
    let antes = s.projeto().clone();
    let n = passos(&s);
    let e = s
        .aplicar_campo_da_elevacao(Lado::Primeiro, "100")
        .unwrap_err();
    assert!(e.to_string().contains("reguláveis não cabem"), "{e}");
    assert!(s.mensagem().contains("reguláveis não cabem"));
    // O clique a uns 100 mm do piso também recusa.
    let ponto = (v.min.0 + 100.0, v.min.1 + 100.0 + 9.0);
    s.mover_na_elevacao(Some(ponto), 0.0);
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert_eq!(*s.projeto(), antes);
    assert_eq!(passos(&s), n);
    let _ = m;
}

#[test]
fn horizontal_com_regulaveis_no_lote_da_elevacao_recusa_todos_sem_mudar_nada() {
    // Dois vãos lado a lado; só o da esquerda tem as reguláveis (a torre as tem no vão raiz, que
    // a divisória vertical leva para a esquerda).
    let (mut s, m) = torre_com_regulaveis();
    s.editar_movel(m, dividir_em(0, Sentido::Vertical, 200.0))
        .unwrap();
    assert!(s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Horizontal));
    let v = vaos(&mut s);
    assert_eq!(v.len(), 2);
    for x in &v {
        s.mover_na_elevacao(Some(centro(x)), 0.0);
        s.clicar_na_elevacao(centro(x), 0.0, CTRL);
    }
    s.digitar_na_elevacao(Lado::Primeiro, "100").unwrap();
    let antes = s.projeto().clone();
    let n = passos(&s);
    let e = s.aplicar_as_selecionadas_da_elevacao().unwrap_err();
    assert!(e.to_string().contains("reguláveis não cabem"), "{e}");
    assert_eq!(*s.projeto(), antes);
    assert_eq!(passos(&s), n);
}

#[test]
fn vertical_recusa_quando_a_parte_da_esquerda_que_recebe_os_itens_fica_com_menos_de_50_mm() {
    let (mut s, m, _) = com_balcao();
    for esquerda in [10.0, 30.0, 49.9] {
        recusada_sem_mudar_nada(
            &mut s,
            m,
            dividir_em(0, Sentido::Vertical, esquerda),
            "a parte da esquerda ficaria com só",
        );
    }
    recusada_sem_mudar_nada(
        &mut s,
        m,
        dividir_em(0, Sentido::Vertical, 30.0),
        "tire-os ou deixe mais espaço à esquerda",
    );
    recusada_sem_mudar_nada(
        &mut s,
        m,
        EdicaoDoMovel::Lote(vec![dividir_em(0, Sentido::Vertical, 30.0)]),
        "a parte da esquerda ficaria com só",
    );
    // Pela elevação: fantasma vermelho, clique e Enter recusam.
    assert!(s.entrar_na_edicao_do_movel());
    assert!(s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Vertical));
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao(Some(centro(&v)), 0.0);
    s.digitar_na_elevacao(Lado::Primeiro, "30").unwrap();
    assert!(!s.realce_de_insercao().fantasma.unwrap().valido);
    let campos = s.campos_da_elevacao().unwrap();
    assert!(
        !campos.valido && campos.dica.contains("esquerda"),
        "{}",
        campos.dica
    );
    let antes = s.projeto().clone();
    assert!(s.aplicar_campo_da_elevacao(Lado::Primeiro, "30").is_err());
    assert_eq!(*s.projeto(), antes);
    // Com 50 a divisória passa e a prateleira vai com a esquerda.
    s.editar_movel(m, dividir_em(0, Sentido::Vertical, 50.0))
        .unwrap();
}

#[test]
fn vertical_com_prateleiras_fixas_confere_a_esquerda_e_sem_itens_nao() {
    let (mut s, m) = com_duas_prateleiras_fixas("MDF-B18");
    recusada_sem_mudar_nada(
        &mut s,
        m,
        dividir_em(0, Sentido::Vertical, 40.0),
        "a parte da esquerda ficaria com só",
    );
    // Vão sem nenhum item: a esquerda pode ter 20 mm (só vale o mínimo da folga).
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    s.editar_movel(m, dividir_em(0, Sentido::Vertical, 20.0))
        .unwrap();
}

#[test]
fn horizontal_com_prateleira_fixa_na_parte_de_baixo_de_100_mm_continua_coberta() {
    // Fixa a 60 livres (de 60 a 78): a divisória a 100 de baixo a deixa com 10 de folga e fica
    // embaixo; a 90 de baixo, a 8 mm da de cima da prateleira, recusa.
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    s.editar_movel(
        m,
        EdicaoDoMovel::PrateleiraFixa {
            no: 0,
            altura: mm(60.0),
        },
    )
    .unwrap();
    recusada_sem_mudar_nada(
        &mut s,
        m,
        dividir_em(0, Sentido::Horizontal, 87.0),
        "prateleira fixa do nó",
    );
    s.editar_movel(m, dividir_em(0, Sentido::Horizontal, 100.0))
        .unwrap();
}

#[test]
fn medida_que_arredonda_a_zero_e_recusada_pela_api_tambem() {
    let (mut s, m) = editando(FerramentaDaElevacao::Selecionar);
    let antes = s.projeto().clone();
    let n = passos(&s);
    for fixa in [0.0, 0.04, -5.0] {
        for sentido in [Sentido::Vertical, Sentido::Horizontal] {
            let e = s
                .editar_movel(
                    m,
                    EdicaoDoMovel::DividirVaoEm {
                        no: 0,
                        sentido,
                        parte_fixa: Medida::de_mm(fixa).unwrap(),
                    },
                )
                .unwrap_err();
            assert!(matches!(e, ErroEdicao::MedidaInvalida(_)), "{fixa}: {e:?}");
            assert_eq!(*s.projeto(), antes);
            assert_eq!(passos(&s), n);
        }
    }
    // Direto em `movel::aplicar` (sem a sessão): nada de `Fixo(0 mm)` na receita.
    let mut r = receita(&s, m);
    let e = editor::movel::aplicar(
        &mut r,
        &EdicaoDoMovel::DividirVaoEm {
            no: 0,
            sentido: Sentido::Horizontal,
            parte_fixa: Medida::de_mm(0.04).unwrap(),
        },
        mm(18.0),
    )
    .unwrap_err();
    assert!(matches!(e, ErroEdicao::MedidaInvalida(_)), "{e:?}");
    assert_eq!(r, receita(&s, m));
}

// ------------------------------------------------------------------ a ação não esquece o alvo (I5)

#[test]
fn dois_enter_seguidos_no_mesmo_vao_funcionam_sem_tocar_no_mouse() {
    let (mut s, m, baixo, cima) = com_vao_de_baixo_e_de_cima();
    // O mouse pára sobre o vão de baixo, passa pelo de cima e sai (rumo aos campos).
    let ponto = (baixo.min.0 + 100.0, baixo.min.1 + 150.0);
    s.mover_na_elevacao_em(Some(ponto), 0.0, 0);
    s.mover_na_elevacao_em(Some(centro(&cima)), 0.0, 400);
    s.mover_na_elevacao_em(None, 0.0, 410);
    let n = passos(&s);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "100").unwrap();
    assert_eq!(passos(&s), n + 1);
    // Segundo Enter, sem mouse: o alvo continua o mesmo vão.
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "200").unwrap();
    assert_eq!(passos(&s), n + 2);
    assert_eq!(vaos_com_prateleira(&s, m), vec![baixo.no]);
    assert_eq!(
        caixas(&s, m, Papel::PrateleiraFixa, 0).len(),
        2,
        "as duas prateleiras no mesmo vão"
    );
    // Um terceiro, também.
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "300").unwrap();
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 0).len(), 3);
}

#[test]
fn depois_do_clique_que_aplica_o_enter_seguinte_age_no_mesmo_vao() {
    let (mut s, m, baixo, cima) = com_vao_de_baixo_e_de_cima();
    let ponto = (baixo.min.0 + 100.0, baixo.min.1 + 100.0);
    s.mover_na_elevacao_em(Some(ponto), 0.0, 0);
    s.clicar_na_elevacao_em(ponto, 0.0, Modificadores::default(), 1);
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 0).len(), 1);
    // Vai aos campos sem pausa, pelo vão de cima.
    s.mover_na_elevacao_em(Some(centro(&cima)), 0.0, 5);
    s.mover_na_elevacao_em(None, 0.0, 10);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "250").unwrap();
    assert_eq!(vaos_com_prateleira(&s, m), vec![baixo.no]);
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 0).len(), 2);
}

#[test]
fn se_a_acao_divide_o_vao_alvo_ele_deixa_de_existir_e_o_alvo_e_esquecido() {
    let (mut s, m) = editando(FerramentaDaElevacao::Horizontal);
    let v = vaos(&mut s).remove(0);
    s.mover_na_elevacao_em(Some(centro(&v)), 0.0, 0);
    s.mover_na_elevacao_em(Some(centro(&v)), 0.0, 400);
    s.mover_na_elevacao_em(None, 0.0, 410);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "300").unwrap();
    // O nó 0 virou dividido: não há mais vão alvo, e o Enter seguinte diz isso, sem agir.
    assert_eq!(s.campos_da_elevacao().unwrap().textos.0, "");
    let antes = s.projeto().clone();
    let e = s
        .aplicar_campo_da_elevacao(Lado::Primeiro, "100")
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::SemAlvo(_)), "{e:?}");
    assert_eq!(*s.projeto(), antes);
    let _ = m;
}

#[test]
fn o_lote_depois_de_aplicar_mantem_o_alvo_fixado_que_ainda_existe() {
    let (mut s, m, baixo, cima) = com_vao_de_baixo_e_de_cima();
    // Fixa o de baixo (clique recusado: 5 mm do piso) e escolhe o de cima com Ctrl+clique.
    let ponto = (baixo.min.0 + 100.0, baixo.min.1 + 5.0);
    s.mover_na_elevacao_em(Some(ponto), 0.0, 0);
    s.clicar_na_elevacao_em(ponto, 0.0, Modificadores::default(), 1);
    s.clicar_na_elevacao_em(centro(&cima), 0.0, CTRL, 2);
    // O Ctrl+clique fixou o de cima; o lote de 1 vão (o escolhido) o mantém como alvo.
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "100").unwrap();
    s.mover_na_elevacao_em(None, 0.0, 10);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "200").unwrap();
    assert_eq!(vaos_com_prateleira(&s, m), vec![cima.no]);
    assert_eq!(caixas(&s, m, Papel::PrateleiraFixa, 0).len(), 2);
}

// ------------------------------------------------------------------ o alvo fixado aparece no desenho (I6)

#[test]
fn o_realce_mostra_o_vao_fixado_quando_nao_e_o_que_esta_sob_o_mouse() {
    let (mut s, _, baixo, cima) = com_vao_de_baixo_e_de_cima();
    // Sem alvo nem mouse, nada.
    assert!(s.realce_de_insercao().alvo_fixado.is_none());
    // O mouse pára no de baixo: ele é o fixado e o realçado, e o contorno do fixado não aparece
    // (o realce já o mostra).
    s.mover_na_elevacao_em(Some(centro(&baixo)), 0.0, 0);
    s.mover_na_elevacao_em(Some(centro(&baixo)), 0.0, 400);
    let r = s.realce_de_insercao();
    assert_eq!(r.sob_o_mouse, Some(baixo.retangulo()));
    assert_eq!(r.alvo_fixado, None);
    // O mouse passa para o de cima: o de baixo continua o alvo e aparece como fixado.
    s.mover_na_elevacao_em(Some(centro(&cima)), 0.0, 410);
    let r = s.realce_de_insercao();
    assert_eq!(r.sob_o_mouse, Some(cima.retangulo()));
    assert_eq!(r.alvo_fixado, Some(baixo.retangulo()));
    assert!(!r.esta_vazio());
    // O mouse sai: só o fixado.
    s.mover_na_elevacao_em(None, 0.0, 420);
    let r = s.realce_de_insercao();
    assert_eq!(r.sob_o_mouse, None);
    assert_eq!(r.alvo_fixado, Some(baixo.retangulo()));
    assert!(!r.esta_vazio());
    // Com vãos escolhidos o Enter age neles, e o fixado deixa de ser mostrado.
    s.clicar_na_elevacao_em(centro(&cima), 0.0, CTRL, 430);
    s.mover_na_elevacao_em(None, 0.0, 440);
    // (o Ctrl+clique fixou o de cima, que é o escolhido)
    assert_eq!(s.realce_de_insercao().alvo_fixado, None);
    // Trocar de ferramenta esquece o alvo, e o contorno some.
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Horizontal);
    assert!(s.realce_de_insercao().esta_vazio());
}

#[test]
fn o_desenho_traceja_o_vao_fixado_em_cor_propria() {
    use editor::edicao_movel::desenho::{COR_DO_ALVO_FIXADO, COR_DO_VAO, ConversorDaElevacao};
    use editor::edicao_movel::visao::VisaoDaElevacao;
    let (mut s, _, baixo, cima) = com_vao_de_baixo_e_de_cima();
    let f = s.frontal_de_edicao().unwrap();
    let mut visao = VisaoDaElevacao::nova();
    visao.definir_area(800.0, 600.0);
    visao.enquadrar(&f);
    let mut conv = ConversorDaElevacao::novo();
    s.mover_na_elevacao_em(Some(centro(&baixo)), 0.0, 0);
    s.mover_na_elevacao_em(Some(centro(&baixo)), 0.0, 400);
    s.mover_na_elevacao_em(Some(centro(&cima)), 0.0, 410);
    let (cena, _) = conv.converter_com_insercao(&f, &[], &s.realce_de_insercao(), &visao, 1.0);
    let c = &cena.dinamica[0];
    let tracos: Vec<_> = c
        .segmentos
        .iter()
        .filter(|x| x.cor == COR_DO_ALVO_FIXADO)
        .collect();
    // Tracejado: bem mais que os 4 lados, e nenhum traço passa dos limites do vão fixado.
    assert!(tracos.len() > 8, "{}", tracos.len());
    let ((h0, v0), (h1, v1)) = baixo.retangulo();
    for t in &tracos {
        for p in [t.a, t.b] {
            assert!(
                p[0] >= h0 - 1e-6 && p[0] <= h1 + 1e-6 && p[1] >= v0 - 1e-6 && p[1] <= v1 + 1e-6,
                "{p:?}"
            );
        }
    }
    // O realce do vão sob o mouse (o de cima) segue contínuo, em outra cor.
    assert_eq!(
        c.segmentos.iter().filter(|x| x.cor == COR_DO_VAO).count(),
        4
    );
    // Sem alvo fixado diferente do realçado, nada tracejado.
    s.mover_na_elevacao_em(Some(centro(&baixo)), 0.0, 420);
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Horizontal);
    s.mover_na_elevacao_em(Some(centro(&baixo)), 0.0, 500);
    let (cena, _) = conv.converter_com_insercao(&f, &[], &s.realce_de_insercao(), &visao, 1.0);
    assert!(
        cena.dinamica
            .iter()
            .flat_map(|c| &c.segmentos)
            .all(|x| x.cor != COR_DO_ALVO_FIXADO)
    );
}

// ------------------------------------------------------------------ o relógio dos testes (N-A)

#[test]
fn o_clique_e_a_acao_usam_so_o_instante_passado_e_nao_o_relogio_de_verdade() {
    let (mut s, m, baixo, cima) = com_vao_de_baixo_e_de_cima();
    // Instantes falsos grandes, só deles: nada aqui lê o relógio de verdade (que dependeria do
    // tempo desde o início do processo e dos testes em paralelo).
    let ponto = (baixo.min.0 + 100.0, baixo.min.1 + 100.0);
    s.mover_na_elevacao_em(Some(ponto), 0.0, 1_000_000);
    s.clicar_na_elevacao_em(ponto, 0.0, Modificadores::default(), 1_000_010);
    // 100 ms depois (menos que a pausa): o mouse só atravessa o de cima e sai.
    s.mover_na_elevacao_em(Some(centro(&cima)), 0.0, 1_000_110);
    s.mover_na_elevacao_em(None, 0.0, 1_000_120);
    // O alvo é o do clique (de baixo), não o de cima que foi só atravessado.
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "250").unwrap();
    assert_eq!(vaos_com_prateleira(&s, m), vec![baixo.no]);
    // Depois da ação, o realce do mouse que ficou parado não registrou instante nenhum: o
    // próximo movimento (qualquer instante) não conta uma pausa fantasma sobre o vão de cima.
    s.mover_na_elevacao_em(Some(centro(&cima)), 0.0, 5);
    s.mover_na_elevacao_em(None, 0.0, 10);
    s.aplicar_campo_da_elevacao(Lado::Primeiro, "350").unwrap();
    assert_eq!(vaos_com_prateleira(&s, m), vec![baixo.no]);
}

fn dois_vaos_escolhidos() -> (Sessao, Id<Movel>, Vec<VaoNaElevacao>) {
    let (mut s, m, vaos) = com_dois_vaos(FerramentaDaElevacao::Prateleira);
    for vao in &vaos {
        s.mover_na_elevacao(Some(centro(vao)), 0.0);
        s.clicar_na_elevacao(centro(vao), 0.0, CTRL);
    }
    (s, m, vaos)
}

#[test]
fn conta_incompleta_nao_aplica_a_medida_anterior() {
    let (mut s, _, _) = dois_vaos_escolhidos();
    let antes = s.projeto().clone();
    let n = passos(&s);
    s.digitar_na_elevacao(Lado::Primeiro, "600").unwrap();
    s.digitar_na_elevacao(Lado::Primeiro, "600 -").unwrap_err();
    let erro = s.aplicar_as_selecionadas_da_elevacao().unwrap_err();
    assert!(matches!(
        erro,
        ErroEdicao::MedidaDigitada(editor::ErroMedida::Invalida)
    ));
    assert!(
        s.mensagem()
            .contains(&editor::ErroMedida::Invalida.to_string())
    );
    assert_eq!(*s.projeto(), antes);
    assert_eq!(passos(&s), n);
}

#[test]
fn conta_corrigida_aplica_nos_dois_vaos() {
    let (mut s, m, vaos) = dois_vaos_escolhidos();
    s.digitar_na_elevacao(Lado::Primeiro, "600 -").unwrap_err();
    s.digitar_na_elevacao(Lado::Primeiro, "600 - 18").unwrap();
    s.aplicar_as_selecionadas_da_elevacao().unwrap();
    let piso = geo(&s, m, vaos[0].no).z.0.mm();
    let prateleiras = caixas(&s, m, Papel::PrateleiraFixa, 0);
    assert_eq!(prateleiras.len(), 2);
    assert!(prateleiras.iter().all(|(min, _)| min[2] == piso + 582.0));
}

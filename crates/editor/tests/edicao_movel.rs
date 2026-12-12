//! A edição do móvel pela sessão: a elevação frontal 2D com seleção ligada ao 3D (só seleção e
//! realce; nada aqui muda o projeto).

use catalogo::CatalogoDaEmpresa;
use editor::selecao::{Contexto, Item};
use editor::{Modificadores, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{Id, ItemFerragem, Material, Medida, Movel, RegraFuracao, TipoMaterial};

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
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    (s, m, c)
}

const CTRL: Modificadores = Modificadores {
    shift: false,
    ctrl: true,
    alt: false,
};

fn centro(p: &cad2d::vistas::PecaNaFrontal) -> (f64, f64) {
    ((p.min.0 + p.max.0) / 2.0, (p.min.1 + p.max.1) / 2.0)
}

fn chapas_selecionadas(s: &Sessao) -> Vec<Id<modelo::Chapa>> {
    s.selecao()
        .itens()
        .filter_map(|i| match i {
            Item::Chapa(c) => Some(c),
            _ => None,
        })
        .collect()
}

#[test]
fn sem_movel_selecionado_nao_entra_na_edicao() {
    let mut s = Sessao::nova();
    assert!(!s.entrar_na_edicao_do_movel());
    assert!(s.edicao_do_movel().is_none());
    assert!(s.frontal_de_edicao().is_none());
    // Sem edição, clicar na elevação e sair não fazem nada nem quebram.
    s.clicar_na_elevacao((1.0, 1.0), 2.0, Modificadores::default());
    s.alternar_frentes_na_elevacao();
    s.sair_da_edicao_do_movel();
    assert!(s.selecao().e_vazia());
}

#[test]
fn so_um_movel_selecionado_entra_na_edicao_e_a_tabela_tem_as_chapas() {
    let (mut s, m, _) = com_balcao();
    assert!(s.selecao().contem(Item::Movel(m)));
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    let e = s.edicao_do_movel().unwrap();
    assert_eq!(e.movel(), m);
    assert_eq!(e.trechos(s.projeto()), vec!["A".to_string()]);
    let f = s.frontal_de_edicao().unwrap();
    assert_eq!(f.pecas.len(), s.projeto().chapas_do_movel(m).count());
    assert!(f.pecas.iter().any(|p| p.frente));
    // Abrir de novo é idempotente.
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(s.edicao_do_movel().unwrap().movel(), m);
}

#[test]
fn clicar_na_elevacao_seleciona_a_chapa_da_frente_e_o_3d_enxerga() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let primeira = &f.pecas[0];
    s.clicar_na_elevacao(centro(primeira), 1.0, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s), vec![primeira.chapa]);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    let e = s.edicao_do_movel().unwrap();
    assert_eq!(e.chapas_realcadas(s.selecao()), vec![primeira.chapa]);
    // Ctrl soma outra chapa (uma que não é a primeira no ponto escolhido).
    let outra = f
        .pecas
        .iter()
        .find(|p| p.chapa != primeira.chapa && cad2d_sob_unica(&f, p))
        .map(|p| (p.chapa, centro(p)))
        .expect("o balcão tem outra chapa que fica na frente no centro dela");
    s.clicar_na_elevacao(outra.1, 0.0, CTRL);
    let escolhidas = chapas_selecionadas(&s);
    assert!(escolhidas.contains(&primeira.chapa));
    assert!(escolhidas.contains(&outra.0));
    assert_eq!(escolhidas.len(), 2);
}

/// A chapa da frente no centro dela mesma (para o teste somar uma segunda).
fn cad2d_sob_unica(f: &cad2d::vistas::FrontalDeEdicao, p: &cad2d::vistas::PecaNaFrontal) -> bool {
    editor::edicao_movel::EdicaoDaElevacao::pecas_sob(f, centro(p), 0.0).first() == Some(&p.chapa)
}

#[test]
fn escolher_no_3d_realca_na_elevacao() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let alvo = f.pecas.last().unwrap().chapa;
    s.selecionar_chapa(m, alvo);
    let e = s.edicao_do_movel().unwrap();
    assert_eq!(e.chapas_realcadas(s.selecao()), vec![alvo]);
    // Entrar na edição com uma chapa já escolhida (duplo clique no 3D) mantém a escolha.
    s.sair_da_edicao_do_movel();
    s.selecionar_chapa(m, alvo);
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(chapas_selecionadas(&s), vec![alvo]);
}

#[test]
fn ocultar_frentes_muda_a_tabela_e_as_candidatas() {
    let (mut s, _, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let frente = f.pecas.iter().find(|p| p.frente).unwrap().clone();
    let ponto = centro(&frente);
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s), vec![frente.chapa]);
    s.alternar_frentes_na_elevacao();
    assert!(s.edicao_do_movel().unwrap().ocultar_frentes());
    let sem = s.frontal_de_edicao().unwrap();
    assert!(sem.pecas.iter().all(|p| !p.frente));
    assert!(sem.pecas.len() < f.pecas.len());
    // Mesmo ponto: agora não pode escolher a frente (que sumiu).
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert!(!chapas_selecionadas(&s).contains(&frente.chapa));
    s.alternar_frentes_na_elevacao();
    assert!(!s.edicao_do_movel().unwrap().ocultar_frentes());
}

#[test]
fn esc_em_dois_tempos_limpa_as_chapas_e_depois_sai() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    s.clicar_na_elevacao(centro(&f.pecas[0]), 1.0, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s).len(), 1);
    s.tecla_esc();
    assert!(s.selecao().e_vazia());
    assert!(s.edicao_do_movel().is_some());
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    s.tecla_esc();
    assert!(s.edicao_do_movel().is_none());
    assert_eq!(s.selecao().contexto(), Contexto::Raiz);
    assert!(s.selecao().contem(Item::Movel(m)));
    // E o Esc seguinte volta a ser o de sempre: limpa a seleção.
    s.tecla_esc();
    assert!(s.selecao().e_vazia());
}

#[test]
fn sair_da_edicao_volta_ao_movel_selecionado() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    s.clicar_na_elevacao(centro(&f.pecas[0]), 1.0, Modificadores::default());
    s.sair_da_edicao_do_movel();
    assert!(s.edicao_do_movel().is_none());
    assert_eq!(s.selecao().contexto(), Contexto::Raiz);
    assert_eq!(
        s.selecao().itens().collect::<Vec<_>>(),
        vec![Item::Movel(m)]
    );
}

#[test]
fn desfazer_que_remove_o_movel_sai_da_edicao_sem_panico() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    s.clicar_na_elevacao(centro(&f.pecas[0]), 1.0, Modificadores::default());
    assert!(s.desfazer().is_some());
    assert!(s.projeto().obter(m).is_none());
    assert!(s.edicao_do_movel().is_none());
    assert!(s.frontal_de_edicao().is_none());
    assert_eq!(s.selecao().contexto(), Contexto::Raiz);
    // Nada quebra depois.
    s.clicar_na_elevacao((1.0, 1.0), 1.0, Modificadores::default());
    s.alternar_frentes_na_elevacao();
    s.tecla_esc();
    // Refazer traz o móvel de volta, mas a edição não reabre sozinha.
    assert!(s.refazer().is_some());
    assert!(s.edicao_do_movel().is_none());
}

#[test]
fn sem_nada_selecionado_depois_do_esc_nao_entra() {
    let (mut s, m, _) = com_balcao();
    let chapa = s.projeto().chapas_do_movel(m).next().unwrap().0;
    // Uma chapa escolhida no 3D já está no contexto do móvel: a edição abre para ele.
    s.selecionar_chapa(m, chapa);
    assert!(s.entrar_na_edicao_do_movel());
    s.sair_da_edicao_do_movel();
    // Esc leva à seleção vazia: não há móvel para editar.
    s.tecla_esc();
    assert!(s.selecao().e_vazia());
    assert!(!s.entrar_na_edicao_do_movel());
    assert!(s.edicao_do_movel().is_none());
}

// ---------------------------------------------------------------- 3D isolado

use editor::edicao_movel::desenho::{COR_DO_REALCE, ConversorDaElevacao};
use editor::edicao_movel::visao::VisaoDaElevacao;
use vista3d::ReferenciaObjeto;

/// Dois móveis na sessão: devolve o primeiro e o segundo.
fn com_dois_moveis() -> (Sessao, Id<Movel>, Id<Movel>) {
    let (mut s, m1, c) = com_balcao();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    assert_ne!(m1, m2);
    (s, m1, m2)
}

fn chapas_do_movel(s: &Sessao, m: Id<Movel>) -> usize {
    s.projeto().chapas_do_movel(m).count()
}

/// Os itens do móvel na cena da obra: as chapas e os desenhos das ferragens dele (dobradiça,
/// corrediça, puxador), que a cena também leva.
fn itens_do_movel(s: &mut Sessao, m: Id<Movel>) -> usize {
    let desenhos = s
        .cena_da_obra()
        .objetos
        .iter()
        .filter(|o| {
            matches!(o.referencia, ReferenciaObjeto::FerragemDesenhada { movel, .. } if movel == m)
        })
        .count();
    chapas_do_movel(s, m) + desenhos
}

/// Se a cena só tem coisas do móvel `m` (chapas e os desenhos das ferragens dele).
fn so_do_movel(cena: &vista3d::CenaVista, m: Id<Movel>) -> bool {
    cena.objetos.iter().all(|o| match o.referencia {
        ReferenciaObjeto::Chapa { movel, .. }
        | ReferenciaObjeto::FerragemDesenhada { movel, .. } => movel == m,
        _ => false,
    })
}

#[test]
fn com_a_edicao_aberta_a_cena_da_vista_so_tem_o_movel_e_a_da_obra_tem_tudo() {
    let (mut s, m1, m2) = com_dois_moveis();
    let (n1, n2) = (itens_do_movel(&mut s, m1), itens_do_movel(&mut s, m2));
    assert_eq!(s.cena().objetos.len(), n1 + n2);
    let v0 = s.versao_da_cena();
    let chapa = s.projeto().chapas_do_movel(m2).next().unwrap().0;
    s.selecionar_chapa(m2, chapa);
    assert!(s.entrar_na_edicao_do_movel());
    let cena = s.cena();
    assert_eq!(cena.objetos.len(), n2);
    assert!(so_do_movel(&cena, m2));
    // Ids renumerados: o id é a posição mais um, e o objeto(id) devolve o próprio.
    for (i, o) in cena.objetos.iter().enumerate() {
        assert_eq!(o.id, i as u32 + 1);
        assert_eq!(cena.objeto(o.id).unwrap().referencia, o.referencia);
    }
    // Nenhum grupo de outro móvel sobra.
    assert_eq!(cena.dimensoes_dos_grupos.len(), 1);
    // A caixa é a do móvel (menor que a da obra) e a versão subiu para a GPU receber.
    let obra = s.cena_da_obra();
    assert_eq!(obra.objetos.len(), n1 + n2);
    assert!(cena.caixa().max[0] - cena.caixa().min[0] < obra.caixa().max[0] - obra.caixa().min[0]);
    assert!(s.versao_da_cena() > v0);
    // O clique no 3D só acha coisa do móvel (chapa ou desenho de ferragem dele): o id vira
    // referência dele.
    for o in &cena.objetos {
        assert!(matches!(
            s.objeto_do_id(o.id),
            Some(
                ReferenciaObjeto::Chapa { movel, .. }
                    | ReferenciaObjeto::FerragemDesenhada { movel, .. }
            ) if movel == m2
        ));
    }
    // Sair devolve a cena inteira e sobe a versão de novo.
    let v1 = s.versao_da_cena();
    s.sair_da_edicao_do_movel();
    assert_eq!(s.cena().objetos.len(), n1 + n2);
    assert!(s.versao_da_cena() > v1);
}

#[test]
fn ids_destacados_seguem_certos_na_cena_isolada() {
    let (mut s, _, m2) = com_dois_moveis();
    let chapa = s.projeto().chapas_do_movel(m2).next().unwrap().0;
    s.selecionar_chapa(m2, chapa);
    assert!(s.entrar_na_edicao_do_movel());
    let ids = s.ids_destacados();
    assert_eq!(ids.len(), 1);
    let cena = s.cena();
    assert!(matches!(
        cena.objeto(ids[0]).unwrap().referencia,
        ReferenciaObjeto::Chapa { chapa: c, movel } if c == chapa && movel == m2
    ));
    // A seleção feita na elevação também aparece no 3D isolado.
    let f = s.frontal_de_edicao().unwrap();
    s.clicar_na_elevacao(centro(&f.pecas[0]), 0.0, Modificadores::default());
    let ids = s.ids_destacados();
    assert_eq!(ids.len(), 1);
    assert!(
        matches!(cena.objeto(ids[0]).unwrap().referencia, ReferenciaObjeto::Chapa { chapa: c, .. } if c == f.pecas[0].chapa)
    );
}

#[test]
fn entrar_enquadra_o_movel_e_sair_devolve_a_camera() {
    let (mut s, _, m2) = com_dois_moveis();
    s.definir_viewport(800.0, 600.0);
    s.enquadrar_tudo();
    let antes = *s.camera();
    let chapa = s.projeto().chapas_do_movel(m2).next().unwrap().0;
    s.selecionar_chapa(m2, chapa);
    assert!(s.entrar_na_edicao_do_movel());
    let dentro = *s.camera();
    assert_ne!(dentro, antes);
    let caixa = s.cena().caixa();
    assert!((dentro.alvo[0] - caixa.centro()[0]).abs() < 1.0);
    // Abrir de novo (idempotente) não reenquadra nem perde a câmera guardada.
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(*s.camera(), dentro);
    s.sair_da_edicao_do_movel();
    assert_eq!(*s.camera(), antes);
}

#[test]
fn trocar_de_movel_refaz_a_cena_e_desfazer_que_remove_o_movel_volta_a_inteira() {
    let (mut s, m1, m2) = com_dois_moveis();
    s.definir_viewport(800.0, 600.0);
    s.enquadrar_tudo();
    let antes = *s.camera();
    let c1 = s.projeto().chapas_do_movel(m1).next().unwrap().0;
    s.selecionar_chapa(m1, c1);
    assert!(s.entrar_na_edicao_do_movel());
    assert!(so_do_movel(&s.cena(), m1));
    let v = s.versao_da_cena();
    let c2 = s.projeto().chapas_do_movel(m2).next().unwrap().0;
    s.selecionar_chapa(m2, c2);
    assert!(s.entrar_na_edicao_do_movel());
    assert!(so_do_movel(&s.cena(), m2));
    assert!(s.versao_da_cena() > v);
    // Desfazer a inserção do segundo móvel fecha a edição e devolve a câmera original.
    assert!(s.desfazer().is_some());
    assert!(s.edicao_do_movel().is_none());
    assert_eq!(s.cena().objetos.len(), itens_do_movel(&mut s, m1));
    assert_eq!(*s.camera(), antes);
}

// ---------------------------------------------------------------- desenho da elevação

fn visao_para(f: &cad2d::vistas::FrontalDeEdicao) -> VisaoDaElevacao {
    let mut v = VisaoDaElevacao::nova();
    v.definir_area(800.0, 600.0);
    v.enquadrar(f);
    v
}

#[test]
fn desenho_sem_selecao_nao_tem_realce_e_com_selecao_tem() {
    let (mut s, _, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let v = visao_para(&f);
    let mut conv = ConversorDaElevacao::novo();
    let (cena, janela) = conv.converter(&f, &[], &v, 1.0);
    assert!(cena.dinamica.is_empty(), "sem seleção, sem realce");
    assert!(!cena.estatica.is_empty());
    assert_eq!(janela.centro, [v.centro().0, v.centro().1]);
    assert_eq!(janela.unidades_por_pixel, v.mm_por_pixel());
    // As frentes têm o preenchimento leve, atrás do desenho.
    assert!(!cena.estatica[0].triangulos.is_empty());
    let normal_max = cena
        .estatica
        .iter()
        .flat_map(|c| &c.segmentos)
        .map(|x| x.largura_px)
        .fold(0.0f32, f32::max);

    let alvo = f.pecas.last().unwrap();
    let (cena, _) = conv.converter(&f, &[alvo.chapa], &v, 1.0);
    assert_eq!(cena.dinamica.len(), 1);
    let c = &cena.dinamica[0];
    assert_eq!(c.segmentos.len(), 4);
    assert_eq!(c.triangulos.len(), 2);
    // A mesma cor do contorno de seleção do 3D (laranja), nos segmentos e no preenchimento.
    assert_eq!(COR_DO_REALCE[..3], vista3d::COR_DO_CONTORNO_DE_SELECAO);
    assert!(c.segmentos.iter().all(|x| x.cor == COR_DO_REALCE));
    assert!(
        c.triangulos
            .iter()
            .all(|t| t.cor[..3] == COR_DO_REALCE[..3])
    );
    assert!(c.segmentos.iter().all(|x| x.largura_px > normal_max));
    // Chapa que não está na frontal não realça.
    let (cena, _) = conv.converter(&f, &[Id::novo()], &v, 1.0);
    assert!(cena.dinamica.is_empty());
}

#[test]
fn chapa_ajustada_ganha_a_marca_laranja_e_sem_ajuste_nao_ha_camada_a_mais() {
    use editor::CampoDaPeca;
    use editor::edicao_movel::desenho::COR_DA_MARCA;
    use modelo::Papel;

    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let v = visao_para(&f);
    let mut conv = ConversorDaElevacao::novo();
    let insercao = s.realce_de_insercao();

    // Sem chapa ajustada: nada de marca, e o resultado é o de `converter_com_insercao`.
    assert!(s.chapas_ajustadas(m).is_empty());
    let (sem, _) = conv.converter_com_marcas(&f, &[], &[], &insercao, &v, 1.0);
    assert!(sem.dinamica.is_empty(), "sem ajuste, sem marca");
    let (igual, _) = conv.converter_com_insercao(&f, &[], &insercao, &v, 1.0);
    assert_eq!(igual.dinamica.len(), sem.dinamica.len());

    // Ajusta uma lateral pelo painel da peça: ela entra na lista das ajustadas.
    let lateral = s
        .projeto()
        .chapas_do_movel(m)
        .find(|(_, c)| c.chave().is_some_and(|k| k.papel == Papel::LateralEsquerda))
        .map(|(id, _)| id)
        .unwrap();
    s.selecionar_chapas(m, &[lateral], editor::ModoSelecao::Substituir);
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "50cm")
        .unwrap();
    let ajustadas = s.chapas_ajustadas(m);
    assert_eq!(ajustadas, vec![lateral]);

    // A frontal foi refeita com a peça ajustada; a lateral aparece nela.
    let f = s.frontal_de_edicao().unwrap();
    let v = visao_para(&f);
    let alvo = f.pecas.iter().find(|p| p.chapa == lateral).unwrap();
    let (cena, _) = conv.converter_com_marcas(&f, &[], &ajustadas, &insercao, &v, 1.0);
    assert_eq!(cena.dinamica.len(), 1);
    let c = &cena.dinamica[0];
    // Contorno fino (4 segmentos) e o losango (2 triângulos), todos na cor da marca.
    assert_eq!(c.segmentos.len(), 4);
    assert_eq!(c.triangulos.len(), 2);
    assert!(c.segmentos.iter().all(|x| x.cor == COR_DA_MARCA));
    assert!(c.triangulos.iter().all(|t| t.cor == COR_DA_MARCA));
    assert_ne!(COR_DA_MARCA, COR_DO_REALCE);
    // O losango fica no centro da peça.
    let (cx, cy) = centro(alvo);
    let pontos: Vec<[f64; 2]> = c.triangulos.iter().flat_map(|t| t.pontos).collect();
    let meio = |eixo: usize| {
        let (min, max) = pontos.iter().fold((f64::MAX, f64::MIN), |(a, b), p| {
            (a.min(p[eixo]), b.max(p[eixo]))
        });
        (min + max) / 2.0
    };
    assert!((meio(0) - cx).abs() < 1e-6 && (meio(1) - cy).abs() < 1e-6);

    // Chapa ajustada que não está na frontal não marca; a marca vai por baixo do realce.
    let (fora, _) = conv.converter_com_marcas(&f, &[], &[Id::novo()], &insercao, &v, 1.0);
    assert!(fora.dinamica.is_empty());
    let (ambas, _) = conv.converter_com_marcas(&f, &[lateral], &ajustadas, &insercao, &v, 1.0);
    assert_eq!(ambas.dinamica.len(), 2);
    assert!(
        ambas.dinamica[0]
            .segmentos
            .iter()
            .all(|x| x.cor == COR_DA_MARCA)
    );
    assert!(
        ambas.dinamica[1]
            .segmentos
            .iter()
            .all(|x| x.cor == COR_DO_REALCE)
    );
}

#[test]
fn seleção_pan_e_zoom_nao_refazem_as_estaticas_mas_ocultar_frentes_sim() {
    let (mut s, _, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let mut v = visao_para(&f);
    let mut conv = ConversorDaElevacao::novo();
    let (c0, _) = conv.converter(&f, &[], &v, 1.0);
    let g0 = c0.geracao;
    let (c1, _) = conv.converter(&f, &[f.pecas[0].chapa], &v, 1.0);
    v.deslocar(10.0, 5.0);
    let (c2, _) = conv.converter(&f, &[f.pecas[0].chapa], &v, 1.0);
    assert_eq!((c1.geracao, c2.geracao), (g0, g0));
    assert_eq!(conv.estaticas_refeitas(), 1);
    s.alternar_frentes_na_elevacao();
    let sem = s.frontal_de_edicao().unwrap();
    let (c3, _) = conv.converter(&sem, &[], &v, 1.0);
    assert_ne!(c3.geracao, g0);
    assert_eq!(conv.estaticas_refeitas(), 2);
    // Sem frentes não há preenchimento delas: a primeira camada já é o desenho.
    assert!(c3.estatica.iter().all(|c| c.triangulos.is_empty()));
}

#[test]
fn clicar_no_pixel_da_visao_escolhe_a_chapa() {
    let (mut s, _, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let v = visao_para(&f);
    let p = &f.pecas[0];
    let px = v.mm_para_px(centro(p));
    s.clicar_na_elevacao(
        v.px_para_mm(px),
        v.tolerancia_do_clique_mm(),
        Modificadores::default(),
    );
    assert_eq!(chapas_selecionadas(&s), vec![p.chapa]);
}

#[test]
fn inserir_durante_a_edicao_vai_para_o_lado_da_obra_e_nao_do_movel_isolado() {
    let (mut s, a, c) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let chapa_de_a = s.frontal_de_edicao().unwrap().pecas[0].chapa;
    s.sair_da_edicao_do_movel();
    // Um segundo móvel, à direita do primeiro.
    let b = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let x_de = |s: &Sessao, m: Id<Movel>| s.projeto().obter(m).unwrap().posicao.translacao[0];
    // Edita o primeiro (o da esquerda) e insere um terceiro: tem de ir para a direita da obra
    // inteira (depois do segundo), e não do móvel isolado (que o poria sobre o segundo).
    s.selecionar_chapa(a, chapa_de_a);
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(s.edicao_do_movel().unwrap().movel(), a);
    let d = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    assert!(
        x_de(&s, d) > x_de(&s, b),
        "o móvel novo fica depois de toda a obra"
    );
    // A edição fecha ao inserir: a pessoa vê o que inseriu (a cena é a da obra) e o novo fica
    // selecionado.
    assert!(s.edicao_do_movel().is_none());
    assert!(s.selecao().contem(Item::Movel(d)));
    assert!(
        s.cena()
            .objetos
            .iter()
            .any(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == d))
    );
}

fn id_da_chapa(s: &mut Sessao, chapa: Id<modelo::Chapa>) -> u32 {
    s.cena()
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { chapa: c, .. } if c == chapa))
        .expect("a chapa está na cena isolada")
        .id
}

const SHIFT: Modificadores = Modificadores {
    shift: true,
    ctrl: false,
    alt: false,
};

#[test]
fn entrar_reenquadra_no_proximo_tamanho_real_e_so_uma_vez() {
    let (mut s, _, c) = com_balcao();
    // Um móvel largo (2700 mm, abaixo do limite da chapa): numa área estreita é a largura que manda no enquadramento.
    let mut de_2700 = pedido(PontoDePartida::Balcao);
    de_2700.larguras[0] = Some(Medida::de_decimos(27_000));
    let largo = s
        .inserir_movel_com_medidas(&de_2700, &c, [None, None])
        .unwrap()
        .0;
    // A aba 3D em tela cheia (larga); depois a tela se divide e a área fica com metade.
    s.definir_viewport(1600.0, 700.0);
    let m1 = largo;
    let c1 = s.projeto().chapas_do_movel(m1).next().unwrap().0;
    s.selecionar_chapa(m1, c1);
    assert!(s.entrar_na_edicao_do_movel());
    let no_tamanho_antigo = *s.camera();
    s.definir_viewport(400.0, 700.0);
    let no_tamanho_real = *s.camera();
    assert_ne!(no_tamanho_antigo, no_tamanho_real, "reenquadrou");
    // É o enquadramento do móvel na proporção nova.
    s.enquadrar_tudo();
    assert_eq!(*s.camera(), no_tamanho_real);
    // Uma vez só: mudar o tamanho de novo não toma a câmera da pessoa.
    s.definir_vista(editor::camera::VistaPronta::Frente);
    let da_pessoa = *s.camera();
    s.definir_viewport(700.0, 700.0);
    assert_eq!(*s.camera(), da_pessoa);
    // Trocar de móvel dentro da edição arma de novo.
    let m2 = s
        .projeto()
        .moveis()
        .iter()
        .map(|(id, _)| id)
        .find(|id| *id != largo)
        .unwrap();
    let c2 = s.projeto().chapas_do_movel(m2).next().unwrap().0;
    s.selecionar_chapa(m2, c2);
    assert!(s.entrar_na_edicao_do_movel());
    s.definir_viewport(300.0, 700.0);
    let depois = *s.camera();
    s.enquadrar_tudo();
    assert_eq!(*s.camera(), depois);
}

#[test]
fn o_ciclo_recomeca_pela_da_frente_depois_do_esc() {
    let (mut s, _, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let porta = f.pecas.iter().find(|p| p.frente).unwrap();
    let ponto = centro(porta);
    let candidatas = editor::edicao_movel::EdicaoDaElevacao::pecas_sob(&f, ponto, 0.0);
    assert!(candidatas.len() > 1, "há peças atrás da porta no centro");
    let da_frente = candidatas[0];
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s), vec![da_frente]);
    // Esc limpa (o primeiro tempo) e o mesmo lugar dá a da frente de novo, e não a de trás.
    s.tecla_esc();
    assert!(s.selecao().e_vazia());
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s), vec![da_frente]);
    // Sem nada no meio, o clique repetido passa para a de trás.
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s), vec![candidatas[1]]);
}

#[test]
fn clique_e_duplo_clique_no_3d_nao_tiram_a_selecao_do_contexto_do_movel() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let (a, b) = (f.pecas[0].chapa, f.pecas.last().unwrap().chapa);
    assert_ne!(a, b);
    // Duplo clique no fundo: limpa as chapas e mantém o contexto.
    s.selecionar_chapa(m, a);
    s.duplo_clique(0);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    assert!(s.selecao().e_vazia());
    // O clique seguinte numa chapa seleciona a chapa (e não o móvel), e a elevação a realça.
    let id_b = id_da_chapa(&mut s, b);
    s.clicar(id_b, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s), vec![b]);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    assert_eq!(
        s.edicao_do_movel().unwrap().chapas_realcadas(s.selecao()),
        vec![b]
    );
    // Duplo clique numa chapa: só ela. Clique no fundo: limpa, no contexto.
    let id_a = id_da_chapa(&mut s, a);
    s.duplo_clique(id_a);
    assert_eq!(chapas_selecionadas(&s), vec![a]);
    s.clicar(0, Modificadores::default());
    assert!(s.selecao().e_vazia());
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    // Ctrl soma duas pelo 3D.
    s.clicar(id_a, CTRL);
    s.clicar(id_b, CTRL);
    assert_eq!(chapas_selecionadas(&s).len(), 2);
    // Esc em dois tempos continua valendo.
    s.tecla_esc();
    assert!(s.edicao_do_movel().is_some());
    s.tecla_esc();
    assert!(s.edicao_do_movel().is_none());
}

#[test]
fn ocultar_frentes_tira_as_frentes_da_selecao_e_deixa_as_outras() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let frentes: Vec<_> = f
        .pecas
        .iter()
        .filter(|p| p.frente)
        .map(|p| p.chapa)
        .collect();
    let outra = f.pecas.iter().find(|p| !p.frente).unwrap().chapa;
    assert!(!frentes.is_empty());
    s.selecionar_chapa(m, frentes[0]);
    let id_outra = id_da_chapa(&mut s, outra);
    s.clicar(id_outra, CTRL);
    assert_eq!(chapas_selecionadas(&s).len(), 2);
    s.alternar_frentes_na_elevacao();
    assert_eq!(chapas_selecionadas(&s), vec![outra]);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    // Mostrar de novo não devolve nada.
    s.alternar_frentes_na_elevacao();
    assert_eq!(chapas_selecionadas(&s), vec![outra]);
}

#[test]
fn movel_sem_chapas_nao_abre_a_edicao() {
    use modelo::{Ambiente, Projeto, Transformacao};
    let mut projeto = Projeto::novo("vazio");
    let (m, _) = projeto
        .transacao("Móvel vazio", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Ambiente 1".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Vazio".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            }))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    // No contexto do móvel (como depois de um duplo clique), sem nenhuma chapa nele.
    s.selecionar_chapa(m, Id::novo());
    assert!(!s.pode_entrar_na_edicao_do_movel());
    assert!(!s.entrar_na_edicao_do_movel());
    assert!(s.edicao_do_movel().is_none());
}

#[test]
fn a_edicao_inteira_nao_mexe_no_modelo_nem_no_desfazer() {
    let (mut s, m, _) = com_balcao();
    // Entrega o que a inserção deixou na fila: o que importa é o que a edição acrescenta.
    let _ = s.tomar_registros();
    let projeto0 = s.projeto().clone();
    let versao0 = s.versao_do_projeto();
    let (desfazer0, refazer0) = (s.pode_desfazer(), s.pode_refazer());
    assert!(desfazer0 && !refazer0);

    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let ponto = centro(f.pecas.iter().find(|p| p.frente).unwrap());
    let outro = centro(f.pecas.last().unwrap());
    let ambos = Modificadores {
        shift: true,
        ctrl: true,
        alt: false,
    };
    for mods in [
        Modificadores::default(),
        CTRL,
        SHIFT,
        ambos,
        Modificadores::default(),
    ] {
        s.clicar_na_elevacao(ponto, 2.0, mods);
        s.clicar_na_elevacao(outro, 2.0, mods);
    }
    // O ciclo.
    for _ in 0..4 {
        s.clicar_na_elevacao(ponto, 2.0, Modificadores::default());
    }
    // O 3D.
    let alvo = f.pecas[0].chapa;
    let id = id_da_chapa(&mut s, alvo);
    s.clicar(id, Modificadores::default());
    s.duplo_clique(id);
    s.duplo_clique(0);
    // Frentes, trecho, Esc e sair.
    s.alternar_frentes_na_elevacao();
    s.clicar_na_elevacao(ponto, 2.0, Modificadores::default());
    assert!(s.escolher_trecho_da_elevacao(0));
    assert!(!s.escolher_trecho_da_elevacao(1));
    s.alternar_frentes_na_elevacao();
    s.clicar_na_elevacao(ponto, 2.0, Modificadores::default());
    s.tecla_esc();
    s.tecla_esc();
    assert!(s.edicao_do_movel().is_none());
    // Entra de novo e sai pelo botão.
    s.selecionar_chapa(m, alvo);
    assert!(s.entrar_na_edicao_do_movel());
    s.sair_da_edicao_do_movel();

    assert_eq!(*s.projeto(), projeto0);
    assert_eq!(s.versao_do_projeto(), versao0);
    assert_eq!((s.pode_desfazer(), s.pode_refazer()), (desfazer0, refazer0));
    assert!(!s.tem_registros_pendentes());
    assert!(s.tomar_registros().is_empty());
}

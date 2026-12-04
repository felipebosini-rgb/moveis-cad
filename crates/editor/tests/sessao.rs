//! A sessão inteira, sem tela e sem GPU: importar, desfazer, selecionar, câmera e fita.

use editor::exemplo::projeto_de_exemplo;
use editor::{
    AcaoCamera, Botoes, Contexto, EsquemaMouse, Ferramenta, Item, Modificadores, Sessao,
    TipoProjecao, VistaPronta,
};
use importador::recursos::SemRecursos;
use modelo::Projeto;
use vista3d::ReferenciaObjeto;

/// Cubo de 100 mm em OBJ.
const CUBO_OBJ: &str = "o cubo\n\
v 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 0\nv 0 0 100\nv 100 0 100\nv 100 100 100\nv 0 100 100\n\
f 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\nf 4 7 3\nf 4 8 7\nf 1 5 8\nf 1 8 4\nf 2 3 7\nf 2 7 6\n";

fn sessao() -> Sessao {
    Sessao::com_projeto(projeto_de_exemplo())
}

/// O id da cena de uma chapa qualquer e o móvel dela.
fn uma_chapa(s: &mut Sessao) -> (u32, modelo::Id<modelo::Movel>, modelo::Id<modelo::Chapa>) {
    let cena = s.cena();
    let o = cena.objetos.first().expect("há chapas no exemplo");
    match o.referencia {
        ReferenciaObjeto::Chapa { chapa, movel } => (o.id, movel, chapa),
        _ => unreachable!(),
    }
}

#[test]
fn cena_do_exemplo_tem_uma_caixa_por_chapa() {
    let mut s = sessao();
    let n = s.projeto().chapas().len();
    assert_eq!(s.cena().objetos.len(), n);
    assert!(!s.cena().caixa().e_vazia());
    let v = s.versao_da_cena();
    assert_eq!(s.versao_da_cena(), v, "sem mudança, a cena não é refeita");
}

#[test]
fn clique_seleciona_o_movel_e_duplo_clique_entra_e_seleciona_a_chapa() {
    let mut s = sessao();
    let (id, movel, chapa) = uma_chapa(&mut s);
    s.clicar(id, Modificadores::NENHUM);
    assert_eq!(
        s.selecao().itens().collect::<Vec<_>>(),
        vec![Item::Movel(movel)]
    );
    // O móvel inteiro recebe contorno: todas as chapas dele.
    let n_chapas_do_movel = s.projeto().chapas_do_movel(movel).count();
    assert_eq!(s.ids_destacados().len(), n_chapas_do_movel);

    s.duplo_clique(id);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(movel));
    assert_eq!(
        s.selecao().itens().collect::<Vec<_>>(),
        vec![Item::Chapa(chapa)]
    );
    assert_eq!(s.ids_destacados(), vec![id]);

    s.tecla_esc();
    assert_eq!(s.selecao().contexto(), Contexto::Raiz);
    assert_eq!(
        s.selecao().itens().collect::<Vec<_>>(),
        vec![Item::Movel(movel)]
    );
    s.tecla_esc();
    assert!(s.selecao().e_vazia());
}

#[test]
fn clique_no_fundo_limpa() {
    let mut s = sessao();
    let (id, ..) = uma_chapa(&mut s);
    s.clicar(id, Modificadores::NENHUM);
    s.clicar(0, Modificadores::NENHUM);
    assert!(s.selecao().e_vazia());
}

#[test]
fn caixa_de_selecao_esquerda_direita_so_pega_inteiro_e_direita_esquerda_pega_o_que_toca() {
    let mut s = sessao();
    s.definir_viewport(1000.0, 700.0);
    s.definir_vista(VistaPronta::Frente);
    s.enquadrar_tudo();
    // Caixa que cobre a tela toda: pega os dois móveis nos dois sentidos.
    s.selecionar_caixa((0.0, 0.0), (1000.0, 700.0), Modificadores::NENHUM);
    assert_eq!(s.selecao().len(), 2);
    s.clicar(0, Modificadores::NENHUM);
    s.selecionar_caixa((1000.0, 700.0), (0.0, 0.0), Modificadores::NENHUM);
    assert_eq!(s.selecao().len(), 2);

    // Caixa pequena sobre uma chapa: esq→dir não pega nada inteiro; dir→esq pega o que toca.
    s.clicar(0, Modificadores::NENHUM);
    let centro = s.cena().objetos[0].caixa.centro();
    let (cx, cy, _) = s.camera_vista().projetar(centro, 1000.0, 700.0).unwrap();
    s.selecionar_caixa(
        (cx - 3.0, cy - 3.0),
        (cx + 3.0, cy + 3.0),
        Modificadores::NENHUM,
    );
    assert!(s.selecao().e_vazia());
    s.selecionar_caixa(
        (cx + 3.0, cy + 3.0),
        (cx - 3.0, cy - 3.0),
        Modificadores::NENHUM,
    );
    assert_eq!(s.selecao().len(), 1);
}

#[test]
fn caixa_dentro_do_movel_seleciona_chapas() {
    let mut s = sessao();
    s.definir_viewport(1000.0, 700.0);
    s.definir_vista(VistaPronta::Frente);
    s.enquadrar_tudo();
    let (id, movel, _) = uma_chapa(&mut s);
    s.duplo_clique(id);
    s.selecionar_caixa((1000.0, 700.0), (0.0, 0.0), Modificadores::NENHUM);
    assert!(s.selecao().len() > 1);
    assert!(
        s.selecao()
            .itens()
            .all(|i| matches!(i, Item::Chapa(c) if s.projeto().obter(c).unwrap().movel == movel))
    );
}

#[test]
fn mouse_do_esquema_move_a_camera() {
    let mut s = sessao();
    s.definir_viewport(1000.0, 700.0);
    let antes = *s.camera();
    // Padrão (SketchUp): meio orbita.
    assert_eq!(s.esquema(), EsquemaMouse::SketchUp);
    assert_eq!(
        s.arrastar_camera(Botoes::MEIO, Modificadores::NENHUM, 50.0, 0.0),
        AcaoCamera::Orbitar
    );
    assert_ne!(s.camera().azimute, antes.azimute);
    // Shift + meio desloca.
    let alvo = s.camera().alvo;
    s.arrastar_camera(Botoes::MEIO, Modificadores::SHIFT, 30.0, 10.0);
    assert_ne!(s.camera().alvo, alvo);
    // Esquerdo sozinho não mexe.
    let c = *s.camera();
    s.arrastar_camera(Botoes::ESQUERDO, Modificadores::NENHUM, 30.0, 10.0);
    assert_eq!(*s.camera(), c);
    // Roda aproxima.
    let d = s.camera().distancia;
    s.roda(2.0, (500.0, 350.0));
    assert!(s.camera().distancia < d);
}

#[test]
fn trocar_de_esquema_muda_o_que_o_meio_faz() {
    let mut cfg = editor::Configuracao::primeira_abertura();
    cfg.escolher_esquema(EsquemaMouse::AutoCad);
    let mut s = sessao().com_configuracao(cfg);
    assert_eq!(
        s.arrastar_camera(Botoes::MEIO, Modificadores::NENHUM, 5.0, 5.0),
        AcaoCamera::Deslocar
    );
    assert_eq!(s.duplo_clique_do_meio(), AcaoCamera::EnquadrarTudo);
}

#[test]
fn vistas_projecao_e_enquadrar() {
    let mut s = sessao();
    s.definir_vista(VistaPronta::Topo);
    assert_eq!(s.camera().elevacao, 90.0);
    s.alternar_projecao();
    assert_eq!(s.camera().projecao, TipoProjecao::Paralela);
    s.definir_projecao(TipoProjecao::Perspectiva);
    // Enquadrar a seleção de um móvel aproxima mais que enquadrar tudo.
    s.enquadrar_tudo();
    let d_tudo = s.camera().distancia;
    let (id, ..) = uma_chapa(&mut s);
    s.clicar(id, Modificadores::NENHUM);
    s.enquadrar_selecao();
    assert!(s.camera().distancia < d_tudo);
    // Sem seleção, enquadra tudo.
    s.clicar(0, Modificadores::NENHUM);
    s.enquadrar_selecao();
    assert!((s.camera().distancia - d_tudo).abs() < 1e-6);
}

#[test]
fn importar_decoracao_poe_no_projeto_e_desfaz() {
    let mut s = sessao();
    let antes: Projeto = s.projeto().clone();
    let n_objetos = s.cena().objetos.len();
    let id = s
        .importar_decoracao(CUBO_OBJ.as_bytes(), "cubo.obj", &SemRecursos)
        .expect("importar");
    assert_eq!(s.projeto().malhas().len(), 1);
    assert_eq!(s.projeto().recursos().len(), 1);
    assert!(s.projeto().validar().is_ok());
    assert!(s.cenas_importadas().len() == 1);
    // A decoração aparece na cena, ao lado do resto, e fica selecionada.
    assert_eq!(s.cena().objetos.len(), n_objetos + 1);
    assert!(s.selecao().contem(Item::Decoracao(id)));
    let obj = s.cena().objetos.last().unwrap().clone();
    assert!(matches!(obj.referencia, ReferenciaObjeto::Decoracao { .. }));
    assert_eq!(obj.malha.triangulos.len(), 12);
    // Cubo de 100 mm (OBJ em mm).
    let c = obj.caixa;
    assert!((c.max[0] - c.min[0] - 100.0).abs() < 1e-6);
    assert!(
        (c.max[2] - c.min[2] - 100.0).abs() < 1e-6,
        "Z para cima: {c:?}"
    );

    // Desfazer.
    assert!(s.pode_desfazer());
    let nome = s.desfazer().expect("havia passo");
    assert!(nome.contains("cubo"));
    assert_eq!(*s.projeto(), antes);
    assert_eq!(s.cena().objetos.len(), n_objetos);
    assert!(!s.selecao().contem(Item::Decoracao(id)));
    // Refazer.
    assert!(s.pode_refazer());
    s.refazer().expect("havia passo");
    assert_eq!(s.projeto().malhas().len(), 1);
    assert_eq!(s.cena().objetos.len(), n_objetos + 1);
}

#[test]
fn importar_o_mesmo_arquivo_duas_vezes_reusa_o_recurso() {
    let mut s = sessao();
    s.importar_decoracao(CUBO_OBJ.as_bytes(), "cubo.obj", &SemRecursos)
        .unwrap();
    s.importar_decoracao(CUBO_OBJ.as_bytes(), "cubo.obj", &SemRecursos)
        .unwrap();
    assert_eq!(s.projeto().malhas().len(), 2);
    assert_eq!(s.projeto().recursos().len(), 1);
    assert!(s.projeto().validar().is_ok());
}

#[test]
fn importar_em_projeto_sem_ambiente_cria_um() {
    let mut s = Sessao::nova();
    assert_eq!(s.projeto().ambientes().len(), 0);
    s.importar_decoracao(CUBO_OBJ.as_bytes(), "cubo.obj", &SemRecursos)
        .unwrap();
    assert_eq!(s.projeto().ambientes().len(), 1);
    assert!(s.projeto().validar().is_ok());
    s.desfazer().unwrap();
    assert_eq!(s.projeto().ambientes().len(), 0);
}

#[test]
fn importar_formato_desconhecido_ou_arquivo_quebrado_da_erro_sem_mexer_no_projeto() {
    let mut s = sessao();
    let antes = s.projeto().clone();
    assert!(
        s.importar_decoracao(b"nada", "x.xyz", &SemRecursos)
            .is_err()
    );
    assert!(
        s.importar_decoracao(b"glTF-quebrado", "x.glb", &SemRecursos)
            .is_err()
    );
    assert_eq!(*s.projeto(), antes);
    assert!(!s.pode_desfazer());
}

#[test]
fn fita_pela_sessao_mede_e_guarda_a_linha_guia() {
    let mut s = sessao();
    s.definir_viewport(1000.0, 700.0);
    s.definir_vista(VistaPronta::Topo);
    s.definir_projecao(TipoProjecao::Paralela);
    s.enquadrar_tudo();
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    assert!(s.status().contains("ponto inicial"));

    // Dois cliques no vazio (piso/face): guarda uma medida.
    assert!(s.fita_mover(300.0, 300.0).is_some());
    s.clicar(0, Modificadores::NENHUM);
    s.fita_mover(500.0, 300.0);
    s.clicar(0, Modificadores::NENHUM);
    assert_eq!(s.guias().len(), 1);
    assert!(s.guias()[0].distancia > 0.0);
    assert!(!s.anotacoes().is_empty());

    // Medida digitada com Enter.
    s.fita_mover(300.0, 300.0);
    s.clicar(0, Modificadores::NENHUM);
    s.fita_mover(600.0, 300.0);
    s.fita_definir_texto("1,2m");
    let m = s.fita_enter().expect("medida digitada");
    assert!((m.distancia - 1200.0).abs() < 1e-6);
    assert_eq!(s.guias().len(), 2);
    assert!(s.guias()[1].digitada);

    // Erro de digitação não guarda nada.
    s.fita_definir_texto("abc");
    assert!(s.fita_enter().is_err());
    assert_eq!(s.guias().len(), 2);

    // Esc cancela a medida e depois sai da ferramenta.
    s.tecla_esc();
    assert_eq!(s.ferramenta(), Ferramenta::FitaMetrica);
    s.tecla_esc();
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    s.limpar_guias();
    assert!(s.guias().is_empty());
}

#[test]
fn fita_nao_seleciona_e_selecao_nao_mede() {
    let mut s = sessao();
    let (id, ..) = uma_chapa(&mut s);
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    s.clicar(id, Modificadores::NENHUM);
    assert!(s.selecao().e_vazia());
    s.definir_ferramenta(Ferramenta::Selecionar);
    assert!(s.fita_mover(1.0, 1.0).is_none());
}

#[test]
fn abas_comecam_no_3d_e_dividem() {
    let mut s = sessao();
    assert_eq!(s.abas().visiveis(), vec![editor::Aba::Vista3d]);
    s.abas_mut().dividir();
    assert_eq!(s.abas().visiveis().len(), 2);
}

#[test]
fn desfazer_sem_historico_nao_faz_nada() {
    let mut s = sessao();
    assert!(s.desfazer().is_none());
    assert!(s.refazer().is_none());
}

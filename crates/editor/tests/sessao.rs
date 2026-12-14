//! A sessão inteira, sem tela e sem GPU: importar, desfazer, selecionar, câmera e fita.

use editor::exemplo::projeto_de_exemplo;
use editor::{
    AcaoCamera, Botoes, Contexto, EsquemaMouse, Ferramenta, Item, Modificadores, Sessao,
    TipoProjecao, VistaPronta,
};
use importador::recursos::{RecursosEmMemoria, SemRecursos};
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
    assert!((s.camera().distancia - d_tudo).abs() < 1e-2);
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
    assert!((c.max[0] - c.min[0] - 100.0).abs() < 1e-2);
    assert!(
        (c.max[2] - c.min[2] - 100.0).abs() < 1e-2,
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
    assert!((m.distancia - 1200.0).abs() < 1e-2);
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

/// Um triângulo com `usemtl mat` e um `.mtl` externo.
const OBJ_COM_MTL: &str =
    "mtllib m.mtl\no tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nusemtl mat\nf 1 2 3\n";

fn mtl(r: u8, g: u8, b: u8) -> Vec<u8> {
    format!("newmtl mat\nKd {r} {g} {b}\n").into_bytes()
}

/// A cor do primeiro triângulo da decoração `d`.
fn cor_da_decoracao(s: &mut Sessao, d: modelo::Id<modelo::ObjetoMalha>) -> [u8; 3] {
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: d })
        .expect("decoração na cena");
    let c = o.malha.cores[0];
    [c[0], c[1], c[2]]
}

#[test]
fn dois_obj_iguais_com_mtl_diferente_sao_dois_recursos_e_desfazer_nao_troca_a_cor() {
    let mut s = Sessao::nova();
    let vermelho = RecursosEmMemoria::novo().com("m.mtl", mtl(1, 0, 0));
    let azul = RecursosEmMemoria::novo().com("m.mtl", mtl(0, 0, 1));
    let a = s
        .importar_decoracao(OBJ_COM_MTL.as_bytes(), "a/tri.obj", &vermelho)
        .unwrap();
    assert_eq!(cor_da_decoracao(&mut s, a), [255, 0, 0]);
    let b = s
        .importar_decoracao(OBJ_COM_MTL.as_bytes(), "b/tri.obj", &azul)
        .unwrap();
    assert_eq!(s.projeto().recursos().len(), 2, "o .mtl entra no hash");
    assert_eq!(s.cenas_importadas().len(), 2);
    assert_eq!(cor_da_decoracao(&mut s, a), [255, 0, 0]);
    assert_eq!(cor_da_decoracao(&mut s, b), [0, 0, 255]);
    assert!(s.projeto().validar().is_ok());

    // Desfazer a segunda não mexe na primeira.
    s.desfazer().unwrap();
    assert_eq!(s.projeto().recursos().len(), 1);
    assert_eq!(cor_da_decoracao(&mut s, a), [255, 0, 0]);
    // Refazer traz a azul de volta, e a vermelha continua vermelha.
    s.refazer().unwrap();
    assert_eq!(cor_da_decoracao(&mut s, a), [255, 0, 0]);
    assert_eq!(cor_da_decoracao(&mut s, b), [0, 0, 255]);
}

#[test]
fn mesmo_obj_e_mesmo_mtl_reusam_o_recurso() {
    let mut s = Sessao::nova();
    let r = RecursosEmMemoria::novo().com("m.mtl", mtl(1, 0, 0));
    s.importar_decoracao(OBJ_COM_MTL.as_bytes(), "tri.obj", &r)
        .unwrap();
    s.importar_decoracao(OBJ_COM_MTL.as_bytes(), "tri.obj", &r)
        .unwrap();
    assert_eq!(s.projeto().malhas().len(), 2);
    assert_eq!(s.projeto().recursos().len(), 1);
}

#[test]
fn a_sessao_guarda_os_bytes_do_principal_e_dos_externos_de_cada_recurso() {
    let mut s = Sessao::nova();
    let vermelho = RecursosEmMemoria::novo().com("m.mtl", mtl(1, 0, 0));
    let azul = RecursosEmMemoria::novo().com("m.mtl", mtl(0, 0, 1));
    s.importar_decoracao(OBJ_COM_MTL.as_bytes(), "tri.obj", &vermelho)
        .unwrap();
    s.importar_decoracao(OBJ_COM_MTL.as_bytes(), "tri.obj", &azul)
        .unwrap();
    let arquivos = s.arquivos_dos_recursos();
    assert_eq!(arquivos.len(), 2);
    for (hash, a) in arquivos {
        assert!(s.projeto().recursos().iter().any(|(_, r)| &r.hash == hash));
        assert!(a.principal.starts_with(b"glTF"), "versão limpa em GLB");
        assert!(a.externos.is_empty());
    }
    // Desfazer não apaga os bytes (o refazer precisa deles, e salvar não pode perder nada).
    s.desfazer().unwrap();
    assert_eq!(s.arquivos_dos_recursos().len(), 2);
}

/// Cubo de 100 mm centrado na origem (como muitos glTF).
const CUBO_CENTRADO_OBJ: &str = "o cubo\n\
v -50 -50 -50\nv 50 -50 -50\nv 50 50 -50\nv -50 50 -50\n\
v -50 -50 50\nv 50 -50 50\nv 50 50 50\nv -50 50 50\n\
f 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\nf 4 7 3\nf 4 8 7\nf 1 5 8\nf 1 8 4\nf 2 3 7\nf 2 7 6\n";

#[test]
fn decoracao_importada_assenta_no_piso_e_fica_ao_lado_da_obra() {
    let mut s = sessao();
    let obra = s.cena().caixa();
    let d = s
        .importar_decoracao(CUBO_CENTRADO_OBJ.as_bytes(), "centrado.obj", &SemRecursos)
        .unwrap();
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: d })
        .unwrap();
    let c = o.caixa;
    assert!(c.min[2].abs() < 1e-2, "z mínimo = 0, mas é {}", c.min[2]);
    assert!(
        (c.min[0] - (obra.max[0] + 500.0)).abs() < 1e-2,
        "ao lado da obra em X: {} contra {}",
        c.min[0],
        obra.max[0]
    );
    assert!((c.min[1] - obra.min[1]).abs() < 1e-2);
    // Não invade a obra.
    assert!(c.min[0] > obra.max[0]);
}

#[test]
fn decoracao_em_projeto_vazio_tambem_assenta_no_piso() {
    let mut s = Sessao::nova();
    let d = s
        .importar_decoracao(CUBO_CENTRADO_OBJ.as_bytes(), "centrado.obj", &SemRecursos)
        .unwrap();
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: d })
        .unwrap();
    assert!(o.caixa.min[2].abs() < 1e-2);
}

#[test]
fn importar_sai_do_contexto_do_movel() {
    let mut s = sessao();
    let (id, movel, _) = uma_chapa(&mut s);
    s.duplo_clique(id);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(movel));
    let d = s
        .importar_decoracao(CUBO_OBJ.as_bytes(), "cubo.obj", &SemRecursos)
        .unwrap();
    assert_eq!(s.selecao().contexto(), Contexto::Raiz);
    assert!(s.selecao().contem(Item::Decoracao(d)));
    // Esc agora limpa a seleção (e não troca a decoração pelo móvel antigo).
    s.tecla_esc();
    assert!(s.selecao().e_vazia());
}

#[test]
fn eixo_y_para_cima_do_obj_vira_z_para_cima_com_objeto_assimetrico() {
    // Caixa 100 (X) × 200 (Y) × 300 (Z) no OBJ, que é Y para cima: no mundo, a altura (Z)
    // vale 200 e a profundidade (Y) vale 300.
    let obj = "o caixa\n\
v 0 0 0\nv 100 0 0\nv 100 200 0\nv 0 200 0\n\
v 0 0 300\nv 100 0 300\nv 100 200 300\nv 0 200 300\n\
f 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\nf 4 7 3\nf 4 8 7\nf 1 5 8\nf 1 8 4\nf 2 3 7\nf 2 7 6\n";
    let mut s = Sessao::nova();
    let d = s
        .importar_decoracao(obj.as_bytes(), "caixa.obj", &SemRecursos)
        .unwrap();
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: d })
        .unwrap();
    let c = o.caixa;
    let tam = |i: usize| c.max[i] - c.min[i];
    assert!((tam(0) - 100.0).abs() < 1e-2, "X: {c:?}");
    assert!((tam(1) - 300.0).abs() < 1e-2, "Y: {c:?}");
    assert!((tam(2) - 200.0).abs() < 1e-2, "Z (altura): {c:?}");
    assert!(c.min[2].abs() < 1e-2, "assentada no piso");
}

#[test]
fn orbita_e_tolerancia_da_fita_seguem_a_escala_de_tela() {
    // Orbitar: o mesmo arrasto em pixels físicos gira metade em 200%.
    let giro = |escala: f64| {
        let mut s = sessao();
        s.definir_escala(escala);
        let antes = s.camera().azimute;
        s.arrastar_camera(Botoes::MEIO, Modificadores::NENHUM, 50.0, 0.0);
        (s.camera().azimute - antes).abs()
    };
    let (g1, g2) = (giro(1.0), giro(2.0));
    assert!(g1 > 1.0);
    assert!((g1 / g2 - 2.0).abs() < 1e-9, "{g1} contra {g2}");

    // Fita: 18 px físicos de um canto atraem em 200% (tolerância de 12 px lógicos = 24 físicos)
    // e não em 100%.
    let atrai = |escala: f64| {
        let mut s = sessao();
        s.definir_escala(escala);
        s.definir_viewport(1000.0, 700.0);
        s.definir_vista(VistaPronta::Topo);
        s.definir_projecao(TipoProjecao::Paralela);
        s.enquadrar_tudo();
        let cena = s.cena();
        // O vértice mais à esquerda (e, entre eles, o de y menor e o mais alto).
        let canto = cena
            .objetos
            .iter()
            .flat_map(|o| o.malha.posicoes.iter().copied())
            .min_by(|a, b| {
                a[0].total_cmp(&b[0])
                    .then(a[1].total_cmp(&b[1]))
                    .then(b[2].total_cmp(&a[2]))
            })
            .expect("há vértice");
        let (x, y, _) = s.camera_vista().projetar(canto, 1000.0, 700.0).unwrap();
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        // Para fora da obra (esquerda do canto): só esse vértice está perto.
        s.fita_mover(x - 18.0, y).map(|snap| snap.tipo)
    };
    assert_ne!(atrai(1.0), Some(editor::TipoSnap::PontoFinal));
    assert_eq!(atrai(2.0), Some(editor::TipoSnap::PontoFinal));
}

#[test]
fn o_primeiro_tamanho_real_da_vista_reenquadra_uma_vez() {
    let mut s = sessao();
    let inicial = s.camera().distancia;
    // Vista bem mais estreita que a padrão (1000 × 700): a obra precisa de mais distância.
    s.definir_viewport(300.0, 700.0);
    let depois = s.camera().distancia;
    assert!(depois > inicial, "{depois} contra {inicial}");
    // Depois disso a câmera é da pessoa: mudar o tamanho não reenquadra.
    s.roda(3.0, (150.0, 350.0));
    let mexida = s.camera().distancia;
    s.definir_viewport(1200.0, 700.0);
    assert_eq!(s.camera().distancia, mexida);
}

#[test]
fn ferramentas_de_camera_movem_a_vista_com_o_botao_esquerdo_e_nao_selecionam() {
    let mut s = sessao();
    s.definir_viewport(1000.0, 700.0);
    let (id, ..) = uma_chapa(&mut s);

    // Orbitar: arrastar com o esquerdo muda azimute e elevação.
    s.definir_ferramenta(Ferramenta::Orbitar);
    let antes = *s.camera();
    let acao = s.arrastar_camera(Botoes::ESQUERDO, Modificadores::NENHUM, 30.0, 10.0);
    assert_eq!(acao, AcaoCamera::Orbitar);
    assert_ne!(s.camera().azimute, antes.azimute);
    // Com Shift o mesmo arrasto desloca o alvo.
    let alvo = s.camera().alvo;
    let acao = s.arrastar_camera(Botoes::ESQUERDO, Modificadores::SHIFT, 30.0, 10.0);
    assert_eq!(acao, AcaoCamera::Deslocar);
    assert_ne!(s.camera().alvo, alvo);
    // Clique não seleciona.
    s.clicar(id, Modificadores::NENHUM);
    assert!(s.selecao().e_vazia());

    // Panorâmica: desloca.
    s.definir_ferramenta(Ferramenta::Panoramica);
    let alvo = s.camera().alvo;
    assert_eq!(
        s.arrastar_camera(Botoes::ESQUERDO, Modificadores::NENHUM, -20.0, 0.0),
        AcaoCamera::Deslocar
    );
    assert_ne!(s.camera().alvo, alvo);

    // Zoom: para cima aproxima, para baixo afasta.
    s.definir_ferramenta(Ferramenta::Zoom);
    let d0 = s.camera().distancia;
    let acao = s.arrastar_camera(Botoes::ESQUERDO, Modificadores::NENHUM, 0.0, -80.0);
    assert!(matches!(acao, AcaoCamera::Aproximar { passos, .. } if passos > 0.0));
    let d1 = s.camera().distancia;
    assert!(d1 < d0, "aproximou: {d0} -> {d1}");
    s.arrastar_camera(Botoes::ESQUERDO, Modificadores::NENHUM, 0.0, 160.0);
    assert!(s.camera().distancia > d1);

    // Sem botão, ou com o meio, as ferramentas não mudam o que o esquema já faz.
    assert_eq!(
        s.arrastar_camera(Botoes::NENHUM, Modificadores::NENHUM, 5.0, 5.0),
        AcaoCamera::Nada
    );
    assert_eq!(
        s.arrastar_camera(Botoes::MEIO, Modificadores::NENHUM, 5.0, 5.0),
        AcaoCamera::Orbitar
    );

    // Esc volta para a seleção; a ferramenta Selecionar não arrasta a câmera.
    s.tecla_esc();
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert_eq!(
        s.arrastar_camera(Botoes::ESQUERDO, Modificadores::NENHUM, 30.0, 10.0),
        AcaoCamera::Nada
    );
}

#[test]
fn trocar_de_ferramenta_de_camera_para_fita_e_de_volta() {
    let mut s = sessao();
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    assert!(s.status().contains("ponto inicial"));
    s.definir_ferramenta(Ferramenta::Orbitar);
    assert!(Ferramenta::Orbitar.e_de_camera());
    assert!(!Ferramenta::FitaMetrica.e_de_camera());
    assert!(!s.status().contains("ponto inicial"));
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    assert!(s.status().contains("ponto inicial"));
}

#[test]
fn mensagem_da_sessao_some_ao_trocar_de_ferramenta_e_a_dica_volta_ao_rodape() {
    let mut s = sessao();
    // Uma mensagem (aqui a de "Importado"/"Desfeito") vale só até a próxima troca.
    s.definir_mensagem("Medida: 560,3 mm");
    assert_eq!(s.status(), "Medida: 560,3 mm");
    s.definir_ferramenta(Ferramenta::Orbitar);
    assert_eq!(s.status(), "", "a mensagem velha não pode ficar no rodapé");

    // Esc que volta de uma ferramenta de câmera para Selecionar.
    s.definir_mensagem("Desfeito: mover");
    s.tecla_esc();
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert_eq!(s.status(), "");

    // Esc que sai da fita (depois de uma medida, que deixa mensagem).
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    s.definir_mensagem("Medida: 1.200 mm");
    s.tecla_esc();
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert_eq!(s.status(), "");

    // Esc que só limpa a seleção não apaga a mensagem (a ferramenta não mudou).
    s.definir_mensagem("Importado: x.glb");
    s.tecla_esc();
    assert_eq!(s.status(), "Importado: x.glb");
}

#[test]
fn corte_3d_liga_desliga_e_guarda_a_cota_digitada() {
    let mut s = sessao();
    assert!(s.corte_3d().is_none());
    assert_eq!(s.altura_corte_3d(), editor::sessao::ALTURA_CORTE_3D_PADRAO);
    s.alternar_corte_3d();
    let plano = s.corte_3d().expect("ligado na cota padrão");
    assert_eq!(plano.ponto()[2], 1500.0);
    // Cota digitada com o corte ligado: o plano se move.
    assert!(s.definir_altura_corte_3d(900.0));
    assert_eq!(s.corte_3d().unwrap().ponto()[2], 900.0);
    // Desligado, a cota fica guardada e volta com o corte.
    s.alternar_corte_3d();
    assert!(s.corte_3d().is_none());
    assert_eq!(s.altura_corte_3d(), 900.0);
    s.alternar_corte_3d();
    assert_eq!(s.corte_3d().unwrap().ponto()[2], 900.0);
    // Valor que não é número é recusado e não muda nada.
    assert!(!s.definir_altura_corte_3d(f64::NAN));
    assert_eq!(s.altura_corte_3d(), 900.0);
}

#[test]
fn alca_do_corte_arrasta_o_plano_e_volta_ao_mesmo_lugar() {
    let mut s = sessao();
    let _ = uma_chapa(&mut s);
    s.enquadrar_tudo();
    s.alternar_corte_3d();
    let p0 = s.corte_3d().unwrap().ponto()[2];
    let (ax, ay) = s.alca_do_corte_px().expect("a alça aparece na tela");
    // Longe da alça não pega.
    assert!(!s.iniciar_arrasto_alca_corte((ax + 200.0, ay + 200.0)));
    assert!(s.iniciar_arrasto_alca_corte((ax, ay)));
    assert!(s.arrastando_alca_corte());
    assert!(s.atualizar_arrasto_alca_corte((ax, ay + 60.0)));
    let p1 = s.corte_3d().unwrap().ponto()[2];
    assert!((p1 - p0).abs() > 1.0, "o plano andou: {p0} -> {p1}");
    // Voltar ao ponto inicial devolve a cota inicial (o arrasto é relativo ao começo).
    assert!(s.atualizar_arrasto_alca_corte((ax, ay)));
    assert!((s.corte_3d().unwrap().ponto()[2] - p0).abs() < 1e-6);
    s.encerrar_arrasto_alca_corte();
    assert!(!s.arrastando_alca_corte());
}

#[test]
fn inverter_corte_troca_o_lado_que_fica() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let antes = s.corte_3d().unwrap().normal();
    s.inverter_corte_3d();
    let depois = s.corte_3d().unwrap().normal();
    assert_eq!(depois, [-antes[0], -antes[1], -antes[2]]);
}

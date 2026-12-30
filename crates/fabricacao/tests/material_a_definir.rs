//! A marca "A definir" (`CODIGO_A_DEFINIR`) de um material trava o pedido de corte (`FB026`)
//! enquanto uma chapa o usar: a exportação não sai e a sessão diz por quê.

mod comum;

use fabricacao::sessao_de_exportacao::{ErroDaCopia, Motivo, SessaoDeExportacao};
use fabricacao::{
    Nivel, Perfil, Saidas, Verificacao, pecas_do_projeto, perfis_de_fabrica, saidas_bloqueadas,
    verificar, verificar_exportacao,
};
use modelo::{
    CODIGO_A_DEFINIR, CODIGO_A_DEFINIR_DESENHO, Chapa, Fitas, Id, Material, Medida, Movel, Origem,
    Papel, Projeto, TipoMaterial, Transformacao, Veio,
};

fn perfil() -> Perfil {
    perfis_de_fabrica().remove(0)
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

/// Material de chapa com o código dado; o nome e o tamanho são os do exemplo.
fn chapa_com_codigo(codigo: &str) -> Material {
    Material {
        nome: "MDF Branco 18".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: mm(18.0),
            comprimento: mm(2750.0),
            largura: mm(1850.0),
            tem_veio: false,
            refilo: mm(10.0),
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn movel_id(p: &Projeto, nome: &str) -> Id<Movel> {
    p.moveis()
        .iter()
        .find(|(_, m)| m.nome == nome)
        .map(|(id, _)| id)
        .expect("móvel do exemplo")
}

/// Todas as chapas do móvel `nome` do exemplo.
fn chapas_do(p: &Projeto, nome: &str) -> Vec<Id<Chapa>> {
    let id = movel_id(p, nome);
    p.chapas_do_movel(id).map(|(chapa, _)| chapa).collect()
}

/// Só a porta do "Aéreo" do exemplo (o móvel tem duas chapas: a lateral e a porta).
fn porta_do_aereo(p: &Projeto) -> Vec<Id<Chapa>> {
    let id = movel_id(p, "Aéreo");
    p.chapas_do_movel(id)
        .filter(|(_, c)| c.nome.as_deref() == Some("Porta"))
        .map(|(chapa, _)| chapa)
        .collect()
}

/// Troca o material das `chapas` por um material novo com o código dado.
fn trocar_material(p: &mut Projeto, codigo: &str, chapas: &[Id<Chapa>]) {
    p.transacao("trocar material", |tx| {
        let material = tx.inserir(chapa_com_codigo(codigo));
        for &chapa in chapas {
            tx.alterar(chapa, |c: &mut Chapa| c.material = material)?;
        }
        Ok(())
    })
    .expect("trocar o material");
}

fn verificar_projeto(p: &Projeto) -> Vec<Verificacao> {
    let perfil = perfil();
    verificar(p, &perfil, &pecas_do_projeto(p, &perfil))
}

/// A primeira peça com material a definir do móvel `nome`, na ordem das peças: a que o achado leva.
fn primeira_marcada(p: &Projeto, nome: &str) -> Option<Id<Chapa>> {
    pecas_do_projeto(p, &perfil())
        .iter()
        .find(|pc| {
            pc.nome_movel == nome
                && p.materiais()
                    .obter(pc.material)
                    .is_some_and(Material::a_definir)
        })
        .map(|pc| pc.chapa)
}

fn fb026(v: &[Verificacao]) -> Vec<&Verificacao> {
    v.iter().filter(|x| x.codigo == "FB026").collect()
}

#[test]
fn movel_com_duas_pecas_a_definir_trava_com_um_achado_so() {
    let mut e = comum::exemplo();
    let chapas = chapas_do(&e.projeto, "Aéreo");
    assert_eq!(chapas.len(), 2);
    trocar_material(&mut e.projeto, CODIGO_A_DEFINIR, &chapas);

    let v = verificar_projeto(&e.projeto);
    let achados = fb026(&v);
    assert_eq!(achados.len(), 1, "{v:?}");
    let a = achados[0];
    assert_eq!(a.nivel, Nivel::Erro);
    assert_eq!(a.movel, Some(movel_id(&e.projeto, "Aéreo")));
    assert_eq!(a.chapa, primeira_marcada(&e.projeto, "Aéreo"));
    assert!(a.chapa.is_some_and(|c| chapas.contains(&c)));
    assert_eq!(
        a.mensagem,
        "O móvel \"Aéreo\" (Cozinha, nº 2) tem 2 peças com material a definir. Escolha os materiais do móvel antes de exportar."
    );
    assert_eq!(a.bloqueia, Saidas::TODAS);
    assert_eq!(saidas_bloqueadas(std::slice::from_ref(a)), Saidas::TODAS);
}

#[test]
fn uma_peca_de_duas_a_definir_diz_1_peca() {
    let mut e = comum::exemplo();
    let porta = porta_do_aereo(&e.projeto);
    assert_eq!(porta.len(), 1);
    trocar_material(&mut e.projeto, CODIGO_A_DEFINIR, &porta);

    let v = verificar_projeto(&e.projeto);
    let achados = fb026(&v);
    assert_eq!(achados.len(), 1, "{v:?}");
    assert_eq!(achados[0].chapa, Some(porta[0]));
    assert_eq!(achados[0].movel, Some(movel_id(&e.projeto, "Aéreo")));
    assert_eq!(
        achados[0].mensagem,
        "O móvel \"Aéreo\" (Cozinha, nº 2) tem 1 peça com material a definir. Escolha os materiais do móvel antes de exportar."
    );
}

#[test]
fn dois_moveis_so_o_marcado_sai_no_achado() {
    let mut e = comum::exemplo();
    let balcao = chapas_do(&e.projeto, "Balcão");
    assert_eq!(balcao.len(), 6);
    trocar_material(&mut e.projeto, CODIGO_A_DEFINIR, &balcao);

    let v = verificar_projeto(&e.projeto);
    let achados = fb026(&v);
    assert_eq!(achados.len(), 1, "{v:?}");
    assert_eq!(achados[0].movel, Some(movel_id(&e.projeto, "Balcão")));
    assert_eq!(achados[0].chapa, primeira_marcada(&e.projeto, "Balcão"));
    assert_eq!(
        achados[0].mensagem,
        "O móvel \"Balcão\" (Cozinha, nº 1) tem 6 peças com material a definir. Escolha os materiais do móvel antes de exportar."
    );
}

#[test]
fn material_comum_nao_gera_fb026() {
    let mut e = comum::exemplo();
    let aereo = chapas_do(&e.projeto, "Aéreo");
    trocar_material(&mut e.projeto, CODIGO_A_DEFINIR, &aereo);
    assert_eq!(fb026(&verificar_projeto(&e.projeto)).len(), 1);

    trocar_material(&mut e.projeto, "MDF-BRANCO-18", &aereo);
    let v = verificar_projeto(&e.projeto);
    assert!(fb026(&v).is_empty(), "{v:?}");
}

#[test]
fn sessao_recusa_exportar_com_a_marca_mesmo_com_avisos_aceitos() {
    let mut e = comum::exemplo();
    let aereo = chapas_do(&e.projeto, "Aéreo");
    trocar_material(&mut e.projeto, CODIGO_A_DEFINIR, &aereo);

    let mut s = SessaoDeExportacao::nova(perfil());
    s.verificar(&e.projeto);
    s.aceitar_todos();
    assert!(
        matches!(s.pode_exportar(&e.projeto), Err(Motivo::Erros(n)) if n >= 1),
        "{:?}",
        s.pode_exportar(&e.projeto)
    );
    assert!(
        matches!(
            s.linhas_para_colar(&e.projeto),
            Err(ErroDaCopia::NaoPode(_))
        ),
        "a cópia para colar não pode sair com a marca"
    );
}

#[test]
fn mesmo_projeto_sem_a_marca_exporta_e_so_o_fb026_some() {
    let mut e = comum::exemplo();
    let aereo = chapas_do(&e.projeto, "Aéreo");
    trocar_material(&mut e.projeto, CODIGO_A_DEFINIR, &aereo);
    let com_marca = verificar_exportacao(&e.projeto, &perfil());
    assert_eq!(fb026(&com_marca).len(), 1);

    // Mesma chapa, mesmo móvel: só o código do material muda.
    trocar_material(&mut e.projeto, "MDF-X", &aereo);
    let sem_marca = verificar_exportacao(&e.projeto, &perfil());
    assert!(fb026(&sem_marca).is_empty(), "{sem_marca:?}");

    let com_marca_sem_fb026: Vec<&Verificacao> =
        com_marca.iter().filter(|v| v.codigo != "FB026").collect();
    let sem: Vec<&Verificacao> = sem_marca.iter().collect();
    assert_eq!(com_marca_sem_fb026, sem);

    let mut s = SessaoDeExportacao::nova(perfil());
    s.verificar(&e.projeto);
    s.aceitar_todos();
    assert!(
        s.pode_exportar(&e.projeto).is_ok(),
        "{:?}",
        s.pode_exportar(&e.projeto)
    );
}

#[test]
fn marca_do_desenho_trava_com_fb026_e_some_com_material_comum() {
    let mut e = comum::exemplo();
    let aereo = chapas_do(&e.projeto, "Aéreo");
    trocar_material(&mut e.projeto, CODIGO_A_DEFINIR_DESENHO, &aereo);

    let v = verificar_projeto(&e.projeto);
    let achados = fb026(&v);
    assert_eq!(achados.len(), 1, "{v:?}");
    assert_eq!(achados[0].nivel, Nivel::Erro);
    assert_eq!(achados[0].bloqueia, Saidas::TODAS);
    assert_eq!(
        saidas_bloqueadas(std::slice::from_ref(achados[0])),
        Saidas::TODAS
    );

    trocar_material(&mut e.projeto, "MDF-X", &aereo);
    let sem_marca = verificar_projeto(&e.projeto);
    assert!(fb026(&sem_marca).is_empty(), "{sem_marca:?}");
}

/// Um móvel livre (sem receita) com duas peças do desenho, de materiais diferentes, os dois provisórios: um achado só,
/// e a mensagem diz "2 peças".
#[test]
fn movel_livre_com_duas_pecas_de_materiais_provisorios_diferentes_diz_2_pecas() {
    let mut e = comum::exemplo();
    let ambiente = e
        .projeto
        .ambientes()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("ambiente do exemplo");
    let (movel, _) = e
        .projeto
        .transacao("móvel livre de duas peças", |tx| {
            let movel = tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Livre".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            for nome in ["Desenho A", "Desenho B"] {
                let material = tx.inserir(Material {
                    nome: nome.into(),
                    ..chapa_com_codigo(CODIGO_A_DEFINIR_DESENHO)
                });
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel: Papel::Outro(nome.into()),
                    comprimento: mm(600.0),
                    largura: mm(400.0),
                    espessura: mm(18.0),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao: Transformacao::identidade(),
                    etiquetas: vec![],
                });
            }
            Ok(movel)
        })
        .expect("móvel livre");

    let v = verificar_projeto(&e.projeto);
    let achados = fb026(&v);
    assert_eq!(achados.len(), 1, "{v:?}");
    assert_eq!(achados[0].movel, Some(movel));
    assert!(
        achados[0].mensagem.contains("2 peças"),
        "{}",
        achados[0].mensagem
    );
}

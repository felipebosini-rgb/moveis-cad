//! Criar e renomear ambiente pela sessão (AMB-A do plano `ambientes`, versão 2). Cada linha do
//! plano em "Critérios de aceitação" com a letra A vira um teste aqui; o escopo padrão da Planta
//! (emenda A do gerente) também.

use cad2d::vistas::Escopo;
use editor::planta::seletor::{escopo_padrao, paredes_do_escopo};
use editor::planta::{OpcaoDeVista, QueMostrar};
use editor::{DadosDeNivel, Sessao};
use modelo::{Id, Nivel, Projeto};

fn digitar(s: &mut Sessao, textos: &[&str]) {
    s.planta_com(|p, m| {
        for t in textos {
            p.linha_enter(m, t);
        }
    });
}

fn nivel(s: &mut Sessao, nome: &str, elevacao: f64, pe_direito: f64) -> Id<Nivel> {
    s.criar_nivel(DadosDeNivel {
        nome: nome.into(),
        elevacao,
        pe_direito,
    })
    .unwrap()
}

fn escolher_planta(s: &mut Sessao) {
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
    });
}

fn escopo_mostrado(s: &Sessao) -> Escopo {
    match s.planta().que_mostrar() {
        QueMostrar::Planta(escopo) => escopo,
        outro => panic!("a planta deveria mostrar uma planta, mostra {outro:?}"),
    }
}

fn nomes_dos_ambientes(s: &Sessao) -> Vec<String> {
    let mut nomes: Vec<_> = s
        .projeto()
        .ambientes()
        .iter()
        .map(|(_, a)| a.nome.clone())
        .collect();
    nomes.sort();
    nomes
}

// ----------------------------------------------------------------- criar

#[test]
fn criar_sem_nivel_no_projeto_vazio_da_ambiente_1() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let id = s.criar_ambiente(None).unwrap();
    let a = s.projeto().ambientes().obter(id).unwrap();
    assert_eq!(a.nome, "Ambiente 1");
    assert_eq!(a.codigo, 1);
    assert_eq!(a.ordem, 0);
    assert_eq!(a.pe_direito, 2700.0);
    assert_eq!(a.nivel, None);
    assert!(a.etiquetas.is_empty());
    assert_eq!(s.status(), "Criado o Ambiente 1.");
}

#[test]
fn segundo_ambiente_sugere_ambiente_2_com_codigo_2_e_ordem_1() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    s.criar_ambiente(None).unwrap();
    let id = s.criar_ambiente(None).unwrap();
    let a = s.projeto().ambientes().obter(id).unwrap();
    assert_eq!(a.nome, "Ambiente 2");
    assert_eq!(a.codigo, 2);
    assert_eq!(a.ordem, 1);
}

#[test]
fn sugerido_pula_o_nome_que_ja_existe() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let um = s.criar_ambiente(None).unwrap();
    s.renomear_ambiente(um, "Ambiente 2").unwrap();
    s.criar_ambiente(None).unwrap();
    assert_eq!(nomes_dos_ambientes(&s), ["Ambiente 2", "Ambiente 3"]);
}

#[test]
fn sugerido_ignora_maiusculas_ao_comparar() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let um = s.criar_ambiente(None).unwrap();
    s.renomear_ambiente(um, "ambiente 2").unwrap();
    s.criar_ambiente(None).unwrap();
    assert_eq!(nomes_dos_ambientes(&s), ["Ambiente 3", "ambiente 2"]);
}

#[test]
fn criar_com_nivel_usa_o_pe_direito_do_nivel_e_diz_o_nivel() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    nivel(&mut s, "Térreo", 0.0, 2700.0);
    let superior = nivel(&mut s, "Superior", 3000.0, 2600.0);
    let id = s.criar_ambiente(Some(superior)).unwrap();
    let a = s.projeto().ambientes().obter(id).unwrap();
    assert_eq!(a.nivel, Some(superior));
    assert_eq!(a.pe_direito, 2600.0);
    assert_eq!(a.nome, "Ambiente 1");
    assert_eq!(s.status(), "Criado o Ambiente 1 no nível Superior.");
}

#[test]
fn criar_em_nivel_que_nao_existe_recusa_sem_mudar_nada() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let fantasma = Id::<Nivel>::novo();
    let erro = s.criar_ambiente(Some(fantasma)).unwrap_err();
    assert_eq!(erro, "Esse nível não existe mais.");
    assert!(s.projeto().ambientes().iter().next().is_none());
}

#[test]
fn criar_somente_leitura_recusa_antes_de_tudo() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    s.definir_somente_leitura(true);
    let erro = s.criar_ambiente(None).unwrap_err();
    assert_eq!(erro, "O projeto está aberto só para leitura.");
    assert!(s.projeto().ambientes().iter().next().is_none());
}

// ------------------------------------------------------------ planta e parede

#[test]
fn planta_passa_para_o_nivel_do_ambiente_novo_e_a_parede_vai_para_ele() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    nivel(&mut s, "Térreo", 0.0, 2700.0);
    let superior = nivel(&mut s, "Superior", 3000.0, 2700.0);
    escolher_planta(&mut s);
    let ambiente = s.criar_ambiente(Some(superior)).unwrap();
    assert_eq!(
        s.planta().que_mostrar(),
        QueMostrar::Planta(Escopo::Nivel(Some(superior)))
    );
    digitar(&mut s, &["PAR", "0,0", "@4000,0", ""]);
    let paredes: Vec<_> = s.projeto().paredes().iter().map(|(_, p)| p).collect();
    assert_eq!(paredes.len(), 1);
    assert_eq!(paredes[0].ambiente, ambiente);
    assert_eq!(paredes[0].nivel, None);
    let no_escopo = paredes_do_escopo(s.projeto(), escopo_mostrado(&s));
    assert_eq!(no_escopo.len(), 1);
}

#[test]
fn planta_em_nivel_none_de_projeto_vazio_recebe_a_parede_do_nivel_novo() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    escolher_planta(&mut s);
    assert_eq!(escopo_mostrado(&s), Escopo::Nivel(None));
    let terreo = nivel(&mut s, "Térreo", 0.0, 2700.0);
    s.criar_ambiente(Some(terreo)).unwrap();
    digitar(&mut s, &["PAR", "0,0", "@4000,0", ""]);
    let total = s.projeto().paredes().iter().count();
    assert_eq!(total, 1);
    assert_eq!(paredes_do_escopo(s.projeto(), escopo_mostrado(&s)).len(), 1);
}

#[test]
fn desenho_livre_nao_muda_o_que_a_planta_mostra() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let terreo = nivel(&mut s, "Térreo", 0.0, 2700.0);
    assert_eq!(s.planta().que_mostrar(), QueMostrar::Desenho);
    s.criar_ambiente(Some(terreo)).unwrap();
    assert_eq!(s.planta().que_mostrar(), QueMostrar::Desenho);
}

// ------------------------------------------------------------ emenda A: escopo padrão

#[test]
fn escopo_padrao_sem_ambiente_e_sem_nivel_e_nivel_implicito() {
    let projeto = Projeto::novo("t");
    assert_eq!(escopo_padrao(&projeto), Escopo::Nivel(None));
}

#[test]
fn escopo_padrao_usa_o_nivel_mais_baixo_quando_o_primeiro_ambiente_nao_tem_nivel() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    s.criar_ambiente(None).unwrap();
    let terreo = nivel(&mut s, "Térreo", 0.0, 2700.0);
    nivel(&mut s, "Superior", 3000.0, 2700.0);
    assert_eq!(escopo_padrao(s.projeto()), Escopo::Nivel(Some(terreo)));
}

#[test]
fn escopo_padrao_sem_ambiente_com_nivel_usa_o_nivel_mais_baixo() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let superior = nivel(&mut s, "Superior", 3000.0, 2700.0);
    let terreo = nivel(&mut s, "Térreo", 0.0, 2700.0);
    assert_ne!(superior, terreo);
    assert_eq!(escopo_padrao(s.projeto()), Escopo::Nivel(Some(terreo)));
}

#[test]
fn projeto_vazio_com_ambiente_sem_nivel_novo_nivel_e_parede_aparece_toda_na_planta() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    s.criar_ambiente(None).unwrap();
    let terreo = nivel(&mut s, "Térreo", 0.0, 2700.0);
    s.criar_ambiente(Some(terreo)).unwrap();
    digitar(&mut s, &["PAR", "0,0", "@4000,0", ""]);
    escolher_planta(&mut s);
    let escopo = escopo_mostrado(&s);
    let total = s.projeto().paredes().iter().count();
    assert!(total >= 1);
    assert_eq!(paredes_do_escopo(s.projeto(), escopo).len(), total);
}

#[test]
fn um_nivel_sem_ambiente_criar_ambiente_sem_nivel_e_parede_continua_no_escopo() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    nivel(&mut s, "Térreo", 0.0, 2700.0);
    s.criar_ambiente(None).unwrap();
    digitar(&mut s, &["PAR", "0,0", "@4000,0", ""]);
    escolher_planta(&mut s);
    let escopo = escopo_mostrado(&s);
    assert_eq!(s.projeto().paredes().iter().count(), 1);
    assert_eq!(paredes_do_escopo(s.projeto(), escopo).len(), 1);
}

// ----------------------------------------------------------------- renomear

#[test]
fn renomear_muda_o_nome_mantem_o_codigo_e_um_desfazer_volta() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let id = s.criar_ambiente(None).unwrap();
    let codigo = s.projeto().ambientes().obter(id).unwrap().codigo;
    s.renomear_ambiente(id, "Cozinha").unwrap();
    let a = s.projeto().ambientes().obter(id).unwrap();
    assert_eq!(a.nome, "Cozinha");
    assert_eq!(a.codigo, codigo);
    assert_eq!(
        s.status(),
        "Ambiente renomeado. O que já foi exportado continua com o nome antigo."
    );
    assert_eq!(s.desfazer().as_deref(), Some("Renomear ambiente"));
    assert_eq!(
        s.projeto().ambientes().obter(id).unwrap().nome,
        "Ambiente 1"
    );
}

#[test]
fn renomear_recusa_nome_invalido_mantendo_o_anterior_e_sem_passo() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let cozinha = s.criar_ambiente(None).unwrap();
    s.renomear_ambiente(cozinha, "Cozinha").unwrap();
    let sala = s.criar_ambiente(None).unwrap();
    let longo = "x".repeat(41);
    for ruim in ["", "   ", "cozinha", longo.as_str(), "a\nb"] {
        assert!(
            s.renomear_ambiente(sala, ruim).is_err(),
            "{ruim:?} devia recusar"
        );
        assert_eq!(
            s.projeto().ambientes().obter(sala).unwrap().nome,
            "Ambiente 2"
        );
    }
    // Nenhum desses passou pela transação: o último passo continua "Criar ambiente".
    assert_eq!(s.desfazer().as_deref(), Some("Criar ambiente"));
}

#[test]
fn renomear_aceita_40_letras_e_recusa_41() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let id = s.criar_ambiente(None).unwrap();
    let quarenta = "a".repeat(40);
    s.renomear_ambiente(id, &quarenta).unwrap();
    assert_eq!(s.projeto().ambientes().obter(id).unwrap().nome, quarenta);
    let quarenta_e_um = "a".repeat(41);
    let erro = s.renomear_ambiente(id, &quarenta_e_um).unwrap_err();
    assert_eq!(erro, "O nome do ambiente pode ter até 40 letras.");
}

#[test]
fn renomear_recusa_nome_repetido_em_outro_ambiente() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let cozinha = s.criar_ambiente(None).unwrap();
    s.renomear_ambiente(cozinha, "Cozinha").unwrap();
    let sala = s.criar_ambiente(None).unwrap();
    let erro = s.renomear_ambiente(sala, "COZINHA").unwrap_err();
    assert_eq!(erro, "Já existe um ambiente com esse nome.");
}

#[test]
fn renomear_para_o_mesmo_nome_e_ok_sem_passo() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let id = s.criar_ambiente(None).unwrap();
    s.renomear_ambiente(id, "Ambiente 1").unwrap();
    assert_eq!(s.desfazer().as_deref(), Some("Criar ambiente"));
}

#[test]
fn renomear_id_inexistente_recusa() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let erro = s
        .renomear_ambiente(Id::<modelo::Ambiente>::novo(), "Cozinha")
        .unwrap_err();
    assert_eq!(erro, "Esse ambiente não existe mais.");
}

#[test]
fn renomear_somente_leitura_recusa_com_a_mensagem() {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    let id = s.criar_ambiente(None).unwrap();
    s.definir_somente_leitura(true);
    let erro = s.renomear_ambiente(id, "Cozinha").unwrap_err();
    assert_eq!(erro, "O projeto está aberto só para leitura.");
}

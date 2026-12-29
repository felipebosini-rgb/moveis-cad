//! Eletrodutos pela sessão (E4, partes 2 e 3): sugerir, esquecer, ligar, mudar flecha e percurso,
//! apagar, os avisos da elétrica e a regra de que eles não entram em "A definir". Cada comando é
//! um passo só de desfazer, e a leitura só recusa tudo.

use editor::sessao::{LugarDoPonto, PropriedadesDoPonto};
use editor::{AvisoDaEletrica, ResumoDaSugestao, Sessao, avisos_da_eletrica};
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, Eletroduto, Erro, EstadoDoEletroduto, FamiliaDoPonto, Fase, Id,
    LadoReferencia, Nivel, Parede, PercursoDoEletroduto, Ponto, PontoPlanta, Projeto, TipoDePonto,
};

const SOMENTE: &str = "O projeto está aberto somente para leitura.";

struct Obra {
    s: Sessao,
    nivel: Id<Nivel>,
    sala: Id<Comodo>,
    quarto: Id<Comodo>,
    cima: Id<Comodo>,
}

fn comodo(nivel: Id<Nivel>) -> Comodo {
    Comodo {
        nome: "Cômodo".to_owned(),
        nivel,
        ambiente: None,
        contorno: vec![
            PontoPlanta {
                x: -10_000.0,
                y: -10_000.0,
            },
            PontoPlanta {
                x: 30_000.0,
                y: -10_000.0,
            },
            PontoPlanta {
                x: 30_000.0,
                y: 30_000.0,
            },
            PontoPlanta {
                x: -10_000.0,
                y: 30_000.0,
            },
        ],
        pe_direito: None,
        etiquetas: vec![],
        medidas_travadas: vec![],
    }
}

/// Um térreo com sala e quarto, e um nível de 3000 mm com um cômodo.
fn obra() -> Obra {
    let mut projeto = Projeto::novo("Eletrodutos");
    let ((nivel, sala, quarto, _superior, cima), _) = projeto
        .transacao("obra", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let sala = tx.inserir(comodo(nivel));
            let quarto = tx.inserir(comodo(nivel));
            let superior = tx.inserir(Nivel {
                nome: "Superior".to_owned(),
                elevacao: 3000.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let cima = tx.inserir(comodo(superior));
            Ok::<_, Erro>((nivel, sala, quarto, superior, cima))
        })
        .unwrap();
    Obra {
        s: Sessao::com_projeto(projeto),
        nivel,
        sala,
        quarto,
        cima,
    }
}

/// Um ponto no piso de um cômodo, com altura (para não entrar em "A definir").
fn ponto(
    o: &mut Obra,
    tipo: TipoDePonto,
    comodo: Id<Comodo>,
    x: f64,
    y: f64,
    circuito: Option<&str>,
    comandos: &[&str],
) -> Id<Ponto> {
    ponto_com_fase(o, tipo, comodo, x, y, circuito, comandos, Fase::Construir)
}

#[allow(clippy::too_many_arguments)]
fn ponto_com_fase(
    o: &mut Obra,
    tipo: TipoDePonto,
    comodo: Id<Comodo>,
    x: f64,
    y: f64,
    circuito: Option<&str>,
    comandos: &[&str],
    fase: Fase,
) -> Id<Ponto> {
    let valor = Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo,
            ponto: PontoPlanta { x, y },
        },
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: None,
        comandos: comandos.iter().map(|c| (*c).to_owned()).collect(),
        circuito: circuito.map(str::to_owned),
        observacao: String::new(),
        fase,
        etiquetas: vec![],
    };
    o.s.aplicar_no_projeto(|pr| pr.transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor))))
        .unwrap()
}

fn eletroduto_com(
    o: &mut Obra,
    a: Id<Ponto>,
    b: Id<Ponto>,
    estado: EstadoDoEletroduto,
    flecha: f64,
    percurso: PercursoDoEletroduto,
) -> Id<Eletroduto> {
    let valor = Eletroduto {
        a,
        b,
        percurso,
        flecha,
        estado,
    };
    o.s.aplicar_no_projeto(|pr| pr.transacao("eletroduto", |tx| Ok::<_, Erro>(tx.inserir(valor))))
        .unwrap()
}

fn eletroduto(
    o: &mut Obra,
    a: Id<Ponto>,
    b: Id<Ponto>,
    estado: EstadoDoEletroduto,
    flecha: f64,
) -> Id<Eletroduto> {
    eletroduto_com(o, a, b, estado, flecha, PercursoDoEletroduto::Teto)
}

fn estado(o: &Obra, id: Id<Eletroduto>) -> Option<EstadoDoEletroduto> {
    o.s.projeto().eletrodutos().obter(id).map(|e| e.estado)
}

fn total(o: &Obra) -> usize {
    o.s.projeto().eletrodutos().len()
}

/// Os eletrodutos (Id, estado, flecha) em ordem de Id: a foto para comparar antes e depois.
fn foto(o: &Obra) -> Vec<(Id<Eletroduto>, EstadoDoEletroduto, u64)> {
    let mut v: Vec<_> =
        o.s.projeto()
            .eletrodutos()
            .iter()
            .map(|(id, e)| (id, e.estado, e.flecha.to_bits()))
            .collect();
    v.sort_by_key(|(id, _, _)| *id);
    v
}

/// Os eletrodutos entre dois pontos, em qualquer ordem, com o estado de cada um.
fn entre(o: &Obra, a: Id<Ponto>, b: Id<Ponto>) -> Vec<EstadoDoEletroduto> {
    o.s.projeto()
        .eletrodutos()
        .iter()
        .filter(|(_, e)| (e.a == a && e.b == b) || (e.a == b && e.b == a))
        .map(|(_, e)| e.estado)
        .collect()
}

fn textos(o: &Obra, nivel: Id<Nivel>) -> Vec<String> {
    avisos_da_eletrica(o.s.projeto(), Some(nivel))
        .into_iter()
        .map(|a| a.texto)
        .collect()
}

fn avisos(o: &Obra, nivel: Id<Nivel>) -> Vec<AvisoDaEletrica> {
    avisos_da_eletrica(o.s.projeto(), Some(nivel))
}

// ---- Sugestão e mensagem ----

#[test]
fn sugerir_cria_os_tres_eletrodutos_e_diz_a_mensagem_exata() {
    let mut o = obra();
    let (sala, quarto, nivel) = (o.sala, o.quarto, o.nivel);
    ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 0.0, None, &[]);
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        2000.0,
        1000.0,
        None,
        &[],
    );
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        5000.0,
        1000.0,
        None,
        &[],
    );
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        quarto,
        2000.0,
        5000.0,
        None,
        &[],
    );
    let resumo =
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
            .unwrap();
    assert_eq!(
        resumo,
        ResumoDaSugestao {
            sugeridos: 3,
            mantidos: 0,
            apagados_respeitados: 0
        }
    );
    assert_eq!(total(&o), 3);
    assert_eq!(
        o.s.mensagem(),
        "3 sugeridos, 0 seus mantidos, 0 apagados respeitados."
    );
}

#[test]
fn mensagem_com_um_de_cada_fica_no_singular() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 1000.0, 0.0, None, &[]);
    let c = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 5000.0, None, &[]);
    eletroduto(&mut o, a, b, EstadoDoEletroduto::Manual, 0.0);
    eletroduto(&mut o, b, c, EstadoDoEletroduto::Recusado, 0.0);
    let resumo =
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
            .unwrap();
    assert_eq!(
        resumo,
        ResumoDaSugestao {
            sugeridos: 1,
            mantidos: 1,
            apagados_respeitados: 1
        }
    );
    assert_eq!(
        o.s.mensagem(),
        "1 sugerido, 1 seu mantido, 1 apagado respeitado."
    );
}

#[test]
fn mensagem_no_plural_e_no_zero_usa_os_plurais_certos() {
    let plural = ResumoDaSugestao {
        sugeridos: 2,
        mantidos: 2,
        apagados_respeitados: 2,
    };
    assert_eq!(
        plural.mensagem(),
        "2 sugeridos, 2 seus mantidos, 2 apagados respeitados."
    );
    let zero = ResumoDaSugestao {
        sugeridos: 0,
        mantidos: 0,
        apagados_respeitados: 0,
    };
    assert_eq!(
        zero.mensagem(),
        "0 sugeridos, 0 seus mantidos, 0 apagados respeitados."
    );
}

#[test]
fn sugerir_duas_vezes_nao_cria_passo_e_mantem_os_ids() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 0.0, None, &[]);
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        2000.0,
        1000.0,
        None,
        &[],
    );
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        5000.0,
        1000.0,
        None,
        &[],
    );
    o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    let primeira: Vec<_> = foto(&o).into_iter().map(|(id, _, _)| id).collect();
    let segunda =
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
            .unwrap();
    assert_eq!(segunda.sugeridos, 2);
    let depois: Vec<_> = foto(&o).into_iter().map(|(id, _, _)| id).collect();
    assert_eq!(primeira, depois, "os mesmos Ids depois da segunda sugestão");
    // Sem passo na segunda vez, um só desfazer tira a primeira sugestão inteira.
    o.s.desfazer();
    assert_eq!(total(&o), 0);
}

#[test]
fn manual_e_recusado_ficam_intactos_e_o_recusado_nao_volta() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 1000.0, 0.0, None, &[]);
    let c = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let manual = eletroduto(&mut o, a, b, EstadoDoEletroduto::Manual, 77.0);
    let recusado = eletroduto(&mut o, a, c, EstadoDoEletroduto::Recusado, 0.0);
    let resumo =
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
            .unwrap();
    assert_eq!(resumo.sugeridos, 1, "só B-C é sugerido");
    assert_eq!(estado(&o, manual), Some(EstadoDoEletroduto::Manual));
    assert_eq!(
        o.s.projeto().eletrodutos().obter(manual).unwrap().flecha,
        77.0
    );
    assert_eq!(estado(&o, recusado), Some(EstadoDoEletroduto::Recusado));
    assert_eq!(
        entre(&o, a, c),
        vec![EstadoDoEletroduto::Recusado],
        "o par recusado não volta"
    );
}

#[test]
fn um_so_desfazer_volta_tudo_o_que_a_sugestao_fez() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 0.0, None, &[]);
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        2000.0,
        1000.0,
        None,
        &[],
    );
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        5000.0,
        1000.0,
        None,
        &[],
    );
    let antes = foto(&o);
    o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    assert!(total(&o) > 0);
    o.s.desfazer();
    assert_eq!(foto(&o), antes);
}

#[test]
fn dados_nao_tem_sugestao_e_diz_a_mensagem_exata() {
    let mut o = obra();
    let nivel = o.nivel;
    assert_eq!(
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Dados)
            .unwrap_err(),
        "Dados e TV não têm sugestão: ligue os pontos à mão."
    );
}

#[test]
fn somente_leitura_recusa_todos_os_comandos() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let c = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 6000.0, 0.0, None, &[]);
    let e = eletroduto(&mut o, a, b, EstadoDoEletroduto::Manual, 10.0);
    o.s.definir_somente_leitura(true);
    assert_eq!(
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
            .unwrap_err(),
        SOMENTE
    );
    assert_eq!(
        o.s.esquecer_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz)
            .unwrap_err(),
        SOMENTE
    );
    assert_eq!(o.s.ligar_pontos(b, c).unwrap_err(), SOMENTE);
    assert_eq!(
        o.s.mudar_flecha_do_eletroduto(e, 99.0).unwrap_err(),
        SOMENTE
    );
    assert_eq!(
        o.s.mudar_percurso_dos_eletrodutos(&[e], PercursoDoEletroduto::Piso)
            .unwrap_err(),
        SOMENTE
    );
    assert_eq!(o.s.apagar_eletrodutos(&[e]).unwrap_err(), SOMENTE);
    assert_eq!(estado(&o, e), Some(EstadoDoEletroduto::Manual));
}

#[test]
fn esquecer_so_tira_os_apagados_da_familia_do_nivel() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 1000.0, 0.0, None, &[]);
    let t1 = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        0.0,
        1000.0,
        None,
        &[],
    );
    let t2 = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        1000.0,
        1000.0,
        None,
        &[],
    );
    let luz_recusada = eletroduto(&mut o, a, b, EstadoDoEletroduto::Recusado, 0.0);
    let forca_recusada = eletroduto(&mut o, t1, t2, EstadoDoEletroduto::Recusado, 0.0);
    assert_eq!(
        o.s.esquecer_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz)
            .unwrap(),
        1
    );
    assert_eq!(estado(&o, luz_recusada), None);
    assert_eq!(
        estado(&o, forca_recusada),
        Some(EstadoDoEletroduto::Recusado),
        "o apagado da Força fica quando se esquece a Luz"
    );
}

// ---- Ligar, mudar e apagar ----

#[test]
fn ligar_cria_manual_teto_com_a_flecha_padrao() {
    let mut o = obra();
    let sala = o.sala;
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let id = o.s.ligar_pontos(a, b).unwrap();
    let e = o.s.projeto().eletrodutos().obter(id).unwrap();
    assert_eq!(e.estado, EstadoDoEletroduto::Manual);
    assert_eq!(e.percurso, PercursoDoEletroduto::Teto);
    assert_eq!(e.flecha, 450.0);
}

#[test]
fn ligar_em_par_recusado_reaproveita_o_mesmo_id_com_sentido_novo() {
    let mut o = obra();
    let sala = o.sala;
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let recusado = eletroduto(&mut o, a, b, EstadoDoEletroduto::Recusado, 0.0);
    let id = o.s.ligar_pontos(b, a).unwrap();
    assert_eq!(id, recusado);
    let e = o.s.projeto().eletrodutos().obter(id).unwrap();
    assert_eq!(e.estado, EstadoDoEletroduto::Manual);
    assert_eq!((e.a, e.b), (b, a));
    assert_eq!(e.flecha, 450.0);
}

#[test]
fn mensagens_de_ligar_saem_exatas() {
    let mut o = obra();
    let (sala, cima) = (o.sala, o.cima);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let mesmo_lugar = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let forca = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        500.0,
        0.0,
        None,
        &[],
    );
    let dados = ponto(&mut o, TipoDePonto::Dados, sala, 6000.0, 0.0, None, &[]);
    let superior = ponto(&mut o, TipoDePonto::LuzDeTeto, cima, 0.0, 0.0, None, &[]);
    eletroduto(&mut o, a, b, EstadoDoEletroduto::Manual, 0.0);
    assert_eq!(
        o.s.ligar_pontos(a, a).unwrap_err(),
        "Escolha dois pontos diferentes."
    );
    assert_eq!(
        o.s.ligar_pontos(a, b).unwrap_err(),
        "Esses pontos já estão ligados."
    );
    assert_eq!(
        o.s.ligar_pontos(a, forca).unwrap_err(),
        "Ponto de luz no teto e Tomada baixa não se ligam por eletroduto."
    );
    assert_eq!(
        o.s.ligar_pontos(a, dados).unwrap_err(),
        "Ponto de luz no teto e Dados não se ligam por eletroduto."
    );
    assert_eq!(
        o.s.ligar_pontos(a, superior).unwrap_err(),
        "Os dois pontos precisam estar no mesmo nível."
    );
    assert_eq!(
        o.s.ligar_pontos(a, mesmo_lugar).unwrap_err(),
        "Os dois pontos estão no mesmo lugar."
    );
}

#[test]
fn mudar_flecha_igual_nao_cria_passo_nem_muda_o_estado() {
    let mut o = obra();
    let sala = o.sala;
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let e = eletroduto(&mut o, a, b, EstadoDoEletroduto::Sugerido, 450.0);
    o.s.mudar_flecha_do_eletroduto(e, 450.0).unwrap();
    assert_eq!(estado(&o, e), Some(EstadoDoEletroduto::Sugerido));
    // Sem passo, o desfazer tira o eletroduto que a preparação criou.
    o.s.desfazer();
    assert_eq!(total(&o), 0);
}

#[test]
fn mudar_flecha_diferente_vira_manual_e_o_desfazer_volta() {
    let mut o = obra();
    let sala = o.sala;
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let e = eletroduto(&mut o, a, b, EstadoDoEletroduto::Sugerido, 450.0);
    o.s.mudar_flecha_do_eletroduto(e, 500.0).unwrap();
    let mudado = o.s.projeto().eletrodutos().obter(e).unwrap();
    assert_eq!(
        (mudado.estado, mudado.flecha),
        (EstadoDoEletroduto::Manual, 500.0)
    );
    o.s.desfazer();
    let antes = o.s.projeto().eletrodutos().obter(e).unwrap();
    assert_eq!(
        (antes.estado, antes.flecha),
        (EstadoDoEletroduto::Sugerido, 450.0)
    );
}

#[test]
fn mudar_percurso_mexe_so_nos_que_mudam() {
    let mut o = obra();
    let sala = o.sala;
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 1000.0, 0.0, None, &[]);
    let c = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 2000.0, 0.0, None, &[]);
    let teto = eletroduto(&mut o, a, b, EstadoDoEletroduto::Sugerido, 150.0);
    let ja_piso = eletroduto_com(
        &mut o,
        b,
        c,
        EstadoDoEletroduto::Sugerido,
        150.0,
        PercursoDoEletroduto::Piso,
    );
    o.s.mudar_percurso_dos_eletrodutos(&[teto, ja_piso], PercursoDoEletroduto::Piso)
        .unwrap();
    let mudou = o.s.projeto().eletrodutos().obter(teto).unwrap();
    assert_eq!(
        (mudou.percurso, mudou.estado),
        (PercursoDoEletroduto::Piso, EstadoDoEletroduto::Manual)
    );
    let igual = o.s.projeto().eletrodutos().obter(ja_piso).unwrap();
    assert_eq!(
        igual.estado,
        EstadoDoEletroduto::Sugerido,
        "valor igual não muda o estado"
    );
}

#[test]
fn recusado_nao_se_edita_e_diz_que_nao_existe_mais() {
    let mut o = obra();
    let sala = o.sala;
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 1000.0, 0.0, None, &[]);
    let r = eletroduto(&mut o, a, b, EstadoDoEletroduto::Recusado, 0.0);
    let msg = "Esse eletroduto não existe mais.";
    assert_eq!(o.s.mudar_flecha_do_eletroduto(r, 10.0).unwrap_err(), msg);
    assert_eq!(
        o.s.mudar_percurso_dos_eletrodutos(&[r], PercursoDoEletroduto::Piso)
            .unwrap_err(),
        msg
    );
    assert_eq!(o.s.apagar_eletrodutos(&[r]).unwrap_err(), msg);
}

#[test]
fn apagar_vira_recusado_e_a_sugestao_nao_o_propoe_de_novo() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    let id = o.s.projeto().eletrodutos().iter().next().unwrap().0;
    o.s.apagar_eletrodutos(&[id]).unwrap();
    assert_eq!(estado(&o, id), Some(EstadoDoEletroduto::Recusado));
    let resumo =
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
            .unwrap();
    assert_eq!(resumo.sugeridos, 0);
    assert_eq!(resumo.apagados_respeitados, 1);
    assert!(
        entre(&o, a, b)
            .iter()
            .all(|e| *e == EstadoDoEletroduto::Recusado)
    );
}

#[test]
fn desfazer_de_ligar_apagar_e_percurso_devolve_cada_um() {
    let mut o = obra();
    let sala = o.sala;
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let antes = foto(&o);
    o.s.ligar_pontos(a, b).unwrap();
    o.s.desfazer();
    assert_eq!(foto(&o), antes, "desfazer ligar");

    let e = eletroduto(&mut o, a, b, EstadoDoEletroduto::Sugerido, 450.0);
    let antes = foto(&o);
    o.s.apagar_eletrodutos(&[e]).unwrap();
    o.s.desfazer();
    assert_eq!(foto(&o), antes, "desfazer apagar");

    o.s.mudar_percurso_dos_eletrodutos(&[e], PercursoDoEletroduto::Parede)
        .unwrap();
    o.s.desfazer();
    assert_eq!(foto(&o), antes, "desfazer percurso");
}

// ---- Avisos da elétrica ----

#[test]
fn aviso_nivel_sem_quadro_some_com_o_quadro() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    assert!(textos(&o, nivel).contains(&"Nível sem quadro".to_owned()));
    ponto(&mut o, TipoDePonto::Quadro, sala, 1000.0, 0.0, None, &[]);
    assert!(!textos(&o, nivel).contains(&"Nível sem quadro".to_owned()));
}

#[test]
fn aviso_interruptor_sem_luz_ligada_sem_letra_e_por_letra() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto(&mut o, TipoDePonto::Quadro, sala, 9000.0, 0.0, None, &[]);
    ponto(&mut o, TipoDePonto::Interruptor, sala, 0.0, 0.0, None, &[]);
    assert!(textos(&o, nivel).contains(&"Interruptor sem luz ligada".to_owned()));

    ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        1000.0,
        0.0,
        None,
        &["x", "y"],
    );
    let t = textos(&o, nivel);
    assert!(t.contains(&"Interruptor sem luz ligada (tecla x)".to_owned()));
    assert!(t.contains(&"Interruptor sem luz ligada (tecla y)".to_owned()));

    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        2000.0,
        0.0,
        None,
        &["a"],
    );
    ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        3000.0,
        0.0,
        None,
        &["a"],
    );
    let depois = textos(&o, nivel);
    assert!(
        !depois.iter().any(|x| x.contains("(tecla a)")),
        "tecla que tem luz não avisa"
    );
}

#[test]
fn aviso_luz_sem_interruptor_sem_letra_ou_com_letra_sem_interruptor() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto(&mut o, TipoDePonto::Quadro, sala, 9000.0, 0.0, None, &[]);
    ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    assert!(textos(&o, nivel).contains(&"Luz sem interruptor".to_owned()));

    ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        1000.0,
        0.0,
        None,
        &["a"],
    );
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        2000.0,
        0.0,
        None,
        &["c"],
    );
    let t = textos(&o, nivel);
    assert_eq!(
        t.iter().filter(|x| *x == "Luz sem interruptor").count(),
        2,
        "a luz de letra c não tem interruptor"
    );

    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        3000.0,
        0.0,
        None,
        &["a"],
    );
    let t = textos(&o, nivel);
    assert_eq!(
        t.iter().filter(|x| *x == "Luz sem interruptor").count(),
        2,
        "luz com letra de interruptor não avisa"
    );
}

#[test]
fn aviso_ponto_sem_eletroduto_olha_a_familia() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 1000.0, 0.0, None, &[]);
    let c = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 5000.0, 0.0, None, &[]);
    ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        0.0,
        1000.0,
        None,
        &[],
    );
    eletroduto(&mut o, a, b, EstadoDoEletroduto::Manual, 0.0);
    let ponto_avisado: Vec<_> = avisos(&o, nivel)
        .into_iter()
        .filter(|x| x.texto == "Ponto sem eletroduto")
        .map(|x| x.ponto)
        .collect();
    assert_eq!(
        ponto_avisado,
        vec![Some(c)],
        "só a luz sem eletroduto avisa; a tomada de Força não recebe aviso por luz"
    );
}

#[test]
fn aviso_eletroduto_que_nao_aparece_por_nivel_familia_ou_lugar() {
    let mut o = obra();
    let (sala, quarto, nivel) = (o.sala, o.quarto, o.nivel);
    let cima = o.cima;
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let superior = ponto(&mut o, TipoDePonto::LuzDeTeto, cima, 0.0, 0.0, None, &[]);
    let forca = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        quarto,
        1000.0,
        0.0,
        None,
        &[],
    );
    let b = ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        quarto,
        3000.0,
        0.0,
        None,
        &[],
    );
    let nivel_errado = eletroduto(&mut o, a, superior, EstadoDoEletroduto::Manual, 0.0);
    let familia_errada = eletroduto(&mut o, a, forca, EstadoDoEletroduto::Manual, 0.0);
    let lugar = ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        quarto,
        3000.0,
        0.0,
        None,
        &[],
    );
    let mesmo_lugar = eletroduto(&mut o, b, lugar, EstadoDoEletroduto::Manual, 0.0);
    let recusado = eletroduto(&mut o, a, b, EstadoDoEletroduto::Recusado, 0.0);
    let avisados: Vec<_> = avisos(&o, nivel)
        .into_iter()
        .filter(|x| x.texto == "Eletroduto que não aparece")
        .map(|x| x.eletroduto)
        .collect();
    assert!(avisados.contains(&Some(nivel_errado)), "níveis diferentes");
    assert!(
        avisados.contains(&Some(familia_errada)),
        "famílias diferentes"
    );
    assert!(
        avisados.contains(&Some(mesmo_lugar)),
        "pontos a menos de 1 mm"
    );
    assert!(
        !avisados.contains(&Some(recusado)),
        "apagado não aparece na lista"
    );
}

#[test]
fn avisos_nao_aparecem_em_a_definir() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let antes = o.s.linhas_a_definir().len();
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 1000.0, 0.0, None, &[]);
    eletroduto(&mut o, a, b, EstadoDoEletroduto::Recusado, 0.0);
    assert!(!textos(&o, nivel).is_empty(), "há avisos");
    assert_eq!(
        o.s.linhas_a_definir().len(),
        antes,
        "os avisos da elétrica não entram em A definir"
    );
}

#[test]
fn ponto_a_demolir_nao_conta_para_os_avisos() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto_com_fase(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        0.0,
        0.0,
        None,
        &[],
        Fase::Demolir,
    );
    assert!(!textos(&o, nivel).contains(&"Nível sem quadro".to_owned()));
}

// ---- Ligar pelo tipo (podem_ser_ligados), hidráulica e primeira letra ----

#[test]
fn ligar_dados_com_tv_e_quadro_com_dados_ou_quadro_valem() {
    let mut o = obra();
    let (sala, quarto) = (o.sala, o.quarto);
    let dados = ponto(&mut o, TipoDePonto::Dados, sala, 0.0, 0.0, None, &[]);
    let tv = ponto(&mut o, TipoDePonto::Tv, sala, 3000.0, 0.0, None, &[]);
    let quadro = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 6000.0, None, &[]);
    let quadro_2 = ponto(
        &mut o,
        TipoDePonto::Quadro,
        quarto,
        6000.0,
        6000.0,
        None,
        &[],
    );
    let dados_2 = ponto(
        &mut o,
        TipoDePonto::Dados,
        quarto,
        9000.0,
        6000.0,
        None,
        &[],
    );
    assert!(o.s.ligar_pontos(dados, tv).is_ok(), "dados com TV valem");
    assert!(
        o.s.ligar_pontos(quadro, dados_2).is_ok(),
        "quadro com dados vale"
    );
    assert!(
        o.s.ligar_pontos(quadro, quadro_2).is_ok(),
        "quadro com quadro vale"
    );
}

#[test]
fn ligar_tomada_com_dados_recusa_pelo_nome_do_tipo_na_forca() {
    let mut o = obra();
    let sala = o.sala;
    let tomada = ponto(&mut o, TipoDePonto::TomadaBaixa, sala, 0.0, 0.0, None, &[]);
    let dados = ponto(&mut o, TipoDePonto::Dados, sala, 1000.0, 0.0, None, &[]);
    assert_eq!(
        o.s.ligar_pontos(tomada, dados).unwrap_err(),
        "Tomada baixa e Dados não se ligam por eletroduto."
    );
}

#[test]
fn ligar_com_hidraulico_recusa_pelo_nome_do_tipo() {
    let mut o = obra();
    let sala = o.sala;
    let tomada = ponto(&mut o, TipoDePonto::TomadaBaixa, sala, 0.0, 0.0, None, &[]);
    let agua = ponto(&mut o, TipoDePonto::AguaFria, sala, 1000.0, 0.0, None, &[]);
    assert_eq!(
        o.s.ligar_pontos(tomada, agua).unwrap_err(),
        "Tomada baixa e Água fria não se ligam por eletroduto."
    );
}

#[test]
fn sugerir_hidraulica_devolve_erro_e_nao_diz_zero() {
    let mut o = obra();
    let nivel = o.nivel;
    assert_eq!(
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Hidraulica)
            .unwrap_err(),
        "Hidráulica não tem eletroduto."
    );
}

#[test]
fn aviso_da_luz_conta_so_a_primeira_letra() {
    // Luz "a, b" com interruptor só de "b": a primeira letra, a, não tem interruptor; e "b" não
    // tem luz, porque na luz ela é a segunda.
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto(&mut o, TipoDePonto::Quadro, sala, 9000.0, 0.0, None, &[]);
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        0.0,
        0.0,
        None,
        &["a", "b"],
    );
    ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        1000.0,
        0.0,
        None,
        &["b"],
    );
    let t = textos(&o, nivel);
    assert!(t.contains(&"Luz sem interruptor".to_owned()));
    assert!(t.contains(&"Interruptor sem luz ligada (tecla b)".to_owned()));

    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto(&mut o, TipoDePonto::Quadro, sala, 9000.0, 0.0, None, &[]);
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        0.0,
        0.0,
        None,
        &["a", "b"],
    );
    ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        1000.0,
        0.0,
        None,
        &["a"],
    );
    let t = textos(&o, nivel);
    assert!(
        !t.contains(&"Luz sem interruptor".to_owned()),
        "a primeira letra tem interruptor"
    );
    assert!(!t.iter().any(|x| x.contains("(tecla a)")));
}

// ---- Revisão do Opus: ligado, família, luz, Dados, flecha, mensagens e sessão ----

const SEM_ELETRODUTO: &str = "Ponto sem eletroduto";

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta { x, y }
}

/// Os pontos dos avisos com este texto, em ordem de Id.
fn pontos_do_aviso(o: &Obra, nivel: Id<Nivel>, texto: &str) -> Vec<Id<Ponto>> {
    let mut v: Vec<Id<Ponto>> = avisos(o, nivel)
        .into_iter()
        .filter(|a| a.texto == texto)
        .filter_map(|a| a.ponto)
        .collect();
    v.sort();
    v
}

/// Os eletrodutos `Sugerido` do projeto, em ordem de Id.
fn sugeridos(o: &Obra) -> Vec<Id<Eletroduto>> {
    o.s.projeto()
        .eletrodutos()
        .iter()
        .filter(|(_, e)| e.estado == EstadoDoEletroduto::Sugerido)
        .map(|(id, _)| id)
        .collect()
}

// Item 4: a família tem eletroduto se há um do nível, recusado incluído, com ponta da família.
#[test]
fn ponto_sem_eletroduto_conta_o_recusado_da_familia() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let l1 = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let l2 = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 6000.0, 0.0, None, &[]);
    let l3 = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 9000.0, 0.0, None, &[]);
    eletroduto(&mut o, l1, l2, EstadoDoEletroduto::Recusado, 0.0);
    let mut esperado = vec![l1, l2, l3];
    esperado.sort();
    assert_eq!(pontos_do_aviso(&o, nivel, SEM_ELETRODUTO), esperado);
}

// Item 4: quadro com quadro não conta para família nenhuma.
#[test]
fn quadro_com_quadro_nao_conta_para_familia_nenhuma() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let q1 = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 0.0, None, &[]);
    let q2 = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 6000.0, None, &[]);
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        3000.0,
        3000.0,
        None,
        &[],
    );
    eletroduto(&mut o, q1, q2, EstadoDoEletroduto::Manual, 0.0);
    assert!(pontos_do_aviso(&o, nivel, SEM_ELETRODUTO).is_empty());
}

// Item 5: "ligado" olha o próprio ponto ou a mesma família na mesma posição; quadro na posição conta.
#[test]
fn ligado_olha_so_a_mesma_familia_na_posicao_e_o_quadro() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let q = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 6000.0, None, &[]);
    let t1 = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        3000.0,
        0.0,
        None,
        &[],
    );
    ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        3000.0,
        0.0,
        None,
        &[],
    );
    let t3 = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        9000.0,
        0.0,
        None,
        &[],
    );
    ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        0.0,
        6000.0,
        None,
        &[],
    );
    let s = ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        9000.0,
        0.0,
        None,
        &["a"],
    );
    let lp = ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        12000.0,
        0.0,
        None,
        &["a"],
    );
    eletroduto(&mut o, q, t1, EstadoDoEletroduto::Manual, 0.0);
    eletroduto(&mut o, s, lp, EstadoDoEletroduto::Manual, 0.0);
    eletroduto(&mut o, q, s, EstadoDoEletroduto::Manual, 0.0);
    assert_eq!(pontos_do_aviso(&o, nivel, SEM_ELETRODUTO), vec![t3]);
}

// Item 6: um interruptor-luz só liga a luz se o interruptor tem outro eletroduto não recusado.
#[test]
fn luz_so_conta_ligada_se_o_interruptor_tem_outro_eletroduto() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let q = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 6000.0, None, &[]);
    let s1 = ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        0.0,
        0.0,
        None,
        &["a"],
    );
    let l1 = ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        3000.0,
        0.0,
        None,
        &["a"],
    );
    let s2 = ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        9000.0,
        0.0,
        None,
        &["b"],
    );
    let l2 = ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        12000.0,
        0.0,
        None,
        &["b"],
    );
    eletroduto(&mut o, q, l1, EstadoDoEletroduto::Recusado, 0.0);
    eletroduto(&mut o, s1, l1, EstadoDoEletroduto::Manual, 0.0);
    eletroduto(&mut o, q, s2, EstadoDoEletroduto::Manual, 0.0);
    eletroduto(&mut o, s2, l2, EstadoDoEletroduto::Manual, 0.0);
    assert_eq!(pontos_do_aviso(&o, nivel, SEM_ELETRODUTO), vec![l1]);
}

// Item 6: interruptor sem letra não recebe "Ponto sem eletroduto"; recebe o dele.
#[test]
fn interruptor_sem_letra_nao_recebe_ponto_sem_eletroduto() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let q = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 6000.0, None, &[]);
    let t = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        3000.0,
        0.0,
        None,
        &[],
    );
    let s0 = ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        9000.0,
        0.0,
        None,
        &[],
    );
    let l = ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        12000.0,
        0.0,
        None,
        &["a"],
    );
    eletroduto(&mut o, q, t, EstadoDoEletroduto::Manual, 0.0);
    eletroduto(&mut o, q, l, EstadoDoEletroduto::Manual, 0.0);
    assert!(pontos_do_aviso(&o, nivel, SEM_ELETRODUTO).is_empty());
    assert_eq!(
        pontos_do_aviso(&o, nivel, "Interruptor sem luz ligada"),
        vec![s0]
    );
}

// Item 7: a tomada que virou dados tira o quadro-tomada sugerido; Dados manual e recusado ficam.
#[test]
fn sugerir_forca_tira_o_sugerido_que_virou_dados_e_respeita_o_resto() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let q = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 0.0, None, &[]);
    let t = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        3000.0,
        0.0,
        None,
        &[],
    );
    let d = ponto(&mut o, TipoDePonto::Dados, sala, 6000.0, 0.0, None, &[]);
    let d2 = ponto(&mut o, TipoDePonto::Dados, sala, 9000.0, 0.0, None, &[]);
    let manual = eletroduto(&mut o, q, d, EstadoDoEletroduto::Manual, 0.0);
    let recusado = eletroduto(&mut o, q, d2, EstadoDoEletroduto::Recusado, 0.0);
    let r1 =
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Forca)
            .unwrap();
    assert_eq!(r1.sugeridos, 1);
    let sugerido = sugeridos(&o)[0];
    o.s.aplicar_propriedades_do_ponto(
        t,
        PropriedadesDoPonto {
            tipo: TipoDePonto::Dados,
            lugar: LugarDoPonto::NoPiso { x: 3000.0, y: 0.0 },
            altura: Some(1200.0),
            circuito: String::new(),
            observacao: String::new(),
            potencia_w: None,
            comandos: Vec::new(),
        },
    )
    .unwrap();
    let r2 =
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Forca)
            .unwrap();
    assert_eq!(r2.sugeridos, 0);
    assert!(o.s.projeto().eletrodutos().obter(sugerido).is_none());
    assert_eq!(estado(&o, manual), Some(EstadoDoEletroduto::Manual));
    assert_eq!(estado(&o, recusado), Some(EstadoDoEletroduto::Recusado));
}

// Item 8: hidráulica nunca tem eletroduto ligado (podem_ser_ligados), então o par aparece no aviso.
#[test]
fn eletroduto_entre_agua_fria_e_agua_fria_nao_aparece() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::AguaFria, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::AguaFria, sala, 3000.0, 0.0, None, &[]);
    let e = eletroduto(&mut o, a, b, EstadoDoEletroduto::Manual, 0.0);
    assert!(
        avisos(&o, nivel)
            .iter()
            .any(|x| { x.texto == "Eletroduto que não aparece" && x.eletroduto == Some(e) })
    );
}

// Item 8: a flecha igual se compara com ==: zero e menos zero são iguais e não criam passo.
#[test]
fn mudar_flecha_menos_zero_e_zero_sao_iguais() {
    let mut o = obra();
    let (sala, _) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let e = eletroduto(&mut o, a, b, EstadoDoEletroduto::Sugerido, 0.0);
    o.s.mudar_flecha_do_eletroduto(e, -0.0).unwrap();
    assert_eq!(estado(&o, e), Some(EstadoDoEletroduto::Sugerido));
}

// Item 9: cada comando diz a sua mensagem na barra.
#[test]
fn comandos_de_eletroduto_dizem_a_mensagem_da_barra() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let c = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 6000.0, 0.0, None, &[]);
    let d = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 9000.0, 0.0, None, &[]);
    let ab = o.s.ligar_pontos(a, b).unwrap();
    assert_eq!(o.s.mensagem(), "Eletroduto criado.");
    o.s.mudar_flecha_do_eletroduto(ab, 300.0).unwrap();
    assert_eq!(o.s.mensagem(), "Curva mudada.");
    o.s.mudar_percurso_dos_eletrodutos(&[ab], PercursoDoEletroduto::Parede)
        .unwrap();
    assert_eq!(o.s.mensagem(), "Percurso mudado.");
    let bc = o.s.ligar_pontos(b, c).unwrap();
    let cd = o.s.ligar_pontos(c, d).unwrap();
    o.s.apagar_eletrodutos(&[ab]).unwrap();
    assert_eq!(o.s.mensagem(), "1 eletroduto apagado.");
    o.s.apagar_eletrodutos(&[bc, cd]).unwrap();
    assert_eq!(o.s.mensagem(), "2 eletrodutos apagados.");
    assert_eq!(
        o.s.esquecer_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz),
        Ok(3)
    );
    assert_eq!(o.s.mensagem(), "3 apagados esquecidos.");
    assert_eq!(
        o.s.esquecer_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz),
        Ok(0)
    );
    assert_eq!(o.s.mensagem(), "Nada a esquecer.");
    let de = o.s.ligar_pontos(a, d).unwrap();
    o.s.apagar_eletrodutos(&[de]).unwrap();
    assert_eq!(
        o.s.esquecer_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz),
        Ok(1)
    );
    assert_eq!(o.s.mensagem(), "1 apagado esquecido.");
}

// Item 12: sugerir de novo tira o velho que mudou, mantém o igual com o mesmo Id, e um desfazer volta.
#[test]
fn sugerir_de_novo_tira_os_velhos_e_mantem_os_iguais_com_o_mesmo_id() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 0.0, None, &[]);
    let l1 = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    let velho = sugeridos(&o)[0];
    o.s.aplicar_propriedades_do_ponto(
        l1,
        PropriedadesDoPonto {
            tipo: TipoDePonto::LuzDeTeto,
            lugar: LugarDoPonto::NoPiso { x: 1000.0, y: 0.0 },
            altura: Some(1200.0),
            circuito: String::new(),
            observacao: String::new(),
            potencia_w: None,
            comandos: Vec::new(),
        },
    )
    .unwrap();
    o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    assert!(
        o.s.projeto().eletrodutos().obter(velho).is_none(),
        "o velho tem de sair"
    );
    let igual = sugeridos(&o)[0];
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        1000.0,
        3000.0,
        None,
        &[],
    );
    let antes = foto(&o);
    o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    assert!(
        o.s.projeto().eletrodutos().obter(igual).is_some(),
        "o igual mantém o Id"
    );
    assert_eq!(sugeridos(&o).len(), 2);
    o.s.desfazer();
    assert_eq!(foto(&o), antes);
}

// Item 13: sugerir em Luz não mexe em Força nem em outro nível.
#[test]
fn sugerir_luz_nao_mexe_em_forca_nem_em_outro_nivel() {
    let mut o = obra();
    let (sala, nivel, cima) = (o.sala, o.nivel, o.cima);
    let q = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 0.0, None, &[]);
    let t = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        6000.0,
        0.0,
        None,
        &[],
    );
    let forca = eletroduto(&mut o, q, t, EstadoDoEletroduto::Sugerido, 300.0);
    let qc = ponto(&mut o, TipoDePonto::Quadro, cima, 0.0, 0.0, None, &[]);
    let lc = ponto(&mut o, TipoDePonto::LuzDeTeto, cima, 3000.0, 0.0, None, &[]);
    let outro = eletroduto(&mut o, qc, lc, EstadoDoEletroduto::Sugerido, 450.0);
    o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    assert_eq!(estado(&o, forca), Some(EstadoDoEletroduto::Sugerido));
    assert_eq!(estado(&o, outro), Some(EstadoDoEletroduto::Sugerido));
}

// Item 13: todos os pares recusados deixam os pontos soltos e avisados.
#[test]
fn pares_todos_recusados_deixam_o_ponto_solto_e_avisam() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let q = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 0.0, None, &[]);
    let l1 = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let l2 = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 6000.0, 0.0, None, &[]);
    eletroduto(&mut o, q, l1, EstadoDoEletroduto::Recusado, 0.0);
    eletroduto(&mut o, q, l2, EstadoDoEletroduto::Recusado, 0.0);
    eletroduto(&mut o, l1, l2, EstadoDoEletroduto::Recusado, 0.0);
    let r =
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
            .unwrap();
    assert_eq!(r.sugeridos, 0);
    let mut esperado = vec![l1, l2];
    esperado.sort();
    assert_eq!(pontos_do_aviso(&o, nivel, SEM_ELETRODUTO), esperado);
}

// Item 13: desfazer de esquecer devolve o apagado.
#[test]
fn desfazer_de_esquecer_devolve_o_apagado() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let a = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 0.0, 0.0, None, &[]);
    let b = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let e = eletroduto(&mut o, a, b, EstadoDoEletroduto::Recusado, 0.0);
    assert_eq!(
        o.s.esquecer_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz),
        Ok(1)
    );
    assert_eq!(total(&o), 0);
    o.s.desfazer();
    assert_eq!(total(&o), 1);
    assert_eq!(estado(&o, e), Some(EstadoDoEletroduto::Recusado));
}

// Item 13: uma manual numa tomada sobreposta vale para a posição.
#[test]
fn manual_numa_tomada_sobreposta_vale_para_a_posicao() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let q = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 0.0, None, &[]);
    let t1 = ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        3000.0,
        0.0,
        None,
        &[],
    );
    ponto(
        &mut o,
        TipoDePonto::TomadaBaixa,
        sala,
        3000.0,
        0.0,
        None,
        &[],
    );
    eletroduto(&mut o, q, t1, EstadoDoEletroduto::Manual, 0.0);
    let r =
        o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Forca)
            .unwrap();
    assert_eq!(r.sugeridos, 0);
    assert_eq!(total(&o), 1);
}

// Item 13: interruptor a demolir fica de fora da sugestão de luz.
#[test]
fn interruptor_a_demolir_fica_de_fora() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let s = ponto_com_fase(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        0.0,
        0.0,
        None,
        &["a"],
        Fase::Demolir,
    );
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        3000.0,
        0.0,
        None,
        &["a"],
    );
    o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    assert!(
        o.s.projeto()
            .eletrodutos()
            .iter()
            .all(|(_, e)| e.a != s && e.b != s)
    );
}

// Item 13: ponto sobreposto a outro já ligado (mesma família) não recebe aviso.
#[test]
fn ponto_sobreposto_ja_ligado_nao_recebe_aviso() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    let q = ponto(&mut o, TipoDePonto::Quadro, sala, 0.0, 6000.0, None, &[]);
    let l1 = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    let l2 = ponto(&mut o, TipoDePonto::LuzDeTeto, sala, 3000.0, 0.0, None, &[]);
    eletroduto(&mut o, q, l1, EstadoDoEletroduto::Manual, 0.0);
    assert!(!pontos_do_aviso(&o, nivel, SEM_ELETRODUTO).contains(&l2));
}

// Item 3: sem nível (pontos em parede de um projeto sem nível): sugere, esquece e avisa com `None`.

fn ponto_na_parede(
    s: &mut Sessao,
    parede: Id<Parede>,
    tipo: TipoDePonto,
    posicao: f64,
) -> Id<Ponto> {
    s.aplicar_no_projeto(|pr| {
        pr.transacao("ponto", |tx| {
            Ok::<_, Erro>(tx.inserir(Ponto {
                tipo,
                apoio: ApoioDoPonto::Parede {
                    parede,
                    posicao,
                    lado_referencia: true,
                },
                altura: Some(1200.0),
                cano: vec![],
                potencia_w: None,
                comandos: vec![],
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
    })
    .unwrap()
}

#[test]
fn projeto_sem_nivel_sugere_esquece_e_avisa() {
    let mut projeto = Projeto::novo("Sem nível");
    let (parede, _) = projeto
        .transacao("parede", |tx| {
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: Vec::new(),
                codigo: 1,
            });
            Ok::<_, Erro>(tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: pt(0.0, 0.0),
                fim: pt(10_000.0, 0.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
                material_face_esquerda: None,
                material_face_direita: None,
            }))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    ponto_na_parede(&mut s, parede, TipoDePonto::Quadro, 1000.0);
    let l1 = ponto_na_parede(&mut s, parede, TipoDePonto::LuzDeParede, 3000.0);
    let l2 = ponto_na_parede(&mut s, parede, TipoDePonto::LuzDeParede, 6000.0);
    let r = s.sugerir_eletrodutos(None, FamiliaDoPonto::Luz).unwrap();
    assert_eq!(r.sugeridos, 2);
    let um = s
        .projeto()
        .eletrodutos()
        .iter()
        .map(|(id, _)| id)
        .min()
        .unwrap();
    s.apagar_eletrodutos(&[um]).unwrap();
    assert_eq!(
        s.esquecer_eletrodutos_apagados(None, FamiliaDoPonto::Luz),
        Ok(1)
    );
    let avisos = avisos_da_eletrica(s.projeto(), None);
    assert!(
        avisos
            .iter()
            .any(|a| a.texto == "Luz sem interruptor" && a.ponto == Some(l1))
    );
    assert!(
        avisos
            .iter()
            .any(|a| a.texto == "Luz sem interruptor" && a.ponto == Some(l2))
    );
}

// Acerto 2: sem quadro no nível, o interruptor ligado à luz conta para a luz: nenhum aviso.
#[test]
fn sem_quadro_o_interruptor_ligado_a_luz_conta_para_ela() {
    let mut o = obra();
    let (sala, nivel) = (o.sala, o.nivel);
    ponto(
        &mut o,
        TipoDePonto::Interruptor,
        sala,
        0.0,
        0.0,
        None,
        &["a"],
    );
    ponto(
        &mut o,
        TipoDePonto::LuzDeTeto,
        sala,
        3000.0,
        0.0,
        None,
        &["a"],
    );
    o.s.sugerir_eletrodutos(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    assert_eq!(total(&o), 1);
    assert!(pontos_do_aviso(&o, nivel, SEM_ELETRODUTO).is_empty());
}

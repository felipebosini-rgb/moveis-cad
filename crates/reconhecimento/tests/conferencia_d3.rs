//! I3 (briefing PR 3b): a conferência aplica escadas e pavimentos aceitos, lista a origem dos
//! itens e permite editar pavimentos, virar o sentido de porta e pular para a próxima dúvida.

use std::collections::BTreeMap;

use modelo::{
    CaminhoDaEscada, Documento2D, ETIQUETA_A_DEFINIR_COTA, ETIQUETA_A_DEFINIR_NIVEL,
    ETIQUETA_A_DEFINIR_PATAMAR, LadoPorta, PontoPlanta, Projeto, SentidoAbertura, TipoAbertura,
    TipoDeEscada,
};
use reconhecimento::{
    AberturaProposta, CategoriaItem, Certeza, CodigoDeMotivo, EscadaProposta,
    EstadoConferenciaPlanta, EstadoItem, NivelProposto, Origem, OrigemValor, PavimentoProposto,
    PerfilDeReconhecimento, elevacoes_dos_pavimentos,
};

fn origem(regra: &str) -> Origem {
    Origem {
        entidades: Vec::new(),
        regra: regra.to_string(),
    }
}

fn nivel(nome: &str, cota: f64) -> NivelProposto {
    NivelProposto {
        nome: nome.to_string(),
        cota,
        pe_direito: 2800.0,
        origem: origem("COM-04"),
        certeza: Certeza::Certo,
        motivos: Vec::new(),
        origem_dos_valores: BTreeMap::new(),
    }
}

fn pavimento(nome: &str, ordem: i32, elevacao: Option<f64>) -> PavimentoProposto {
    PavimentoProposto {
        nome: nome.to_string(),
        ordem,
        elevacao,
        deslocamento_alinhamento: PontoPlanta::novo(0.0, 0.0),
        contorno: Vec::new(),
        origem: origem("PAV-01"),
        certeza: Certeza::Duvida,
        motivos: vec![CodigoDeMotivo::PavimentoAConfirmar],
    }
}

fn escada_reta(nivel_saida: usize, nivel_chegada: Option<usize>) -> EscadaProposta {
    EscadaProposta {
        caminho: CaminhoDaEscada::Reta {
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(3000.0, 0.0),
        },
        largura: 1000.0,
        degraus: 12,
        tipo: TipoDeEscada::Escada,
        nivel_saida,
        nivel_chegada,
        origem: origem("ESC-01"),
        certeza: Certeza::Duvida,
        motivos: vec![CodigoDeMotivo::NivelDeChegadaDesconhecido],
        origem_dos_valores: BTreeMap::new(),
    }
}

/// Estado com dois pavimentos aceitos (Térreo ordem 0 e Superior ordem 1, sem elevação) e uma
/// escada de 0 para 1 aceita. Os dados vêm direto da proposta, sem desenho.
fn casa_com_escada() -> EstadoConferenciaPlanta {
    let mut e = EstadoConferenciaPlanta::novo(
        Documento2D::novo(),
        PerfilDeReconhecimento::padrao(),
        "Casa",
    );
    e.proposta.niveis = vec![nivel("Térreo", 0.0)];
    e.proposta.pavimentos = vec![pavimento("Térreo", 0, None), pavimento("Superior", 1, None)];
    e.estado_pavimentos = vec![EstadoItem::Aceito, EstadoItem::Aceito];
    e.proposta.escadas = vec![escada_reta(0, Some(1))];
    e.estado_escadas = vec![EstadoItem::Aceito];
    e
}

fn nome_da_etiqueta(projeto: &Projeto, id: modelo::Id<modelo::Etiqueta>) -> String {
    projeto
        .etiquetas()
        .obter(id)
        .map(|x| x.nome.clone())
        .unwrap_or_default()
}

/// I3: escada aceita entra no projeto ligando o Térreo ao Superior. O nível de chegada do perfil
/// (elevação não lida do desenho) vira "A DEFINIR" e a escada herda a marca de nível.
#[test]
fn escada_aceita_entra_no_projeto_com_nivel_de_chegada_a_definir() {
    let e = casa_com_escada();
    let mut projeto = Projeto::novo("Teste D3");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");

    assert_eq!(resumo.escadas_criadas.len(), 1, "a escada aceita entra");
    assert!(resumo.escadas_recusadas.is_empty());
    assert_eq!(projeto.escadas().len(), 1);
    assert_eq!(
        projeto.niveis().len(),
        2,
        "Térreo e Superior, sem Nível duplicado"
    );

    let (_, escada) = projeto.escadas().iter().next().expect("escada");
    let saida = projeto.niveis().obter(escada.nivel_saida).expect("saída");
    let chegada = projeto
        .niveis()
        .obter(escada.nivel_chegada)
        .expect("chegada");
    assert_eq!(saida.nome, "Térreo");
    assert_eq!(chegada.nome, "Superior");
    assert_eq!(
        chegada.elevacao, e.perfil.pe_direito_mm,
        "sobe um pé-direito do perfil"
    );

    let etiquetas: Vec<String> = escada
        .etiquetas
        .iter()
        .map(|id| nome_da_etiqueta(&projeto, *id))
        .collect();
    assert!(
        etiquetas.contains(&ETIQUETA_A_DEFINIR_NIVEL.to_string()),
        "{etiquetas:?}"
    );
    assert!(
        !etiquetas.contains(&ETIQUETA_A_DEFINIR_PATAMAR.to_string()),
        "escada reta não tem patamar"
    );
}

/// I3: pavimento aceito vira `Nivel` com a cota "A DEFINIR" e o pé-direito do perfil marcado.
#[test]
fn pavimento_aceito_vira_nivel_com_cota_a_definir() {
    let mut e = casa_com_escada();
    e.proposta.escadas.clear();
    e.estado_escadas.clear();
    let mut projeto = Projeto::novo("Teste D3");
    let (_, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");

    let superior = projeto
        .niveis()
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.nome == "Superior")
        .expect("nível do superior");
    assert_eq!(superior.elevacao, 2800.0);
    let etiquetas: Vec<String> = superior
        .etiquetas
        .iter()
        .map(|id| nome_da_etiqueta(&projeto, *id))
        .collect();
    assert!(
        etiquetas.contains(&ETIQUETA_A_DEFINIR_COTA.to_string()),
        "{etiquetas:?}"
    );
}

/// I3: confirmar a elevação (editar o pavimento) tira a marca da cota; a ordem confirmada vale.
#[test]
fn pavimento_com_elevacao_confirmada_nao_leva_a_marca_de_cota() {
    let mut e = casa_com_escada();
    e.proposta.escadas.clear();
    e.estado_escadas.clear();
    e.editar_pavimento(1, "Superior", 1, Some(3000.0));
    let mut projeto = Projeto::novo("Teste D3");
    let (_, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");

    let superior = projeto
        .niveis()
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.nome == "Superior")
        .expect("nível do superior");
    assert_eq!(superior.elevacao, 3000.0);
    let etiquetas: Vec<String> = superior
        .etiquetas
        .iter()
        .map(|id| nome_da_etiqueta(&projeto, *id))
        .collect();
    assert!(
        !etiquetas.contains(&ETIQUETA_A_DEFINIR_COTA.to_string()),
        "{etiquetas:?}"
    );
}

/// I3: escada sem pavimento acima da saída (a saída é o de cima, sem chegada) não entra; fica listada
/// como recusada e não quebra a transação. Com um pavimento acima pela ordem, a chegada é ele (N5).
#[test]
fn escada_sem_pavimento_acima_fica_de_fora() {
    let mut e = casa_com_escada();
    e.proposta.escadas = vec![escada_reta(1, None)];
    let mut projeto = Projeto::novo("Teste D3");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");
    assert!(resumo.escadas_criadas.is_empty());
    assert_eq!(resumo.escadas_recusadas, vec![0]);
    assert_eq!(projeto.escadas().len(), 0);
}

/// I3: escada que chega a um pavimento rejeitado não entra.
#[test]
fn escada_para_pavimento_rejeitado_fica_de_fora() {
    let mut e = casa_com_escada();
    e.estado_pavimentos[1] = EstadoItem::Rejeitado;
    let mut projeto = Projeto::novo("Teste D3");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");
    assert_eq!(resumo.escadas_recusadas, vec![0]);
    assert_eq!(projeto.escadas().len(), 0);
}

/// I3: escada que sobe para um nível abaixo do de saída (chegada no subsolo) não entra.
#[test]
fn escada_que_nao_sobe_fica_de_fora() {
    let mut e = casa_com_escada();
    e.proposta.pavimentos = vec![pavimento("Térreo", 0, None), pavimento("Subsolo", -1, None)];
    e.estado_pavimentos = vec![EstadoItem::Aceito, EstadoItem::Aceito];
    let mut projeto = Projeto::novo("Teste D3");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");
    assert_eq!(resumo.escadas_recusadas, vec![0]);
    assert_eq!(projeto.escadas().len(), 0);
}

/// I3: escada em L com o patamar vindo do perfil sai com a marca "A DEFINIR: patamar".
#[test]
fn escada_em_l_marca_o_patamar_do_perfil() {
    let mut e = casa_com_escada();
    e.proposta.escadas = vec![EscadaProposta {
        caminho: CaminhoDaEscada::EmL {
            inicio: PontoPlanta::novo(0.0, 0.0),
            canto: PontoPlanta::novo(2000.0, 0.0),
            fim: PontoPlanta::novo(2000.0, 2000.0),
            patamar: 1000.0,
        },
        origem_dos_valores: BTreeMap::from([("patamar".to_string(), OrigemValor::Perfil)]),
        ..escada_reta(0, Some(1))
    }];
    let mut projeto = Projeto::novo("Teste D3");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");
    assert_eq!(resumo.escadas_criadas.len(), 1);
    let (_, escada) = projeto.escadas().iter().next().expect("escada");
    let etiquetas: Vec<String> = escada
        .etiquetas
        .iter()
        .map(|id| nome_da_etiqueta(&projeto, *id))
        .collect();
    assert!(
        etiquetas.contains(&ETIQUETA_A_DEFINIR_PATAMAR.to_string()),
        "{etiquetas:?}"
    );
}

/// I3: a conta das elevações sobe a partir do Térreo e desce para o subsolo, com a marca só onde
/// a elevação não veio do desenho.
#[test]
fn elevacoes_dos_pavimentos_sobem_e_descem_do_terreo() {
    let res = elevacoes_dos_pavimentos(
        &[
            (1, None),
            (-1, None),
            (2, None),
            (0, None),
            (3, Some(9000.0)),
        ],
        0.0,
        2800.0,
    );
    assert_eq!(res[0], (2800.0, true));
    assert_eq!(res[1], (-2800.0, true));
    assert_eq!(res[2], (5600.0, true));
    assert_eq!(res[3], (0.0, false));
    assert_eq!(res[4], (9000.0, false), "elevação confirmada não muda");
}

/// I3: "Próxima dúvida" percorre escadas e pavimentos pendentes na ordem da tela e dá a volta.
#[test]
fn proxima_duvida_percorre_as_categorias_e_da_a_volta() {
    let mut e = casa_com_escada();
    e.proposta.escadas = vec![escada_reta(0, Some(1)), escada_reta(0, Some(1))];
    e.estado_escadas = vec![EstadoItem::Pendente, EstadoItem::Aceito];
    e.estado_pavimentos = vec![EstadoItem::Aceito, EstadoItem::Pendente];

    assert_eq!(e.proxima_duvida(None), Some((CategoriaItem::Escada, 0)));
    assert_eq!(
        e.proxima_duvida(Some((CategoriaItem::Escada, 0))),
        Some((CategoriaItem::Pavimento, 1))
    );
    assert_eq!(
        e.proxima_duvida(Some((CategoriaItem::Pavimento, 1))),
        Some((CategoriaItem::Escada, 0)),
        "dá a volta no fim da lista"
    );

    e.definir_estado(CategoriaItem::Escada, 0, EstadoItem::Aceito);
    e.definir_estado(CategoriaItem::Pavimento, 1, EstadoItem::Aceito);
    assert_eq!(e.proxima_duvida(None), None, "sem dúvidas, não há próxima");
}

/// I3: editar um pavimento confirma o nome, a ordem e a elevação e aceita o item.
#[test]
fn editar_pavimento_aceita_o_item() {
    let mut e = casa_com_escada();
    e.estado_pavimentos = vec![EstadoItem::Pendente, EstadoItem::Pendente];
    e.editar_pavimento(0, "Térreo", 0, Some(-50.0));
    assert_eq!(e.estado_pavimentos[0], EstadoItem::Aceito);
    assert_eq!(e.proposta.pavimentos[0].elevacao, Some(-50.0));
    assert_eq!(
        e.estado_pavimentos[1],
        EstadoItem::Pendente,
        "só o editado muda"
    );
}

/// I3: virar o sentido da porta inverte o lado para onde ela abre e não mexe no resto.
#[test]
fn inverter_abertura_vira_o_sentido_da_porta() {
    let mut e = casa_com_escada();
    e.proposta.aberturas = vec![AberturaProposta {
        parede: 0,
        tipo: TipoAbertura::Porta,
        posicao: 100.0,
        largura: 800.0,
        altura: 2100.0,
        peitoril: 0.0,
        sentido: Some(SentidoAbertura {
            dobradica: LadoPorta::Esquerda,
            abre_para_referencia: true,
        }),
        fase: modelo::Fase::Existente,
        origem: origem("ABE-02"),
        certeza: Certeza::Duvida,
        motivos: Vec::new(),
        origem_dos_valores: BTreeMap::new(),
    }];
    e.estado_aberturas = vec![EstadoItem::Pendente];
    assert!(e.inverter_abertura(0));
    let s = e.proposta.aberturas[0].sentido.expect("sentido");
    assert!(!s.abre_para_referencia);
    assert_eq!(s.dobradica, LadoPorta::Esquerda);
    assert_eq!(
        e.estado_aberturas[0],
        EstadoItem::Pendente,
        "virar não aceita sozinho"
    );
}

/// I3: a origem da informação aparece com o selo da tela ("do desenho", "do texto", "padrão do
/// escritório").
#[test]
fn origem_do_valor_tem_selo_da_tela() {
    assert_eq!(OrigemValor::Geometria.selo(), "do desenho");
    assert_eq!(OrigemValor::TextoDoDwg.selo(), "do texto");
    assert_eq!(OrigemValor::Perfil.selo(), "padrão do escritório");
    assert_eq!(OrigemValor::Usuario.selo(), "editado na conferência");
}

/// I3: cada motivo tem uma explicação curta para a tela.
#[test]
fn motivo_tem_descricao_para_a_tela() {
    assert!(
        CodigoDeMotivo::NivelDeChegadaDesconhecido
            .descricao()
            .contains("chegada")
    );
    assert!(!CodigoDeMotivo::EscadaComPatamar.descricao().is_empty());
}

/// M12: a aplicação sobre um projeto que já tem conteúdo deixa só o que foi aceito, e o desfazer
/// volta o projeto ao mesmo JSON, byte a byte.
#[test]
fn aplicar_em_projeto_com_conteudo_e_desfazer_voltam_o_mesmo_json() {
    let mut projeto = Projeto::novo("Teste D3 M12");
    let mut historico = modelo::Historico::novo(50);

    let primeira = casa_com_escada();
    let mut primeira = primeira;
    primeira.proposta.escadas.clear();
    primeira.estado_escadas.clear();
    let (_, registro) = primeira
        .aplicar_no_projeto(&mut projeto)
        .expect("primeira planta");
    historico.registrar(registro);
    let antes = serde_json::to_string(&projeto).expect("json antes");

    let segunda = casa_com_escada();
    let (resumo, registro) = segunda
        .aplicar_no_projeto(&mut projeto)
        .expect("segunda planta");
    historico.registrar(registro);
    assert_eq!(
        resumo.escadas_criadas.len(),
        1,
        "a escada entra sobre o conteúdo anterior"
    );
    assert_ne!(serde_json::to_string(&projeto).expect("json depois"), antes);

    historico.desfazer(&mut projeto).expect("desfazer");
    assert_eq!(
        serde_json::to_string(&projeto).expect("json desfeito"),
        antes,
        "o desfazer volta ao JSON de antes da segunda planta"
    );
}

fn parede_proposta(inicio: (f64, f64), fim: (f64, f64)) -> reconhecimento::ParedeProposta {
    reconhecimento::ParedeProposta {
        inicio: PontoPlanta::novo(inicio.0, inicio.1),
        fim: PontoPlanta::novo(fim.0, fim.1),
        espessura: 150.0,
        altura: 2800.0,
        lado_referencia: modelo::LadoReferencia::Centro,
        fase: modelo::Fase::Existente,
        origem: origem("PAR-01"),
        certeza: Certeza::Certo,
        motivos: Vec::new(),
        origem_dos_valores: BTreeMap::new(),
    }
}

/// Caixa retangular de 3 m de altura, de `x0` a `x1`, usada como contorno de um pavimento.
fn caixa_do_pavimento(x0: f64, x1: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(x0, 0.0),
        PontoPlanta::novo(x1, 0.0),
        PontoPlanta::novo(x1, 3000.0),
        PontoPlanta::novo(x0, 3000.0),
    ]
}

/// A2: sem Térreo, o pavimento de menor ordem é o próprio nível base (não cria nível novo). Cada
/// ilha vai para o nível do seu pavimento, com as paredes transladadas pelo alinhamento.
#[test]
fn a2_pavimento_de_menor_ordem_e_o_nivel_base_e_as_ilhas_vao_para_o_seu_nivel() {
    let mut e = EstadoConferenciaPlanta::novo(
        Documento2D::novo(),
        PerfilDeReconhecimento::padrao(),
        "Casa",
    );
    e.proposta.niveis = vec![nivel("Térreo", 0.0)];
    let mut primeiro = pavimento("Pavimento 1", 1, None);
    primeiro.contorno = caixa_do_pavimento(0.0, 4000.0);
    let mut segundo = pavimento("Pavimento 2", 2, None);
    segundo.contorno = caixa_do_pavimento(10000.0, 14000.0);
    segundo.deslocamento_alinhamento = PontoPlanta::novo(-10000.0, 0.0);
    e.proposta.pavimentos = vec![primeiro, segundo];
    e.estado_pavimentos = vec![EstadoItem::Aceito, EstadoItem::Aceito];
    e.proposta.paredes = vec![
        parede_proposta((0.0, 0.0), (4000.0, 0.0)),
        parede_proposta((10000.0, 0.0), (14000.0, 0.0)),
    ];
    e.estado_paredes = vec![EstadoItem::Aceito, EstadoItem::Aceito];

    let mut projeto = Projeto::novo("Teste A2");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");

    assert_eq!(
        resumo.niveis_criados.len(),
        1,
        "só o Pavimento 2 é nível novo"
    );
    assert_eq!(
        projeto.niveis().len(),
        2,
        "base e Pavimento 2, sem nível vazio"
    );
    let base = projeto.niveis().obter(resumo.nivel).expect("base");
    assert_eq!(base.nome, "Pavimento 1", "o de menor ordem é o base");
    let da_base = projeto
        .paredes()
        .obter(resumo.paredes_criadas[0])
        .expect("parede da base");
    assert_eq!(da_base.nivel, Some(resumo.nivel));
    let do_segundo = projeto
        .paredes()
        .obter(resumo.paredes_criadas[1])
        .expect("parede do segundo");
    assert_eq!(do_segundo.nivel, Some(resumo.niveis_criados[0]));
    assert_eq!(
        (do_segundo.inicio.x, do_segundo.fim.x),
        (0.0, 4000.0),
        "transladada para o quadro do base"
    );
}

/// A2: a elevação do pavimento de menor ordem é a do próprio base quando não há Térreo.
#[test]
fn a2_elevacoes_sem_terreo_partem_do_pavimento_de_menor_ordem() {
    let res = elevacoes_dos_pavimentos(&[(1, None), (2, None)], 0.0, 2800.0);
    assert_eq!(res, vec![(0.0, false), (2800.0, true)]);
}

/// N4: as elevações empilham só sobre os pavimentos aceitos (e o base). Um pavimento rejeitado no
/// meio não conta: o de cima fica um pé-direito acima do base, e não dois.
#[test]
fn n4_pavimento_rejeitado_no_meio_nao_conta_na_elevacao_do_de_cima() {
    let mut e = casa_com_escada();
    e.proposta.escadas.clear();
    e.estado_escadas.clear();
    e.proposta.pavimentos = vec![
        pavimento("Térreo", 0, None),
        pavimento("Falso", 1, None),
        pavimento("Cima", 2, None),
    ];
    e.estado_pavimentos = vec![
        EstadoItem::Aceito,
        EstadoItem::Rejeitado,
        EstadoItem::Aceito,
    ];
    let mut projeto = Projeto::novo("Teste N4");
    e.aplicar_no_projeto(&mut projeto).expect("aplica");
    let cima = projeto
        .niveis()
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.nome == "Cima")
        .expect("nível de cima");
    assert_eq!(
        cima.elevacao, 2800.0,
        "um pé-direito acima do base: o pavimento rejeitado não sobe o de cima"
    );
}

/// B5: a elevação confirmada (ou lida do texto) do Térreo vale para o base, e o de cima conta a
/// partir dela.
#[test]
fn b5_elevacao_do_terreo_e_respeitada_e_o_de_cima_conta_a_partir_dela() {
    let mut e = casa_com_escada();
    e.proposta.escadas.clear();
    e.estado_escadas.clear();
    e.editar_pavimento(0, "Térreo", 0, Some(150.0));
    let mut projeto = Projeto::novo("Teste B5");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");
    let base = projeto.niveis().obter(resumo.nivel).expect("base");
    assert_eq!(base.elevacao, 150.0);
    assert!(!projeto.campo_a_definir(&base.etiquetas, ETIQUETA_A_DEFINIR_COTA));
    let superior = projeto
        .niveis()
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.nome == "Superior")
        .expect("superior");
    assert_eq!(superior.elevacao, 2950.0);
}

/// B5: a escada sobe para o pavimento logo acima do de saída pela ordem que a pessoa confirmou.
#[test]
fn b5_escada_acompanha_a_ordem_confirmada_na_tela() {
    let mut e = casa_com_escada();
    e.proposta.pavimentos = vec![
        pavimento("Térreo", 0, None),
        pavimento("A", 1, None),
        pavimento("B", 2, None),
    ];
    e.estado_pavimentos = vec![EstadoItem::Aceito; 3];
    e.proposta.escadas = vec![escada_reta(0, Some(1))];
    e.estado_escadas = vec![EstadoItem::Aceito];
    // A pessoa inverte A e B na tela: B passa a ser o pavimento logo acima do Térreo.
    e.editar_pavimento(1, "A", 2, None);
    e.editar_pavimento(2, "B", 1, None);
    let mut projeto = Projeto::novo("Teste B5 escada");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");
    assert_eq!(resumo.escadas_criadas.len(), 1);
    let (_, escada) = projeto.escadas().iter().next().expect("escada");
    let chegada = projeto
        .niveis()
        .obter(escada.nivel_chegada)
        .expect("chegada");
    assert_eq!(chegada.nome, "B");
}

/// N5: a chegada vem da ordem confirmada mesmo quando o reconhecimento não achou uma: o pavimento
/// logo acima da saída é o de chegada, e a escada entra.
#[test]
fn n5_escada_sem_chegada_achada_pega_o_pavimento_logo_acima_pela_ordem() {
    let mut e = casa_com_escada();
    e.proposta.pavimentos = vec![pavimento("Térreo", 0, None), pavimento("A", 1, None)];
    e.estado_pavimentos = vec![EstadoItem::Aceito; 2];
    e.proposta.escadas = vec![escada_reta(0, None)];
    e.estado_escadas = vec![EstadoItem::Aceito];
    let mut projeto = Projeto::novo("Teste N5");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");
    assert_eq!(resumo.escadas_criadas.len(), 1, "a escada entra");
    let (_, escada) = projeto.escadas().iter().next().expect("escada");
    let chegada = projeto
        .niveis()
        .obter(escada.nivel_chegada)
        .expect("chegada");
    assert_eq!(chegada.nome, "A");
}

/// B1: escada aceita que a aplicação não leva (sem pavimento acima da saída) volta a dúvida antes de
/// aplicar, para continuar visível na lista em vez de sumir com a tela.
#[test]
fn b1_escada_recusada_volta_a_duvida_e_fica_na_lista() {
    let mut e = casa_com_escada();
    e.proposta.escadas = vec![escada_reta(1, None)];
    assert_eq!(e.escadas_recusadas_ao_aplicar(), vec![0]);
    assert_eq!(e.devolver_escadas_recusadas_a_duvida(), vec![0]);
    assert_eq!(
        e.estado(CategoriaItem::Escada, 0),
        Some(EstadoItem::Pendente)
    );
    assert_eq!(e.total_duvidas_pendentes(), 1);
    // Uma escada que entra não é tocada.
    e.proposta.escadas = vec![escada_reta(0, Some(1))];
    e.definir_estado(CategoriaItem::Escada, 0, EstadoItem::Aceito);
    assert!(e.devolver_escadas_recusadas_a_duvida().is_empty());
    assert_eq!(e.estado(CategoriaItem::Escada, 0), Some(EstadoItem::Aceito));
}

/// N6: o ensaio das escadas recusadas não depende da referência do DWG. Com ou sem ela, a lista é a
/// mesma que a aplicação real dá, e o ensaio não precisa copiar o desenho de referência.
#[test]
fn n6_ensaio_das_escadas_nao_depende_da_referencia() {
    let mut e = casa_com_escada();
    e.proposta.escadas = vec![escada_reta(1, None)];
    e.manter_referencia_dwg = true;
    let com_referencia = e.escadas_recusadas_ao_aplicar();
    e.manter_referencia_dwg = false;
    let sem_referencia = e.escadas_recusadas_ao_aplicar();
    assert_eq!(com_referencia, vec![0]);
    assert_eq!(sem_referencia, com_referencia);
    let mut projeto = Projeto::novo("N6");
    let (resumo, _) = e.aplicar_no_projeto(&mut projeto).expect("aplica");
    assert_eq!(resumo.escadas_recusadas, sem_referencia);
}

/// N6: o ensaio não chama a função que copia a referência, nem com a referência pedida pela
/// aplicação (`manter_referencia_dwg`). Com a cópia no ensaio, a chamada aparece aqui.
#[test]
fn n6_ensaio_das_escadas_nao_copia_a_referencia() {
    let mut e = casa_com_escada();
    e.proposta.escadas = vec![escada_reta(1, None)];
    e.manter_referencia_dwg = true;
    let copias = std::cell::Cell::new(0);
    let recusadas = e.escadas_recusadas_ao_aplicar_com(|original| {
        copias.set(copias.get() + 1);
        original.clone()
    });
    assert_eq!(recusadas, vec![0]);
    assert_eq!(copias.get(), 0, "o ensaio copiou o desenho de referência");
}

/// B4: reclassificar uma camada cancelada para a conta e não muda o perfil nem a conferência.
#[test]
fn b4_reclassificar_cancelado_para_a_conta_e_nao_muda_nada() {
    use std::sync::atomic::AtomicBool;
    let mut e = casa_com_escada();
    let perfil_antes = e.perfil.clone();
    let proposta_antes = e.proposta.clone();
    let parar = AtomicBool::new(true);
    assert!(!e.alterar_classe_camada_cancelavel(
        "CAMADA",
        reconhecimento::ClasseCamada::Ignorar,
        &parar
    ));
    assert_eq!(e.perfil, perfil_antes);
    assert_eq!(e.proposta, proposta_antes);
    // Sem o sinal, a mesma troca vai até o fim e grava a classe nova.
    let seguir = AtomicBool::new(false);
    assert!(e.alterar_classe_camada_cancelavel(
        "CAMADA",
        reconhecimento::ClasseCamada::Ignorar,
        &seguir
    ));
    assert!(e.perfil.camadas_ignorar.iter().any(|c| c == "CAMADA"));
}

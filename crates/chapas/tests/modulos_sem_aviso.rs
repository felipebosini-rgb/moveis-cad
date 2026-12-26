//! A conta de `largura_sem_aviso` contra o motor: com os pontos de partida e a chapa de 18 mm,
//! a largura que a conta dá gera sem aviso de porta nem de prateleira, e um pouco mais que ela
//! dispara o aviso certo. A conta pode pedir um módulo a mais, nunca a menos.

mod comum;

use chapas::limites::largura_sem_aviso;
use chapas::pontos_de_partida::{FerragensPartida, MateriaisPartida, balcao, balcao_de_pia, torre};
use chapas::verificacao::{Codigo, Nivel};
use chapas::{IdsSequenciais, recalcular_movel, verificar};
use comum::*;
use modelo::*;

/// Um ponto de partida com a conta que o motor precisa para a largura sem aviso.
struct Linha {
    nome: &'static str,
    ponto: fn(&MateriaisPartida, &FerragensPartida) -> Receita,
    /// Quantas folhas de porta o ponto de partida tem.
    folhas: Option<u32>,
    /// Se o ponto de partida tem prateleira.
    prateleira: bool,
    /// A largura que a conta do motor dá (conferida no teste, não repetida aqui como conta).
    sem_aviso_esperada: i32,
    /// Largura digitada logo acima da sem aviso, e o aviso que ela dispara.
    acima: i32,
    aviso: Codigo,
}

const LINHAS: [Linha; 3] = [
    Linha {
        nome: "balcão (par de portas, prateleira)",
        ponto: balcao,
        folhas: Some(2),
        prateleira: true,
        sem_aviso_esperada: 1036,
        acima: 1039,
        aviso: Codigo::PrateleiraComVaoGrande,
    },
    Linha {
        nome: "balcão de pia (par de portas)",
        ponto: balcao_de_pia,
        folhas: Some(2),
        prateleira: false,
        sem_aviso_esperada: 1200,
        acima: 1207,
        aviso: Codigo::PortaLarga,
    },
    Linha {
        nome: "torre (1 porta, prateleiras)",
        ponto: torre,
        folhas: Some(1),
        prateleira: true,
        sem_aviso_esperada: 600,
        acima: 604,
        aviso: Codigo::PortaLarga,
    },
];

/// Pontos de partida com a caixa de 18 mm (o material MDF de 18 é a caixa).
fn materiais_18() -> MateriaisPartida {
    MateriaisPartida {
        caixa: id(MDF18),
        fundo: id(MDF6),
        frente: id(MDF18),
        fita_caixa: Some(id(FITA)),
        fita_frente: Some(id(FITA)),
    }
}

/// O mesmo ponto de partida com a caixa com essa largura.
fn com_largura(receita: &Receita, largura: Medida) -> Receita {
    let mut r = receita.clone();
    r.trechos[0].caixa.largura = largura;
    r
}

/// Os códigos de porta larga e de prateleira com vão grande que o motor acusa no móvel, sem
/// repetir: o motor dá um aviso por folha, e a tabela fala de um código por tipo.
fn avisos_de_porta_e_prateleira(receita: Receita) -> Vec<Codigo> {
    let mut p = projeto_com(Some(receita));
    recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS)).expect("recalcula");
    let mut codigos: Vec<Codigo> = verificar(&p)
        .iter()
        .filter(|a| a.nivel == Nivel::Aviso)
        .map(|a| a.codigo)
        .filter(|c| matches!(c, Codigo::PortaLarga | Codigo::PrateleiraComVaoGrande))
        .collect();
    codigos.sort();
    codigos.dedup();
    codigos
}

#[test]
fn a_conta_da_largura_sem_aviso_dos_pontos_de_partida() {
    let limites = modelo::Limites::default();
    let espessura = mm(18.0);
    let m = materiais_18();
    let f = ferragens_partida();
    for linha in &LINHAS {
        let receita = (linha.ponto)(&m, &f);
        // A conta com as folhas e a prateleira do ponto de partida, do jeito que a tela usa.
        let conta = largura_sem_aviso(&limites, espessura, linha.folhas, linha.prateleira);
        assert_eq!(
            conta,
            Some(mm(f64::from(linha.sem_aviso_esperada))),
            "{}",
            linha.nome
        );
        let sem_aviso = conta.expect("a conta dá uma largura");
        // Na largura da conta, nem porta larga nem prateleira com vão grande.
        let achados = avisos_de_porta_e_prateleira(com_largura(&receita, sem_aviso));
        assert!(
            achados.is_empty(),
            "{} em {}: {achados:?}",
            linha.nome,
            sem_aviso
        );
        // Um pouco acima: o aviso que o ponto de partida tem de dar.
        let acima = mm(f64::from(linha.acima));
        let achados = avisos_de_porta_e_prateleira(com_largura(&receita, acima));
        assert_eq!(achados, vec![linha.aviso], "{} em {}", linha.nome, acima);
    }
}

//! Os quatro modelos de canto da onda 2 (porta em L, ferragem de canto e dobradiça de ligação), de
//! ponta a ponta no app: a lista de corte (crate `fabricacao`) tem peças para cada um, e o projeto
//! gravado em `.axarq` e reaberto volta com a mesma receita.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use editor::{PontoDePartida, Sessao};

use crate::movel_ui::testes::{catalogo, pedido_do_ponto as pedido_de};

/// Os quatro pontos novos da onda 2.
const NOVOS: [PontoDePartida; 4] = [
    PontoDePartida::BalcaoDeCantoPortaEmL,
    PontoDePartida::AereoDeCantoPortaEmL,
    PontoDePartida::BalcaoDeCantoComCarrossel,
    PontoDePartida::BalcaoCegoComCantoMagico,
];

/// Os três pontos de canto diagonal da onda 3.
const DIAGONAIS: [PontoDePartida; 3] = [
    PontoDePartida::BalcaoDiagonal,
    PontoDePartida::AereoDiagonal,
    PontoDePartida::RoupeiroDiagonal,
];

/// Uma pasta de teste limpa, dentro da pasta temporária do sistema.
fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("axiordos-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// A configuração do arquivo de verdade (contêiner ZIP), com a recuperação dentro da pasta de teste.
fn configuracao(pasta: &Path) -> arquivo::Configuracao {
    let mut cfg = arquivo::Configuracao::nova(Arc::new(arquivo::ConteinerZip));
    cfg.pasta_recuperacao = Some(pasta.join("recuperacao"));
    cfg
}

#[test]
fn lista_de_corte_dos_modelos_de_canto_tem_pecas() {
    lista_de_corte_tem_pecas(&NOVOS);
}

#[test]
fn lista_de_corte_dos_modelos_diagonais_tem_pecas() {
    lista_de_corte_tem_pecas(&DIAGONAIS);
}

fn lista_de_corte_tem_pecas(pontos: &[PontoDePartida]) {
    let c = catalogo();
    let perfil = fabricacao::perfis_de_fabrica().remove(0);
    for &partida in pontos {
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido_de(partida), &c).unwrap();
        let pecas = fabricacao::pecas_do_projeto(s.projeto(), &perfil);
        let do_movel = pecas.iter().filter(|p| p.movel == m).count();
        assert!(
            do_movel > 0,
            "{partida:?}: a lista de corte não tem peças do móvel"
        );
    }
}

#[test]
fn modelos_de_canto_gravados_em_axarq_e_reabertos_voltam_com_a_mesma_receita() {
    gravados_e_reabertos("modelos-de-canto", &NOVOS);
}

#[test]
fn modelos_diagonais_gravados_em_axarq_e_reabertos_voltam_com_a_mesma_receita() {
    gravados_e_reabertos("modelos-diagonais", &DIAGONAIS);
}

fn gravados_e_reabertos(nome: &str, pontos: &[PontoDePartida]) {
    let dir = pasta(nome);
    let c = catalogo();
    for &partida in pontos {
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido_de(partida), &c).unwrap();
        let receita = s.projeto().obter(m).unwrap().receita.clone().unwrap();
        let cfg = configuracao(&dir);
        let caminho = dir.join(format!("{partida:?}.axarq"));
        let mut documento = arquivo::Documento::novo(s.projeto(), cfg.clone()).unwrap();
        documento.salvar_como(&caminho, s.projeto()).unwrap();
        drop(documento);
        let arquivo::Abertura::Aberto(aberto) = arquivo::Documento::abrir(&caminho, cfg).unwrap()
        else {
            panic!("{partida:?}: o arquivo gravado não abriu para edição");
        };
        let reaberto: Vec<_> = aberto
            .projeto
            .moveis()
            .iter()
            .filter_map(|(_, mv)| mv.receita.clone())
            .collect();
        assert_eq!(reaberto, vec![receita], "{partida:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

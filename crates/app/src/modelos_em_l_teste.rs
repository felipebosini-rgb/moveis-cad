//! Os seis pontos de partida da onda 1 dos modelos em L, de ponta a ponta no app: a lista de
//! corte (crate `fabricacao`) tem peças para cada um, e o projeto gravado em `.axarq` e reaberto
//! volta com a mesma receita.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use editor::{PontoDePartida, Sessao};

use crate::movel_ui::testes::{catalogo, pedido};

/// Os seis pontos da onda 1.
const NOVOS: [PontoDePartida; 6] = [
    PontoDePartida::AereoEmL,
    PontoDePartida::BalcaoEmLAberto,
    PontoDePartida::ClosetEmL,
    PontoDePartida::EstanteEmL,
    PontoDePartida::BancadaBanheiroEmL,
    PontoDePartida::RoupeiroEmLDeCorrer,
];

fn pedido_de(partida: PontoDePartida) -> editor::PedidoDeInsercao {
    editor::PedidoDeInsercao {
        partida,
        ..pedido()
    }
}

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
fn lista_de_corte_dos_pontos_novos_tem_pecas() {
    let c = catalogo();
    let perfil = fabricacao::perfis_de_fabrica().remove(0);
    for partida in NOVOS {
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
fn pontos_novos_gravados_em_axarq_e_reabertos_voltam_com_a_mesma_receita() {
    let dir = pasta("modelos-em-l");
    let c = catalogo();
    for partida in NOVOS {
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

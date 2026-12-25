//! As opções de DXF e furação do perfil: o que cada uma muda no arquivo, e a prova de que a escolha
//! na tela chega a ele.

use fabricacao::perfil::{
    Canto, LadoDaPeca, MomentoDaUsinagem, OrigemPeca, Perfil, UnidadeDxf, VersaoDxf,
};

use crate::exportacao_ui::{
    canto_do_indice, eixo_do_indice, momento_do_indice, unidade_do_indice, versao_dxf_do_indice,
};
use crate::{EdicaoPerfil, NotasDoDxf};

const SO_CHAPA: &str =
    "Só vale no DXF por peça, que está desligado: o DXF por chapa não usa esta origem.";
const SOMA_CHAPA: &str = " O DXF por chapa não usa esta origem.";
const SOMA_ESPELHO: &str =
    " A figura sai espelhada: só serve à máquina que mede a partir desse canto (aviso FB018).";

/// O texto ao lado de cada opção do DXF: o que a escolha da edição muda no arquivo. `base` é o
/// perfil salvo: rasgo, furo de borda, faces, alívio de canto e a virada do verso não estão na
/// tela, e vêm dele. As notas das camadas e o aviso das camadas ficam para a parte C-2.
pub fn notas_do_dxf(base: &Perfil, e: &EdicaoPerfil) -> NotasDoDxf {
    let u = &base.usinagem;
    let so_chapa = !e.dxf && e.chapas;
    let origem = OrigemPeca {
        canto: canto_do_indice(e.canto),
        eixo_x: eixo_do_indice(e.eixo_x),
    };
    let canto = if so_chapa {
        SO_CHAPA.to_owned()
    } else {
        let (a, b) = bordas_do_zero(origem.canto, u.virar_em_torno_de);
        let mut t = format!(
            "Na face principal, o zero fica no canto das bordas {a}. No arquivo do verso, com a peça virada, ele fica no canto das bordas {b}."
        );
        // O aviso FB018 só existe com o DXF por peça: sem ele, a figura espelhada não sai.
        if e.dxf && origem.espelha_a_figura() {
            t.push_str(SOMA_ESPELHO);
        }
        if e.chapas {
            t.push_str(SOMA_CHAPA);
        }
        t
    };
    let eixo_x = if so_chapa {
        SO_CHAPA.to_owned()
    } else {
        let mut t = match origem.eixo_x {
            LadoDaPeca::Comprimento => "X é o comprimento da peça e Y, a largura.",
            LadoDaPeca::Largura => "X é a largura da peça e Y, o comprimento.",
        }
        .to_owned();
        if e.chapas {
            t.push_str(SOMA_CHAPA);
        }
        t
    };
    NotasDoDxf {
        desligado: nota_desligado(e).into(),
        versao: nota_da_versao(e.versao_dxf).into(),
        unidade: nota_da_unidade(e.unidade).into(),
        canto: canto.into(),
        eixo_x: eixo_x.into(),
        momento: nota_do_momento(e.momento).into(),
        ..NotasDoDxf::default()
    }
}

/// Sem DXF (nem por peça nem por chapa), nenhum DXF sai. Etiquetas e G-code ainda usam brocas e
/// profundidade, então a nota diz isso quando eles estão ligados.
fn nota_desligado(e: &EdicaoPerfil) -> String {
    if e.dxf || e.chapas {
        return String::new();
    }
    let mut t = "As saídas \"DXF\" e \"DXF por chapa\" estão desligadas na aba Geral: nenhum DXF sai neste perfil.".to_owned();
    if e.etiquetas || e.gcode {
        t.push_str(
            " Brocas e profundidade máxima ainda valem na conferência das etiquetas e do G-code.",
        );
    }
    t
}

fn nota_da_versao(i: i32) -> String {
    match versao_dxf_do_indice(i) {
        VersaoDxf::R12 => "O DXF de fabricação sai em R12 (AC1009), o único formato que esta exportação grava.".to_owned(),
        VersaoDxf::R2000 => "Esta exportação ainda não grava R2000: com o DXF ligado, este perfil não se salva. Use R12: aí o nome das camadas passa pela regra do R12 (só maiúsculas, sem espaço nem acento, até 31 caracteres).".to_owned(),
    }
}

fn nota_da_unidade(i: i32) -> String {
    match unidade_do_indice(i) {
        UnidadeDxf::Milimetro => "Coordenadas em milímetros: 100 mm sai 100.0. A máquina precisa abrir na mesma unidade.".to_owned(),
        UnidadeDxf::Centimetro => "Coordenadas em centímetros: 100 mm sai 10.0. No nome das camadas, os números continuam em milímetros. A máquina precisa abrir na mesma unidade.".to_owned(),
        UnidadeDxf::Polegada => "Coordenadas em polegadas: 100 mm sai 3.93701. No nome das camadas, os números continuam em milímetros. A máquina precisa abrir na mesma unidade.".to_owned(),
    }
}

fn nota_do_momento(i: i32) -> String {
    match momento_do_indice(i) {
        MomentoDaUsinagem::AntesDaFita => "O contorno sai na medida de corte, e as posições e a profundidade do furo de borda acompanham. Só desconta a fita que o padrão do móvel ou este perfil manda descontar: a mais fina que o limite não entra na conta.".to_owned(),
        MomentoDaUsinagem::DepoisDaFita => "O contorno sai na medida final, com a fita: posições e profundidades como no projeto. Não vale com o arranjo livre (DXF por chapa e G-code).".to_owned(),
    }
}

/// As bordas do zero, `(face principal, verso)`, para cada canto. O verso sai com a peça virada
/// (ver `Desenho::saida` em `fabricacao::dxf`): a virada troca a ponta de onde se conta, e o zero
/// cai em outra borda.
fn bordas_do_zero(canto: Canto, virar: LadoDaPeca) -> (&'static str, &'static str) {
    match (canto, virar) {
        (Canto::InferiorEsquerdo, LadoDaPeca::Largura) => ("L1 e C1", "L2 e C1"),
        (Canto::InferiorEsquerdo, LadoDaPeca::Comprimento) => ("L1 e C1", "L1 e C2"),
        (Canto::InferiorDireito, LadoDaPeca::Largura) => ("L2 e C1", "L1 e C1"),
        (Canto::InferiorDireito, LadoDaPeca::Comprimento) => ("L2 e C1", "L2 e C2"),
        (Canto::SuperiorEsquerdo, LadoDaPeca::Largura) => ("L1 e C2", "L2 e C2"),
        (Canto::SuperiorEsquerdo, LadoDaPeca::Comprimento) => ("L1 e C2", "L1 e C1"),
        (Canto::SuperiorDireito, LadoDaPeca::Largura) => ("L2 e C2", "L1 e C2"),
        (Canto::SuperiorDireito, LadoDaPeca::Comprimento) => ("L2 e C2", "L2 e C1"),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use fabricacao::perfil::{DescontoFita, LadoDaPeca, Perfil};
    use fabricacao::perfis_da_empresa::CatalogoDePerfis;
    use fabricacao::verificacao::Nivel;
    use modelo::{
        Ambiente, Borda, Chapa, Face, Fitas, Material, Medida, Movel, Origem, OrigemUsinagem,
        Papel, Projeto, TipoMaterial, Transformacao, Usinagem, Veio,
    };

    use super::notas_do_dxf;
    use crate::exportacao_ui::{TelaDeExportacao, edicao_do_perfil};
    use crate::{EdicaoPerfil, NotasDoDxf};

    const DATA: &str = "2026-12-24";

    fn pasta_temp(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-dxf-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("pasta de teste");
        p
    }

    fn mm(v: i32) -> Medida {
        Medida::de_um(v * 1000)
    }

    /// Uma chapa "Base", 600 x 400 x 18 mm, com as usinagens e as fitas dadas. `fitas` são a borda e
    /// a espessura da fita (a largura é de 22 mm).
    fn projeto_de_pecas(usinagens: Vec<Usinagem>, fitas: &[(Borda, Medida)]) -> Projeto {
        let mut p = Projeto::novo("Peças");
        p.transacao("peças", |tx| {
            let material = tx.inserir(Material {
                nome: "MDF Branco 18".into(),
                codigo: "MDF-18".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: false,
                    refilo: mm(10),
                },
                cor: None,
                textura: None,
                aparencia: None,
            });
            let mut fitas_da_chapa = Fitas::default();
            for (i, (borda, espessura)) in fitas.iter().enumerate() {
                let fita = tx.inserir(Material {
                    nome: format!("Fita {i}"),
                    codigo: format!("FITA-{i}"),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Fita {
                        largura: mm(22),
                        espessura: *espessura,
                        combina_com: None,
                    },
                    cor: None,
                    textura: None,
                    aparencia: None,
                });
                fitas_da_chapa.definir(*borda, Some(fita));
            }
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nivel: None,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let movel = tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Armário".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            tx.inserir(Chapa {
                numero: 0,
                movel,
                nome: Some("Base".into()),
                origem: Origem::Manual,
                papel: Papel::Base,
                comprimento: mm(600),
                largura: mm(400),
                espessura: mm(18),
                material,
                veio: Veio::Indiferente,
                fitas: fitas_da_chapa,
                usinagens,
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("projeto de teste");
        p
    }

    /// Furo com centro `(x, y)` da face, em milímetros, não passante e acrescentado à mão.
    fn furo(face: Face, x: i32, y: i32, diametro: i32, profundidade: i32) -> Usinagem {
        Usinagem::Furo {
            face,
            x: mm(x),
            y: mm(y),
            diametro: mm(diametro),
            profundidade: mm(profundidade),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        }
    }

    /// A tela com o perfil 1 ("DXF genérico de furos") copiado como "Central", e `mudar` aplicado à
    /// cópia.
    fn tela_com(mudar: impl FnOnce(&mut Perfil)) -> TelaDeExportacao {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.escolher(1).expect("perfil 1 de fábrica");
        t.duplicar("Central").expect("duplica");
        let mut p = t.perfil().clone();
        mudar(&mut p);
        t.trocar("Central", p).expect("troca");
        t
    }

    /// Põe a edição na tela, salva e confere. Não dá a ciência dos avisos.
    fn conferir(
        t: &mut TelaDeExportacao,
        editar: impl FnOnce(&mut EdicaoPerfil),
        projeto: &Projeto,
    ) {
        let opcoes = t.opcoes_de_sistema();
        let mut e = edicao_do_perfil(t.perfil(), &opcoes);
        editar(&mut e);
        t.salvar_edicao(&e).expect("salva a edição");
        t.verificar(projeto);
    }

    /// Dá a ciência de tudo que pode ser dada e exporta para `raiz/saida`. Devolve a pasta que saiu.
    fn sair(t: &mut TelaDeExportacao, projeto: &Projeto, raiz: &Path) -> PathBuf {
        t.ciente_todos();
        let (pode, texto) = t.situacao(projeto);
        assert!(pode, "a tela não deixa exportar: {texto}");
        t.exportar(projeto, &raiz.join("saida"), DATA);
        assert!(
            !t.resultado.starts_with("Não foi exportado"),
            "{}",
            t.resultado
        );
        pasta_unica(&raiz.join("saida"))
    }

    /// Edita, confere e exporta pela tela. Devolve a pasta que saiu.
    fn exportar_pela_tela(
        t: &mut TelaDeExportacao,
        editar: impl FnOnce(&mut EdicaoPerfil),
        projeto: &Projeto,
        raiz: &Path,
    ) -> PathBuf {
        conferir(t, editar, projeto);
        sair(t, projeto, raiz)
    }

    fn pasta_unica(saida: &Path) -> PathBuf {
        let pastas: Vec<PathBuf> = std::fs::read_dir(saida)
            .expect("saída")
            .map(|e| e.expect("entrada").path())
            .collect();
        assert_eq!(pastas.len(), 1, "uma pasta só: {pastas:?}");
        pastas[0].clone()
    }

    fn ler(pasta: &Path, arquivo: &str) -> String {
        std::fs::read_to_string(pasta.join(arquivo)).expect("arquivo DXF")
    }

    /// Os DXF de uma pasta, em qualquer subpasta.
    fn arquivos_dxf(pasta: &Path) -> Vec<PathBuf> {
        let mut achados = Vec::new();
        if let Ok(entradas) = std::fs::read_dir(pasta) {
            for e in entradas.flatten() {
                let caminho = e.path();
                if caminho.is_dir() {
                    achados.extend(arquivos_dxf(&caminho));
                } else if caminho.extension().and_then(|x| x.to_str()) == Some("dxf") {
                    achados.push(caminho);
                }
            }
        }
        achados
    }

    /// Os pares de um trecho de DXF, como o arquivo grava: código alinhado à direita em 3 colunas e
    /// fim de linha CRLF.
    fn trecho(pares: &[(u32, &str)]) -> String {
        pares
            .iter()
            .map(|(codigo, valor)| format!("{codigo:>3}\r\n{valor}\r\n"))
            .collect()
    }

    #[test]
    fn origem_unidade_e_camadas_chegam_ao_dxf() {
        let raiz = pasta_temp("origem");
        let p = projeto_de_pecas(
            vec![
                furo(Face::Principal, 100, 50, 8, 12),
                furo(Face::Verso, 200, 150, 5, 10),
            ],
            &[],
        );
        let mut t = tela_com(|_| {});
        conferir(
            &mut t,
            |e| {
                e.canto = 3;
                e.eixo_x = 1;
                e.unidade = 1;
                e.cam_furo_face = "F{diametro}-{profundidade}".into();
                e.cam_contorno = "CORTE".into();
            },
            &p,
        );
        assert!(
            t.linhas().iter().any(|l| l.codigo == "FB018"),
            "falta o FB018: a figura do canto superior direito sai espelhada"
        );
        let pasta = sair(&mut t, &p, &raiz);
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        let verso = ler(&pasta, "dxf/A-01-01_verso.dxf");

        let esperados_no_principal = [
            trecho(&[(9, "$INSUNITS"), (70, "5")]),
            trecho(&[(9, "$EXTMAX"), (10, "40.0"), (20, "60.0"), (30, "0.0")]),
            trecho(&[
                (0, "CIRCLE"),
                (8, "F8-12"),
                (10, "35.0"),
                (20, "50.0"),
                (30, "0.0"),
                (40, "0.4"),
            ]),
            trecho(&[
                (0, "VERTEX"),
                (8, "CORTE"),
                (10, "40.0"),
                (20, "60.0"),
                (30, "0.0"),
            ]),
            trecho(&[
                (0, "VERTEX"),
                (8, "CORTE"),
                (10, "40.0"),
                (20, "0.0"),
                (30, "0.0"),
            ]),
            trecho(&[
                (0, "VERTEX"),
                (8, "CORTE"),
                (10, "0.0"),
                (20, "0.0"),
                (30, "0.0"),
            ]),
            trecho(&[
                (0, "VERTEX"),
                (8, "CORTE"),
                (10, "0.0"),
                (20, "60.0"),
                (30, "0.0"),
            ]),
        ];
        for esperado in &esperados_no_principal {
            assert!(
                principal.contains(esperado),
                "falta no principal:\n{esperado}"
            );
        }
        for proibido in ["FURO_D8_P12", "CONTORNO", "F5-10"] {
            assert!(!principal.contains(proibido), "não devia ter {proibido}");
        }

        let esperado_no_verso = trecho(&[
            (0, "CIRCLE"),
            (8, "F5-10"),
            (10, "25.0"),
            (20, "20.0"),
            (30, "0.0"),
            (40, "0.25"),
        ]);
        assert!(
            verso.contains(&esperado_no_verso),
            "falta no verso:\n{esperado_no_verso}"
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn polegada_sai_convertida() {
        let raiz = pasta_temp("polegada");
        let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
        let mut t = tela_com(|_| {});
        let pasta = exportar_pela_tela(&mut t, |e| e.unidade = 2, &p, &raiz);
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        assert!(
            principal.contains(&trecho(&[
                (0, "CIRCLE"),
                (8, "FURO_D8_P12"),
                (10, "3.93701"),
                (20, "1.9685"),
                (30, "0.0"),
                (40, "0.15748"),
            ])),
            "{principal}"
        );
        assert!(principal.contains(&trecho(&[(9, "$INSUNITS"), (70, "1")])));
        assert!(
            !t.linhas().iter().any(|l| l.codigo == "FB018"),
            "o canto inferior esquerdo não espelha a figura"
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn antes_e_depois_da_fita_mudam_as_medidas() {
        // (momento, $EXTMAX em X e Y, furo de face em X e Y, camada do furo de borda, X e Z da linha)
        let casos = [
            (0, "598.0", "399.0", "98.0", "49.0", "11", "248.0"),
            (1, "600.0", "400.0", "100.0", "50.0", "12", "250.0"),
        ];
        for (momento, extmax_x, extmax_y, cx, cy, prof_borda, x_borda) in casos {
            let raiz = pasta_temp(&format!("fita-{momento}"));
            let p = projeto_de_pecas(
                vec![
                    furo(Face::Principal, 100, 50, 8, 12),
                    furo(Face::C1, 250, 9, 8, 12),
                ],
                &[(Borda::L1, mm(2)), (Borda::C1, mm(1))],
            );
            let mut t = tela_com(|p| {
                p.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(Medida::de_decimos(4));
                p.usinagem.faces_usinadas = Face::TODAS.to_vec();
                p.usinagem.aceita_furo_de_borda = true;
            });
            let pasta = exportar_pela_tela(&mut t, |e| e.momento = momento, &p, &raiz);
            let principal = ler(&pasta, "dxf/A-01-01.dxf");
            assert!(
                principal.contains(&trecho(&[(9, "$EXTMAX"), (10, extmax_x), (20, extmax_y),])),
                "momento {momento}:\n{principal}"
            );
            let camada = format!("FURO_BORDA_D8_P{prof_borda}");
            let fim_da_linha = format!("{prof_borda}.0");
            assert!(
                principal.contains(&trecho(&[
                    (0, "CIRCLE"),
                    (8, "FURO_D8_P12"),
                    (10, cx),
                    (20, cy),
                    (30, "0.0"),
                ])),
                "momento {momento}:\n{principal}"
            );
            assert!(
                principal.contains(&trecho(&[
                    (0, "LINE"),
                    (8, camada.as_str()),
                    (10, x_borda),
                    (20, "0.0"),
                    (30, "9.0"),
                    (11, x_borda),
                    (21, fim_da_linha.as_str()),
                    (31, "9.0"),
                ])),
                "momento {momento}:\n{principal}"
            );
            let _ = std::fs::remove_dir_all(&raiz);
        }
    }

    #[test]
    fn fita_fina_nao_desconta_e_a_medida_fica() {
        // Fita de 0,45 mm: o padrão da empresa só desconta a partir de 1 mm.
        let raiz = pasta_temp("fita-fina");
        let p = projeto_de_pecas(
            vec![furo(Face::Principal, 100, 50, 8, 12)],
            &[
                (Borda::L1, Medida::de_um(450)),
                (Borda::C1, Medida::de_um(450)),
            ],
        );
        let mut t = tela_com(|_| {});
        let pasta = exportar_pela_tela(&mut t, |_| {}, &p, &raiz);
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        assert!(
            principal.contains(&trecho(&[(9, "$EXTMAX"), (10, "600.0"), (20, "400.0")])),
            "{principal}"
        );
        assert!(principal.contains(&trecho(&[
            (0, "CIRCLE"),
            (8, "FURO_D8_P12"),
            (10, "100.0"),
            (20, "50.0"),
        ])));
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn brocas_fora_da_lista_travam_e_nada_sai() {
        let raiz = pasta_temp("broca");
        let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
        let mut t = tela_com(|_| {});
        conferir(&mut t, |e| e.brocas = "5".into(), &p);
        assert!(
            t.linhas()
                .iter()
                .any(|l| l.codigo == "FB004" && l.nivel == Nivel::Erro),
            "falta o FB004 de erro"
        );
        t.ciente_todos();
        assert!(!t.situacao(&p).0, "com FB004 não pode sair");
        t.exportar(&p, &raiz.join("saida"), DATA);
        assert!(arquivos_dxf(&raiz).is_empty(), "saiu DXF com FB004");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn profundidade_acima_do_limite_trava_e_nada_sai() {
        let raiz = pasta_temp("profundidade");
        let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
        let mut t = tela_com(|_| {});
        conferir(&mut t, |e| e.profundidade = "10".into(), &p);
        assert!(
            t.linhas()
                .iter()
                .any(|l| l.codigo == "FB005" && l.nivel == Nivel::Erro),
            "falta o FB005 de erro"
        );
        t.ciente_todos();
        assert!(!t.situacao(&p).0, "com FB005 não pode sair");
        t.exportar(&p, &raiz.join("saida"), DATA);
        assert!(arquivos_dxf(&raiz).is_empty(), "saiu DXF com FB005");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn brocas_e_profundidade_no_limite_nao_mudam_o_desenho() {
        let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
        let base_raiz = pasta_temp("sem-trava");
        let base = exportar_pela_tela(&mut tela_com(|_| {}), |_| {}, &p, &base_raiz);
        let limite_raiz = pasta_temp("no-limite");
        let no_limite = exportar_pela_tela(
            &mut tela_com(|_| {}),
            |e| {
                e.brocas = "8".into();
                e.profundidade = "12".into();
            },
            &p,
            &limite_raiz,
        );
        let do_base = std::fs::read(base.join("dxf/A-01-01.dxf")).expect("base");
        let do_limite = std::fs::read(no_limite.join("dxf/A-01-01.dxf")).expect("no limite");
        assert_eq!(do_base, do_limite, "o arquivo mudou com a trava no limite");
        let _ = std::fs::remove_dir_all(&base_raiz);
        let _ = std::fs::remove_dir_all(&limite_raiz);
    }

    /// As notas da edição de `t`, sobre o perfil que `t` tem escolhido.
    fn notas_de(t: &TelaDeExportacao, mudar: impl FnOnce(&mut EdicaoPerfil)) -> NotasDoDxf {
        let base = t.perfil();
        let mut e = edicao_do_perfil(base, &t.opcoes_de_sistema());
        mudar(&mut e);
        notas_do_dxf(base, &e)
    }

    /// A tela com o perfil de fábrica `indice` escolhido, sem cópia.
    fn tela_de_fabrica(indice: usize) -> TelaDeExportacao {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.escolher(indice).expect("perfil de fábrica");
        t
    }

    const ESPELHO: &str =
        " A figura sai espelhada: só serve à máquina que mede a partir desse canto (aviso FB018).";
    const SUFIXO_CHAPA: &str = " O DXF por chapa não usa esta origem.";
    const SO_CHAPA: &str =
        "Só vale no DXF por peça, que está desligado: o DXF por chapa não usa esta origem.";

    fn zero(a: &str, b: &str) -> String {
        format!(
            "Na face principal, o zero fica no canto das bordas {a}. No arquivo do verso, com a peça virada, ele fica no canto das bordas {b}."
        )
    }

    #[test]
    fn notas_do_dxf_dizem_o_que_muda_no_arquivo() {
        let t = tela_com(|_| {});

        // Sem DXF: a saída desligada; com etiquetas ou G-code, a soma sobre brocas e profundidade.
        assert_eq!(
            notas_de(&t, |e| e.dxf = false).desligado.as_str(),
            "As saídas \"DXF\" e \"DXF por chapa\" estão desligadas na aba Geral: nenhum DXF sai neste perfil."
        );
        assert_eq!(
            notas_de(&t, |e| {
                e.dxf = false;
                e.etiquetas = true;
            })
            .desligado
            .as_str(),
            "As saídas \"DXF\" e \"DXF por chapa\" estão desligadas na aba Geral: nenhum DXF sai neste perfil. Brocas e profundidade máxima ainda valem na conferência das etiquetas e do G-code."
        );
        assert_eq!(
            notas_de(&t, |e| {
                e.dxf = false;
                e.gcode = true;
            })
            .desligado
            .as_str(),
            "As saídas \"DXF\" e \"DXF por chapa\" estão desligadas na aba Geral: nenhum DXF sai neste perfil. Brocas e profundidade máxima ainda valem na conferência das etiquetas e do G-code."
        );
        assert!(notas_de(&t, |_| {}).desligado.is_empty());

        // Versão.
        assert_eq!(
            notas_de(&t, |e| e.versao_dxf = 0).versao.as_str(),
            "O DXF de fabricação sai em R12 (AC1009), o único formato que esta exportação grava."
        );
        assert_eq!(
            notas_de(&t, |e| e.versao_dxf = 1).versao.as_str(),
            "Esta exportação ainda não grava R2000: com o DXF ligado, este perfil não se salva. Use R12: aí o nome das camadas passa pela regra do R12 (só maiúsculas, sem espaço nem acento, até 31 caracteres)."
        );

        // Unidade.
        assert_eq!(
            notas_de(&t, |e| e.unidade = 0).unidade.as_str(),
            "Coordenadas em milímetros: 100 mm sai 100.0. A máquina precisa abrir na mesma unidade."
        );
        assert_eq!(
            notas_de(&t, |e| e.unidade = 1).unidade.as_str(),
            "Coordenadas em centímetros: 100 mm sai 10.0. No nome das camadas, os números continuam em milímetros. A máquina precisa abrir na mesma unidade."
        );
        assert_eq!(
            notas_de(&t, |e| e.unidade = 2).unidade.as_str(),
            "Coordenadas em polegadas: 100 mm sai 3.93701. No nome das camadas, os números continuam em milímetros. A máquina precisa abrir na mesma unidade."
        );

        // Momento.
        assert_eq!(
            notas_de(&t, |e| e.momento = 0).momento.as_str(),
            "O contorno sai na medida de corte, e as posições e a profundidade do furo de borda acompanham. Só desconta a fita que o padrão do móvel ou este perfil manda descontar: a mais fina que o limite não entra na conta."
        );
        assert_eq!(
            notas_de(&t, |e| e.momento = 1).momento.as_str(),
            "O contorno sai na medida final, com a fita: posições e profundidades como no projeto. Não vale com o arranjo livre (DXF por chapa e G-code)."
        );

        // Canto: as oito linhas da tabela, com o texto inteiro, eixo ao longo do comprimento. O
        // espelho só nos cantos 1 e 2 (com o eixo do comprimento).
        let oito = [
            (0, LadoDaPeca::Largura, zero("L1 e C1", "L2 e C1")),
            (0, LadoDaPeca::Comprimento, zero("L1 e C1", "L1 e C2")),
            (
                1,
                LadoDaPeca::Largura,
                format!("{}{ESPELHO}", zero("L2 e C1", "L1 e C1")),
            ),
            (
                1,
                LadoDaPeca::Comprimento,
                format!("{}{ESPELHO}", zero("L2 e C1", "L2 e C2")),
            ),
            (
                2,
                LadoDaPeca::Largura,
                format!("{}{ESPELHO}", zero("L1 e C2", "L2 e C2")),
            ),
            (
                2,
                LadoDaPeca::Comprimento,
                format!("{}{ESPELHO}", zero("L1 e C2", "L1 e C1")),
            ),
            (3, LadoDaPeca::Largura, zero("L2 e C2", "L1 e C2")),
            (3, LadoDaPeca::Comprimento, zero("L2 e C2", "L2 e C1")),
        ];
        for (canto, virar, esperado) in oito {
            let t = tela_com(|p| p.usinagem.virar_em_torno_de = virar);
            let n = notas_de(&t, |e| e.canto = canto);
            assert_eq!(n.canto.as_str(), esperado, "canto {canto}, virar {virar:?}");
        }

        // Com o DXF ligado, a figura espelha só em (canto, eixo) = (1,0), (2,0), (0,1), (3,1).
        let espelha = [(1, 0), (2, 0), (0, 1), (3, 1)];
        for canto in 0..4 {
            for eixo in 0..2 {
                let n = notas_de(&t, |e| {
                    e.canto = canto;
                    e.eixo_x = eixo;
                });
                assert_eq!(
                    n.canto.contains("espelhada"),
                    espelha.contains(&(canto, eixo)),
                    "canto {canto}, eixo {eixo}: {}",
                    n.canto
                );
            }
        }

        // Eixo X.
        assert_eq!(
            notas_de(&t, |e| e.eixo_x = 0).eixo_x.as_str(),
            "X é o comprimento da peça e Y, a largura."
        );
        assert_eq!(
            notas_de(&t, |e| e.eixo_x = 1).eixo_x.as_str(),
            "X é a largura da peça e Y, o comprimento."
        );
    }

    #[test]
    fn so_a_chapa_e_a_chapa_com_o_dxf_dizem_a_origem_certa() {
        // Perfil 3 ("CNC de exemplo"): só a chapa ligada, canto 1.
        let t = tela_de_fabrica(3);
        let so = notas_de(&t, |e| {
            e.dxf = false;
            e.chapas = true;
            e.canto = 1;
        });
        assert_eq!(so.canto.as_str(), SO_CHAPA);
        assert_eq!(so.eixo_x.as_str(), SO_CHAPA);
        assert!(so.desligado.is_empty(), "{}", so.desligado);
        assert!(!so.canto.contains("espelhada"));

        // Com o DXF e a chapa ligados: as duas notas terminam com a soma da chapa.
        let os_dois = notas_de(&t, |e| {
            e.dxf = true;
            e.chapas = true;
            e.canto = 1;
        });
        assert!(os_dois.canto.ends_with(SUFIXO_CHAPA), "{}", os_dois.canto);
        assert!(os_dois.eixo_x.ends_with(SUFIXO_CHAPA), "{}", os_dois.eixo_x);
    }

    #[test]
    fn os_valores_das_notas_sao_os_do_arquivo() {
        // 1. O furo principal (100, 50) nas três unidades: o número da nota é o do arquivo.
        for (unidade, numero) in [(0, "100.0"), (1, "10.0"), (2, "3.93701")] {
            let raiz = pasta_temp(&format!("valor-{unidade}"));
            let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
            let mut t = tela_com(|_| {});
            let nota = notas_de(&t, |e| e.unidade = unidade).unidade;
            let pasta = exportar_pela_tela(&mut t, |e| e.unidade = unidade, &p, &raiz);
            let principal = ler(&pasta, "dxf/A-01-01.dxf");
            assert!(
                principal.contains(&trecho(&[(10, numero)])),
                "unidade {unidade}:\n{principal}"
            );
            assert!(nota.contains(numero), "unidade {unidade}: {nota}");
            let _ = std::fs::remove_dir_all(&raiz);
        }

        // 2. O furo do verso (200, 150) de 5 com 10, tudo de fábrica: contado de L2, e o zero em L2 e C1.
        let raiz = pasta_temp("verso-de-fabrica");
        let p = projeto_de_pecas(vec![furo(Face::Verso, 200, 150, 5, 10)], &[]);
        let mut t = tela_com(|_| {});
        let nota = notas_de(&t, |_| {}).canto;
        let pasta = exportar_pela_tela(&mut t, |_| {}, &p, &raiz);
        let verso = ler(&pasta, "dxf/A-01-01_verso.dxf");
        assert!(
            verso.contains(&trecho(&[
                (0, "CIRCLE"),
                (8, "FURO_D5_P10"),
                (10, "400.0"),
                (20, "150.0"),
                (30, "0.0"),
                (40, "2.5"),
            ])),
            "{verso}"
        );
        assert!(
            nota.contains("ele fica no canto das bordas L2 e C1"),
            "{nota}"
        );
        let _ = std::fs::remove_dir_all(&raiz);

        // 3. O mesmo com a virada em torno do comprimento: contado de C2, e o zero em L1 e C2.
        let raiz = pasta_temp("verso-comprimento");
        let p = projeto_de_pecas(vec![furo(Face::Verso, 200, 150, 5, 10)], &[]);
        let mut t = tela_com(|p| p.usinagem.virar_em_torno_de = LadoDaPeca::Comprimento);
        let nota = notas_de(&t, |_| {}).canto;
        let pasta = exportar_pela_tela(&mut t, |_| {}, &p, &raiz);
        let verso = ler(&pasta, "dxf/A-01-01_verso.dxf");
        assert!(
            verso.contains(&trecho(&[(10, "200.0"), (20, "250.0")])),
            "{verso}"
        );
        assert!(
            nota.contains("ele fica no canto das bordas L1 e C2"),
            "{nota}"
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }
}

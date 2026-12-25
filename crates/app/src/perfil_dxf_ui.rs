//! As opções de DXF e furação do perfil: o que cada uma muda no arquivo, e a prova de que a escolha
//! na tela chega a ele.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use fabricacao::perfil::{DescontoFita, Perfil};
    use fabricacao::perfis_da_empresa::CatalogoDePerfis;
    use fabricacao::verificacao::Nivel;
    use modelo::{
        Ambiente, Borda, Chapa, Face, Fitas, Material, Medida, Movel, Origem, OrigemUsinagem,
        Papel, Projeto, TipoMaterial, Transformacao, Usinagem, Veio,
    };

    use crate::EdicaoPerfil;
    use crate::exportacao_ui::{TelaDeExportacao, edicao_do_perfil};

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
}

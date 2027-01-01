//! A foto 360° como a sessão a prepara: a cena da obra sem o modelo do arquiteto, os suspeitos e os
//! pontos técnicos (o que sai na imagem), o ponto de vista e a câmera dele. Não muda o projeto, o
//! histórico, a câmera nem a cena guardada da sessão. Se a cena da vista estiver vencida, ela é
//! refeita, como em qualquer leitura da câmera.

use modelo::{Comodo, Id};
use vista3d::{CameraVista, CenaVista, ReferenciaObjeto};

use super::Sessao;
use crate::configuracao::ModoDeTrabalho;
use crate::foto_360::{
    ComodoDaFoto, PontoDeVista, SemPonto, comodos_da_foto, completar_cena, ponto_de_vista,
};

/// A foto 360° pronta para a tela e para o render.
pub struct Foto360 {
    /// A cena da foto: a obra, com o piso e o teto que faltam.
    pub cena: CenaVista,
    /// A câmera da foto: olho e alvo do ponto, `cima` [0, 0, 1] e a projeção da vista.
    pub camera: CameraVista,
    /// O piso e o teto acima do olho: só a câmera e os reflexos os veem (não fazem sombra).
    pub so_para_a_camera: Vec<ReferenciaObjeto>,
    /// O aviso dos blocos suspeitos de erro de luz, se houver (ficam de fora da imagem).
    pub suspeitos: Option<String>,
    /// De onde a foto é tirada.
    pub ponto: PontoDeVista,
}

/// O plano da foto para a tela: os cômodos que ela pode usar e o ponto de vista (ou o motivo de não
/// haver um).
pub struct PlanoDaFoto360 {
    pub comodos: Vec<ComodoDaFoto>,
    pub ponto: Result<PontoDeVista, SemPonto>,
}

impl Sessao {
    /// O plano da foto: os cômodos e o ponto de vista do `escolhido` (ou do que a câmera aponta).
    /// Não monta a cena da foto nem muda a sessão.
    pub fn planejar_foto_360(&mut self, escolhido: Option<Id<Comodo>>) -> PlanoDaFoto360 {
        let (cena, _suspeitos) = self.cena_da_foto();
        let camera = self.camera_vista();
        let ponto = ponto_de_vista(&self.projeto, &cena, &camera, escolhido);
        PlanoDaFoto360 {
            comodos: comodos_da_foto(&self.projeto),
            ponto,
        }
    }

    /// A foto 360° pronta: a cena com o piso e o teto automáticos, a câmera e o ponto. Não muda o
    /// projeto, o histórico, a câmera nem a cena guardada da sessão. Se a cena da vista estiver
    /// vencida, ela é refeita, como em qualquer leitura da câmera.
    pub fn preparar_foto_360(
        &mut self,
        escolhido: Option<Id<Comodo>>,
    ) -> Result<Foto360, SemPonto> {
        let (mut cena, suspeitos) = self.cena_da_foto();
        let camera = self.camera_vista();
        let ponto = ponto_de_vista(&self.projeto, &cena, &camera, escolhido)?;
        let ja_tem = self.configuracao.modo_de_trabalho() == ModoDeTrabalho::Arquitetura;
        let so_para_a_camera = completar_cena(&mut cena, &self.projeto, ja_tem, ponto.olho[2]);
        let camera = CameraVista {
            olho: ponto.olho,
            alvo: ponto.alvo,
            cima: [0.0, 0.0, 1.0],
            ..camera
        };
        Ok(Foto360 {
            cena,
            camera,
            so_para_a_camera,
            suspeitos,
            ponto,
        })
    }

    /// A cena da obra inteira, preparada para a imagem: sem o modelo do arquiteto, os suspeitos e os
    /// pontos técnicos.
    fn cena_da_foto(&mut self) -> (CenaVista, Option<String>) {
        let obra = self.cena_da_obra();
        self.preparar_cena_para_exportacao(&obra)
    }
}

#[cfg(test)]
mod testes {
    use importador::recursos::SemRecursos;
    use modelo::{
        Abertura, Ambiente, Comodo, Erro, Fase, Forro, Id, LadoReferencia, Material, Medida, Nivel,
        Parede, PerfilPilar, Pilar, Piso, PontoPlanta, Projeto, TipoAbertura, TipoMaterial,
    };
    use vista3d::{CenaVista, ReferenciaObjeto};

    use super::*;
    use crate::movel::{PedidoDeInsercao, PontoDePartida};
    use catalogo::CatalogoDaEmpresa;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
        vec![pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)]
    }

    /// Um projeto com os níveis `(nome, elevação, pé-direito)` e os cômodos `(nome, índice do nível,
    /// contorno)`. Devolve os ids dos cômodos, na ordem dada. Dados inventados.
    fn projeto_com(
        niveis: &[(&str, f64, f64)],
        comodos: &[(&str, usize, Vec<PontoPlanta>)],
    ) -> (Projeto, Vec<Id<Comodo>>) {
        let mut projeto = Projeto::novo("Teste");
        let (ids, _) = projeto
            .transacao("obra", |tx| {
                let ids_niveis: Vec<Id<Nivel>> = niveis
                    .iter()
                    .enumerate()
                    .map(|(i, (nome, elevacao, pe))| {
                        tx.inserir(Nivel {
                            nome: nome.to_string(),
                            elevacao: *elevacao,
                            pe_direito: *pe,
                            ordem: i as u32,
                            etiquetas: vec![],
                        })
                    })
                    .collect();
                let ids: Vec<Id<Comodo>> = comodos
                    .iter()
                    .map(|(nome, n, contorno)| {
                        tx.inserir(Comodo {
                            nome: nome.to_string(),
                            nivel: ids_niveis[*n],
                            ambiente: None,
                            contorno: contorno.clone(),
                            pe_direito: None,
                            etiquetas: vec![],
                            medidas_travadas: vec![],
                        })
                    })
                    .collect();
                Ok::<_, Erro>(ids)
            })
            .unwrap();
        (projeto, ids)
    }

    /// Uma sala de 4000 x 3000 mm no térreo (pé-direito 2700), sem piso nem forro.
    fn sala_4000_3000() -> (Projeto, Id<Comodo>) {
        let (projeto, ids) = projeto_com(
            &[("Térreo", 0.0, 2700.0)],
            &[("Sala", 0, retangulo(0.0, 0.0, 4000.0, 3000.0))],
        );
        (projeto, ids[0])
    }

    fn inserir_piso(
        projeto: &mut Projeto,
        comodo: Id<Comodo>,
        contorno: Option<Vec<PontoPlanta>>,
        fase: Fase,
    ) -> Id<Piso> {
        projeto
            .transacao("piso", |tx| {
                Ok::<_, Erro>(tx.inserir(Piso {
                    comodo,
                    acabamento: "Porcelanato".into(),
                    material: None,
                    espessura: 10.0,
                    contorno,
                    fase,
                    etiquetas: vec![],
                }))
            })
            .unwrap()
            .0
    }

    fn inserir_forro(
        projeto: &mut Projeto,
        comodo: Id<Comodo>,
        altura: f64,
        contorno: Option<Vec<PontoPlanta>>,
        fase: Fase,
    ) -> Id<Forro> {
        projeto
            .transacao("forro", |tx| {
                Ok::<_, Erro>(tx.inserir(Forro {
                    comodo,
                    acabamento: "Gesso liso".into(),
                    material: None,
                    altura,
                    espessura: 20.0,
                    contorno,
                    fase,
                    etiquetas: vec![],
                }))
            })
            .unwrap()
            .0
    }

    fn piso_do(comodo: Id<Comodo>) -> ReferenciaObjeto {
        ReferenciaObjeto::Piso {
            piso: Id::de_uuid(comodo.uuid()),
        }
    }

    fn teto_do(comodo: Id<Comodo>) -> ReferenciaObjeto {
        ReferenciaObjeto::Forro {
            forro: Id::de_uuid(comodo.uuid()),
        }
    }

    fn tem(cena: &CenaVista, referencia: &ReferenciaObjeto) -> bool {
        cena.objetos.iter().any(|o| o.referencia == *referencia)
    }

    /// Cota de baixo e de cima (mm, Z para cima) do objeto com essa referência.
    fn faixa_z(cena: &CenaVista, referencia: &ReferenciaObjeto) -> (f64, f64) {
        let o = cena
            .objetos
            .iter()
            .find(|o| o.referencia == *referencia)
            .expect("objeto na cena");
        (o.caixa.min[2], o.caixa.max[2])
    }

    /// Um material de chapa inventado (o mesmo formato dos testes de `modulos`).
    fn chapa(codigo: &str, espessura_mm: i32) -> Material {
        Material {
            nome: codigo.into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_decimos(espessura_mm * 10),
                comprimento: Medida::de_decimos(27500),
                largura: Medida::de_decimos(18500),
                tem_veio: false,
                refilo: Medida::ZERO,
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    fn catalogo() -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![
                chapa("MDF-B18", 18),
                chapa("MDF-B06", 6),
                chapa("MDF-M18", 18),
            ],
            ..CatalogoDaEmpresa::default()
        }
    }

    fn pedido_minimo() -> PedidoDeInsercao {
        PedidoDeInsercao {
            partida: PontoDePartida::Balcao,
            nome: None,
            ambiente: None,
            material_caixa: "MDF-B18".into(),
            material_fundo: "MDF-B06".into(),
            material_frente: "MDF-M18".into(),
            fita_caixa: None,
            fita_frente: None,
            minifix: None,
            cavilha: None,
            parafuso: None,
            suporte_prateleira: None,
            dobradica: None,
            puxador: None,
            pistao: None,
            corredica: None,
            trilho: None,
            ligacao: None,
            ferragem_de_canto: None,
            roldanas: None,
            larguras: [Some(Medida::de_decimos(30000)), None, None],
        }
    }

    #[test]
    fn marcenaria_sem_piso_nem_forro_ganha_piso_e_teto() {
        let (projeto, comodo) = sala_4000_3000();
        let mut s = Sessao::com_projeto(projeto);
        let foto = s.preparar_foto_360(None).expect("ponto");
        assert_eq!(foto.cena.objetos.len(), 2);
        assert_eq!(faixa_z(&foto.cena, &piso_do(comodo)), (-12.0, -2.0));
        assert_eq!(faixa_z(&foto.cena, &teto_do(comodo)), (2680.0, 2685.0));
        assert_eq!(foto.so_para_a_camera, vec![teto_do(comodo)]);
    }

    #[test]
    fn arquitetura_com_forro_inteiro_nao_ganha_teto_e_o_forro_fica_fora_da_lista() {
        let (mut projeto, comodo) = sala_4000_3000();
        let forro = inserir_forro(&mut projeto, comodo, 2500.0, None, Fase::Existente);
        let mut s = Sessao::com_projeto(projeto);
        s.escolher_modo_de_trabalho(ModoDeTrabalho::Arquitetura);
        let foto = s.preparar_foto_360(None).expect("ponto");
        let forro_ref = ReferenciaObjeto::Forro { forro };
        assert!(tem(&foto.cena, &forro_ref));
        assert!(!tem(&foto.cena, &teto_do(comodo)));
        assert!(foto.so_para_a_camera.is_empty());
    }

    #[test]
    fn marcenaria_com_o_mesmo_forro_mete_o_forro_na_cena_e_na_lista() {
        let (mut projeto, comodo) = sala_4000_3000();
        let forro = inserir_forro(&mut projeto, comodo, 2500.0, None, Fase::Existente);
        let mut s = Sessao::com_projeto(projeto);
        let foto = s.preparar_foto_360(None).expect("ponto");
        let forro_ref = ReferenciaObjeto::Forro { forro };
        assert!(tem(&foto.cena, &forro_ref));
        assert!(!tem(&foto.cena, &teto_do(comodo)));
        assert_eq!(foto.so_para_a_camera, vec![forro_ref]);
    }

    #[test]
    fn forro_com_regiao_ainda_ganha_o_teto_automatico() {
        let (mut projeto, comodo) = sala_4000_3000();
        inserir_forro(
            &mut projeto,
            comodo,
            2500.0,
            Some(retangulo(0.0, 0.0, 1000.0, 1000.0)),
            Fase::Existente,
        );
        let mut s = Sessao::com_projeto(projeto);
        let foto = s.preparar_foto_360(None).expect("ponto");
        assert_eq!(faixa_z(&foto.cena, &teto_do(comodo)), (2680.0, 2685.0));
        assert!(foto.so_para_a_camera.contains(&teto_do(comodo)));
    }

    #[test]
    fn piso_e_forro_a_demolir_somem_e_os_automaticos_entram() {
        let (mut projeto, comodo) = sala_4000_3000();
        let piso = inserir_piso(&mut projeto, comodo, None, Fase::Demolir);
        let forro = inserir_forro(&mut projeto, comodo, 2500.0, None, Fase::Demolir);
        let mut s = Sessao::com_projeto(projeto);
        let foto = s.preparar_foto_360(None).expect("ponto");
        assert!(!tem(&foto.cena, &ReferenciaObjeto::Piso { piso }));
        assert!(!tem(&foto.cena, &ReferenciaObjeto::Forro { forro }));
        assert!(tem(&foto.cena, &piso_do(comodo)));
        assert!(tem(&foto.cena, &teto_do(comodo)));
        assert_eq!(foto.cena.objetos.len(), 2);
    }

    #[test]
    fn dois_andares_olho_embaixo_e_olho_em_cima() {
        let (projeto, ids) = projeto_com(
            &[("Térreo", 0.0, 2700.0), ("Superior", 2700.0, 2700.0)],
            &[
                ("Sala", 0, retangulo(0.0, 0.0, 4000.0, 3000.0)),
                ("Sala", 1, retangulo(0.0, 0.0, 4000.0, 3000.0)),
            ],
        );
        let (baixo, cima) = (ids[0], ids[1]);
        // Olho no andar de baixo (1600 mm): o piso e o teto do de cima ficam na lista.
        let mut cena = CenaVista::vazia();
        let so = completar_cena(&mut cena, &projeto, false, 1600.0);
        assert!(so.contains(&piso_do(cima)));
        assert!(so.contains(&teto_do(cima)));
        assert!(!so.contains(&piso_do(baixo)));
        // Olho no andar de cima (2700 + 1600 mm): o teto do de baixo fica abaixo do olho.
        let mut cena = CenaVista::vazia();
        let so = completar_cena(&mut cena, &projeto, false, 4300.0);
        assert!(!so.contains(&teto_do(baixo)));
        assert!(tem(&cena, &teto_do(baixo)));
        assert!(so.contains(&teto_do(cima)));
    }

    #[test]
    fn preparar_nao_muda_versao_cena_camera_nem_o_que_da_para_desfazer() {
        let (projeto, _) = sala_4000_3000();
        let mut s = Sessao::com_projeto(projeto);
        let versao = s.versao_da_cena();
        let quantidade = s.cena().objetos.len();
        let camera = s.camera_vista();
        let passos = s.historico().passos_desfazer();
        let _ = s.preparar_foto_360(None).expect("ponto");
        assert_eq!(s.versao_da_cena(), versao);
        assert_eq!(s.cena().objetos.len(), quantidade);
        assert_eq!(s.camera_vista(), camera);
        assert_eq!(s.historico().passos_desfazer(), passos);
    }

    #[test]
    fn com_a_edicao_do_movel_aberta_a_foto_tem_as_paredes() {
        let (mut projeto, ids) = projeto_com(
            &[("Térreo", 0.0, 2700.0)],
            &[("Sala", 0, retangulo(0.0, 0.0, 4000.0, 3000.0))],
        );
        let nivel = projeto.comodos().obter(ids[0]).expect("cômodo").nivel;
        projeto
            .transacao("parede", |tx| {
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: pt(0.0, 0.0),
                    fim: pt(4000.0, 0.0),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok::<_, Erro>(())
            })
            .unwrap();
        let mut s = Sessao::com_projeto(projeto);
        let c = catalogo();
        let mut p = pedido_minimo();
        p.larguras[0] = Some(Medida::de_decimos(15000));
        let movel = s.inserir_movel_de_partida(&p, &c).unwrap();
        let chapa_do_movel = s.projeto().chapas_do_movel(movel).next().unwrap().0;
        s.selecionar_chapa(movel, chapa_do_movel);
        assert!(s.entrar_na_edicao_do_movel());
        let parede = |c: &CenaVista| {
            c.objetos
                .iter()
                .any(|o| matches!(o.referencia, ReferenciaObjeto::Parede { .. }))
        };
        assert!(!parede(&s.cena()), "a vista isola o móvel");
        let foto = s.preparar_foto_360(None).expect("ponto");
        assert!(parede(&foto.cena));
    }

    #[test]
    fn a_referencia_do_arquiteto_fica_de_fora() {
        const CUBO: &str = "o Cubo\nv 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\nv 0 0 300\n\
            v 300 0 300\nv 300 300 300\nv 0 300 300\nf 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\n\
            f 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";
        let mut s = Sessao::nova();
        let dados = crate::DadosDaRemessa {
            data: "2027-01-01".into(),
            de_quem: "Escritório Exemplo".into(),
            observacao: String::new(),
        };
        let imp = s
            .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
            .expect("preparar");
        s.confirmar_importacao_do_arquiteto(&imp, &dados)
            .expect("importar");
        let decoracao = |c: &CenaVista| {
            c.objetos
                .iter()
                .any(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { .. }))
        };
        assert!(decoracao(&s.cena_da_obra()), "a referência entra na obra");
        let foto = s.preparar_foto_360(None).expect("ponto");
        assert!(!decoracao(&foto.cena));
    }

    #[test]
    fn planejar_e_preparar_dao_o_mesmo_ponto() {
        let (projeto, comodo) = sala_4000_3000();
        let mut s = Sessao::com_projeto(projeto);
        let plano = s.planejar_foto_360(None);
        let foto = s.preparar_foto_360(None).expect("ponto");
        assert_eq!(plano.ponto.as_ref().expect("ponto"), &foto.ponto);
        assert_eq!(plano.comodos.len(), 1);
        assert_eq!(plano.comodos[0].id, comodo);
    }

    #[test]
    fn comodo_sem_lugar_livre_da_o_mesmo_erro_nos_dois() {
        // Um cômodo de 20 mm não tem nenhum ponto da malha dentro: não há lugar para a foto.
        let (projeto, ids) = projeto_com(
            &[("Térreo", 0.0, 2700.0)],
            &[("Mini", 0, retangulo(0.0, 0.0, 20.0, 20.0))],
        );
        let mut s = Sessao::com_projeto(projeto);
        let erro = SemPonto::SemEspaco { comodo: ids[0] };
        let plano = s.planejar_foto_360(None);
        assert_eq!(plano.ponto, Err(erro.clone()));
        assert_eq!(s.preparar_foto_360(None).err(), Some(erro));
    }

    /// Duas salas de 3000 x 3000 mm, com uma parede de 150 mm entre elas (x 3000 a 3150). Com porta,
    /// a abertura vai de y 1200 a 2100. Devolve o projeto e o id da parede.
    fn duas_salas(com_porta: bool) -> (Projeto, Id<Parede>) {
        let (mut projeto, ids) = projeto_com(
            &[("Térreo", 0.0, 2700.0)],
            &[
                ("A", 0, retangulo(0.0, 0.0, 3000.0, 3000.0)),
                ("B", 0, retangulo(3150.0, 0.0, 6150.0, 3000.0)),
            ],
        );
        let nivel = projeto.comodos().obter(ids[0]).expect("cômodo").nivel;
        let (parede, _) = projeto
            .transacao("parede", |tx| {
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                let parede = tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: pt(3075.0, 0.0),
                    fim: pt(3075.0, 3000.0),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                if com_porta {
                    tx.inserir(Abertura {
                        parede,
                        tipo: TipoAbertura::Porta,
                        posicao: 1200.0,
                        largura: 900.0,
                        altura: 2100.0,
                        peitoril: 0.0,
                        sentido: None,
                        detalhe: None,
                        fase: Fase::Existente,
                        etiquetas: Vec::new(),
                    });
                }
                Ok::<_, Erro>(parede)
            })
            .unwrap();
        (projeto, parede)
    }

    #[test]
    fn a_laje_do_vao_cobre_o_meio_da_porta_entre_as_duas_salas() {
        let (projeto, parede) = duas_salas(true);
        let mut s = Sessao::com_projeto(projeto);
        let foto = s.preparar_foto_360(None).expect("ponto");
        let vao = ReferenciaObjeto::Piso {
            piso: Id::de_uuid(parede.uuid()),
        };
        let o = foto
            .cena
            .objetos
            .iter()
            .find(|o| o.referencia == vao)
            .expect("laje do vão");
        assert_eq!((o.caixa.min[2], o.caixa.max[2]), (-14.0, -4.0));
        assert!(o.caixa.min[0] <= 3075.0 && 3075.0 <= o.caixa.max[0]);
        assert!(o.caixa.min[1] <= 1500.0 && 1500.0 <= o.caixa.max[1]);
    }

    #[test]
    fn parede_sem_abertura_nao_ganha_laje_de_vao() {
        let (projeto, parede) = duas_salas(false);
        let mut s = Sessao::com_projeto(projeto);
        let foto = s.preparar_foto_360(None).expect("ponto");
        let vao = ReferenciaObjeto::Piso {
            piso: Id::de_uuid(parede.uuid()),
        };
        assert!(!tem(&foto.cena, &vao));
    }

    fn inserir_pilar(
        projeto: &mut Projeto,
        nivel: Id<Nivel>,
        centro: PontoPlanta,
        largura: f64,
        profundidade: f64,
    ) {
        projeto
            .transacao("pilar", |tx| {
                tx.inserir(Pilar {
                    nome: "Pilar".into(),
                    nivel,
                    ambiente: None,
                    material: None,
                    perfil: PerfilPilar::Retangular {
                        centro,
                        largura,
                        profundidade,
                        angulo_graus: 0.0,
                    },
                    elevacao_base: 0.0,
                    altura: 2700.0,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok::<_, Erro>(())
            })
            .unwrap();
    }

    /// Abre a edição de um móvel inserido (o mesmo roteiro de `com_a_edicao_do_movel_aberta`).
    fn com_movel_em_edicao(s: &mut Sessao) {
        let c = catalogo();
        let mut p = pedido_minimo();
        p.larguras[0] = Some(Medida::de_decimos(15000));
        let movel = s.inserir_movel_de_partida(&p, &c).unwrap();
        let chapa_do_movel = s.projeto().chapas_do_movel(movel).next().unwrap().0;
        s.selecionar_chapa(movel, chapa_do_movel);
        assert!(s.entrar_na_edicao_do_movel());
    }

    #[test]
    fn pilar_do_tamanho_do_comodo_da_sem_espaco_nos_dois() {
        let (mut projeto, ids) = projeto_com(
            &[("Térreo", 0.0, 2700.0)],
            &[("Sala", 0, retangulo(0.0, 0.0, 3000.0, 3000.0))],
        );
        let nivel = projeto.comodos().obter(ids[0]).expect("cômodo").nivel;
        inserir_pilar(&mut projeto, nivel, pt(1500.0, 1500.0), 3000.0, 3000.0);
        let mut s = Sessao::com_projeto(projeto);
        let erro = SemPonto::SemEspaco { comodo: ids[0] };
        assert_eq!(s.planejar_foto_360(None).ponto, Err(erro.clone()));
        assert_eq!(s.preparar_foto_360(None).err(), Some(erro));
    }

    #[test]
    fn com_edicao_aberta_o_pilar_do_meio_conta_para_o_ponto() {
        let (mut projeto, ids) = projeto_com(
            &[("Térreo", 0.0, 2700.0)],
            &[("Sala", 0, retangulo(0.0, 0.0, 4000.0, 3000.0))],
        );
        let nivel = projeto.comodos().obter(ids[0]).expect("cômodo").nivel;
        // Pilar de 400 x 400 mm onde o ponto cairia sem ele (com o móvel em edição): planta de x 1250 a
        // 1650 e de y 1450 a 1850. Sem o pilar na conta, o ponto ficaria dentro dele.
        inserir_pilar(&mut projeto, nivel, pt(1450.0, 1650.0), 400.0, 400.0);
        let mut s = Sessao::com_projeto(projeto);
        com_movel_em_edicao(&mut s);
        let foto = s.preparar_foto_360(None).expect("ponto");
        let (x, y) = (foto.ponto.olho[0], foto.ponto.olho[1]);
        let dx = (1250.0 - x).max(x - 1650.0).max(0.0);
        let dy = (1450.0 - y).max(y - 1850.0).max(0.0);
        let distancia = dx.hypot(dy);
        assert!(
            distancia >= 300.0 - 1e-6,
            "o ponto está a {distancia} mm do pilar"
        );
    }

    #[test]
    fn piso_desenhado_inteiro_entra_e_o_automatico_do_comodo_nao() {
        let (mut projeto, comodo) = sala_4000_3000();
        let piso = inserir_piso(&mut projeto, comodo, None, Fase::Existente);
        let mut s = Sessao::com_projeto(projeto);
        let foto = s.preparar_foto_360(None).expect("ponto");
        let desenhado = ReferenciaObjeto::Piso { piso };
        assert!(tem(&foto.cena, &desenhado));
        assert!(!tem(&foto.cena, &piso_do(comodo)));
        assert!(!foto.so_para_a_camera.contains(&desenhado));
        assert!(!foto.so_para_a_camera.contains(&piso_do(comodo)));
    }

    #[test]
    fn piso_de_uma_regiao_nao_impede_o_automatico() {
        let (mut projeto, comodo) = sala_4000_3000();
        let piso = inserir_piso(
            &mut projeto,
            comodo,
            Some(retangulo(0.0, 0.0, 1000.0, 1000.0)),
            Fase::Existente,
        );
        let mut s = Sessao::com_projeto(projeto);
        let foto = s.preparar_foto_360(None).expect("ponto");
        assert!(tem(&foto.cena, &ReferenciaObjeto::Piso { piso }));
        assert_eq!(faixa_z(&foto.cena, &piso_do(comodo)), (-12.0, -2.0));
    }
}

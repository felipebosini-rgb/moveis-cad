//! Apoio dos testes: contêiner trivial só para teste, relógio falso, pasta temporária e
//! projetos de exemplo.
#![allow(dead_code)]

use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arquivo::*;
use modelo::{
    Desenho2D, Documento2D, DonoDesenho, Entidade2D, Forma2D, Projeto, Registro, Texto, Uuid,
    VERSAO_FORMATO,
};

/// Contêiner trivial, só para os testes (os de ZIP real usam `ConteinerZip`):
///
/// ```text
/// "CONTEINER-DE-TESTE\n" | u32 quantidade | (u32 tamanho do nome, nome, u64 tamanho, bytes)*
/// ```
///
/// Os números são little-endian. A leitura passa pelos limites de [`Limites::ler_entrada`].
#[derive(Debug, Default)]
pub struct ConteinerDeTeste;

const MAGICO: &[u8] = b"CONTEINER-DE-TESTE\n";

impl Conteiner for ConteinerDeTeste {
    fn escrever(&self, entradas: &[Entrada], destino: &mut dyn Destino) -> io::Result<()> {
        destino.write_all(MAGICO)?;
        destino.write_all(&u32::try_from(entradas.len()).unwrap().to_le_bytes())?;
        for e in entradas {
            destino.write_all(&u32::try_from(e.nome.len()).unwrap().to_le_bytes())?;
            destino.write_all(e.nome.as_bytes())?;
            destino.write_all(&(e.bytes.len() as u64).to_le_bytes())?;
            destino.write_all(&e.bytes)?;
        }
        Ok(())
    }

    fn ler(&self, origem: &mut dyn Origem, limites: &Limites) -> Result<Vec<Entrada>, ErroPacote> {
        let invalido = |detalhe: &str| ErroPacote::ConteinerInvalido {
            detalhe: detalhe.to_owned(),
        };
        let mut magico = vec![0; MAGICO.len()];
        origem
            .read_exact(&mut magico)
            .map_err(|_| invalido("curto"))?;
        if magico != MAGICO {
            return Err(invalido("não é o contêiner de teste"));
        }
        let mut n4 = [0u8; 4];
        origem.read_exact(&mut n4).map_err(|_| invalido("curto"))?;
        let quantidade = u32::from_le_bytes(n4) as usize;
        if quantidade > limites.max_entradas {
            return Err(ErroPacote::EntradasDemais {
                limite: limites.max_entradas,
            });
        }
        let mut total = 0u64;
        let mut entradas = Vec::new();
        for _ in 0..quantidade {
            origem.read_exact(&mut n4).map_err(|_| invalido("curto"))?;
            let tamanho_nome = u32::from_le_bytes(n4) as usize;
            if tamanho_nome > 4096 {
                return Err(invalido("nome longo"));
            }
            let mut nome = vec![0; tamanho_nome];
            origem
                .read_exact(&mut nome)
                .map_err(|_| invalido("curto"))?;
            let nome = String::from_utf8(nome).map_err(|_| invalido("nome"))?;
            let mut n8 = [0u8; 8];
            origem.read_exact(&mut n8).map_err(|_| invalido("curto"))?;
            let tamanho = u64::from_le_bytes(n8);
            let bytes = limites.ler_entrada(&nome, &mut origem.take(tamanho), &mut total)?;
            if bytes.len() as u64 != tamanho {
                return Err(invalido("entrada cortada"));
            }
            entradas.push(Entrada { nome, bytes });
        }
        Ok(entradas)
    }
}

/// Relógio falso, que só anda quando o teste manda.
#[derive(Debug, Clone)]
pub struct RelogioFalso(Arc<Mutex<SystemTime>>);

impl RelogioFalso {
    /// Começa em 2026-12-04T13:45:10Z.
    pub fn novo() -> Self {
        RelogioFalso(Arc::new(Mutex::new(
            UNIX_EPOCH + Duration::from_secs(1_796_391_910),
        )))
    }
    pub fn avancar(&self, d: Duration) {
        let mut t = self.0.lock().unwrap();
        *t += d;
    }
    pub fn agora_data(&self) -> DataHora {
        DataHora::de_system_time(self.agora())
    }
}

impl Relogio for RelogioFalso {
    fn agora(&self) -> SystemTime {
        *self.0.lock().unwrap()
    }
}

/// Pasta temporária apagada no fim do teste.
pub struct PastaTemp(pub PathBuf);

impl PastaTemp {
    pub fn nova(nome: &str) -> Self {
        static CONTADOR: AtomicU64 = AtomicU64::new(0);
        let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
        let caminho = std::env::temp_dir().join(format!(
            "arquivo-teste-{}-{}-{nome}-{n}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&caminho).unwrap();
        PastaTemp(caminho)
    }
    pub fn caminho(&self, nome: &str) -> PathBuf {
        self.0.join(nome)
    }
    /// Nomes dos arquivos da pasta, em ordem.
    pub fn listar(&self) -> Vec<String> {
        listar(&self.0)
    }
}

/// Nomes dos arquivos da pasta, em ordem. O arquivo de vida de uma sessão
/// (`<arquivo>.trava.viva.<id_sessao>`) aparece como `<arquivo>.trava.viva.<id>`: o
/// identificador muda a cada execução.
pub fn listar(pasta: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(pasta)
        .unwrap()
        .map(|e| normalizar_vida(&e.unwrap().file_name().to_string_lossy()))
        .collect();
    v.sort();
    v
}

/// `obra.axarq.trava.viva.<uuid>` vira `obra.axarq.trava.viva.<id>`.
pub fn normalizar_vida(nome: &str) -> String {
    match nome.rsplit_once(".trava.viva.") {
        Some((base, id)) if id.len() == 36 && Uuid::parse_str(id).is_ok() => {
            format!("{base}.trava.viva.<id>")
        }
        _ => nome.to_owned(),
    }
}

/// O arquivo de vida da sessão de `id` ao lado de `projeto`.
pub fn caminho_da_vida(projeto: &Path, id: Uuid) -> PathBuf {
    let mut nome = projeto.file_name().unwrap().to_os_string();
    nome.push(format!(".trava.viva.{}", id.hyphenated()));
    projeto.with_file_name(nome)
}

impl Drop for PastaTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn identidade(usuario: &str, maquina: &str) -> Identidade {
    Identidade {
        usuario: usuario.into(),
        maquina: maquina.into(),
        pid: 4242,
    }
}

/// Configuração de teste: contêiner de teste, relógio falso, identidade "ana@oficina".
pub fn configuracao(relogio: &RelogioFalso) -> Configuracao {
    let mut c = Configuracao::nova(Arc::new(ConteinerDeTeste));
    c.relogio = Arc::new(relogio.clone());
    c.identidade = identidade("ana", "oficina");
    c.versao_programa = "0.1.0-teste".into();
    c
}

pub fn dados(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome)
}

/// O projeto de exemplo do `modelo` (todas as tabelas com conteúdo, inclusive desenhos).
pub fn projeto_completo() -> Projeto {
    let texto = std::fs::read_to_string(dados("projeto-completo.json")).unwrap();
    serde_json::from_str(&texto).unwrap()
}

/// O projeto de exemplo da versão 6 do formato: o [`projeto_completo_v5`] (que já traz o balcão sem
/// fundo, o pistão e a folga de encaixe de 8 mm) com um segundo trecho
/// ("B", mais largo) no móvel que só tinha um, para o exemplo mostrar a lista de trechos. O B tem
/// uma prateleira e uma porta (frente), as chapas e a dobradiça que o motor geraria para eles
/// (chaves com `trecho` 1) e um ajuste de chapa do B (a chave com trecho dentro do alvo).
pub fn projeto_completo_v6() -> Projeto {
    use modelo::{
        Ajuste, Alvo, Chapa, Chave, ChaveFerragem, Conteudo, FerragemAplicada, Fitas, Frente, Id,
        Item, LadoPorta, Medida, Movel, Mudanca, Origem, Papel, Sobreposicao, Tamanho,
        TipoFerragem, TipoFrente, Transformacao, Vao, Veio,
    };
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    let mut p = projeto_completo_v5();
    let movel: Id<Movel> = fixo(0x78);
    let lateral = Chave::no_trecho(1, 2, Papel::LateralEsquerda, 0);
    let prateleira = Chave::no_trecho(1, 3, Papel::PrateleiraFixa, 0);
    let porta = Chave::no_trecho(1, 4, Papel::Porta, 0);
    p.transacao("segundo trecho", |tx| {
        tx.alterar(movel, |m| {
            let r = m.receita.as_mut().expect("o móvel 0x78 tem receita");
            let mut caixa = r.trechos[0].caixa.clone();
            caixa.largura = Medida::de_decimos(9000);
            // Nós do B: 2 (vão), 3 (prateleira) e 4 (frente).
            r.proximo_no = 5;
            r.cantos = vec![modelo::Canto {
                virada: modelo::Lado::Direita,
                passa: modelo::Passa::Primeiro,
                tipo: modelo::TipoDeCanto::Cego,
                regua: Medida::ZERO,
            }];
            r.trechos.push(modelo::Trecho {
                acabamentos: Default::default(),
                caixa,
                interior: Vao {
                    no: 2,
                    conteudo: Conteudo::Livre(vec![Item::PrateleiraFixa {
                        no: 3,
                        altura: Tamanho::Proporcao(1),
                    }]),
                },
                frentes: vec![Frente {
                    ligacao: None,
                    no: 4,
                    cobre: vec![2],
                    tipo: TipoFrente::Porta {
                        lado: LadoPorta::Esquerda,
                    },
                    sobreposicao: Sobreposicao::Total,
                    dobradica: None,
                    puxador: None,
                    pistao: None,
                    correr: None,
                }],
            });
            m.ajustes.push(Ajuste {
                alvo: Alvo::Chapa(porta.clone()),
                mudanca: Mudanca::Nota("porta do trecho B".into()),
            });
        })?;
        let chapa = |chave: &Chave, papel: Papel, c: i32, l: i32, e: i32, material: u128| Chapa {
            movel,
            nome: None,
            origem: Origem::Gerada {
                chave: chave.clone(),
            },
            papel,
            comprimento: Medida::de_decimos(c),
            largura: Medida::de_decimos(l),
            espessura: Medida::de_decimos(e),
            material: fixo(material),
            veio: Veio::Indiferente,
            fitas: Fitas::default(),
            usinagens: Vec::new(),
            posicao: Transformacao::identidade(),
            etiquetas: Vec::new(),
            numero: 0,
        };
        tx.inserir_com_id(
            fixo(0x500),
            chapa(&lateral, Papel::LateralEsquerda, 21000, 5600, 150, 0x0a),
        )?;
        tx.inserir_com_id(
            fixo(0x501),
            chapa(&prateleira, Papel::PrateleiraFixa, 8700, 5400, 150, 0x0a),
        )?;
        tx.inserir_com_id(
            fixo(0x502),
            chapa(&porta, Papel::Porta, 20700, 8970, 180, 0x0e),
        )?;
        tx.inserir_com_id(
            fixo(0x503),
            FerragemAplicada {
                movel,
                item: fixo(0x17),
                origem: Origem::Gerada {
                    chave: ChaveFerragem::juncao(
                        TipoFerragem::Dobradica,
                        lateral.clone(),
                        porta.clone(),
                        0,
                    ),
                },
                chapas: vec![fixo(0x500), fixo(0x502)],
                posicao: Medida::de_decimos(1000),
                afastamento: Some(Medida::de_decimos(225)),
                comprimento_nominal: None,
                etiquetas: Vec::new(),
            },
        )?;
        Ok(())
    })
    .expect("o exemplo v6 monta");
    p
}

/// O projeto de exemplo da versão 7 do formato: o [`projeto_completo_v6`] com **medidas de
/// construção próprias** no gaveteiro do balcão da pia (móvel `0x28`): materiais da caixa (MDF 18) e do
/// fundo (MDF 6) da gaveta, recuos, folga do vão, altura mínima, folga entre frentes e recuo
/// frontal. O gaveteiro do exemplo v6 não tinha nada disso (grava igual, sem `construcao`).
pub fn projeto_completo_v7() -> Projeto {
    use modelo::{ConstrucaoDoGaveteiro, Conteudo, Id, Item, Material, Medida, Movel, Vao};
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    fn primeiro_gaveteiro(v: &mut Vao) -> Option<&mut ConstrucaoDoGaveteiro> {
        match &mut v.conteudo {
            Conteudo::Livre(itens) => itens.iter_mut().find_map(|i| match i {
                Item::Gaveteiro { construcao, .. } => Some(construcao),
                _ => None,
            }),
            Conteudo::Dividido { partes, .. } => partes
                .iter_mut()
                .find_map(|p| primeiro_gaveteiro(&mut p.vao)),
        }
    }
    let mut p = projeto_completo_v6();
    let movel: Id<Movel> = fixo(0x28);
    p.transacao("medidas do gaveteiro", |tx| {
        tx.alterar(movel, |m| {
            let r = m.receita.as_mut().expect("o móvel 0x28 tem receita");
            let c =
                primeiro_gaveteiro(&mut r.trechos[0].interior).expect("o móvel 0x28 tem gaveteiro");
            *c = ConstrucaoDoGaveteiro {
                material_caixa: Some(fixo::<Material>(0x0e)),
                material_fundo: Some(fixo::<Material>(0x0b)),
                recuo_baixo: Some(Medida::de_decimos(250)),
                recuo_cima: Some(Medida::de_decimos(300)),
                folga_vao: Some(Medida::de_decimos(60)),
                altura_minima: Some(Medida::de_decimos(700)),
                folga_entre_frentes: Some(Medida::de_decimos(40)),
                recuo_frontal: Some(Medida::de_decimos(100)),
            };
        })?;
        Ok(())
    })
    .expect("o exemplo v7 monta");
    p
}

/// O projeto de exemplo da versão 8 do formato: o [`projeto_completo_v7`] com um **terceiro
/// trecho** ("C", 1200 mm) no móvel `0x78` com uma **porta de correr de duas folhas** e o trilho:
/// os itens de trilho (`0x1c`, "conjunto" de 2 peças por unidade) e de roldanas (`0x1d`, sem
/// usinagem), a frente `correr` (nó 6) sobre o vão 5, e o que o motor geraria para ela (o tampo e a
/// base do trecho, as duas folhas `porta_correr`, as duas metades do trilho e as roldanas de cada
/// folha, com as chaves do trecho 2). O padrão de correr do móvel fica com os valores iniciais
/// (não é gravado).
pub fn projeto_completo_v8() -> Projeto {
    use modelo::{
        Chapa, Chave, ChaveFerragem, Conteudo, FerragemAplicada, Fitas, FolhasDeCorrer, Frente, Id,
        ItemFerragem, Medida, MontagemCorrer, Movel, Origem, Papel, RegraFuracao, Sobreposicao,
        Tamanho, TipoFerragem, TipoFrente, Transformacao, Vao, Veio,
    };
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    let mut p = projeto_completo_v7();
    let movel: Id<Movel> = fixo(0x78);
    let (tampo, base) = (
        Chave::no_trecho(2, 5, Papel::Tampo, 0),
        Chave::no_trecho(2, 5, Papel::Base, 0),
    );
    let folha = |i: u16| Chave::no_trecho(2, 6, Papel::PortaCorrer, i);
    p.transacao("porta de correr", |tx| {
        let item =
            |nome: &str, codigo: &str, tipo: &str, regra: RegraFuracao, por: u32| ItemFerragem {
                forma: Default::default(),
                nome: nome.into(),
                codigo: codigo.into(),
                revisao: 1,
                tipo: tipo.into(),
                unidade: "un".into(),
                pecas_por_unidade: por,
                codigos_externos: Default::default(),
                regra,
                conferido_em: None,
            };
        tx.inserir_com_id(
            fixo(0x1c),
            item(
                "Trilho de correr 2 planos (a conferir)",
                "TRI-2P",
                "trilho",
                RegraFuracao::trilho(),
                2,
            ),
        )?;
        tx.inserir_com_id(
            fixo(0x1d),
            item(
                "Kit de roldanas (a conferir)",
                "ROL-KIT",
                "roldana",
                RegraFuracao::sem_usinagem(),
                1,
            ),
        )?;
        tx.alterar(movel, |m| {
            let r = m.receita.as_mut().expect("o móvel 0x78 tem receita");
            let mut caixa = r.trechos[0].caixa.clone();
            caixa.largura = Medida::de_decimos(12000);
            // Nós do C: 5 (vão) e 6 (frente).
            r.proximo_no = 7;
            r.cantos = vec![
                modelo::Canto {
                    virada: modelo::Lado::Esquerda,
                    passa: modelo::Passa::Segundo,
                    tipo: modelo::TipoDeCanto::Cego,
                    regua: Medida::ZERO,
                },
                modelo::Canto {
                    virada: modelo::Lado::Direita,
                    passa: modelo::Passa::Primeiro,
                    tipo: modelo::TipoDeCanto::Cego,
                    regua: Medida::ZERO,
                },
            ];
            r.trechos.push(modelo::Trecho {
                acabamentos: Default::default(),
                caixa,
                interior: Vao {
                    no: 5,
                    conteudo: Conteudo::Livre(Vec::new()),
                },
                frentes: vec![Frente {
                    ligacao: None,
                    no: 6,
                    cobre: vec![5],
                    tipo: TipoFrente::Correr,
                    sobreposicao: Sobreposicao::Total,
                    dobradica: None,
                    puxador: None,
                    pistao: None,
                    correr: Some(FolhasDeCorrer {
                        montagem: MontagemCorrer::Interna,
                        larguras: vec![
                            Tamanho::Proporcao(1),
                            Tamanho::Fixo(Medida::de_decimos(6000)),
                        ],
                        trilho: Some(fixo(0x1c)),
                        roldanas: Some(fixo(0x1d)),
                    }),
                }],
            });
        })?;
        let chapa = |chave: &Chave, papel: Papel, c: i32, l: i32, e: i32, material: u128| Chapa {
            movel,
            nome: None,
            origem: Origem::Gerada {
                chave: chave.clone(),
            },
            papel,
            comprimento: Medida::de_decimos(c),
            largura: Medida::de_decimos(l),
            espessura: Medida::de_decimos(e),
            material: fixo(material),
            veio: Veio::Indiferente,
            fitas: Fitas::default(),
            usinagens: Vec::new(),
            posicao: Transformacao::identidade(),
            etiquetas: Vec::new(),
            numero: 0,
        };
        tx.inserir_com_id(
            fixo(0x510),
            chapa(&tampo, Papel::Tampo, 12000, 5600, 150, 0x0a),
        )?;
        tx.inserir_com_id(
            fixo(0x511),
            chapa(&base, Papel::Base, 12000, 5600, 150, 0x0a),
        )?;
        tx.inserir_com_id(
            fixo(0x512),
            chapa(&folha(0), Papel::PortaCorrer, 19600, 6030, 180, 0x0e),
        )?;
        tx.inserir_com_id(
            fixo(0x513),
            chapa(&folha(1), Papel::PortaCorrer, 19600, 6000, 180, 0x0e),
        )?;
        let ferragem =
            |chave: ChaveFerragem, item: u128, chapas: Vec<u128>, nominal| FerragemAplicada {
                movel,
                item: fixo(item),
                origem: Origem::Gerada { chave },
                chapas: chapas.into_iter().map(fixo).collect(),
                posicao: Medida::de_decimos(180),
                afastamento: None,
                comprimento_nominal: nominal,
                etiquetas: Vec::new(),
            };
        // O trilho: a metade de cima na peça de cima e a de baixo na base, cada uma ligada à
        // folha 0 da frente; o comprimento é a largura livre do vão.
        for (id, tipo, peca, ch, indice) in [
            (0x520, TipoFerragem::Trilho, &tampo, 0x510, 0),
            (0x521, TipoFerragem::Trilho, &base, 0x511, 1),
        ] {
            tx.inserir_com_id(
                fixo(id),
                ferragem(
                    ChaveFerragem::juncao(tipo, peca.clone(), folha(0), indice),
                    0x1c,
                    vec![ch, 0x512],
                    Some(Medida::de_decimos(11640)),
                ),
            )?;
        }
        for i in 0..2u16 {
            tx.inserir_com_id(
                fixo(0x522 + u128::from(i)),
                ferragem(
                    ChaveFerragem::de_uma_chapa(TipoFerragem::Roldana, folha(i), 0),
                    0x1d,
                    vec![0x512 + u128::from(i)],
                    None,
                ),
            )?;
        }
        Ok(())
    })
    .expect("o exemplo v8 monta");
    p
}

/// O completo da versão 10: o da 8 com a régua do canto do móvel `0x78` fora do valor de fábrica
/// (30 mm), para que o exemplo v10 leve o campo novo do padrão gravado no arquivo.
pub fn projeto_completo_v10() -> Projeto {
    use modelo::{Id, Medida, Movel};
    let mut p = projeto_completo_v8();
    let movel: Id<Movel> = Id::de_uuid(Uuid::from_u128(0x78));
    p.transacao("régua do canto", |tx| {
        tx.alterar(movel, |m| {
            let r = m.receita.as_mut().expect("o móvel 0x78 tem receita");
            r.padrao.regua_de_canto = Medida::de_decimos(300);
        })
    })
    .expect("a régua do canto entra no móvel 0x78");
    p
}

/// O completo da versão 11: o da 10 com o reforço de canto do móvel `0x78` fora do valor de
/// fábrica (80 mm), para que o exemplo v11 leve o campo novo do padrão gravado no arquivo.
pub fn projeto_completo_v11() -> Projeto {
    use modelo::{Id, Medida, Movel};
    let mut p = projeto_completo_v10();
    let movel: Id<Movel> = Id::de_uuid(Uuid::from_u128(0x78));
    p.transacao("reforço do canto", |tx| {
        tx.alterar(movel, |m| {
            let r = m.receita.as_mut().expect("o móvel 0x78 tem receita");
            r.padrao.reforco_de_canto = Medida::de_decimos(800);
        })
    })
    .expect("o reforço do canto entra no móvel 0x78");
    p
}

/// O projeto de exemplo da versão 4 do formato, já na forma da versão atual (receitas com
/// `trechos`): o [`projeto_completo`] mais vistas nomeadas, pranchas (com carimbo e janelas de
/// vista, uma delas solta e travada) e o desenho livre de uma vista. Montado por transação, com
/// identificadores fixos. Como o arquivo v4 abre convertido, é o que o exemplo v4 vira ao abrir.
/// O completo da versão 12: o da 11 com a porta de canto e a ferragem de canto do móvel `0x78`.
/// O trecho B (o que passa pelos dois cantos do U, 900 mm) leva a porta de canto (`porta_de_canto`)
/// no lugar da porta comum (frente 4, mesmo nó, então a chave da folha é a mesma), com a dobradiça
/// de ligação (0x1f); e a ferragem de canto (carrossel, item 0x1e) no lugar da prateleira fixa do
/// vão 2 (nó 3). A porta e a ferragem cobrem o vão inteiro do B, que vai de um canto ao outro. O
/// trecho A (que para) fica como na versão 11. A porta não pode ficar no trecho que para (A): isso
/// é `FrenteInvalida`.
pub fn projeto_completo_v12() -> Projeto {
    use modelo::{Conteudo, Id, Item, ItemFerragem, Movel, RegraFuracao, TipoFrente, Vao};
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    let mut p = projeto_completo_v11();
    let movel: Id<Movel> = fixo(0x78);
    p.transacao("porta de canto e ferragem de canto", |tx| {
        let item = |nome: &str, codigo: &str, tipo: &str, regra: RegraFuracao| ItemFerragem {
            forma: Default::default(),
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            tipo: tipo.into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra,
            conferido_em: None,
        };
        tx.inserir_com_id(
            fixo(0x1e),
            item(
                "Ferragem de canto carrossel (a conferir)",
                "CAR-1",
                "ferragem de canto",
                RegraFuracao::carrossel(),
            ),
        )?;
        tx.inserir_com_id(
            fixo(0x1f),
            item(
                "Dobradiça de ligação (a conferir)",
                "DLI-1",
                "dobradiça de ligação",
                RegraFuracao::dobradica_de_ligacao(),
            ),
        )?;
        tx.alterar(movel, |m| {
            let r = m.receita.as_mut().expect("o móvel 0x78 tem receita");
            // B (trecho 1): o vão 2 leva a ferragem de canto no lugar da prateleira (nó 3), e a
            // frente 4 vira a porta de canto, com a dobradiça de ligação.
            let trecho = &mut r.trechos[1];
            trecho.interior = Vao {
                no: 2,
                conteudo: Conteudo::Livre(vec![Item::FerragemDeCanto {
                    no: 3,
                    item: fixo(0x1e),
                }]),
            };
            let porta = trecho
                .frentes
                .iter_mut()
                .find(|f| f.no == 4)
                .expect("a frente 4 é a porta do trecho B");
            porta.tipo = TipoFrente::PortaDeCanto;
            porta.ligacao = Some(fixo(0x1f));
        })
    })
    .expect("a porta de canto e a ferragem de canto entram no móvel 0x78");
    p
}

/// O completo da versão 13: o da 12 mais um cabideiro (`Item::Cabideiro`, tubo e suporte do
/// catálogo) num móvel novo do exemplo, cópia da torre `0x78` (com a porta de canto e a ferragem
/// de canto da versão 12) com o vão do primeiro trecho só com o cabideiro (um vão folha vazio,
/// como a regra pede), para que o exemplo v13 leve o item novo gravado no arquivo.
pub fn projeto_completo_v13() -> Projeto {
    use modelo::{Conteudo, Id, Item, ItemFerragem, Medida, Movel, RegraFuracao, Vao};
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    let mut p = projeto_completo_v12();
    let mut cabideiro: Movel = p
        .obter(fixo::<Movel>(0x78))
        .expect("o móvel 0x78 existe")
        .clone();
    cabideiro.nome = "Cabideiro".into();
    cabideiro.ajustes = Vec::new();
    cabideiro.encostado_em = None;
    let receita = cabideiro
        .receita
        .as_mut()
        .expect("o móvel 0x78 tem receita");
    receita.trechos[0].interior = Vao {
        no: 0,
        conteudo: Conteudo::Livre(vec![Item::Cabideiro {
            no: 1,
            tubo: fixo(0x30),
            suporte: Some(fixo(0x31)),
            distancia_topo: Some(Medida::de_decimos(1000)),
        }]),
    };
    let item = |nome: &str, codigo: &str, regra: RegraFuracao, tipo: &str| ItemFerragem {
        forma: Default::default(),
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: tipo.into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    };
    p.transacao("cabideiro", |tx| {
        tx.inserir_com_id(
            fixo(0x30),
            item(
                "Tubo cabideiro oblongo 30×15",
                "TUB30",
                RegraFuracao::tubo_cabideiro(),
                "tubo de cabideiro",
            ),
        )?;
        tx.inserir_com_id(
            fixo(0x31),
            item(
                "Suporte lateral para tubo oblongo",
                "SUP30",
                RegraFuracao::suporte_cabideiro(),
                "suporte de cabideiro",
            ),
        )?;
        cabideiro.numero = tx.alterar_meta(|m| {
            let numero = m.proximo_numero_movel.max(1);
            m.proximo_numero_movel = numero.saturating_add(1);
            numero
        });
        tx.inserir_com_id(fixo(0x79), cabideiro)
    })
    .expect("o cabideiro entra no exemplo v13");
    p
}

/// O projeto do exemplo da versão 14 (o [`projeto_completo_v13`] mais um aéreo de um trecho, base
/// suspensa, com tamponamento): esquerdo com material próprio (o do fundo) e avanço de 30 mm,
/// superior e inferior com o padrão (o material da frente e o avanço de fábrica).
pub fn projeto_completo_v14() -> Projeto {
    use modelo::{
        Acabamentos, Base, Conteudo, Id, LadoDoTamponamento, Movel, Receita, Tamponamento, Vao,
    };
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    let mut p = projeto_completo_v13();
    let origem = p
        .obter(fixo::<Movel>(0x79))
        .expect("o cabideiro existe")
        .clone();
    let receita_origem = origem.receita.as_ref().expect("o cabideiro tem receita");
    let mut caixa = receita_origem.trechos[0].caixa.clone();
    caixa.base = Base::Suspenso;
    let mut receita = Receita::um_trecho(
        receita_origem.motor,
        caixa.clone(),
        Vao {
            no: 0,
            conteudo: Conteudo::Livre(Vec::new()),
        },
        Vec::new(),
        receita_origem.padrao.clone(),
        1,
    );
    let mut acabamentos = Acabamentos::default();
    acabamentos.tamponamento[LadoDoTamponamento::Esquerdo.indice()] = Some(Tamponamento {
        material: Some(caixa.material_fundo),
        avanco_frontal: Some(modelo::Medida::de_decimos(300)),
    });
    acabamentos.tamponamento[LadoDoTamponamento::Superior.indice()] = Some(Tamponamento {
        material: None,
        avanco_frontal: None,
    });
    acabamentos.tamponamento[LadoDoTamponamento::Inferior.indice()] = Some(Tamponamento {
        material: None,
        avanco_frontal: None,
    });
    receita.trechos[0].acabamentos = acabamentos;
    let mut aereo: Movel = origem.clone();
    aereo.nome = "Aéreo com tamponamento".into();
    aereo.ajustes = Vec::new();
    aereo.encostado_em = None;
    aereo.receita = Some(receita);
    p.transacao("aéreo com tamponamento", |tx| {
        aereo.numero = tx.alterar_meta(|m| {
            let numero = m.proximo_numero_movel.max(1);
            m.proximo_numero_movel = numero.saturating_add(1);
            numero
        });
        tx.inserir_com_id(fixo(0x7a), aereo)
    })
    .expect("o aéreo com tamponamento entra no exemplo v14");
    p
}

/// O exemplo da versão 17: o da versão 16 mais um bloco de malha com quarentena, 3 partes em
/// quarentena (com impressões), `liberado_pela_pessoa`, `recurso_original` e `laudo`.
pub fn projeto_completo_v17() -> Projeto {
    use modelo::{
        ChaveDoLaudo, Id, ImpressaoDaParte, ObjetoMalha, ParteDaMalha, Quarentena, Recurso,
    };
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    let mut p = projeto_completo_v16();
    let rec_original = Recurso {
        hash: "0682c5f2076f099c34cfdd15a9e063849ed437a49677e6fcc5b4198c76575be5".into(),
        extensao: "glb".into(),
        nome_original: "geladeira-original.glb".into(),
    };
    let id_rec_original: Id<Recurso> = fixo(0x04);
    let id_malha_base: Id<ObjetoMalha> = fixo(0x3c);
    p.transacao("quarentena e laudo v17", |tx| {
        tx.inserir_com_id(id_rec_original, rec_original)?;
        tx.alterar(id_malha_base, |m| {
            m.quarentena = Some(Quarentena {
                codigos: vec!["B01".into(), "B04".into()],
            });
            m.partes_em_quarentena = vec![
                ParteDaMalha {
                    no: 0,
                    corpo: Some(0),
                },
                ParteDaMalha {
                    no: 0,
                    corpo: Some(2),
                },
                ParteDaMalha { no: 1, corpo: None },
            ];
            m.impressoes_das_partes_em_quarentena = vec![
                ImpressaoDaParte {
                    parte: ParteDaMalha {
                        no: 0,
                        corpo: Some(0),
                    },
                    triangulos: 120,
                    caixa: Some([0, 0, 0, 5000, 5000, 5000]),
                },
                ImpressaoDaParte {
                    parte: ParteDaMalha {
                        no: 0,
                        corpo: Some(2),
                    },
                    triangulos: 64,
                    caixa: Some([0, 0, 5000, 5000, 5000, 7000]),
                },
                ImpressaoDaParte {
                    parte: ParteDaMalha { no: 1, corpo: None },
                    triangulos: 240,
                    caixa: None,
                },
            ];
            m.liberado_pela_pessoa = true;
            m.recurso_original = Some(id_rec_original);
            m.laudo = Some(ChaveDoLaudo {
                hash_recurso: "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752"
                    .into(),
                mm_por_unidade: 1000.0,
                versao_regras: 1,
            });
        })?;
        Ok(())
    })
    .expect("exemplo v17 válido");
    p
}

/// O projeto do exemplo da versão 16 (o [`projeto_completo_v15`] mais dois móveis de um trecho
/// com arremate, contra a parede): um com o arremate esquerdo (folga 40 mm) e o superior (folga
/// 180 mm), com a sobra e o retorno de fábrica; e um com o arremate direito (folga 25 mm) de
/// material próprio (o do fundo), sobra 0 e retorno 0.
pub fn projeto_completo_v16() -> Projeto {
    use modelo::{Acabamentos, Arremate, Conteudo, Id, Medida, Movel, Receita, Vao};
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    let mut p = projeto_completo_v15();
    let origem = p
        .obter(fixo::<Movel>(0x79))
        .expect("o cabideiro existe")
        .clone();
    let receita_origem = origem.receita.as_ref().expect("o cabideiro tem receita");
    let caixa = receita_origem.trechos[0].caixa.clone();
    let com_arremate = |nome: &str, arremates: [Option<Arremate>; 3]| {
        let acabamentos = Acabamentos {
            arremate: arremates,
            ..Default::default()
        };
        let mut receita = Receita::um_trecho(
            receita_origem.motor,
            caixa.clone(),
            Vao {
                no: 0,
                conteudo: Conteudo::Livre(Vec::new()),
            },
            Vec::new(),
            receita_origem.padrao.clone(),
            1,
        );
        receita.trechos[0].acabamentos = acabamentos;
        let mut movel: Movel = origem.clone();
        movel.nome = nome.into();
        movel.ajustes = Vec::new();
        movel.encostado_em = None;
        movel.receita = Some(receita);
        movel
    };
    let roupeiro = com_arremate(
        "Roupeiro com arremate",
        [
            Some(Arremate {
                folga: Medida::de_decimos(400),
                sobra: None,
                retorno: None,
                material: None,
            }),
            None,
            Some(Arremate {
                folga: Medida::de_decimos(1800),
                sobra: None,
                retorno: None,
                material: None,
            }),
        ],
    );
    let proprio = com_arremate(
        "Arremate de material próprio",
        [
            None,
            Some(Arremate {
                folga: Medida::de_decimos(250),
                sobra: Some(Medida::ZERO),
                retorno: Some(Medida::ZERO),
                material: Some(caixa.material_fundo),
            }),
            None,
        ],
    );
    p.transacao("móveis com arremate", |tx| {
        for (n, mut movel) in [(0x7c, roupeiro), (0x7d, proprio)] {
            movel.numero = tx.alterar_meta(|m| {
                let numero = m.proximo_numero_movel.max(1);
                m.proximo_numero_movel = numero.saturating_add(1);
                numero
            });
            tx.inserir_com_id(fixo(n), movel)?;
        }
        Ok(())
    })
    .expect("os móveis com arremate entram no exemplo v16");
    p
}

/// O projeto do exemplo da versão 15: o da 14 (com o aéreo de tamponamento) mais um móvel em L com
/// canto diagonal (`TipoDeCanto::Diagonal`, cópia da torre `0x78` só com os dois primeiros trechos,
/// a porta de canto e a ferragem de canto da versão 12) e uma fita no recorte de uma chapa da torre
/// `0x78` (a fita branca, material `0x0c`), para que o exemplo v15 leve os dois itens novos gravados
/// no arquivo.
pub fn projeto_completo_v15() -> Projeto {
    use modelo::{Id, Medida, Movel, OrigemUsinagem, Ponto2, TipoDeCanto, Usinagem};
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).expect("medida")
    }
    let mut p = projeto_completo_v14();
    let mut diagonal: Movel = p
        .obter(fixo::<Movel>(0x78))
        .expect("o móvel 0x78 existe")
        .clone();
    diagonal.nome = "Canto diagonal".into();
    diagonal.ajustes = Vec::new();
    diagonal.encostado_em = None;
    // Um L: sem o terceiro trecho (o U da torre), o canto entre os dois primeiros é o diagonal.
    let receita = diagonal.receita.as_mut().expect("o móvel 0x78 tem receita");
    receita.trechos.truncate(2);
    receita.cantos.truncate(1);
    receita.cantos[0].tipo = TipoDeCanto::Diagonal;
    let chapa: Id<modelo::Chapa> = p
        .chapas_do_movel(fixo(0x78))
        .next()
        .map(|(id, _)| id)
        .expect("a torre 0x78 tem chapas");
    p.transacao("canto diagonal e fita do recorte", |tx| {
        diagonal.numero = tx.alterar_meta(|m| {
            let numero = m.proximo_numero_movel.max(1);
            m.proximo_numero_movel = numero.saturating_add(1);
            numero
        });
        tx.inserir_com_id(fixo(0x7b), diagonal)?;
        tx.alterar(chapa, |c| {
            c.usinagens.push(Usinagem::Recorte {
                contorno: vec![
                    Ponto2::novo(mm(0.0), mm(0.0)),
                    Ponto2::novo(mm(100.0), mm(0.0)),
                    Ponto2::novo(mm(100.0), mm(100.0)),
                ],
                origem: OrigemUsinagem::Receita,
                fita: Some(fixo(0x0c)),
            });
        })
    })
    .expect("o canto diagonal e a fita do recorte entram no exemplo v15");
    p
}

pub fn projeto_completo_v4() -> Projeto {
    use modelo::{
        DefinicaoDeVista, DirecaoCardeal, EscalaDaVista, EscopoDaVista, FormatoDaPrancha, Id,
        Janela, MargensDaPrancha, ModeloDoCarimbo, Prancha, TipoDaVista, Vetor3D,
    };
    fn fixo<T>(n: u128) -> Id<T> {
        Id::de_uuid(Uuid::from_u128(n))
    }
    fn janela(n: u128, numero: i32, vista: Option<Id<DefinicaoDeVista>>) -> Entidade2D {
        let mut e = Entidade2D::nova(Forma2D::Janela(Janela {
            centro: Vetor3D::novo(100.0 * f64::from(numero), 150.0, 0.0),
            largura: 120.0,
            altura: 80.0,
            numero,
            altura_vista: 4000.0,
            vista,
            travada: numero == 4,
            ..Janela::default()
        }));
        e.id = fixo(n);
        e
    }
    let mut p = projeto_completo();
    p.transacao("vistas e pranchas", |tx| {
        tx.alterar_meta(|m| {
            m.endereco = Some("Rua das Flores, 100".into());
            m.responsavel = Some("Eng. Fulana".into());
        });
        tx.inserir_com_id(
            fixo(0x400),
            DefinicaoDeVista::nova(
                "Planta baixa",
                EscalaDaVista::PADRAO,
                TipoDaVista::Planta {
                    escopo: EscopoDaVista::Nivel { nivel: None },
                },
            ),
        )?;
        tx.inserir_com_id(
            fixo(0x401),
            DefinicaoDeVista::nova(
                "Elevação sul",
                EscalaDaVista::nova(25).unwrap(),
                TipoDaVista::Elevacao {
                    parede: fixo(0x1f),
                    olhando_para: DirecaoCardeal::Sul,
                },
            ),
        )?;
        let mut anotacoes = Documento2D::novo();
        let mut nota = Entidade2D::nova(Forma2D::Texto(Texto {
            valor: "Altura 2600".into(),
            ..Texto::default()
        }));
        nota.id = fixo(0x440);
        anotacoes.modelo.push(nota);
        tx.inserir_com_id(
            fixo(0x420),
            Desenho2D {
                dono: DonoDesenho::Vista { vista: fixo(0x401) },
                nome: "Elevação sul".into(),
                documento: anotacoes,
                origem: modelo::OrigemDesenho::Livre,
            },
        )?;
        let mut prancha = Prancha::nova("Cozinha", 1, FormatoDaPrancha::A3_PAISAGEM);
        prancha.carimbo.revisao = "R01".into();
        prancha.carimbo.data = Some("2026-12-07".into());
        prancha
            .carimbo
            .campos
            .insert("DESENHISTA".into(), "Beltrano".into());
        prancha.tabela_de_penas = Some("padrao-axiordos".into());
        let mut documento = prancha.documento_inicial();
        documento.folhas[0].entidades.extend([
            janela(0x430, 2, Some(fixo(0x400))),
            janela(0x431, 3, Some(fixo(0x401))),
            janela(0x432, 4, Some(fixo(0x4ff))),
        ]);
        tx.inserir_com_id(fixo(0x410), prancha)?;
        tx.inserir_com_id(
            fixo(0x421),
            Desenho2D {
                dono: DonoDesenho::Prancha {
                    prancha: fixo(0x410),
                },
                nome: "Cozinha".into(),
                documento,
                origem: modelo::OrigemDesenho::Livre,
            },
        )?;
        let mut p2 = Prancha::nova(
            "Detalhes",
            2,
            FormatoDaPrancha::Personalizado {
                largura: 600.0,
                altura: 450.5,
            },
        );
        p2.margens = MargensDaPrancha {
            esquerda: 25.0,
            direita: 5.5,
            superior: 5.5,
            inferior: 12.0,
        };
        p2.carimbo.modelo = ModeloDoCarimbo::Bloco {
            nome: "CARIMBO-EMPRESA".into(),
        };
        tx.inserir_com_id(fixo(0x411), p2)?;
        Ok(())
    })
    .expect("o exemplo v4 monta");
    p
}

/// Tira o campo `folga_de_encaixe` do padrão (acrescentado na versão 5 com valor padrão ao ler),
/// em qualquer profundidade; devolve quantos tirou (para conferir que estavam lá). Os testes que
/// comparam um projeto de hoje com o JSON de uma versão antiga o usam.
pub fn sem_folga_de_encaixe(valor: &mut serde_json::Value) -> usize {
    match valor {
        serde_json::Value::Object(mapa) => {
            usize::from(mapa.remove("folga_de_encaixe").is_some())
                + mapa.values_mut().map(sem_folga_de_encaixe).sum::<usize>()
        }
        serde_json::Value::Array(itens) => itens.iter_mut().map(sem_folga_de_encaixe).sum(),
        _ => 0,
    }
}

/// O projeto de exemplo da versão 5 do formato, já na forma da versão atual (receitas com um
/// único trecho): o [`projeto_completo_v4`] (vistas nomeadas, pranchas e o desenho livre de uma
/// vista, da etapa 6A) mais o que a versão 5 acrescenta. Como o arquivo v5 abre convertido, é o
/// que o exemplo v5 vira ao abrir:
///
/// - um balcão de pia **sem fundo** (`padrao.fundo = {"tipo": "sem_fundo"}`), cópia da torre com
///   o contador de números de móvel adiantado;
/// - o **pistão** da frente basculante do aéreo: um item de ferragem com a regra de furação do
///   pistão e a frente apontando para ele (`pistao`);
/// - a **folga de encaixe** do padrão do aéreo fora do valor inicial (8 mm; os outros móveis
///   gravam os 5 mm iniciais).
///
/// O `projeto-completo.json` (o "atual", compartilhado com os outros testes) não tem nada disso,
/// para os arquivos antigos convertidos continuarem iguais a ele.
pub fn projeto_completo_v5() -> Projeto {
    let mut v = serde_json::to_value(projeto_completo_v4()).unwrap();
    let moveis = v["moveis"].as_object_mut().unwrap();
    let torre = moveis
        .values()
        .find(|m| m["receita"]["padrao"]["fundo"]["tipo"] == "rasgo" && m["nome"] == "Torre")
        .expect("a torre do exemplo tem fundo em rasgo")
        .clone();
    let mut pia = torre;
    pia["nome"] = "Balcão da pia".into();
    pia["numero"] = 4.into();
    pia["receita"]["padrao"]["fundo"] = serde_json::json!({"tipo": "sem_fundo"});
    moveis.insert("00000000-0000-0000-0000-000000000125".into(), pia);
    v["meta"]["proximo_numero_movel"] = 5.into();

    // O pistão: o item (cópia do puxador, com o tipo e a regra do pistão) e a frente basculante.
    let itens = v["itens_ferragem"].as_object_mut().unwrap();
    let mut pistao = itens["00000000-0000-0000-0000-00000000001a"].clone();
    pistao["nome"] = "Pistão a gás 80 N".into();
    pistao["codigo"] = "PIS80".into();
    pistao["tipo"] = serde_json::to_value(modelo::TipoFerragem::Pistao).unwrap();
    pistao["regra"] = serde_json::to_value(modelo::RegraFuracao::pistao()).unwrap();
    itens.insert("00000000-0000-0000-0000-00000000001b".into(), pistao);
    let aereo = &mut v["moveis"]["00000000-0000-0000-0000-00000000006e"]["receita"];
    let basculante = aereo["trechos"][0]["frentes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["tipo"]["tipo"] == "basculante")
        .expect("o aéreo tem frente basculante");
    basculante["pistao"] = "00000000-0000-0000-0000-00000000001b".into();
    aereo["padrao"]["folga_de_encaixe"] = 8.0.into();
    serde_json::from_value(v).expect("o projeto do exemplo v5 abre")
}

/// O projeto de exemplo da versão 1 do formato, como o JSON gravado na época (não abre
/// direto no modelo: passa pela conversão do pacote).
pub fn projeto_completo_v1_json() -> serde_json::Value {
    let texto = std::fs::read_to_string(dados("projeto-completo-v1.json")).unwrap();
    serde_json::from_str(&texto).unwrap()
}

/// O projeto de exemplo da versão 2 do formato (Modo Arquitetura, ainda com o desenho 2D em
/// `conteudo`), como o JSON gravado na época: não abre direto no modelo.
pub fn projeto_completo_v2_json() -> serde_json::Value {
    let texto = std::fs::read_to_string(dados("projeto-completo-v2.json")).unwrap();
    serde_json::from_str(&texto).unwrap()
}

/// O projeto de exemplo da versão 4 do formato (vistas e pranchas, CAD 2D etapa 6A), como o JSON
/// gravado na época (`projeto-completo-v4.json`, cópia do que era `projeto-completo.json` antes
/// da versão 5; receitas ainda sem `trechos`): não abre direto no modelo, que só lê a atual.
pub fn projeto_completo_v4_json() -> serde_json::Value {
    let texto = std::fs::read_to_string(dados("projeto-completo-v4.json")).unwrap();
    serde_json::from_str(&texto).unwrap()
}

/// O projeto de exemplo da versão 3 do formato (CAD 2D etapa 1), como o JSON gravado na época
/// (`projeto-completo-v3.json`, cópia do que era `projeto-completo.json` antes da versão 4):
/// não abre direto no modelo, que só lê a versão atual.
pub fn projeto_completo_v3_json() -> serde_json::Value {
    let texto = std::fs::read_to_string(dados("projeto-completo-v3.json")).unwrap();
    serde_json::from_str(&texto).unwrap()
}

/// A conversão 5 → 6 feita à mão sobre o JSON de um projeto (de propósito sem usar o código do
/// pacote): a versão do `meta` sobe para a atual e, em cada receita não nula, `caixa`, `interior`
/// e `frentes` vão para `trechos: [{..}]`.
pub fn json_v5_para_v6(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 5);
    v["meta"]["versao_formato"] = serde_json::json!(VERSAO_FORMATO);
    for (_, movel) in v["moveis"].as_object_mut().unwrap() {
        if movel["receita"].is_null() {
            continue;
        }
        let receita = movel["receita"].as_object_mut().unwrap();
        let trecho = serde_json::json!({
            "caixa": receita.remove("caixa").unwrap(),
            "interior": receita.remove("interior").unwrap(),
            "frentes": receita.remove("frentes").unwrap(),
        });
        receita.insert("trechos".into(), serde_json::json!([trecho]));
    }
    if let Some(obj) = v.as_object_mut() {
        for tabela in ["coberturas", "escadas", "pontos"] {
            obj.entry(tabela).or_insert_with(|| serde_json::json!({}));
        }
    }
    v
}

/// A conversão 4 → 5 → 6 feita à mão: a 4 → 5 só sobe a versão do `meta`; o resto é o de
/// [`json_v5_para_v6`].
pub fn json_v4_para_v6(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 4);
    v["meta"]["versao_formato"] = serde_json::json!(5);
    json_v5_para_v6(v)
}

/// [`json_v4_para_v6`] e a leitura pelo modelo.
pub fn projeto_v4_json_para_v6(v: serde_json::Value) -> Projeto {
    serde_json::from_value(json_v4_para_v6(v)).expect("o projeto convertido à mão abre")
}

/// As conversões 3 → 4, 4 → 5 e 5 → 6 feitas à mão sobre o JSON de um projeto: as tabelas
/// `vistas` e `pranchas` entram vazias e o resto é o de [`json_v4_para_v6`].
pub fn projeto_v3_json_para_v6(mut v: serde_json::Value) -> Projeto {
    assert_eq!(v["meta"]["versao_formato"], 3);
    v["meta"]["versao_formato"] = serde_json::json!(4);
    v["vistas"] = serde_json::json!({});
    v["pranchas"] = serde_json::json!({});
    projeto_v4_json_para_v6(v)
}

/// As conversões 2 → 3, 3 → 4, 4 → 5 e 5 → 6 feitas à mão sobre o JSON de um projeto (de
/// propósito sem usar o código do pacote, para os testes de conversão não conferirem o código com
/// ele mesmo): em cada desenho, `conteudo` vira `documento` (`{}` se vazio; senão
/// `{"legado_texto": <o texto>}`) e o resto é o de [`projeto_v3_json_para_v6`].
pub fn projeto_v2_json_para_v6(mut v: serde_json::Value) -> Projeto {
    v["meta"]["versao_formato"] = serde_json::json!(3);
    for (_, desenho) in v["desenhos"].as_object_mut().unwrap() {
        let objeto = desenho.as_object_mut().unwrap();
        let conteudo = objeto.remove("conteudo").unwrap();
        objeto.insert(
            "documento".into(),
            if conteudo == "" {
                serde_json::json!({})
            } else {
                serde_json::json!({ "legado_texto": conteudo })
            },
        );
    }
    projeto_v3_json_para_v6(v)
}

/// O registro de exemplo do `modelo`, que se aplica ao projeto completo.
pub fn registro_completo() -> Registro {
    let texto = std::fs::read_to_string(dados("registro-completo.json")).unwrap();
    serde_json::from_str(&texto).unwrap()
}

/// Muda o nome do projeto; devolve o registro.
pub fn renomear(p: &mut Projeto, nome: &str) -> Registro {
    p.transacao("renomear", |tx| {
        tx.alterar_meta(|m| m.nome = nome.into());
        Ok(())
    })
    .unwrap()
    .1
}

/// Insere um desenho 2D; devolve o registro.
pub fn novo_desenho(p: &mut Projeto, nome: &str) -> Registro {
    p.transacao("novo desenho", |tx| {
        tx.inserir(Desenho2D {
            dono: DonoDesenho::Projeto,
            nome: nome.into(),
            documento: {
                let mut d = Documento2D::novo();
                d.modelo.push(Entidade2D::nova(Forma2D::Texto(Texto {
                    valor: format!("conteúdo de {nome}"),
                    ..Texto::default()
                })));
                d
            },
            origem: modelo::OrigemDesenho::Livre,
        });
        Ok(())
    })
    .unwrap()
    .1
}

pub fn manifesto_fixo() -> Manifesto {
    Manifesto {
        formato: NOME_FORMATO.into(),
        versao_formato: VERSAO_FORMATO,
        versao_programa: "0.1.0".into(),
        criado_em: DataHora::de_segundos(1_796_000_000),
        gravado_em: DataHora::de_segundos(1_796_391_910),
        id_projeto: Uuid::from_u128(0xA1),
        id_gravacao: Uuid::from_u128(0xB2),
    }
}

/// Grava o pacote com o contêiner de teste e devolve os bytes.
pub fn em_bytes(entradas: &[Entrada]) -> Vec<u8> {
    let mut v = Cursor::new(Vec::new());
    ConteinerDeTeste.escrever(entradas, &mut v).unwrap();
    v.into_inner()
}

/// Leitor que só lê (a busca falha): para fontes "infinitas" em testes de contêiner que não
/// busca.
pub struct SoLeitura<R>(pub R);

impl<R: Read> Read for SoLeitura<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl<R> Seek for SoLeitura<R> {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::Error::other("sem busca"))
    }
}

/// O documento aberto de uma abertura que não tem recuperação nem trava alheia.
pub fn aberto(a: Abertura) -> Aberto {
    match a {
        Abertura::Aberto(a) => *a,
        Abertura::Recuperacao(p) => panic!("recuperação pendente: {:?}", p.situacao()),
        Abertura::Travado(t) => panic!("travado: {t:?}"),
    }
}

/// A recuperação pendente de uma abertura.
pub fn pendente(a: Abertura) -> RecuperacaoPendente {
    match a {
        Abertura::Recuperacao(p) => *p,
        Abertura::Aberto(a) => panic!("aberto sem recuperação: {:?}", a.documento),
        Abertura::Travado(t) => panic!("travado: {t:?}"),
    }
}

/// A trava alheia de uma abertura recusada.
pub fn travado(a: Abertura) -> TravaAlheia {
    match a {
        Abertura::Travado(t) => t,
        Abertura::Aberto(a) => panic!("abriu: {:?}", a.documento),
        Abertura::Recuperacao(p) => panic!("recuperação pendente: {:?}", p.situacao()),
    }
}

/// Configuração para um projeto ainda sem arquivo: a recuperação vai para `rec` (e não para
/// a pasta do usuário).
pub fn configuracao_com_pasta(relogio: &RelogioFalso, rec: &PastaTemp) -> Configuracao {
    let mut c = configuracao(relogio);
    c.pasta_recuperacao = Some(rec.0.clone());
    c
}

/// Grava `projeto` em `caminho` e fecha, sem deixar nada além do arquivo.
pub fn criar_arquivo(caminho: &Path, projeto: &Projeto, cfg: Configuracao) {
    let rec = PastaTemp::nova("rec-criar");
    let mut cfg = cfg;
    cfg.pasta_recuperacao = Some(rec.0.clone());
    let mut doc = Documento::novo(projeto, cfg).unwrap();
    doc.salvar_como(caminho, projeto).unwrap();
    doc.fechar().unwrap();
}

/// Cria `caminho` com `projeto` e o abre para edição com `cfg` (recuperação ao lado).
pub fn criar_e_abrir(caminho: &Path, projeto: &Projeto, cfg: Configuracao) -> Aberto {
    criar_arquivo(caminho, projeto, cfg.clone());
    aberto(Documento::abrir(caminho, cfg).unwrap())
}

/// Simula a queda do programa: o documento some sem fechar (o `Drop` solta só a trava e o
/// bloqueio; os arquivos de recuperação ficam).
pub fn queda(a: Aberto) {
    drop(a);
}

/// Igual a [`queda`], para um documento sem o projeto.
pub fn queda_documento(d: Documento) {
    drop(d);
}

/// O `projeto.json` de uma versão antiga como o programa de hoje o grava: a cadeia de conversões
/// até a atual. Sobe a versão e, desde a 9, acrescenta o canto padrão aos móveis de mais de um
/// trecho (ver `conversao::de_8_para_9`).
pub fn projeto_ate_a_atual(de: u32, projeto: serde_json::Value) -> serde_json::Value {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: serde_json::json!({ "versao_formato": de }),
        projeto,
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::converter_em_cadeia(
        &mut d,
        de,
        VERSAO_FORMATO,
        arquivo::conversao::CONVERSOES,
    )
    .unwrap();
    d.projeto
}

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

/// O projeto de exemplo da versão 4 do formato: o [`projeto_completo`] mais vistas nomeadas,
/// pranchas (com carimbo e janelas de vista, uma delas solta e travada) e o desenho livre de uma
/// vista. Montado por transação, com identificadores fixos.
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

/// O projeto de exemplo da versão 5 do formato: o [`projeto_completo_v4`] (vistas nomeadas,
/// pranchas e o desenho livre de uma vista, da etapa 6A) mais o que a versão 5 acrescenta:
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
    let basculante = aereo["frentes"]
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
/// da versão 5): não abre direto no modelo, que só lê a versão atual.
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

/// A conversão 3 → 4 → 5 feita à mão sobre o JSON de um projeto (de propósito sem usar o código
/// do pacote): a versão do `meta` sobe para a atual e as tabelas `vistas` e `pranchas` entram
/// vazias (a 4 → 5 só sobe a versão).
pub fn projeto_v3_json_para_v5(mut v: serde_json::Value) -> Projeto {
    assert_eq!(v["meta"]["versao_formato"], 3);
    v["meta"]["versao_formato"] = serde_json::json!(VERSAO_FORMATO);
    v["vistas"] = serde_json::json!({});
    v["pranchas"] = serde_json::json!({});
    serde_json::from_value(v).expect("o projeto convertido à mão abre")
}

/// A conversão 4 → 5 feita à mão sobre o JSON de um projeto: só a versão do `meta` sobe.
pub fn projeto_v4_json_para_v5(mut v: serde_json::Value) -> Projeto {
    assert_eq!(v["meta"]["versao_formato"], 4);
    v["meta"]["versao_formato"] = serde_json::json!(VERSAO_FORMATO);
    serde_json::from_value(v).expect("o projeto convertido à mão abre")
}

/// As conversões 2 → 3, 3 → 4 e 4 → 5 feitas à mão sobre o JSON de um projeto (de propósito sem
/// usar o código do pacote, para os testes de conversão não conferirem o código com ele mesmo):
/// em cada desenho, `conteudo` vira `documento` (`{}` se vazio; senão
/// `{"legado_texto": <o texto>}`), a versão do `meta` sobe para a atual e as tabelas `vistas` e
/// `pranchas` entram vazias.
pub fn projeto_v2_json_para_v5(mut v: serde_json::Value) -> Projeto {
    v["meta"]["versao_formato"] = serde_json::json!(VERSAO_FORMATO);
    v["vistas"] = serde_json::json!({});
    v["pranchas"] = serde_json::json!({});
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
    serde_json::from_value(v).expect("o projeto convertido à mão abre")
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

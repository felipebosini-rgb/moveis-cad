//! A abertura de um projeto em segundo plano. Abrir (pelo diálogo, pelos recentes, pela linha de
//! comando), assumir a trava, abrir só para leitura, recuperar e descartar a recuperação leem o
//! arquivo e cada modelo importado (um .skp grande leva dezenas de segundos). Quem faz isso é uma
//! thread de trabalho (`abertura-projeto`); a janela segue respondendo, mostra o painel com a etapa
//! e a fração, e Cancelar pede a parada pelo `Acompanhamento`.
//!
//! Só uma abertura por vez. Enquanto ela corre, o projeto atual continua aberto e o painel modal
//! impede a edição. Quando a thread termina, o resultado volta à interface pelo canal e o tique
//! segue o caminho que pediu a abertura (ver [`AoAbrir`] e `arquivo_ui`).
//!
//! Este módulo não fala com o Slint: a decisão do tique ([`AberturaEmCurso::passo`]), o texto do
//! painel e a execução da tarefa são testados aqui com arquivos reais.

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};

use arquivo::{Configuracao, Erro, RecuperacaoPendente, TravaAlheia};
use editor::PuloDeModelo;
use importador::{Acompanhamento, Progresso};

use crate::importacao_fundo::fracao_da_barra;
use crate::projeto_aberto::{Aberta, FalhaRecuperacao, ProjetoAberto};

/// Mensagem da faixa quando a pessoa cancela a abertura de um projeto.
pub const MENSAGEM_CANCELADA: &str = "Abertura cancelada. O projeto atual continua aberto.";

/// O que a thread de trabalho faz. Cada caminho que abre um projeto tem a sua tarefa.
pub enum Tarefa {
    /// Abrir um arquivo para edição.
    Abrir(PathBuf),
    /// Assumir a trava de outra sessão (a pessoa confirmou).
    Assumir {
        caminho: PathBuf,
        alheia: Box<TravaAlheia>,
    },
    /// Abrir só para leitura (o projeto está travado por outra sessão).
    SomenteLeitura(PathBuf),
    /// Aplicar a recuperação pendente.
    Recuperar(Box<RecuperacaoPendente>),
    /// Descartar a recuperação pendente e abrir o projeto como foi salvo.
    Descartar(Box<RecuperacaoPendente>),
}

/// O que a thread devolve. [`Desfecho::Cancelada`] quando a pessoa pediu Cancelar: o que a leitura
/// achou depois do pedido é solto, e o projeto atual não muda.
pub enum Desfecho {
    /// O projeto pronto, com os textos dos avisos da abertura.
    Pronta(Box<ProjetoAberto>, Vec<String>),
    /// Outra sessão está com o projeto: a pessoa decide.
    Travada(Box<TravaAlheia>),
    /// Há alterações não salvas de uma sessão anterior: recuperar ou descartar.
    Recuperacao(Box<RecuperacaoPendente>),
    /// A recuperação não aplicou por erro de disco: continua pendente.
    FalhaRecuperacao(FalhaRecuperacao),
    /// Erro de disco ou de formato ao abrir.
    Erro(Erro),
    /// A pessoa cancelou.
    Cancelada,
    /// A thread de trabalho sumiu sem resultado.
    Interrompida,
}

/// O que o tique faz com o resultado (ou com o progresso), para quem pediu a abertura.
pub enum AoAbrir {
    /// Abrir um arquivo (diálogo, recentes, linha de comando). Com `descartar`, as alterações do
    /// projeto atual já foram descartadas de propósito.
    Abrir { caminho: PathBuf, descartar: bool },
    /// Assumir a trava de outra sessão: como abrir, mas o erro de trava mudada tem o seu diálogo.
    Assumir { caminho: PathBuf, descartar: bool },
    /// Abrir só para leitura, pelo diálogo de projeto travado.
    SomenteLeitura { caminho: PathBuf, descartar: bool },
    /// Recuperar a recuperação pendente. `ao_iniciar`: veio da abertura do programa.
    Recuperar { descartar: bool, ao_iniciar: bool },
    /// Descartar a recuperação pendente. `ao_iniciar`: veio da abertura do programa.
    Descartar { descartar: bool, ao_iniciar: bool },
}

impl AoAbrir {
    /// Se a abertura veio da abertura do programa (a recuperação que o programa oferece ao iniciar).
    pub fn ao_iniciar(&self) -> bool {
        matches!(
            self,
            AoAbrir::Recuperar {
                ao_iniciar: true,
                ..
            } | AoAbrir::Descartar {
                ao_iniciar: true,
                ..
            }
        )
    }
}

/// O que o tique recebe de uma abertura em curso.
pub enum Evento {
    /// A leitura segue: o painel mostra o texto, a fração da barra e se pode pular o modelo atual.
    Progresso {
        texto: String,
        fracao: f32,
        pode_pular: bool,
    },
    /// A leitura terminou (ou foi cancelada).
    Fim(Desfecho),
}

/// A abertura que não começou: a thread não subiu. A tarefa e o pedido voltam para quem chamou,
/// que decide o que mostrar (uma recuperação pendente volta ao diálogo, e não some).
pub struct FalhaAoIniciar {
    pub erro: io::Error,
    pub tarefa: Tarefa,
    pub ao_abrir: AoAbrir,
}

/// Uma abertura lendo em segundo plano.
pub struct AberturaEmCurso {
    nome: String,
    pub ao_abrir: AoAbrir,
    acomp: Acompanhamento,
    pular: PuloDeModelo,
    resposta: Receiver<Desfecho>,
}

impl AberturaEmCurso {
    /// Começa a tarefa numa thread de trabalho. `nome` é o do arquivo, para o painel e as mensagens.
    /// Se a thread não sobe, a tarefa volta em [`FalhaAoIniciar`] (a tarefa é guardada num campo
    /// compartilhado: a thread a retira dele, e se não chegou a subir, quem chamou a retira).
    pub fn iniciar(
        nome: String,
        tarefa: Tarefa,
        ao_abrir: AoAbrir,
        cfg: Configuracao,
    ) -> Result<Self, FalhaAoIniciar> {
        let acomp = Acompanhamento::default();
        let pular = PuloDeModelo::novo();
        let (enviar, resposta) = mpsc::channel();
        let acomp_da_thread = acomp.clone();
        let pular_da_thread = pular.clone();
        let guarda = Arc::new(Mutex::new(Some(tarefa)));
        let guarda_da_thread = Arc::clone(&guarda);
        let subiu = std::thread::Builder::new()
            .name("abertura-projeto".into())
            .spawn(move || {
                let desfecho = match trava(&guarda_da_thread).take() {
                    Some(tarefa) => {
                        executar_com_pulo(tarefa, &cfg, &acomp_da_thread, Some(&pular_da_thread))
                    }
                    None => Desfecho::Interrompida,
                };
                // Se a janela já não espera (fechou, ou a abertura foi abandonada), o resultado
                // é descartado, e com ele o projeto que se leu.
                let _ = enviar.send(desfecho);
            });
        match subiu {
            Ok(_) => Ok(Self {
                nome,
                ao_abrir,
                acomp,
                pular,
                resposta,
            }),
            Err(erro) => {
                // Com a thread que não subiu, o closure nunca rodou: a tarefa ainda está na guarda.
                let tarefa = trava(&guarda)
                    .take()
                    .expect("a tarefa fica na guarda quando a thread não sobe");
                Err(FalhaAoIniciar {
                    erro,
                    tarefa,
                    ao_abrir,
                })
            }
        }
    }

    /// Se a parada já foi pedida.
    pub fn cancelando(&self) -> bool {
        self.acomp.cancelado()
    }

    /// Pede a parada. O que a leitura achar depois disso vira [`Desfecho::Cancelada`].
    pub fn cancelar(&self) {
        self.acomp.cancelar();
    }

    /// Pede para pular apenas o modelo que está sendo lido agora, mantendo o restante do projeto.
    pub fn pular_modelo(&self) {
        self.pular.pular_atual();
    }

    /// Se há um pedido ativo para pular o modelo atual.
    pub fn pulando_modelo(&self) -> bool {
        self.pular.pulando_atual()
    }

    /// O que o tique faz agora: o progresso enquanto a leitura segue, e o fim quando ela termina.
    /// Depois de [`AberturaEmCurso::cancelar`], nenhum resultado abre projeto.
    pub fn passo(&self) -> Evento {
        match self.resposta.try_recv() {
            Ok(desfecho) => Evento::Fim(self.ao_terminar(desfecho)),
            Err(TryRecvError::Empty) => {
                let progresso = self.acomp.progresso();
                let cancelando = self.cancelando();
                let pulando = self.pulando_modelo();
                let pode_pular = !progresso.rotulo.is_empty() && !cancelando && !pulando;
                let texto = if cancelando {
                    format!("Cancelando a abertura de «{}»…", self.nome)
                } else if pulando && !progresso.rotulo.is_empty() {
                    format!(
                        "Abrindo «{}»…\n{}\nPulando este modelo…",
                        self.nome, progresso.rotulo
                    )
                } else {
                    texto_do_painel(&self.nome, &progresso)
                };
                Evento::Progresso {
                    texto,
                    fracao: fracao_da_barra(&progresso),
                    pode_pular,
                }
            }
            Err(TryRecvError::Disconnected) => Evento::Fim(Desfecho::Interrompida),
        }
    }

    fn ao_terminar(&self, desfecho: Desfecho) -> Desfecho {
        if self.cancelando() {
            // Quem cancelou não recebe o projeto: o que chegou é solto aqui.
            drop(desfecho);
            return Desfecho::Cancelada;
        }
        desfecho
    }
}

/// O painel da abertura: "Abrindo «nome»…"; depois, se há, o rótulo do que está sendo lido ("Lendo
/// modelo 2 de 5: cozinha.skp"); e por último a etapa e a porcentagem (sem porcentagem, só a etapa).
/// Sem etapa ainda, diz que se lê o arquivo.
pub fn texto_do_painel(nome: &str, progresso: &Progresso) -> String {
    let etapa = if progresso.etapa.is_empty() {
        "Lendo o arquivo"
    } else {
        progresso.etapa.as_str()
    };
    let linha_da_etapa = match progresso.fracao.filter(|f| f.is_finite()) {
        Some(fracao) => format!("{etapa} · {:.0}%", fracao.clamp(0.0, 1.0) * 100.0),
        None => etapa.to_owned(),
    };
    if progresso.rotulo.is_empty() {
        format!("Abrindo «{nome}»…\n{linha_da_etapa}")
    } else {
        format!("Abrindo «{nome}»…\n{}\n{linha_da_etapa}", progresso.rotulo)
    }
}

/// Trava de um campo compartilhado; envenenada por um panic de outra thread, ainda se lê.
fn trava<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Executa a tarefa (na thread de trabalho, ou direto nos testes). Se a parada foi pedida no
/// meio, o resultado vira [`Desfecho::Cancelada`] e o projeto que se leu é solto.
#[cfg(test)]
pub fn executar(tarefa: Tarefa, cfg: &Configuracao, acomp: &Acompanhamento) -> Desfecho {
    executar_com_pulo(tarefa, cfg, acomp, None)
}

/// Como [`executar`], aceitando um sinal de pulo por modelo durante a leitura.
pub fn executar_com_pulo(
    tarefa: Tarefa,
    cfg: &Configuracao,
    acomp: &Acompanhamento,
    pular: Option<&PuloDeModelo>,
) -> Desfecho {
    let desfecho = match tarefa {
        Tarefa::Abrir(caminho) => da_aberta(ProjetoAberto::abrir_acompanhado_com_pulo(
            &caminho, cfg, acomp, pular,
        )),
        Tarefa::Assumir { caminho, alheia } => da_aberta(
            ProjetoAberto::assumir_acompanhado_com_pulo(&caminho, &alheia, cfg, acomp, pular),
        ),
        Tarefa::SomenteLeitura(caminho) => {
            match ProjetoAberto::abrir_somente_leitura_acompanhado_com_pulo(
                &caminho, cfg, acomp, pular,
            ) {
                Ok(Some((projeto, textos))) => Desfecho::Pronta(Box::new(projeto), textos),
                Ok(None) => Desfecho::Cancelada,
                Err(erro) => Desfecho::Erro(erro),
            }
        }
        Tarefa::Recuperar(pendente) => da_recuperacao(
            ProjetoAberto::recuperar_acompanhado_com_pulo(*pendente, cfg, acomp, pular),
        ),
        Tarefa::Descartar(pendente) => da_recuperacao(
            ProjetoAberto::descartar_recuperacao_acompanhado_com_pulo(*pendente, cfg, acomp, pular),
        ),
    };
    if acomp.cancelado() {
        drop(desfecho);
        return Desfecho::Cancelada;
    }
    // O cache de impressões de geometria do projeto aberto é preenchido aqui, em segundo plano: a
    // primeira importação não calcula na tela as impressões de todas as malhas.
    if let Desfecho::Pronta(projeto, _) = &desfecho {
        projeto.sessao.aquecer_impressoes_de_geometria();
    }
    desfecho
}

fn da_aberta(resultado: Result<Option<Aberta>, Erro>) -> Desfecho {
    match resultado {
        Ok(None) => Desfecho::Cancelada,
        Ok(Some(Aberta::Pronta(projeto, textos))) => Desfecho::Pronta(projeto, textos),
        Ok(Some(Aberta::Travada(alheia))) => Desfecho::Travada(alheia),
        Ok(Some(Aberta::Recuperacao(pendente))) => Desfecho::Recuperacao(pendente),
        Err(erro) => Desfecho::Erro(erro),
    }
}

fn da_recuperacao(
    resultado: Result<Option<(ProjetoAberto, Vec<String>)>, FalhaRecuperacao>,
) -> Desfecho {
    match resultado {
        Ok(None) => Desfecho::Cancelada,
        Ok(Some((projeto, textos))) => Desfecho::Pronta(Box::new(projeto), textos),
        Err(falha) => Desfecho::FalhaRecuperacao(falha),
    }
}

#[cfg(test)]
mod testes {
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    use importador::recursos::SemRecursos;
    use modelo::Projeto;

    use super::*;

    const OBJ: &str = "o tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\n";

    /// Pasta temporária do teste (apagada ao fim), com a recuperação dentro dela.
    struct Pasta(PathBuf);

    impl Pasta {
        fn nova() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "axarq-abertura-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("criar a pasta do teste");
            Pasta(p)
        }

        fn arquivo(&self, nome: &str) -> PathBuf {
            self.0.join(nome)
        }

        fn cfg(&self) -> Configuracao {
            let mut c = Configuracao::padrao();
            c.pasta_recuperacao = Some(self.0.join("recuperacao"));
            c
        }
    }

    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Um `.axarq` com uma decoração importada (um triângulo) salvo em `destino`.
    fn gravar_projeto_com_decoracao(pasta: &Pasta, destino: &Path) {
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &pasta.cfg());
        p.sessao
            .importar_decoracao(OBJ.as_bytes(), "tri.obj", &SemRecursos)
            .expect("importar a decoração do teste");
        p.salvar_como(destino).expect("salvar o projeto do teste");
        p.encerrar(false).expect("fechar o projeto do teste");
    }

    /// Espera o fim da abertura (no máximo 10 s), contando os passos de progresso.
    fn esperar(abertura: &AberturaEmCurso) -> Desfecho {
        let limite = Instant::now() + Duration::from_secs(10);
        loop {
            match abertura.passo() {
                Evento::Fim(desfecho) => return desfecho,
                Evento::Progresso { .. } => {}
            }
            assert!(Instant::now() < limite, "a abertura não terminou em 10 s");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn pronta(desfecho: Desfecho) -> (ProjetoAberto, Vec<String>) {
        match desfecho {
            Desfecho::Pronta(p, textos) => (*p, textos),
            outro => panic!("devia abrir o projeto, veio {:?}", nome_do_desfecho(&outro)),
        }
    }

    fn nome_do_desfecho(d: &Desfecho) -> &'static str {
        match d {
            Desfecho::Pronta(..) => "pronta",
            Desfecho::Travada(_) => "travada",
            Desfecho::Recuperacao(_) => "recuperação",
            Desfecho::FalhaRecuperacao(_) => "falha de recuperação",
            Desfecho::Erro(_) => "erro",
            Desfecho::Cancelada => "cancelada",
            Desfecho::Interrompida => "interrompida",
        }
    }

    /// Quantas decorações a cena do projeto mostra.
    fn decoracoes(p: &mut ProjetoAberto) -> usize {
        p.sessao
            .cena()
            .objetos
            .iter()
            .filter(|o| matches!(o.referencia, vista3d::ReferenciaObjeto::Decoracao { .. }))
            .count()
    }

    #[test]
    fn abrir_em_fundo_devolve_o_mesmo_que_o_sincrono_com_decoracao_importada() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        gravar_projeto_com_decoracao(&pasta, &destino);

        // O sincrono primeiro, e fechado: o arquivo tem uma trava só.
        let (mut sincrono, textos_sincrono) = pronta(
            match ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() {
                Aberta::Pronta(p, t) => Desfecho::Pronta(p, t),
                _ => panic!("o arquivo devia abrir direto"),
            },
        );
        let projeto_sincrono = sincrono.sessao.projeto().clone();
        assert_eq!(decoracoes(&mut sincrono), 1, "a decoração reabre");
        sincrono.encerrar(false).unwrap();

        let abertura = AberturaEmCurso::iniciar(
            "obra.axarq".into(),
            Tarefa::Abrir(destino.clone()),
            AoAbrir::Abrir {
                caminho: destino.clone(),
                descartar: false,
            },
            pasta.cfg(),
        )
        .unwrap_or_else(|falha| panic!("a thread de abertura: {}", falha.erro));
        let (mut em_fundo, textos_fundo) = pronta(esperar(&abertura));

        assert_eq!(em_fundo.sessao.projeto(), &projeto_sincrono);
        assert_eq!(textos_fundo, textos_sincrono);
        assert_eq!(decoracoes(&mut em_fundo), 1, "a decoração reabre em fundo");
        assert_eq!(em_fundo.caminho(), Some(destino.as_path()));
        assert!(!em_fundo.alterado());
        em_fundo.encerrar(false).unwrap();
    }

    #[test]
    fn cancelar_a_abertura_nao_entrega_projeto_e_libera_a_trava() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        gravar_projeto_com_decoracao(&pasta, &destino);

        // Cancelada logo depois de começar: qualquer resultado que chegue vira Cancelada.
        let abertura = AberturaEmCurso::iniciar(
            "obra.axarq".into(),
            Tarefa::Abrir(destino.clone()),
            AoAbrir::Abrir {
                caminho: destino.clone(),
                descartar: false,
            },
            pasta.cfg(),
        )
        .unwrap_or_else(|falha| panic!("a thread de abertura: {}", falha.erro));
        abertura.cancelar();
        assert!(matches!(esperar(&abertura), Desfecho::Cancelada));

        // A trava foi solta: o arquivo abre de novo, direto, para quem pedir depois.
        let (mut depois, _) = pronta(
            match ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() {
                Aberta::Pronta(p, t) => Desfecho::Pronta(p, t),
                _ => panic!("a trava devia estar solta"),
            },
        );
        assert_eq!(decoracoes(&mut depois), 1);
        depois.encerrar(false).unwrap();
    }

    #[test]
    fn cancelar_antes_de_abrir_nao_olha_o_arquivo() {
        // O caminho não existe: se a leitura começasse, daria erro. Cancelada prova que ela não
        // começou (nem leu o pacote, nem pegou a trava).
        let pasta = Pasta::nova();
        let inexistente = pasta.arquivo("nao-existe.axarq");
        let acomp = Acompanhamento::default();
        acomp.cancelar();
        let desfecho = executar(Tarefa::Abrir(inexistente.clone()), &pasta.cfg(), &acomp);
        assert!(matches!(desfecho, Desfecho::Cancelada));
        let (_dono, alheia) = travada_de_teste(&pasta);
        assert!(matches!(
            executar(
                Tarefa::SomenteLeitura(inexistente.clone()),
                &pasta.cfg(),
                &acomp
            ),
            Desfecho::Cancelada
        ));
        assert!(matches!(
            executar(
                Tarefa::Assumir {
                    caminho: inexistente.clone(),
                    alheia: Box::new(alheia),
                },
                &pasta.cfg(),
                &acomp
            ),
            Desfecho::Cancelada
        ));
        // E o arquivo de verdade continua abrível, sem trava presa.
        let destino = pasta.arquivo("obra.axarq");
        gravar_projeto_com_decoracao(&pasta, &destino);
        let desfecho = executar(Tarefa::Abrir(destino.clone()), &pasta.cfg(), &acomp);
        assert!(matches!(desfecho, Desfecho::Cancelada));
        let (p, _) = pronta(
            match ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() {
                Aberta::Pronta(p, t) => Desfecho::Pronta(p, t),
                _ => panic!("devia abrir"),
            },
        );
        drop(p);
    }

    /// Um arquivo com a trava tomada por um projeto aberto (o dono, devolvido para ficar vivo
    /// enquanto o teste precisa da trava), e a trava vista por quem chega depois (para o `Assumir`).
    fn travada_de_teste(pasta: &Pasta) -> (ProjetoAberto, TravaAlheia) {
        let destino = pasta.arquivo("travada.axarq");
        gravar_projeto_com_decoracao(pasta, &destino);
        let (dono, _) = pronta(
            match ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() {
                Aberta::Pronta(p, t) => Desfecho::Pronta(p, t),
                _ => panic!("devia abrir o dono da trava"),
            },
        );
        match ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() {
            Aberta::Travada(t) => (dono, *t),
            _ => panic!("devia estar travado"),
        }
    }

    /// Uma abertura com o desfecho já pronto no canal (a thread não roda): o caso "o resultado
    /// chegou e a pessoa cancelou antes de o tique ver".
    fn abertura_com_desfecho(desfecho: Desfecho, acomp: Acompanhamento) -> AberturaEmCurso {
        let (enviar, resposta) = mpsc::channel();
        enviar.send(desfecho).expect("o canal da abertura de teste");
        AberturaEmCurso {
            nome: "obra.axarq".into(),
            ao_abrir: AoAbrir::Abrir {
                caminho: PathBuf::from("obra.axarq"),
                descartar: false,
            },
            acomp,
            pular: PuloDeModelo::novo(),
            resposta,
        }
    }

    #[test]
    fn cancelar_depois_de_montada_solta_o_projeto_e_a_trava() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        gravar_projeto_com_decoracao(&pasta, &destino);
        let (p, textos) = pronta(
            match ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() {
                Aberta::Pronta(p, t) => Desfecho::Pronta(p, t),
                _ => panic!("devia abrir"),
            },
        );
        // O projeto já montado chega ao tique, e a pessoa cancela antes de ele ver.
        let abertura = abertura_com_desfecho(
            Desfecho::Pronta(Box::new(p), textos),
            Acompanhamento::default(),
        );
        abertura.cancelar();
        assert!(matches!(abertura.passo(), Evento::Fim(Desfecho::Cancelada)));
        // O projeto cancelado foi solto: o arquivo reabre direto, com a decoração e sem recuperação.
        let (mut depois, _) = pronta(
            match ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() {
                Aberta::Pronta(p, t) => Desfecho::Pronta(p, t),
                _ => panic!("a trava devia estar solta, sem recuperação"),
            },
        );
        assert_eq!(decoracoes(&mut depois), 1);
        depois.encerrar(false).unwrap();
    }

    #[test]
    fn cancelar_a_recuperacao_depois_de_montada_a_oferece_de_novo() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        gravar_projeto_com_decoracao(&pasta, &destino);
        // Alteração depois da gravação, e queda: o programa some sem fechar (a trava solta, a
        // recuperação fica no disco).
        let (mut p, _) = pronta(
            match ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() {
                Aberta::Pronta(p, t) => Desfecho::Pronta(p, t),
                _ => panic!("devia abrir"),
            },
        );
        p.sessao
            .importar_decoracao(OBJ.as_bytes(), "outra.obj", &SemRecursos)
            .expect("alterar o projeto");
        // As alterações chegam ao arquivo de recuperação pelo `drenar` (como na queda do teste de
        // `projeto_aberto`); sem isso não há o que oferecer.
        assert!(p.drenar().is_empty());
        drop(p);
        let Aberta::Recuperacao(pendente) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("devia oferecer a recuperação");
        };
        let passos = pendente.passos();
        let (recuperado, textos) = match ProjetoAberto::recuperar(*pendente, &pasta.cfg()) {
            Ok(par) => par,
            Err(_) => panic!("a recuperação devia aplicar"),
        };
        assert!(textos.is_empty(), "{textos:?}");
        // Cancelada depois de montada: o projeto é solto, e a recuperação volta com os mesmos passos.
        let abertura = abertura_com_desfecho(
            Desfecho::Pronta(Box::new(recuperado), textos),
            Acompanhamento::default(),
        );
        abertura.cancelar();
        assert!(matches!(abertura.passo(), Evento::Fim(Desfecho::Cancelada)));
        let Aberta::Recuperacao(de_novo) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("a recuperação devia ser oferecida de novo");
        };
        assert_eq!(de_novo.passos(), passos, "os mesmos passos");
        drop(de_novo);
    }

    #[test]
    fn o_painel_mostra_o_rotulo_do_modelo_e_a_barra_geral() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        gravar_projeto_com_decoracao(&pasta, &destino);
        let acomp = Acompanhamento::default();
        // Segundo de cinco modelos, a meio caminho do modelo: o rótulo fica mesmo com a etapa
        // trocada pelo leitor, e a barra é a do total (2 de 5 mais a metade de um).
        acomp.rotulo("Lendo modelo 2 de 5: cozinha.skp");
        acomp.trecho(0.2, 0.4);
        acomp.etapa("Analisando peças", 4);
        acomp.avancar(2);
        let (_envia, resposta) = mpsc::channel::<Desfecho>();
        let abertura = AberturaEmCurso {
            nome: "obra.axarq".into(),
            ao_abrir: AoAbrir::Abrir {
                caminho: destino,
                descartar: false,
            },
            acomp,
            pular: PuloDeModelo::novo(),
            resposta,
        };
        let Evento::Progresso {
            texto,
            fracao,
            pode_pular,
        } = abertura.passo()
        else {
            panic!("a leitura segue: devia haver progresso");
        };
        assert_eq!(
            texto,
            "Abrindo «obra.axarq»…\nLendo modelo 2 de 5: cozinha.skp\nAnalisando peças · 30%"
        );
        assert!((fracao - 0.3).abs() < 1e-6, "fração geral: {fracao}");
        assert!(pode_pular, "durante a leitura de um modelo, pode pular");
    }

    #[test]
    fn arquivo_que_nao_existe_vira_erro_e_nao_cancelada() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("sumiu.axarq");
        let abertura = AberturaEmCurso::iniciar(
            "sumiu.axarq".into(),
            Tarefa::Abrir(destino.clone()),
            AoAbrir::Abrir {
                caminho: destino,
                descartar: false,
            },
            pasta.cfg(),
        )
        .unwrap_or_else(|falha| panic!("a thread de abertura: {}", falha.erro));
        assert!(matches!(esperar(&abertura), Desfecho::Erro(_)));
    }

    #[test]
    fn o_painel_diz_o_arquivo_a_etapa_e_a_porcentagem() {
        let com_fracao = Progresso {
            etapa: "Lendo o .skp".into(),
            rotulo: "Lendo modelo 2 de 5: cozinha.skp".into(),
            fracao: Some(0.4),
        };
        assert_eq!(
            texto_do_painel("obra.axarq", &com_fracao),
            "Abrindo «obra.axarq»…\nLendo modelo 2 de 5: cozinha.skp\nLendo o .skp · 40%"
        );
        let sem_fracao = Progresso {
            etapa: String::new(),
            rotulo: String::new(),
            fracao: None,
        };
        assert_eq!(
            texto_do_painel("obra.axarq", &sem_fracao),
            "Abrindo «obra.axarq»…\nLendo o arquivo"
        );
        let sem_rotulo = Progresso {
            etapa: "Lendo o .skp".into(),
            rotulo: String::new(),
            fracao: None,
        };
        assert_eq!(
            texto_do_painel("obra.axarq", &sem_rotulo),
            "Abrindo «obra.axarq»…\nLendo o .skp"
        );
    }

    #[test]
    fn assumir_e_somente_leitura_passam_pela_mesma_execucao() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        gravar_projeto_com_decoracao(&pasta, &destino);
        let desfecho = executar(
            Tarefa::SomenteLeitura(destino.clone()),
            &pasta.cfg(),
            &Acompanhamento::default(),
        );
        let (p, _) = pronta(desfecho);
        assert!(p.somente_leitura());
        drop(p);
    }

    #[test]
    fn cancelar_assumir_nao_rouba_a_trava_alheia() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        gravar_projeto_com_decoracao(&pasta, &destino);

        let Aberta::Pronta(mut dono, _) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("primeira sessão devia abrir");
        };
        let Aberta::Travada(alheia) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() else {
            panic!("segunda sessão devia ver a trava alheia");
        };
        let id_dono = alheia.dados.as_ref().expect("dados da trava").id_sessao;

        let acomp = Acompanhamento::default();
        acomp.cancelar();
        let desfecho = executar_com_pulo(
            Tarefa::Assumir {
                caminho: destino.clone(),
                alheia,
            },
            &pasta.cfg(),
            &acomp,
            None,
        );
        assert!(matches!(desfecho, Desfecho::Cancelada));

        // A trava continua intacta com o dono original.
        let Aberta::Travada(ainda_do_dono) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("a trava original devia permanecer intacta após cancelar Assumir");
        };
        assert_eq!(
            ainda_do_dono
                .dados
                .as_ref()
                .expect("dados da trava")
                .id_sessao,
            id_dono
        );
        dono.encerrar(false).unwrap();
    }

    #[test]
    fn pular_modelo_durante_abertura_em_fundo_abre_o_restante_com_aviso() {
        use std::fmt::Write as _;

        let pasta = Pasta::nova();
        let destino = pasta.arquivo("dois-modelos.axarq");
        let mut obj_grande = String::from("o grande\n");
        let n_tris = 40_000usize;
        for i in 0..=n_tris {
            let x = i as f64;
            let _ = writeln!(obj_grande, "v {x} 0 0\nv {x} 50 0");
        }
        for i in 0..n_tris {
            let a = 2 * i + 1;
            let b = a + 1;
            let c = a + 2;
            let _ = writeln!(obj_grande, "f {a} {b} {c}");
        }
        {
            let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &pasta.cfg());
            p.sessao
                .importar_decoracao(obj_grande.as_bytes(), "grande.obj", &SemRecursos)
                .unwrap();
            p.sessao
                .importar_decoracao(OBJ.as_bytes(), "pequeno.obj", &SemRecursos)
                .unwrap();
            p.salvar_como(&destino).unwrap();
            p.encerrar(false).unwrap();
        }

        // O pedido de pulo sai do próprio leitor: a primeira consulta de cancelamento feita com o rótulo
        // do modelo grande (todo leitor consulta enquanto lê) já pede o pulo. Assim a leitura dele ainda
        // está em curso, sem depender do relógio. O modelo pequeno não entra nesse caso.
        let pular = PuloDeModelo::novo();
        let acomp = Acompanhamento::default();
        let pediu = Arc::new(AtomicBool::new(false));
        {
            let pular = pular.clone();
            let pediu = Arc::clone(&pediu);
            acomp.definir_gancho_de_consultas(move |progresso| {
                if progresso.rotulo.contains("grande.obj") && !pediu.swap(true, Ordering::SeqCst) {
                    pular.pular_atual();
                }
            });
        }
        let desfecho =
            executar_com_pulo(Tarefa::Abrir(destino), &pasta.cfg(), &acomp, Some(&pular));
        // `pediu` só prova que o gancho viu o rótulo do modelo grande. Se o pulo não tivesse efeito,
        // as asserções abaixo falhariam (o grande abriria, e não haveria o aviso).
        assert!(
            pediu.load(Ordering::SeqCst),
            "nenhuma leitura consultou o cancelamento com o modelo grande"
        );
        let (mut p, textos) = pronta(desfecho);
        assert_eq!(decoracoes(&mut p), 1, "só o modelo pequeno devia abrir");
        assert!(
            textos.iter().any(|t| t.contains("grande.obj")),
            "esperava aviso citando grande.obj, veio {textos:?}"
        );
        p.encerrar(false).unwrap();
    }
}

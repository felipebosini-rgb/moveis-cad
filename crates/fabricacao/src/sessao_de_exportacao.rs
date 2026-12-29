//! A lógica da tela de exportação, sem interface: escolher o perfil, ver os erros e avisos
//! (levando até a peça), dar ciência dos avisos e exportar.
//!
//! # Fluxo
//!
//! 1. [`SessaoDeExportacao::nova`] com o perfil inicial; [`escolher_perfil`](SessaoDeExportacao::escolher_perfil)
//!    troca de perfil (a verificação e as ciências anteriores caem: os avisos dependem do perfil).
//! 2. [`verificar`](SessaoDeExportacao::verificar) roda as travas sem gerar arquivo. Chame de novo
//!    sempre que o projeto mudar; as ciências de avisos que sumiram são esquecidas.
//! 3. [`linhas_para_tela`](SessaoDeExportacao::linhas_para_tela) devolve a lista plana para a
//!    interface; cada linha traz a chave estável do aviso ([`chave_do_aviso`]) para
//!    [`aceitar_chave`](SessaoDeExportacao::aceitar_chave), e a chapa e o móvel para "levar até a peça".
//! 4. [`pode_exportar`](SessaoDeExportacao::pode_exportar) diz se o botão vale e se a exportação
//!    será parcial (só usinagem bloqueada).
//! 5. [`exportar`](SessaoDeExportacao::exportar) gera e grava a pasta (nunca sobrescreve).
//! 6. [`linhas_para_colar`](SessaoDeExportacao::linhas_para_colar) devolve o texto da lista para
//!    colar no programa da central, com as mesmas travas da exportação e sem gravar nada.
//!
//! A ciência vale por "este aviso nesta peça" (a chave de [`chave_do_aviso`]) e fica no
//! `resumo.txt` pela própria [`exportar`](crate::exportar::exportar).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use modelo::{Chapa, Id, ItemFerragem, Movel, Projeto};

use crate::exportar::{
    ErroExportacao, atinge, chave_do_aviso, exportar, gravar_pasta, livres, saidas_ligadas,
    verificar_exportacao,
};
use crate::lista::{linhas_da_lista, linhas_para_colar};
use crate::peca::{ferragens_do_projeto, pecas_do_projeto};
use crate::perfil::{ErroPerfil, Perfil};
use crate::verificacao::{Nivel, Saidas, Verificacao, ciencia_um_a_um, saidas_bloqueadas};

/// Por que a exportação não pode sair agora.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Motivo {
    /// Falta chamar [`SessaoDeExportacao::verificar`] (nada foi conferido ainda).
    NaoVerificado,
    /// O projeto passado não é o que foi conferido (trocou ou foi alterado depois).
    ProjetoMudou,
    PerfilInvalido(Vec<ErroPerfil>),
    /// Há erro e nenhuma das saídas ligadas fica livre.
    Erros(usize),
    /// Avisos sem ciência.
    AvisosPendentes(usize),
}

impl fmt::Display for Motivo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Motivo::NaoVerificado => write!(f, "confira o projeto antes de exportar"),
            Motivo::ProjetoMudou => write!(
                f,
                "o projeto mudou depois da conferência: confira de novo antes de exportar"
            ),
            Motivo::PerfilInvalido(e) => write!(f, "o perfil tem {} problema(s)", e.len()),
            Motivo::Erros(n) => write!(
                f,
                "{n} erro(s) impedem a exportação: corrija as peças indicadas"
            ),
            Motivo::AvisosPendentes(n) => {
                write!(f, "{n} aviso(s) esperam a sua ciência para exportar")
            }
        }
    }
}

/// O que sairá se o usuário exportar agora.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Liberacao {
    /// Saídas ligadas no perfil que nenhum erro bloqueia (o `resumo.txt` sai sempre).
    pub saidas: Saidas,
    /// Há saída ligada no perfil que não sairá.
    pub parcial: bool,
    /// Texto para a tela quando é parcial: diz o que não sai e por quê.
    pub mensagem: Option<String>,
}

/// Por que a exportação falhou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDaSessao {
    NaoPode(Motivo),
    /// O gerador recusou (por exemplo, o projeto mudou depois da verificação).
    Exportacao(ErroExportacao),
    /// Falha ao gravar a pasta.
    Gravacao(String),
}

impl fmt::Display for ErroDaSessao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDaSessao::NaoPode(m) => write!(f, "{m}"),
            ErroDaSessao::Exportacao(e) => write!(f, "{e}"),
            ErroDaSessao::Gravacao(m) => write!(f, "não foi possível gravar a pasta: {m}"),
        }
    }
}

/// A lista copiada para colar no programa da central (ver [`SessaoDeExportacao::linhas_para_colar`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhasCopiadas {
    /// Tabulação entre as células e `\r\n` no fim de cada linha.
    pub texto: String,
    /// Linhas de peça e de ferragem, sem a de títulos.
    pub linhas: usize,
}

/// Por que as linhas não foram copiadas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDaCopia {
    /// As mesmas travas da exportação (ver [`Motivo`]).
    NaoPode(Motivo),
    /// A saída "Lista" não sai neste perfil (desligada, ou bloqueada por erro).
    ListaNaoSai,
    /// O projeto não tem nenhuma linha de peça ou de ferragem.
    SemLinhas,
}

impl fmt::Display for ErroDaCopia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDaCopia::NaoPode(m) => write!(f, "{m}"),
            ErroDaCopia::ListaNaoSai => write!(
                f,
                "a lista não sai neste perfil: ligue a saída Lista ou corrija os erros"
            ),
            ErroDaCopia::SemLinhas => write!(f, "o projeto não tem peça para copiar"),
        }
    }
}

impl std::error::Error for ErroDaCopia {}

impl std::error::Error for ErroDaSessao {}

/// Resultado de uma exportação gravada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultadoDaExportacao {
    /// A pasta criada.
    pub pasta: PathBuf,
    /// Saídas que de fato saíram.
    pub geradas: Saidas,
    /// Saiu menos do que o perfil liga.
    pub parcial: bool,
    pub arquivos: usize,
    /// Por que alguma saída livre caiu (DXF, etiquetas ou plano): um texto por motivo.
    pub falhas: Vec<String>,
    /// Informações do plano de corte, para quem exporta (vazio = nada a dizer).
    pub informacoes: Vec<String>,
}

/// Uma linha da lista da tela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDaTela {
    pub nivel: Nivel,
    pub codigo: &'static str,
    pub mensagem: String,
    /// Número da peça (`A-03-12`), quando há.
    pub numero_peca: Option<String>,
    /// Para "levar até a peça": a chapa e o móvel a selecionar.
    pub chapa: Option<Id<Chapa>>,
    pub movel: Option<Id<Movel>>,
    /// Para o atalho "Conferir esta ferragem" da linha do FB009: o item do projeto envolvido.
    pub ferragem: Option<Id<ItemFerragem>>,
    /// Chave estável do aviso, para [`SessaoDeExportacao::aceitar_chave`].
    pub chave: String,
    /// Só aviso pede ciência.
    pub pede_ciencia: bool,
    /// Ciência dada.
    pub aceito: bool,
    /// Saídas que este achado bloqueia (só vale para erro).
    pub bloqueia: Saidas,
}

/// Estado da tela de exportação.
#[derive(Clone, Debug)]
pub struct SessaoDeExportacao {
    perfil: Perfil,
    /// `None` até a primeira [`verificar`](Self::verificar) deste perfil.
    verificacoes: Option<Vec<Verificacao>>,
    /// Cópia do projeto que foi conferido: a conferência e as ciências só valem para ele.
    conferido: Option<Projeto>,
    avisos_aceitos: BTreeSet<String>,
}

fn nome_da_saida(s: Saidas) -> Vec<&'static str> {
    let mut v = Vec::new();
    if s.lista {
        v.push("lista");
    }
    if s.orcamento {
        v.push("orçamento");
    }
    if s.etiquetas {
        v.push("etiquetas");
    }
    if s.furacao_na_etiqueta && !s.etiquetas {
        v.push("furação nas etiquetas");
    }
    if s.dxf {
        v.push("DXF");
    }
    if s.plano {
        v.push("plano de corte");
    }
    if s.chapas {
        v.push("DXF por chapa");
    }
    if s.gcode {
        v.push("G-code");
    }
    v
}

impl SessaoDeExportacao {
    pub fn nova(perfil: Perfil) -> Self {
        SessaoDeExportacao {
            perfil,
            verificacoes: None,
            conferido: None,
            avisos_aceitos: BTreeSet::new(),
        }
    }

    pub fn perfil(&self) -> &Perfil {
        &self.perfil
    }

    /// Troca o perfil. Perfil inválido é recusado (a sessão não muda). Trocar descarta a
    /// verificação e as ciências: os avisos mudam com o perfil.
    pub fn escolher_perfil(&mut self, perfil: Perfil) -> Result<(), Vec<ErroPerfil>> {
        let erros = perfil.validar();
        if !erros.is_empty() {
            return Err(erros);
        }
        self.perfil = perfil;
        self.verificacoes = None;
        self.conferido = None;
        self.avisos_aceitos.clear();
        Ok(())
    }

    /// Roda as travas do perfil escolhido sem gerar arquivo. Esquece a ciência de avisos que
    /// não existem mais. Devolve a quantidade de achados.
    pub fn verificar(&mut self, projeto: &Projeto) -> usize {
        let achados = verificar_exportacao(projeto, &self.perfil);
        let existentes: BTreeSet<String> = achados.iter().map(chave_do_aviso).collect();
        self.avisos_aceitos.retain(|k| existentes.contains(k));
        let n = achados.len();
        self.verificacoes = Some(achados);
        self.conferido = Some(projeto.clone());
        n
    }

    /// As verificações da última conferência, com `aceito` marcado.
    pub fn verificacoes(&self) -> Vec<Verificacao> {
        let mut v = self.verificacoes.clone().unwrap_or_default();
        for x in &mut v {
            if x.nivel == Nivel::Aviso && self.avisos_aceitos.contains(&chave_do_aviso(x)) {
                x.aceito = true;
            }
        }
        v
    }

    /// As verificações agrupadas por nível (erros, avisos, informações), cada grupo na ordem
    /// determinística da exportação.
    pub fn por_nivel(&self) -> BTreeMap<Nivel, Vec<Verificacao>> {
        let mut m: BTreeMap<Nivel, Vec<Verificacao>> = BTreeMap::new();
        for v in self.verificacoes() {
            m.entry(v.nivel).or_default().push(v);
        }
        m
    }

    /// Quantos achados há de cada nível (para os contadores da tela).
    pub fn contagem(&self, nivel: Nivel) -> usize {
        self.verificacoes
            .iter()
            .flatten()
            .filter(|v| v.nivel == nivel)
            .count()
    }

    /// Dá ciência de um aviso. Só avisos pedem ciência: erro e informação devolvem `false`.
    pub fn aceitar(&mut self, aviso: &Verificacao) -> bool {
        if aviso.nivel != Nivel::Aviso {
            return false;
        }
        self.avisos_aceitos.insert(chave_do_aviso(aviso));
        true
    }

    /// Dá ciência pelo `chave` de uma [`LinhaDaTela`]. `false` se não é um aviso desta
    /// verificação.
    pub fn aceitar_chave(&mut self, chave: &str) -> bool {
        let existe = self
            .verificacoes
            .iter()
            .flatten()
            .any(|v| v.nivel == Nivel::Aviso && chave_do_aviso(v) == chave);
        if existe {
            self.avisos_aceitos.insert(chave.to_owned());
        }
        existe
    }

    /// Tira a ciência de um aviso.
    pub fn desfazer_aceite(&mut self, chave: &str) {
        self.avisos_aceitos.remove(chave);
    }

    /// Dá ciência de todos os avisos da verificação atual, menos dos que pedem ciência um a um
    /// ([`ciencia_um_a_um`]: o G-code não foi validado). Devolve quantos ficaram sem ciência.
    pub fn aceitar_todos(&mut self) -> usize {
        let chaves: Vec<String> = self
            .verificacoes
            .iter()
            .flatten()
            .filter(|v| v.nivel == Nivel::Aviso && !ciencia_um_a_um(v.codigo))
            .map(chave_do_aviso)
            .collect();
        self.avisos_aceitos.extend(chaves);
        self.avisos_pendentes()
    }

    /// Avisos sem ciência que "ciência a todos" não marca.
    pub fn pendentes_um_a_um(&self) -> usize {
        self.verificacoes()
            .iter()
            .filter(|v| v.nivel == Nivel::Aviso && !v.aceito && ciencia_um_a_um(v.codigo))
            .count()
    }

    /// Chaves aceitas (o que [`exportar`](crate::exportar::exportar) recebe).
    pub fn avisos_aceitos(&self) -> &BTreeSet<String> {
        &self.avisos_aceitos
    }

    /// Avisos sem ciência.
    pub fn avisos_pendentes(&self) -> usize {
        self.verificacoes()
            .iter()
            .filter(|v| v.nivel == Nivel::Aviso && !v.aceito)
            .count()
    }

    /// Pode exportar? `Ok` diz o que sai (e se é parcial); `Err` diz por quê não. Erro que
    /// bloqueia todas as saídas ligadas impede tudo; erro só de usinagem (`FB004`, `FB005`,
    /// `FB009`, `FB014`) deixa sair o que não é usinagem, e a [`Liberacao`] avisa.
    ///
    /// `projeto` é o projeto que se quer exportar: se não for igual ao que foi conferido
    /// ([`Motivo::ProjetoMudou`]), é preciso conferir de novo.
    pub fn pode_exportar(&self, projeto: &Projeto) -> Result<Liberacao, Motivo> {
        let erros_do_perfil = self.perfil.validar();
        if !erros_do_perfil.is_empty() {
            return Err(Motivo::PerfilInvalido(erros_do_perfil));
        }
        let (Some(_), Some(conferido)) = (&self.verificacoes, &self.conferido) else {
            return Err(Motivo::NaoVerificado);
        };
        if conferido != projeto {
            return Err(Motivo::ProjetoMudou);
        }
        let verificacoes = self.verificacoes();
        let ligadas = saidas_ligadas(&self.perfil);
        let erros = verificacoes
            .iter()
            .filter(|v| v.nivel == Nivel::Erro && atinge(v.bloqueia, ligadas))
            .count();
        let livres = livres(ligadas, saidas_bloqueadas(&verificacoes));
        if erros > 0 && livres.e_vazia() {
            return Err(Motivo::Erros(erros));
        }
        let pendentes = verificacoes
            .iter()
            .filter(|v| v.nivel == Nivel::Aviso && !v.aceito)
            .count();
        if pendentes > 0 {
            return Err(Motivo::AvisosPendentes(pendentes));
        }
        let parcial = erros > 0;
        let mensagem = parcial.then(|| {
            let cai = Saidas {
                lista: ligadas.lista && !livres.lista,
                orcamento: ligadas.orcamento && !livres.orcamento,
                etiquetas: ligadas.etiquetas && !livres.etiquetas,
                furacao_na_etiqueta: ligadas.furacao_na_etiqueta && !livres.furacao_na_etiqueta,
                dxf: ligadas.dxf && !livres.dxf,
                plano: ligadas.plano && !livres.plano,
                chapas: ligadas.chapas && !livres.chapas,
                gcode: ligadas.gcode && !livres.gcode,
            };
            // Só o G-code: o erro pode ser do cadastro da máquina, e não da usinagem.
            if cai == Saidas::SO_GCODE {
                return format!(
                    "Exportação parcial: o G-code não sai por causa de {erros} erro(s); o resto sai normalmente."
                );
            }
            format!(
                "Exportação parcial: {} não saem por causa dos {erros} erro(s) de usinagem; o resto sai normalmente.",
                nome_da_saida(cai).join(", ")
            )
        });
        Ok(Liberacao {
            saidas: livres,
            parcial,
            mensagem,
        })
    }

    /// Gera e grava `<destino>/<obra>-<perfil>-<data>` (ver [`gravar_pasta`]). `data` é escrita
    /// no resumo e no nome da pasta como veio. Exige verificação
    /// feita **deste mesmo projeto** e ciência dada: um projeto diferente do conferido é recusado
    /// com [`Motivo::ProjetoMudou`]. As travas ainda rodam de novo na geração.
    pub fn exportar(
        &self,
        projeto: &Projeto,
        destino: &Path,
        data: &str,
    ) -> Result<ResultadoDaExportacao, ErroDaSessao> {
        self.pode_exportar(projeto).map_err(ErroDaSessao::NaoPode)?;
        let e = exportar(projeto, &self.perfil, data, &self.avisos_aceitos)
            .map_err(ErroDaSessao::Exportacao)?;
        let pasta = gravar_pasta(destino, &projeto.meta().nome, &self.perfil, data, &e)
            .map_err(|e| ErroDaSessao::Gravacao(e.to_string()))?;
        let ligadas = saidas_ligadas(&self.perfil);
        let falhas = [e.erro_dxf, e.erro_etiquetas, e.erro_plano, e.erro_chapas]
            .into_iter()
            .flatten()
            .collect();
        Ok(ResultadoDaExportacao {
            pasta,
            geradas: e.geradas,
            parcial: e.geradas != ligadas,
            arquivos: e.arquivos.len(),
            falhas,
            informacoes: e.informacoes,
        })
    }

    /// As linhas da lista para colar no programa da central (ver
    /// [`linhas_para_colar`](crate::lista::linhas_para_colar)). Passa pelas mesmas travas da
    /// exportação ([`pode_exportar`](Self::pode_exportar)) e não grava nada em disco.
    pub fn linhas_para_colar(&self, projeto: &Projeto) -> Result<LinhasCopiadas, ErroDaCopia> {
        let liberacao = self.pode_exportar(projeto).map_err(ErroDaCopia::NaoPode)?;
        if !liberacao.saidas.lista {
            return Err(ErroDaCopia::ListaNaoSai);
        }
        let pecas = pecas_do_projeto(projeto, &self.perfil);
        let ferragens = ferragens_do_projeto(projeto, &self.perfil);
        let linhas = linhas_da_lista(&self.perfil, &pecas, &ferragens);
        if linhas == 0 {
            return Err(ErroDaCopia::SemLinhas);
        }
        Ok(LinhasCopiadas {
            texto: linhas_para_colar(projeto, &self.perfil, &pecas, &ferragens),
            linhas,
        })
    }

    /// A lista plana da tela: erros, avisos e informações, nessa ordem; dentro do nível por
    /// código, número da peça e mensagem.
    pub fn linhas_para_tela(&self) -> Vec<LinhaDaTela> {
        let mut linhas: Vec<LinhaDaTela> = self
            .verificacoes()
            .into_iter()
            .map(|v| LinhaDaTela {
                nivel: v.nivel,
                codigo: v.codigo,
                chave: chave_do_aviso(&v),
                pede_ciencia: v.nivel == Nivel::Aviso,
                aceito: v.aceito,
                numero_peca: v.numero_peca,
                chapa: v.chapa,
                movel: v.movel,
                ferragem: v.ferragem,
                bloqueia: v.bloqueia,
                mensagem: v.mensagem,
            })
            .collect();
        linhas.sort_by(|a, b| {
            (a.nivel, a.codigo, &a.numero_peca, &a.mensagem).cmp(&(
                b.nivel,
                b.codigo,
                &b.numero_peca,
                &b.mensagem,
            ))
        });
        linhas
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::perfil::perfis_de_fabrica;
    use crate::testes_comuns::{Cena, cena};
    use modelo::Fitas;
    use std::fs;

    /// "Fornecedor padrão": lista, orçamento, DXF, etiquetas e plano.
    fn perfil() -> Perfil {
        perfis_de_fabrica().remove(2)
    }

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-sessao-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn cena_com_erro_geral() -> Cena {
        let mut c = cena();
        let grande = c.chapa(1, 3000.0, 500.0, 18.0, Fitas::default());
        c.inserir(grande);
        c
    }

    #[test]
    fn sem_verificar_nao_exporta() {
        let c = cena();
        let s = SessaoDeExportacao::nova(perfil());
        assert_eq!(s.pode_exportar(&c.projeto), Err(Motivo::NaoVerificado));
        assert!(s.linhas_para_tela().is_empty());
    }

    #[test]
    fn aceitar_so_vale_para_aviso() {
        let c = cena_com_erro_geral();
        let mut s = SessaoDeExportacao::nova(perfil());
        s.verificar(&c.projeto);
        let erro = s
            .verificacoes()
            .into_iter()
            .find(|v| v.nivel == Nivel::Erro)
            .expect("erro");
        assert!(!s.aceitar(&erro));
        assert!(!s.aceitar_chave(&chave_do_aviso(&erro)));
        assert!(s.avisos_aceitos().is_empty());
    }

    #[test]
    fn erro_geral_bloqueia_tudo() {
        let c = cena_com_erro_geral();
        let mut s = SessaoDeExportacao::nova(perfil());
        s.verificar(&c.projeto);
        s.aceitar_todos();
        let Err(Motivo::Erros(n)) = s.pode_exportar(&c.projeto) else {
            panic!("devia bloquear: {:?}", s.pode_exportar(&c.projeto));
        };
        assert!(n >= 1);
        assert!(s.contagem(Nivel::Erro) >= 1);
        let grupos = s.por_nivel();
        assert!(grupos[&Nivel::Erro].iter().any(|v| v.codigo == "FB002"));
        let raiz = pasta_de_teste("erro");
        let r = s.exportar(&c.projeto, &raiz, "2026-12-05");
        assert!(
            matches!(r, Err(ErroDaSessao::NaoPode(Motivo::Erros(_)))),
            "{r:?}"
        );
        assert!(!raiz.exists());
    }

    #[test]
    fn trocar_de_perfil_descarta_ciencia_e_verificacao() {
        let c = cena_com_erro_geral();
        let mut s = SessaoDeExportacao::nova(perfil());
        s.verificar(&c.projeto);
        s.aceitar_todos();
        assert!(!s.avisos_aceitos().is_empty());
        s.escolher_perfil(perfis_de_fabrica().remove(0))
            .expect("perfil");
        assert!(s.avisos_aceitos().is_empty());
        assert_eq!(s.pode_exportar(&c.projeto), Err(Motivo::NaoVerificado));
        // Perfil inválido: recusado, sessão intacta.
        let mut ruim = perfil();
        ruim.lista.colunas.clear();
        assert!(s.escolher_perfil(ruim).is_err());
        assert_eq!(s.perfil(), &perfis_de_fabrica()[0]);
    }

    #[test]
    fn linhas_sao_ordenadas_e_deterministicas() {
        let c = cena_com_erro_geral();
        let mut s = SessaoDeExportacao::nova(perfil());
        s.verificar(&c.projeto);
        let a = s.linhas_para_tela();
        s.verificar(&c.projeto);
        assert_eq!(a, s.linhas_para_tela());
        assert!(
            a.windows(2)
                .all(|w| (w[0].nivel, w[0].codigo) <= (w[1].nivel, w[1].codigo))
        );
    }
}

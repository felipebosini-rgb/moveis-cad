//! Pintar no modo de edição do modelo livre (P9a, sem tela): com um material no balde, um clique pinta a face; Shift,
//! a peça inteira; num grupo fechado, o clique pinta as faces sem material (Shift, todas); Alt copia para o balde o
//! material da face. Cada pintura é um passo de desfazer. O balde é da sessão: sobrevive a fechar e abrir o modo e
//! não vai para o arquivo.

use acervo::Acervos;
use modelo::{Id, Material, PREFIXO_DO_MATERIAL_DO_PROJETO, nome_do_material_do_projeto};
use modelo_livre::AlvoRef;
use modelo_livre::grupos::{Bloqueio, bloqueio_do_grupo, expandir_grupo};
use modelo_livre::pintar::{Pintado, Quais, Tinta, pintar};
use vista3d::cena::cor_na_cena;

use crate::escolha::RegraDeGrupo;
use crate::mouse::Modificadores;
use crate::movel::ErroEdicao;

use super::aparencia::material_do_acervo_escolhido;
use super::desenho_livre::PRAZO_DA_ACAO;
use super::grupos_livres::FRASE_FORA_DO_GRUPO;
use super::puxar_livre::{FaceDoClique, face_do_clique};
use super::{Ferramenta, Sessao};

/// O que está no balde do Pintar. É da sessão: sobrevive a fechar e abrir o modo, e não vai para o arquivo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Balde {
    #[default]
    Vazio,
    SemMaterial,
    Material(Id<Material>),
}

/// Um material da lista do painel.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialParaPintar {
    pub id: Id<Material>,
    pub nome: String,
    pub cor: [u8; 3],
}

const FRASE_SEM_BALDE: &str = "Escolha um material no painel antes de pintar.";
const FRASE_SAIU_DO_PROJETO: &str =
    "O material que estava no balde saiu do projeto. Escolha outro.";
const FRASE_FORA_DA_FACE: &str = "Clique numa face deste modelo para pintar.";
const FRASE_COPIAR_SEM_FACE: &str = "Clique numa face deste modelo para copiar o material dela.";
const FRASE_SHIFT_TIRA_GRUPO: &str = "Shift + clique tira a pintura do grupo inteiro.";
const FRASE_GRUPO_JA_PINTADO: &str =
    "Todas as faces do grupo já têm material. Shift + clique troca todas.";
const FRASE_GRUPO_BLOQUEADO: &str = "Grupo bloqueado.";
const FRASE_PECA_BLOQUEADA: &str = "Há uma peça bloqueada no grupo.";
const FRASE_PECA_BLOQUEADA_NA_FACE: &str = "Peça bloqueada.";
const FRASE_PECA_BLOQUEADA_FICOU: &str = " A peça bloqueada ficou como estava.";
const FRASE_COMPONENTE_NAO_SE_PINTA: &str = "Componente não se pinta.";
const FRASE_COMPONENTE_FICOU: &str = " O componente ficou como estava.";
const FRASE_PINTURA_RETIRADA: &str = "Pintura retirada.";
const FRASE_FACE_SEM_MATERIAL: &str = "A face já está sem material.";
const FRASE_NAO_HA_PINTURA: &str = "Não há pintura para tirar.";
const FRASE_FACE_JA_TEM: &str = "A face já tem esse material.";
const FRASE_TUDO_JA_TEM: &str = "Tudo já tem esse material.";
const FRASE_COPIA_SEM_MATERIAL: &str = "A face está sem material. O balde agora tira a pintura.";
const FRASE_COPIA_SUMIU: &str = "O material desta face não está mais no projeto.";
const FRASE_COPIA_NAO_E_DO_PROJETO: &str =
    "O material desta face não é do projeto e não dá para copiar.";

impl Sessao {
    /// O que está no balde do Pintar.
    pub fn balde(&self) -> Balde {
        self.balde
    }

    /// Põe `b` no balde. Material que não existe no projeto vira `Vazio`. Limpa a mensagem.
    pub fn escolher_no_balde(&mut self, b: Balde) {
        self.balde = match b {
            Balde::Material(id) if self.projeto.materiais().obter(id).is_none() => Balde::Vazio,
            outro => outro,
        };
        self.mensagem.clear();
    }

    /// A cor de um material na vista (painel e tinta): a cadastrada; senão a média da foto do catálogo; senão a do
    /// nome. As chaves das fotos ficam na sessão, porque o painel se refaz a cada mudança da tela.
    fn cor_do_material_na_vista(&self, m: &Material) -> [u8; 4] {
        cor_na_cena(
            Some(m),
            &self.imagens,
            &mut self.chaves_das_texturas.borrow_mut(),
        )
    }

    /// Os materiais do projeto para o painel do Pintar: por nome (sem diferença de maiúscula; empate, pelo id), com a
    /// cor que a vista usa para eles.
    pub fn materiais_para_pintar(&self) -> Vec<MaterialParaPintar> {
        let mut lista: Vec<MaterialParaPintar> = self
            .projeto
            .materiais()
            .iter()
            .map(|(id, m)| {
                let c = self.cor_do_material_na_vista(m);
                MaterialParaPintar {
                    id,
                    nome: m.nome.clone(),
                    cor: [c[0], c[1], c[2]],
                }
            })
            .collect();
        lista.sort_by_cached_key(|m| (m.nome.to_lowercase(), m.id));
        lista
    }

    /// Depois de desfazer ou refazer: se o material do balde saiu do projeto, o balde volta a `Vazio`. A frase só
    /// aparece com a ferramenta Pintar: fora dela, ninguém está olhando o balde.
    pub(crate) fn sincronizar_balde(&mut self) {
        if let Balde::Material(id) = self.balde
            && self.projeto.materiais().obter(id).is_none()
        {
            self.balde = Balde::Vazio;
            if self.ferramenta == Ferramenta::Pintar {
                self.mensagem = FRASE_SAIU_DO_PROJETO.to_owned();
            }
        }
    }

    /// O rodapé do Pintar, conforme o balde.
    pub(crate) fn texto_do_passo_do_pintar(&self) -> &'static str {
        match self.balde {
            Balde::Vazio => "Escolha um material no painel, ou copie com Alt + clique. Esc sai.",
            Balde::SemMaterial => {
                "Clique numa face para tirar a pintura. Shift: a peça inteira. Alt: copia o material. Esc sai."
            }
            Balde::Material(_) => {
                "Clique numa face para pintar. Shift: a peça inteira. Alt: copia o material. Esc sai."
            }
        }
    }

    /// Um clique com Pintar no modo de edição (P9a): pinta as faces pedidas com o material do balde ou, com Alt,
    /// copia para o balde o material da face. Sem mudança, não há passo.
    pub(crate) fn clicar_pintar(&mut self, pos: (f64, f64), mods: Modificadores) {
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let regra = self.regra_de_grupo();
        let clique = face_do_clique(&pecas, regra, pos);
        if mods.alt {
            self.copiar_material_do_clique(clique);
            return;
        }
        let balde = self.balde;
        let (tinta, material_nome) = match balde {
            Balde::Vazio => {
                self.mensagem = FRASE_SEM_BALDE.to_owned();
                return;
            }
            Balde::SemMaterial => (None, None),
            Balde::Material(id) => {
                let Some(material) = self.projeto.materiais().obter(id) else {
                    self.balde = Balde::Vazio;
                    self.mensagem = FRASE_SAIU_DO_PROJETO.to_owned();
                    return;
                };
                let c = self.cor_do_material_na_vista(material);
                (
                    Some(Tinta::do_projeto(id, [c[0], c[1], c[2]])),
                    Some(material.nome.clone()),
                )
            }
        };
        let shift = mods.shift;
        // As faces pedidas e o que o balde pode mudar nelas; o grupo fechado onde o clique caiu (`None` se a face não é
        // de grupo); se o grupo está bloqueado (a frase do "nada mudou" diz "Grupo bloqueado."); e se o clique caiu
        // num componente (a frase diz que ele fica como estava).
        let (faces, quais, grupo, grupo_bloqueado, componente) = match clique {
            FaceDoClique::Pega(f, _) => {
                let faces = if shift {
                    let ligadas = self
                        .modelo_livre_do_projeto(objeto)
                        .and_then(|m| pecas.alvos.ligados(&m, AlvoRef::Face(f), true));
                    let mut todas = vec![f];
                    todas.extend(ligadas.map(|l| l.faces).unwrap_or_default());
                    todas
                } else {
                    pecas.alvos.superficie(f)
                };
                (faces, Quais::Todas, None, false, false)
            }
            // Componente que a regra deixa escolher (solto com grupo fechado, ou dentro do grupo aberto): não tem face,
            // não se pinta e não faz passo.
            FaceDoClique::Componente => {
                self.mensagem = FRASE_COMPONENTE_NAO_SE_PINTA.to_owned();
                return;
            }
            FaceDoClique::Recusada(a) if regra == RegraDeGrupo::Fechados => {
                let Some(p) = pecas.alvos.grupo_de_cima(a) else {
                    self.mensagem = FRASE_FORA_DA_FACE.to_owned();
                    return;
                };
                let Some(modelo) = self.modelo_livre_do_projeto(objeto) else {
                    return;
                };
                let bloqueado = bloqueio_do_grupo(modelo.modelo(), p) == Some(Bloqueio::Grupo);
                let faces: Vec<u32> = expandir_grupo(modelo.modelo(), p)
                    .into_iter()
                    .filter_map(|alvo| match alvo {
                        AlvoRef::Face(f) => Some(f),
                        _ => None,
                    })
                    .collect();
                // Grupo sem faces (só componentes): não é pintado e não faz passo.
                if faces.is_empty() {
                    self.mensagem = FRASE_COMPONENTE_NAO_SE_PINTA.to_owned();
                    return;
                }
                if !shift && balde == Balde::SemMaterial {
                    self.mensagem = FRASE_SHIFT_TIRA_GRUPO.to_owned();
                    return;
                }
                let quais = if shift {
                    Quais::Todas
                } else {
                    Quais::SoSemMaterial
                };
                let componente = matches!(a, AlvoRef::Instancia(_));
                (faces, quais, Some(p), bloqueado, componente)
            }
            FaceDoClique::Recusada(_) => {
                self.mensagem = FRASE_FORA_DO_GRUPO.to_owned();
                return;
            }
            FaceDoClique::Nenhuma => {
                self.mensagem = FRASE_FORA_DA_FACE.to_owned();
                return;
            }
        };
        let nome_do_passo = if tinta.is_some() {
            "Pintar"
        } else {
            "Tirar a pintura"
        };
        // Guarda o resultado de `pintar`: sem mudança, `gravar_acao_livre` não devolve o `Pintado`.
        let mut resumo = Pintado::default();
        let gravado = self.gravar_acao_livre(objeto, nome_do_passo, |m| {
            match pintar(m, &faces, tinta.as_ref(), quais, Some(PRAZO_DA_ACAO)) {
                Ok(pintado) => {
                    let mudou = pintado.mudaram > 0;
                    resumo = pintado;
                    Ok(((), mudou))
                }
                Err(erro) => Err(erro),
            }
        });
        if let Err(erro) = gravado {
            self.mensagem = erro.to_string();
            return;
        }
        self.mensagem = if resumo.mudaram > 0 {
            let mut texto = match &material_nome {
                Some(nome) => format!("Pintado com {nome}."),
                None => FRASE_PINTURA_RETIRADA.to_owned(),
            };
            if resumo.bloqueadas > 0 {
                texto.push_str(FRASE_PECA_BLOQUEADA_FICOU);
            }
            if componente {
                texto.push_str(FRASE_COMPONENTE_FICOU);
            }
            texto
        } else if grupo_bloqueado {
            FRASE_GRUPO_BLOQUEADO.to_owned()
        } else if grupo.is_some() && !shift && resumo.bloqueadas < faces.len() {
            // Sem Shift, o grupo só pinta as faces sem material: se a peça bloqueada não é todo o grupo, o resto já tem.
            FRASE_GRUPO_JA_PINTADO.to_owned()
        } else if resumo.bloqueadas > 0 {
            if grupo.is_some() {
                FRASE_PECA_BLOQUEADA.to_owned()
            } else {
                FRASE_PECA_BLOQUEADA_NA_FACE.to_owned()
            }
        } else {
            let frase = match (material_nome.is_some(), shift || grupo.is_some()) {
                (false, false) => FRASE_FACE_SEM_MATERIAL,
                (false, true) => FRASE_NAO_HA_PINTURA,
                (true, false) => FRASE_FACE_JA_TEM,
                (true, true) => FRASE_TUDO_JA_TEM,
            };
            frase.to_owned()
        };
    }

    /// Alt: copia para o balde o material da face clicada (ou põe o balde em "tirar", se a face não tem material).
    /// Nunca muda o desenho nem cria passo de desfazer.
    fn copiar_material_do_clique(&mut self, clique: FaceDoClique) {
        let face = match clique {
            FaceDoClique::Pega(f, _) | FaceDoClique::Recusada(AlvoRef::Face(f)) => f,
            _ => {
                self.mensagem = FRASE_COPIAR_SEM_FACE.to_owned();
                return;
            }
        };
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let Some(modelo) = self.modelo_livre_do_projeto(objeto) else {
            return;
        };
        let Some(face_livre) = modelo.modelo().faces.get(&face) else {
            self.mensagem = FRASE_COPIAR_SEM_FACE.to_owned();
            return;
        };
        let Some(nome_da_face) = face_livre.material.clone() else {
            self.balde = Balde::SemMaterial;
            self.mensagem = FRASE_COPIA_SEM_MATERIAL.to_owned();
            return;
        };
        if let Some((id, nome)) = self.material_do_projeto_pelo_nome(&nome_da_face) {
            self.balde = Balde::Material(id);
            self.mensagem = format!("Material copiado: {nome}.");
        } else if nome_da_face.starts_with(PREFIXO_DO_MATERIAL_DO_PROJETO) {
            self.mensagem = FRASE_COPIA_SUMIU.to_owned();
        } else {
            self.mensagem = FRASE_COPIA_NAO_E_DO_PROJETO.to_owned();
        }
    }

    /// "Do acervo…" no Pintar: traz o material `id` do acervo para o projeto (um passo "Trazer <nome> do acervo", ou
    /// nenhum se o projeto já tem a cópia) e o põe no balde. Item que não é material ou não existe é recusado antes de
    /// qualquer mudança, e o balde fica como estava. A ferramenta e o modo de edição não mudam.
    pub fn por_acervo_no_balde(
        &mut self,
        acervo: &Acervos,
        id: &str,
    ) -> Result<Id<Material>, ErroEdicao> {
        let nome = material_do_acervo_escolhido(acervo, id)?.nome.clone();
        let material = self.material_do_acervo(acervo, id)?;
        self.escolher_no_balde(Balde::Material(material));
        self.mensagem = format!("{nome} está no balde.");
        Ok(material)
    }

    /// O material do projeto cujo nome na face é `nome` (`mat-projeto:<id>`), com o nome dele.
    fn material_do_projeto_pelo_nome(&self, nome: &str) -> Option<(Id<Material>, String)> {
        self.projeto
            .materiais()
            .iter()
            .find(|(id, _)| nome_do_material_do_projeto(*id) == nome)
            .map(|(id, m)| (id, m.nome.clone()))
    }
}

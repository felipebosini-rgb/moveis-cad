//! As marcas do arquivo do Revit (`OpcoesDoRevit::marcar`): "Veio do Revit" em tudo o que a aplicação cria, e
//! "A CONFERIR: <motivo>" só no que tem suspeita. São etiquetas do projeto, de nome fixo (`modelo::apresentacao`):
//! ficam depois de salvar e reabrir, e a pessoa tira a do motivo que conferiu.
//!
//! A conversão junta as suspeitas de duas origens em `Conversao::a_conferir`: as dela (ponta e peitoril
//! simplificados de risco) e as da leitura do `.rvt` (`OpcoesConversao::suspeitas_do_revit`, por GlobalId). As
//! etiquetas só nascem na aplicação, no objeto que ela **cria** e no que veio de IFC e ela **muda**, que passa a ser
//! do Revit. O que já está no projeto fica com as etiquetas dele, então a marca que a pessoa tirou não volta, com
//! duas exceções: a parede que mudou no arquivo recebe de novo as suspeitas, e o nativo que o arquivo novo só traz
//! como malha recebe `MotivoAConferir::SoAForma` (ver "Reimportação" no documento). A marca "A DEFINIR: pé-direito"
//! nasce do mesmo jeito.

use std::collections::{BTreeMap, HashMap, HashSet};

use modelo::{
    ETIQUETA_A_DEFINIR_PE_DIREITO, ETIQUETA_VEIO_DO_REVIT, Etiqueta, Id, IdQualquer,
    MotivoAConferir, NomeTabela, Objeto, Tx, Uuid, VistaProjeto,
};

use super::tipos::{AvisoIfc, Conversao, ObjetoAConferir, SuspeitaDoRevit};

/// Cinza da marca de origem e laranja da "A CONFERIR": as mesmas cores das marcas do reconhecimento do DWG.
const COR_DA_ORIGEM: [u8; 3] = [120, 120, 120];
const COR_A_CONFERIR: [u8; 3] = [230, 126, 34];

/// Quem ganhou um Id de cada GlobalId do arquivo, na ordem. Mais de um quando o GlobalId se repete, e também
/// quando a parede vai para referência (os dois com o mesmo Id).
pub(super) type DonosDoGuid = HashMap<String, Vec<DonoDoGuid>>;

/// Um objeto a que o GlobalId leva.
pub(super) struct DonoDoGuid {
    pub id: Uuid,
    pub nome: Option<String>,
    /// O GlobalId é o do vão, e a abertura tem o Id da porta ou da janela dele. Só vale para a abertura
    /// nativa: em referência, a porta com esse Id entra com a forma dela, e a dúvida era do vão.
    pub pelo_vao: bool,
}

impl Conversao {
    /// Liga as marcas e junta o que conferir. Uma suspeita sem objeto não derruba nada: só conta no `IR034`.
    pub(super) fn marcar_o_que_veio_do_revit(
        &mut self,
        donos: &DonosDoGuid,
        suspeitas: &[SuspeitaDoRevit],
    ) {
        self.veio_do_revit = true;
        let mut lista: Vec<ObjetoAConferir> = Vec::new();
        for p in &self.paredes_simplificadas {
            if p.tem_degrau_e_corte_obliquo()
                || p.trecho_cheio_menor_que_a_espessura()
                || p.tem_degrau_grande()
            {
                lista.push(ObjetoAConferir {
                    objeto: IdQualquer::de(p.parede),
                    motivo: MotivoAConferir::PontaSimplificada,
                });
            }
        }
        for p in &self.peitoris_simplificados {
            if p.tem_queda_grande() {
                lista.push(ObjetoAConferir {
                    objeto: IdQualquer::de(p.abertura),
                    motivo: MotivoAConferir::PeitorilSimplificado,
                });
            }
        }

        // O mesmo par pode vir de duas listas do relatório: vale a maior diferença.
        let mut sem_guid = 0usize;
        let mut maiores: BTreeMap<(&str, MotivoAConferir), Option<u32>> = BTreeMap::new();
        for s in suspeitas {
            if s.global_id.trim().is_empty() {
                sem_guid += 1;
                continue;
            }
            let maior = maiores.entry((&s.global_id, s.motivo)).or_default();
            *maior = (*maior).max(s.diferenca_mm);
        }
        let objetos = self.objetos_por_uuid();
        let mut desconhecidos: HashSet<&str> = HashSet::new();
        for ((guid, motivo), diferenca) in maiores {
            let achados: Vec<(IdQualquer, Option<&String>)> = donos
                .get(guid)
                .into_iter()
                .flatten()
                .filter_map(|dono| Some((*objetos.get(&dono.id)?, dono)))
                .filter(|(objeto, dono)| !dono.pelo_vao || objeto.tabela == NomeTabela::Aberturas)
                .map(|(objeto, dono)| (objeto, dono.nome.as_ref()))
                .collect();
            let Some((_, nome)) = achados.first() else {
                desconhecidos.insert(guid);
                continue;
            };
            let tamanho = diferenca
                .map(|mm| format!(" (diferença de {mm} mm)"))
                .unwrap_or_default();
            self.avisos.push(AvisoIfc {
                codigo: "IR033",
                global_id: Some(guid.to_string()),
                nome: nome.cloned(),
                texto: format!("a conferir: {}{tamanho}", motivo.explicacao()),
            });
            lista.extend(achados.iter().map(|(objeto, _)| ObjetoAConferir {
                objeto: *objeto,
                motivo,
            }));
        }
        if sem_guid + desconhecidos.len() > 0 {
            self.avisos.push(AvisoIfc {
                codigo: "IR034",
                global_id: None,
                nome: None,
                texto: format!(
                    "indicações de conferência que não acharam o objeto: {sem_guid} sem GlobalId e {} de elemento que não entrou na conversão",
                    desconhecidos.len()
                ),
            });
        }
        lista.sort_unstable();
        lista.dedup();
        self.a_conferir = lista;
    }

    /// Os objetos da conversão pelo UUID do Id. Os ambientes ficam de fora: não têm GlobalId.
    pub(super) fn objetos_por_uuid(&self) -> HashMap<Uuid, IdQualquer> {
        fn de<T: Objeto>(lista: &[(Id<T>, T)]) -> impl Iterator<Item = IdQualquer> + '_ {
            lista.iter().map(|(id, _)| IdQualquer::de(*id))
        }
        de(&self.niveis)
            .chain(de(&self.comodos))
            .chain(de(&self.paredes))
            .chain(de(&self.aberturas))
            .chain(de(&self.pisos))
            .chain(de(&self.forros))
            .chain(de(&self.pilares))
            .chain(de(&self.vigas))
            .chain(de(&self.lajes))
            .chain(self.referencias.iter().map(|r| IdQualquer::de(r.id)))
            .map(|o| (o.id, o))
            .collect()
    }
}

/// Se uma das `etiquetas` tem este nome.
pub(super) fn tem_etiqueta(
    projeto: VistaProjeto<'_>,
    etiquetas: &[Id<Etiqueta>],
    nome: &str,
) -> bool {
    etiquetas
        .iter()
        .any(|e| projeto.obter(*e).is_some_and(|e| e.nome == nome))
}

/// Tira de `etiquetas` as que têm este nome.
pub(super) fn tirar_etiqueta(
    projeto: VistaProjeto<'_>,
    etiquetas: &mut Vec<Id<Etiqueta>>,
    nome: &str,
) {
    etiquetas.retain(|e| projeto.obter(*e).is_none_or(|e| e.nome != nome));
}

/// Põe uma marca, se o objeto ainda não a tem.
fn acrescentar(tx: &mut Tx<'_>, etiquetas: &mut Vec<Id<Etiqueta>>, nome: &str, cor: [u8; 3]) {
    if !tem_etiqueta(tx.projeto(), etiquetas, nome) {
        etiquetas.push(tx.etiqueta_de_nome(nome, cor));
    }
}

/// Marca o nativo do projeto que o arquivo novo do Revit só traz como malha.
pub(super) fn marcar_so_a_forma(tx: &mut Tx<'_>, etiquetas: &mut Vec<Id<Etiqueta>>) {
    let nome = MotivoAConferir::SoAForma.etiqueta();
    acrescentar(tx, etiquetas, nome, COR_A_CONFERIR);
}

/// Marca o pé-direito de 2.800 mm num pavimento ou ambiente que o projeto já tinha. "Veio do Revit" vai junto: é
/// ela que diz, da próxima vez, que o valor do projeto já passou por aqui e é da pessoa.
pub(super) fn marcar_pe_direito(tx: &mut Tx<'_>, etiquetas: &mut Vec<Id<Etiqueta>>) {
    acrescentar(tx, etiquetas, ETIQUETA_VEIO_DO_REVIT, COR_DA_ORIGEM);
    acrescentar(tx, etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO, COR_A_CONFERIR);
}

/// As etiquetas de cada objeto que a aplicação cria.
pub(super) struct Marcador {
    veio_do_revit: bool,
    motivos: HashMap<IdQualquer, Vec<MotivoAConferir>>,
    /// Os pavimentos e ambientes com o pé-direito "A DEFINIR".
    a_definir: HashSet<IdQualquer>,
}

impl Marcador {
    pub(super) fn novo(conversao: &Conversao) -> Self {
        let mut motivos: HashMap<IdQualquer, Vec<MotivoAConferir>> = HashMap::new();
        for a in &conversao.a_conferir {
            motivos.entry(a.objeto).or_default().push(a.motivo);
        }
        Self {
            veio_do_revit: conversao.veio_do_revit,
            motivos,
            a_definir: conversao.pes_direitos_a_definir.keys().copied().collect(),
        }
    }

    /// As marcas do objeto `id` da conversão, que vai entrar no projeto. Nenhuma se o arquivo não é do Revit.
    pub(super) fn etiquetas<T: Objeto>(&self, tx: &mut Tx<'_>, id: Id<T>) -> Vec<Id<Etiqueta>> {
        let mut etiquetas = Vec::new();
        if self.veio_do_revit {
            self.passar_ao_revit(tx, id, &mut etiquetas);
        }
        if self.a_definir.contains(&IdQualquer::de(id)) {
            let nome = ETIQUETA_A_DEFINIR_PE_DIREITO;
            acrescentar(tx, &mut etiquetas, nome, COR_A_CONFERIR);
        }
        etiquetas
    }

    /// As marcas do nativo que toma o lugar de uma malha: as que ela tinha, e as que a conversão dá a ele. A marca
    /// "forma em caixa" fala da forma: a da malha só passa se o nativo também é uma caixa, e a da conversão só entra
    /// se a malha não tinha vindo do Revit (se tinha, a pessoa já a viu e pode ter tirado).
    pub(super) fn herdadas<T: Objeto>(
        &self,
        tx: &mut Tx<'_>,
        id: Id<T>,
        da_malha: &[Id<Etiqueta>],
    ) -> Vec<Id<Etiqueta>> {
        const CAIXA: MotivoAConferir = MotivoAConferir::FormaEmCaixa;
        let mut etiquetas = da_malha.to_vec();
        let motivos = self.motivos.get(&IdQualquer::de(id));
        if !motivos.is_some_and(|m| m.contains(&CAIXA)) {
            tirar_etiqueta(tx.projeto(), &mut etiquetas, CAIXA.etiqueta());
        }
        if self.veio_do_revit {
            let ja_era = tem_etiqueta(tx.projeto(), &etiquetas, ETIQUETA_VEIO_DO_REVIT);
            acrescentar(tx, &mut etiquetas, ETIQUETA_VEIO_DO_REVIT, COR_DA_ORIGEM);
            for motivo in motivos.into_iter().flatten() {
                if *motivo != CAIXA || !ja_era {
                    acrescentar(tx, &mut etiquetas, motivo.etiqueta(), COR_A_CONFERIR);
                }
            }
        }
        etiquetas
    }

    /// A origem e as suspeitas do objeto `id` da conversão, que entra ou que veio de IFC e o arquivo do Revit mudou.
    pub(super) fn passar_ao_revit<T: Objeto>(
        &self,
        tx: &mut Tx<'_>,
        id: Id<T>,
        etiquetas: &mut Vec<Id<Etiqueta>>,
    ) {
        acrescentar(tx, etiquetas, ETIQUETA_VEIO_DO_REVIT, COR_DA_ORIGEM);
        self.acrescentar_suspeitas(tx, id, etiquetas);
    }

    /// Acrescenta as marcas de suspeita do objeto `id` da conversão que `etiquetas` ainda não tem.
    pub(super) fn acrescentar_suspeitas<T: Objeto>(
        &self,
        tx: &mut Tx<'_>,
        id: Id<T>,
        etiquetas: &mut Vec<Id<Etiqueta>>,
    ) {
        for motivo in self.motivos.get(&IdQualquer::de(id)).into_iter().flatten() {
            acrescentar(tx, etiquetas, motivo.etiqueta(), COR_A_CONFERIR);
        }
    }
}

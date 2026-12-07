//! Conferência do documento antes de gravar: ajusta o que o AutoCAD recusaria (camada, tipo de
//! linha, estilo ou bloco que não existe, nome de folha repetido) e refaz o que depende dos
//! ganchos das etapas seguintes (desenho das cotas, blocos de seta). Trabalha numa cópia do
//! documento, então o documento do chamador nunca muda; cada ajuste vira um aviso.

use std::collections::{HashMap, HashSet};

use super::Avisos;
use super::grupos::{
    MotivoGrupo, TIPOS_GUARDADOS, ajuste_de_cota_valido, descrever, grupo_valido,
    variavel_de_cota_valida,
};
use crate::documento::{
    Camada, Documento2D, Entidade2D, EstiloCota, EstiloTexto, Folha, Forma2D, Ganchos, GrupoDxf,
    Janela, TipoLinha, Vetor3D, anotacao_valida, envolver_lista, soltar_ligacoes,
};

/// Uma lista de entidades do documento.
#[derive(Clone, Copy)]
enum Lista {
    Modelo,
    Bloco(usize),
    Folha(usize),
}

fn lista_mut(d: &mut Documento2D, l: Lista) -> &mut Vec<Entidade2D> {
    match l {
        Lista::Modelo => &mut d.modelo,
        Lista::Bloco(k) => &mut d.blocos[k].entidades,
        Lista::Folha(k) => &mut d.folhas[k].entidades,
    }
}

struct Conferencia<'a> {
    ganchos: &'a dyn Ganchos,
    avisos: &'a mut Avisos,
    avisou_rgb: bool,
    /// Os nomes (em minúsculas) dos blocos do documento, para `conferir_lista` não varrer
    /// `d.blocos` a cada cota e a cada inserção. Montado em `conferir`, depois das etapas que
    /// renomeiam blocos; a geração do bloco de uma cota (que acrescenta blocos) o atualiza.
    nomes_de_blocos: HashSet<String>,
}

fn nomes_dos_blocos(d: &Documento2D) -> HashSet<String> {
    d.blocos.iter().map(|b| b.nome.to_lowercase()).collect()
}

/// Confere e ajusta o documento (uma cópia). Devolve o índice da folha ativa: se não há folha,
/// cria a `Layout1` vazia. Folha com entidades e sem a janela 1 ganha uma (só na gravação).
pub(super) fn conferir(d: &mut Documento2D, ganchos: &dyn Ganchos, avisos: &mut Avisos) -> usize {
    let mut c = Conferencia {
        ganchos,
        avisos,
        avisou_rgb: false,
        nomes_de_blocos: HashSet::new(),
    };
    c.conferir_nomes(d);
    c.tirar_insercoes_circulares(d);
    c.conferir_variaveis_de_cota(d);
    c.atualizar_cotas(d);
    c.conferir_setas(d);
    c.conferir_estilos_de_texto_das_cotas(d);
    c.nomes_de_blocos = nomes_dos_blocos(d);
    c.conferir_lista(d, Lista::Modelo, "no modelo");
    c.conferir_folhas(d);
    // Por índice: a cota sem bloco pode ganhar um bloco novo no fim da lista.
    let mut k = 0;
    while k < d.blocos.len() {
        let onde = format!("no bloco {}", d.blocos[k].nome);
        c.conferir_lista(d, Lista::Bloco(k), &onde);
        k += 1;
    }
    for k in 0..d.camadas.len() {
        let tipo = d.camadas[k].tipo_linha.clone();
        if tipo.is_empty() || d.tipo_linha(&tipo).is_none() {
            if !tipo.is_empty() {
                let nome = d.camadas[k].nome.clone();
                c.avisos.avisar(format!(
                    "Camada {nome}: tipo de linha {tipo} não existe; usado Continuous."
                ));
            }
            d.camadas[k].tipo_linha = "Continuous".to_owned();
        }
        if !(1..=255).contains(&d.camadas[k].cor) {
            d.camadas[k].cor = 7;
        }
    }
    if d.camada("0").is_none() {
        d.camadas.insert(0, Camada::nova("0"));
    }
    if d.estilo_texto("Standard").is_none() {
        d.estilos_texto.insert(0, EstiloTexto::novo("Standard"));
    }
    if d.tipo_linha("Continuous").is_none() {
        d.tipos_linha.insert(0, TipoLinha::novo("Continuous"));
    }
    preparar_folhas(d)
}

/// O nome começa com o prefixo, sem diferença de maiúsculas.
fn comeca_com_ci(nome: &str, prefixo: &str) -> bool {
    nome.len() >= prefixo.len()
        && nome.as_bytes()[..prefixo.len()].eq_ignore_ascii_case(prefixo.as_bytes())
}

impl Conferencia<'_> {
    /// Nomes que a leitura descartaria ou fundiria, e com isso perderia dado: bloco com nome
    /// vazio, reservado (`*Model_Space...`, `*Paper_Space...`) ou repetido é renomeado (o conteúdo
    /// fica); camada, tipo de linha, estilo de texto e estilo de cota repetidos ou sem nome saem
    /// (fica o primeiro). Tudo com aviso: nada some calado.
    fn conferir_nomes(&mut self, d: &mut Documento2D) {
        let mut todos: HashSet<String> = d.blocos.iter().map(|b| b.nome.to_lowercase()).collect();
        let mut vistos: HashSet<String> = HashSet::new();
        for k in 0..d.blocos.len() {
            let nome = d.blocos[k].nome.clone();
            let reservado = nome.trim().is_empty()
                || comeca_com_ci(&nome, "*Model_Space")
                || comeca_com_ci(&nome, "*Paper_Space");
            if !reservado && vistos.insert(nome.to_lowercase()) {
                continue;
            }
            let base = if reservado { "Bloco" } else { nome.as_str() };
            let mut n = 2;
            let novo = loop {
                let candidato = format!("{base}_{n}");
                n += 1;
                if !todos.contains(&candidato.to_lowercase()) {
                    break candidato;
                }
            };
            todos.insert(novo.to_lowercase());
            vistos.insert(novo.to_lowercase());
            self.avisos.avisar(format!(
                "Bloco com nome vazio, reservado ou repetido (\"{nome}\") gravado como {novo}."
            ));
            d.blocos[k].nome = novo;
        }
        self.sem_repetidos(&mut d.camadas, "camada", |x| x.nome.clone(), |_| false);
        self.sem_repetidos(
            &mut d.tipos_linha,
            "tipo de linha",
            |x| x.nome.clone(),
            |n| n.eq_ignore_ascii_case("ByBlock") || n.eq_ignore_ascii_case("ByLayer"),
        );
        self.sem_repetidos(
            &mut d.estilos_texto,
            "estilo de texto",
            |x| x.nome.clone(),
            |_| false,
        );
        self.sem_repetidos(
            &mut d.estilos_cota,
            "estilo de cota",
            |x| x.nome.clone(),
            |_| false,
        );
    }

    /// Tira da tabela os registros sem nome, de nome reservado (`reservado`) ou repetido.
    fn sem_repetidos<T>(
        &mut self,
        tabela: &mut Vec<T>,
        o_que: &str,
        nome: impl Fn(&T) -> String,
        reservado: impl Fn(&str) -> bool,
    ) {
        let mut vistos: HashSet<String> = HashSet::new();
        let mut k = 0;
        while k < tabela.len() {
            let n = nome(&tabela[k]);
            if n.is_empty() || reservado(&n) || !vistos.insert(n.to_lowercase()) {
                self.avisos.avisar(format!(
                    "Registro de {o_que} sem nome, reservado ou repetido (\"{n}\") não gravado."
                ));
                tabela.remove(k);
            } else {
                k += 1;
            }
        }
    }

    /// Bloco que se insere a si mesmo, direta ou indiretamente: o AutoCAD e o ezdxf recusam o
    /// arquivo ("referência circular de bloco"). A inserção que fecha o ciclo (a aresta de
    /// volta de uma busca em profundidade, na ordem dos blocos e das entidades) não é
    /// gravada, com aviso; o resto do bloco fica. O que sobrar de ciclo (por bloco de cota,
    /// que não se pode tirar) só avisa, e as medidas cortam a volta.
    fn tirar_insercoes_circulares(&mut self, d: &mut Documento2D) {
        let mut indice: HashMap<String, usize> = HashMap::new();
        for (k, b) in d.blocos.iter().enumerate() {
            indice.entry(b.nome.to_lowercase()).or_insert(k);
        }
        // Para cada bloco, as inserções (posição na lista, bloco de destino).
        let arestas: Vec<Vec<(usize, usize)>> = d
            .blocos
            .iter()
            .map(|b| {
                b.entidades
                    .iter()
                    .enumerate()
                    .filter_map(|(pos, e)| match &e.forma {
                        Forma2D::Insercao(i) => indice
                            .get(&i.nome_bloco.to_lowercase())
                            .map(|&destino| (pos, destino)),
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        // 0 = não visitado, 1 = na pilha da busca, 2 = terminado. Busca sem recursão: a cadeia
        // de blocos pode ser longa e a pilha da thread, curta.
        let mut cor = vec![0u8; d.blocos.len()];
        let mut a_tirar: Vec<(usize, usize, usize)> = Vec::new();
        for raiz in 0..d.blocos.len() {
            if cor[raiz] != 0 {
                continue;
            }
            cor[raiz] = 1;
            let mut pilha: Vec<(usize, usize)> = vec![(raiz, 0)];
            while let Some(topo) = pilha.last_mut() {
                let u = topo.0;
                let Some(&(pos, v)) = arestas[u].get(topo.1) else {
                    cor[u] = 2;
                    pilha.pop();
                    continue;
                };
                topo.1 += 1;
                match cor[v] {
                    0 => {
                        cor[v] = 1;
                        pilha.push((v, 0));
                    }
                    1 => a_tirar.push((u, pos, v)),
                    _ => {}
                }
            }
        }
        // Do fim para o começo, para as posições continuarem valendo.
        a_tirar.sort_unstable_by_key(|x| std::cmp::Reverse((x.0, x.1)));
        for (u, pos, v) in a_tirar {
            self.avisos.avisar(format!(
                "Inserção do bloco {} no bloco {} não gravada: fecharia um ciclo de blocos (o \
                 AutoCAD recusa um bloco que se insere a si mesmo, direta ou indiretamente).",
                d.blocos[v].nome, d.blocos[u].nome
            ));
            let lista = &mut d.blocos[u].entidades;
            let id = lista[pos].id;
            soltar_ligacoes(lista, id);
            lista.remove(pos);
        }
        for nome in crate::documento::blocos_com_referencia_circular(d) {
            self.avisos.avisar(aviso_de_bloco_circular(&nome));
        }
    }

    /// Variáveis dos estilos de cota que não podem ir para o arquivo como estão.
    fn conferir_variaveis_de_cota(&mut self, d: &mut Documento2D) {
        for e in &mut d.estilos_cota {
            let nome = e.nome.clone();
            e.variaveis
                .retain(|v| match variavel_de_cota_valida(v.codigo, &v.valor) {
                    Ok(()) => true,
                    Err(m) => {
                        self.avisos.avisar(aviso_de_grupo(
                            &format!("estilo de cota {nome}"),
                            v.codigo,
                            m,
                        ));
                        false
                    }
                });
        }
    }

    /// Tira os grupos crus que não podem ir para o arquivo como estão (ver [`grupo_valido`]).
    fn limpar_grupos(&mut self, grupos: &mut Vec<GrupoDxf>, onde: &str) {
        grupos.retain(|g| match grupo_valido(g.codigo, &g.valor) {
            Ok(()) => true,
            Err(m) => {
                self.avisos.avisar(aviso_de_grupo(onde, g.codigo, m));
                false
            }
        });
    }

    /// Cota mudada pela API do documento: o bloco `*D` é refeito antes de gravar. Cota lida e
    /// não mudada não é tocada (a ida e volta continua igual byte a byte).
    fn atualizar_cotas(&mut self, d: &mut Documento2D) {
        for a in crate::documento::atualizar_cotas(d, self.ganchos).avisos {
            self.avisos.avisar(a);
        }
    }

    /// Blocos de seta do estilo e dos ajustes das cotas: cria a seta do AutoCAD que falta (gancho
    /// da etapa 2); bloco do usuário que não existe sai da lista (fica a seta cheia), com aviso.
    fn conferir_setas(&mut self, d: &mut Documento2D) {
        for k in 0..d.estilos_cota.len() {
            for cod in 341..=344 {
                let Some(v) = d.estilos_cota[k].valor(cod).map(str::to_owned) else {
                    continue;
                };
                if !self.ganchos.garantir_bloco_de_seta(d, &v) {
                    let nome = d.estilos_cota[k].nome.clone();
                    self.avisos.avisar(format!(
                        "Estilo de cota {nome}: bloco de seta {v} não existe; usada a seta cheia."
                    ));
                    d.estilos_cota[k].remover(cod);
                }
            }
        }
        self.conferir_cotas_de(d, Lista::Modelo);
        let mut k = 0;
        while k < d.blocos.len() {
            self.conferir_cotas_de(d, Lista::Bloco(k));
            k += 1;
        }
    }

    fn conferir_cotas_de(&mut self, d: &mut Documento2D, l: Lista) {
        for k in 0..lista_mut(d, l).len() {
            for cod in 341..=344 {
                let v = match &lista_mut(d, l)[k].forma {
                    Forma2D::Cota(c) => c.ajuste(cod).map(str::to_owned),
                    _ => None,
                };
                let Some(v) = v else { continue };
                if !self.ganchos.garantir_bloco_de_seta(d, &v) {
                    self.avisos.avisar(format!(
                        "Bloco de seta {v} não existe; a cota ficou com a seta do estilo."
                    ));
                    if let Forma2D::Cota(c) = &mut lista_mut(d, l)[k].forma {
                        c.remover_ajuste(cod);
                    }
                }
            }
        }
    }

    /// O estilo de texto do estilo de cota (DIMTXSTY) e o do ajuste 340 de cada cota têm de
    /// existir: o que não existe vira o `Standard`, com aviso.
    fn conferir_estilos_de_texto_das_cotas(&mut self, d: &mut Documento2D) {
        let existe = |d: &Documento2D, nome: &str| {
            let nome = if nome.is_empty() { "Standard" } else { nome };
            d.estilo_texto(nome).is_some() || nome.eq_ignore_ascii_case("Standard")
        };
        for k in 0..d.estilos_cota.len() {
            let estilo = d.estilos_cota[k].estilo_texto.clone();
            if !existe(d, &estilo) {
                let nome = d.estilos_cota[k].nome.clone();
                self.avisos.avisar(format!(
                    "Estilo de cota {nome}: estilo de texto {estilo} não existe; usado Standard."
                ));
                d.estilos_cota[k].estilo_texto = "Standard".to_owned();
            }
        }
        let mut listas = vec![Lista::Modelo];
        listas.extend((0..d.blocos.len()).map(Lista::Bloco));
        listas.extend((0..d.folhas.len()).map(Lista::Folha));
        for l in listas {
            for k in 0..lista_mut(d, l).len() {
                let estilo = match &lista_mut(d, l)[k].forma {
                    Forma2D::Cota(c) => c.ajuste(340).map(str::to_owned),
                    _ => None,
                };
                let Some(estilo) = estilo else { continue };
                if !existe(d, &estilo) {
                    self.avisos.avisar(format!(
                        "Ajuste de cota: estilo de texto {estilo} não existe; usado Standard."
                    ));
                    if let Forma2D::Cota(c) = &mut lista_mut(d, l)[k].forma {
                        c.ajustar(340, "Standard");
                    }
                }
            }
        }
    }

    /// Nomes das folhas: sem repetição, sem vazio e sem "Model" (o AutoCAD recusa). Janela do
    /// papel só existe numa folha: fora dela não é gravada.
    fn conferir_folhas(&mut self, d: &mut Documento2D) {
        self.tirar_janelas(d, Lista::Modelo, "no modelo");
        for k in 0..d.blocos.len() {
            let onde = format!("no bloco {}", d.blocos[k].nome);
            self.tirar_janelas(d, Lista::Bloco(k), &onde);
        }
        let mut nomes: Vec<String> = vec!["model".to_owned()];
        for k in 0..d.folhas.len() {
            let atual = d.folhas[k].nome.clone();
            if atual.trim().is_empty() || nomes.contains(&atual.to_lowercase()) {
                let mut n2 = k + 1;
                let novo = loop {
                    let candidato = format!("Layout{n2}");
                    n2 += 1;
                    if !nomes.contains(&candidato.to_lowercase()) {
                        break candidato;
                    }
                };
                self.avisos.avisar(format!(
                    "Folha com nome vazio ou repetido (\"{atual}\") gravada como {novo}."
                ));
                d.folhas[k].nome = novo;
            }
            nomes.push(d.folhas[k].nome.to_lowercase());
            let onde = format!("na folha {}", d.folhas[k].nome);
            let mut g = std::mem::take(&mut d.folhas[k].grupos);
            self.limpar_grupos(&mut g, &format!("folha {}", d.folhas[k].nome));
            d.folhas[k].grupos = g;
            self.conferir_lista(d, Lista::Folha(k), &onde);
        }
    }

    fn tirar_janelas(&mut self, d: &mut Documento2D, l: Lista, onde: &str) {
        let mut q = lista_mut(d, l).len();
        while q > 0 {
            q -= 1;
            if matches!(lista_mut(d, l)[q].forma, Forma2D::Janela(_)) {
                self.avisos.avisar(format!(
                    "Janela do papel {onde} não gravada: janela só existe numa folha."
                ));
                let lista = lista_mut(d, l);
                let id = lista[q].id;
                soltar_ligacoes(lista, id);
                lista.remove(q);
            }
        }
    }

    /// Ajusta o que o AutoCAD recusaria: camada, tipo de linha, estilo ou bloco inexistente.
    fn conferir_lista(&mut self, d: &mut Documento2D, l: Lista, onde: &str) {
        let mut k = lista_mut(d, l).len();
        while k > 0 {
            k -= 1;
            let id = lista_mut(d, l)[k].id;
            let tipo_guardada = match &lista_mut(d, l)[k].forma {
                Forma2D::Guardada { tipo, .. } => Some(tipo.clone()),
                _ => None,
            };
            if let Some(tipo) = tipo_guardada {
                if !TIPOS_GUARDADOS.contains(&tipo.as_str()) {
                    self.avisos.avisar(format!(
                        "Entidade guardada de tipo {tipo} {onde} não gravada: só {} são guardadas.",
                        TIPOS_GUARDADOS.join(", ")
                    ));
                    let lista = lista_mut(d, l);
                    soltar_ligacoes(lista, id);
                    lista.remove(k);
                    continue;
                }
                // Valor que não bate com o tipo do código: sem o grupo a entidade ficaria
                // malformada (uma ELLIPSE sem o centro muda a geometria), então ela sai inteira,
                // com aviso. Grupo de estrutura (handle, dono, 0...) sai sozinho: o gravador
                // refaz esses.
                let ruim = match &lista_mut(d, l)[k].forma {
                    Forma2D::Guardada { grupos, .. } => {
                        grupos
                            .iter()
                            .find_map(|g| match grupo_valido(g.codigo, &g.valor) {
                                Err(m) if m != MotivoGrupo::Estrutural => Some((g.codigo, m)),
                                _ => None,
                            })
                    }
                    _ => None,
                };
                if let Some((codigo, motivo)) = ruim {
                    self.avisos.avisar(format!(
                        "Entidade guardada {tipo} {onde} não gravada: grupo {codigo} com {}.",
                        descrever(motivo)
                    ));
                    let lista = lista_mut(d, l);
                    soltar_ligacoes(lista, id);
                    lista.remove(k);
                    continue;
                }
                if let Forma2D::Guardada { grupos, .. } = &mut lista_mut(d, l)[k].forma {
                    let mut g = std::mem::take(grupos);
                    self.limpar_grupos(&mut g, &format!("entidade {tipo} {onde}"));
                    *grupos = g;
                }
            }
            if let Forma2D::Janela(j) = &mut lista_mut(d, l)[k].forma {
                let mut g = std::mem::take(&mut j.grupos);
                self.limpar_grupos(&mut g, &format!("janela {onde}"));
                j.grupos = g;
            }
            if let Forma2D::Cota(c) = &mut lista_mut(d, l)[k].forma {
                // Ajuste inválido (vindo da API ou do JSON) sai com aviso, em vez de sumir calado
                // no gravador.
                c.ajustes
                    .retain(|v| match ajuste_de_cota_valido(v.codigo, &v.valor) {
                        Ok(()) => true,
                        Err(m) => {
                            self.avisos.avisar(aviso_de_grupo(
                                &format!("ajuste de cota {onde}"),
                                v.codigo,
                                m,
                            ));
                            false
                        }
                    });
            }
            if let Forma2D::Cota(c) = &lista_mut(d, l)[k].forma {
                let estilo = c.estilo.clone();
                let bloco = c.nome_bloco.clone();
                // O Standard só entra no arquivo se uma cota precisa dele: o documento lido de um
                // DXF sem o Standard é gravado sem ele (o documento novo já nasce com o Standard).
                if d.estilo_cota(&estilo).is_none() {
                    if !estilo.eq_ignore_ascii_case("Standard") {
                        self.avisos.avisar(format!(
                            "Estilo de cota {estilo} não existe; usado Standard."
                        ));
                    }
                    if let Forma2D::Cota(c) = &mut lista_mut(d, l)[k].forma {
                        c.estilo = "Standard".to_owned();
                    }
                    if d.estilo_cota("Standard").is_none() {
                        d.estilos_cota.insert(0, EstiloCota::novo("Standard"));
                    }
                }
                let gerado = if self.nomes_de_blocos.contains(&bloco.to_lowercase()) {
                    None
                } else {
                    let antes = d.blocos.len();
                    let g = self.ganchos.gerar_bloco_cota_avisando(d, id);
                    // O gancho acrescenta blocos no fim da lista.
                    self.nomes_de_blocos.extend(
                        d.blocos[antes.min(d.blocos.len())..]
                            .iter()
                            .map(|b| b.nome.to_lowercase()),
                    );
                    Some(g)
                };
                if let Some(g) = &gerado {
                    for a in &g.avisos {
                        self.avisos.avisar(a.clone());
                    }
                }
                if gerado.is_some_and(|g| !g.feito) {
                    self.avisos.avisar(format!(
                        "Cota sem o bloco do desenho {onde} não gravada (só a linear e a alinhada \
                         são redesenhadas pelo programa)."
                    ));
                    lista_mut(d, l).remove(k);
                    continue;
                }
            }
            if let Forma2D::Chamada(c) = &lista_mut(d, l)[k].forma
                && c.vertices.len() < 2
            {
                // O DXF exige pelo menos 2 vértices numa LEADER: o ezdxf apaga a entidade
                // ("Deleted entity LEADER with invalid vertex count") e o AUDIT do AutoCAD a
                // acusa. Gravar o que o arquivo não aceita seria gravar lixo.
                self.avisos.avisar(format!(
                    "Chamada {onde} com {} vértice(s) não gravada: o DXF exige pelo menos 2.",
                    c.vertices.len()
                ));
                let lista = lista_mut(d, l);
                soltar_ligacoes(lista, id);
                lista.remove(k);
                continue;
            }
            if let Forma2D::Chamada(c) = &lista_mut(d, l)[k].forma {
                let estilo = c.estilo.clone();
                let anotacao = c.anotacao;
                if d.estilo_cota(&estilo).is_none() {
                    if !estilo.eq_ignore_ascii_case("Standard") {
                        self.avisos.avisar(format!(
                            "Estilo de cota {estilo} da chamada {onde} não existe; usado Standard."
                        ));
                    }
                    if let Forma2D::Chamada(c) = &mut lista_mut(d, l)[k].forma {
                        c.estilo = "Standard".to_owned();
                    }
                    if d.estilo_cota("Standard").is_none() {
                        d.estilos_cota.insert(0, EstiloCota::novo("Standard"));
                    }
                }
                if let Some(alvo) = anotacao
                    && !anotacao_valida(lista_mut(d, l), id, alvo)
                {
                    self.avisos.avisar(if alvo == id {
                        format!("Chamada {onde} ligada a si mesma: gravada sem a ligação.")
                    } else {
                        format!(
                            "Chamada {onde} ligada a uma anotação que não está na mesma lista \
                             (ou que é uma janela): gravada sem a ligação."
                        )
                    });
                    if let Forma2D::Chamada(c) = &mut lista_mut(d, l)[k].forma {
                        c.anotacao = None;
                    }
                }
            }
            let bloco_da_insercao = match &lista_mut(d, l)[k].forma {
                Forma2D::Insercao(i) => Some(i.nome_bloco.clone()),
                _ => None,
            };
            if let Some(nome) = bloco_da_insercao
                && !self.nomes_de_blocos.contains(&nome.to_lowercase())
            {
                self.avisos.avisar(format!(
                    "Inserção do bloco {nome} {onde} não gravada: o bloco não existe."
                ));
                let lista = lista_mut(d, l);
                soltar_ligacoes(lista, id);
                lista.remove(k);
                continue;
            }
            self.conferir_comuns(d, l, k);
        }
    }

    fn conferir_comuns(&mut self, d: &mut Documento2D, l: Lista, k: usize) {
        if lista_mut(d, l)[k].comuns.camada.trim().is_empty() {
            lista_mut(d, l)[k].comuns.camada = "0".to_owned();
        }
        let camada = lista_mut(d, l)[k].comuns.camada.clone();
        if d.camada(&camada).is_none() {
            d.garantir_camada(&camada);
            self.avisos.avisar(format!(
                "Camada {camada} criada porque era usada e não existia."
            ));
        }
        let tipo = lista_mut(d, l)[k].comuns.tipo_linha.clone();
        if !tipo.is_empty()
            && !tipo.eq_ignore_ascii_case("ByBlock")
            && d.tipo_linha(&tipo).is_none()
        {
            self.avisos.avisar(format!(
                "Tipo de linha {tipo} não existe; a entidade passou a usar o da camada."
            ));
            lista_mut(d, l)[k].comuns.tipo_linha.clear();
        }
        if lista_mut(d, l)[k].comuns.cor_rgb.is_some() && !self.avisou_rgb {
            self.avisos.avisar(
                "Cor RGB gravada como a cor ACI mais próxima (o DXF R2000 não tem cor verdadeira).",
            );
            self.avisou_rgb = true;
        }
        // Estilo de texto que não existe vira o Standard.
        let estilo = match &lista_mut(d, l)[k].forma {
            Forma2D::Texto(t) => Some(t.estilo.clone()),
            Forma2D::DefinicaoAtributo(a) => Some(a.texto.estilo.clone()),
            Forma2D::TextoMultilinha(t) => Some(t.estilo.clone()),
            _ => None,
        };
        if let Some(estilo) = estilo
            && d.estilo_texto(&estilo).is_none()
        {
            self.avisos.avisar(format!(
                "Estilo de texto {estilo} não existe; usado Standard."
            ));
            match &mut lista_mut(d, l)[k].forma {
                Forma2D::Texto(t) => t.estilo = "Standard".to_owned(),
                Forma2D::DefinicaoAtributo(a) => a.texto.estilo = "Standard".to_owned(),
                Forma2D::TextoMultilinha(t) => t.estilo = "Standard".to_owned(),
                _ => {}
            }
        }
        // Atributos de inserção: camada, estilo e tipo de linha.
        let qtd = match &lista_mut(d, l)[k].forma {
            Forma2D::Insercao(i) => i.atributos.len(),
            _ => 0,
        };
        for q in 0..qtd {
            let (camada, estilo, tipo) = match &lista_mut(d, l)[k].forma {
                Forma2D::Insercao(i) => (
                    i.atributos[q].comuns.camada.clone(),
                    i.atributos[q].texto.estilo.clone(),
                    i.atributos[q].comuns.tipo_linha.clone(),
                ),
                _ => continue,
            };
            if d.camada(&camada).is_none() {
                d.garantir_camada(&camada);
            }
            let estilo_falta = d.estilo_texto(&estilo).is_none();
            let tipo_falta = !tipo.is_empty() && d.tipo_linha(&tipo).is_none();
            if let Forma2D::Insercao(i) = &mut lista_mut(d, l)[k].forma {
                if estilo_falta {
                    i.atributos[q].texto.estilo = "Standard".to_owned();
                }
                if tipo_falta {
                    i.atributos[q].comuns.tipo_linha.clear();
                }
            }
        }
    }
}

/// Lista de folhas a gravar. Sem folha, cria a `Layout1` vazia. Folha com entidades e sem a
/// janela 1 ganha uma (sem ela o AutoCAD cria uma com tipo de linha inválido e o AUDIT acusa).
/// Devolve o índice da folha ativa.
fn preparar_folhas(d: &mut Documento2D) -> usize {
    let ativa = if d.folhas.is_empty() {
        let mut f = Folha::nova("Layout1");
        f.ordem = 1;
        d.folhas.push(f);
        0
    } else {
        match d.folha_ativa {
            Some(a) if a < d.folhas.len() => a,
            _ => 0,
        }
    };
    for f in &mut d.folhas {
        if f.entidades.is_empty() || f.janela_da_folha().is_some() {
            continue;
        }
        let (min, max) = match envolver_lista(&f.entidades) {
            Some(c) => (c.min, c.max),
            None => (Vetor3D::default(), Vetor3D::novo(297.0, 210.0, 0.0)),
        };
        let largura = ((max.x - min.x) * 1.1).max(1.0);
        let altura = ((max.y - min.y) * 1.1).max(1.0);
        let centro = Vetor3D::novo((min.x + max.x) / 2.0, (min.y + max.y) / 2.0, 0.0);
        let janela = Janela {
            numero: 1,
            estado: 1,
            centro,
            largura,
            altura,
            centro_vista: centro,
            altura_vista: altura,
            ..Janela::default()
        };
        f.entidades
            .insert(0, Entidade2D::nova(Forma2D::Janela(janela)));
    }
    ativa
}

pub(super) fn aviso_de_bloco_circular(nome: &str) -> String {
    format!(
        "Bloco {nome} se insere a si mesmo (direta ou indiretamente): o AutoCAD recusa esse \
         desenho; os limites ignoram a volta."
    )
}

fn aviso_de_grupo(onde: &str, codigo: i32, motivo: MotivoGrupo) -> String {
    format!(
        "Grupo {codigo} de {onde} não gravado: {}.",
        descrever(motivo)
    )
}

//! Montar a cena a partir do projeto: móveis, paredes, decorações, modelos livres e estrutura.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use importador::Cena as CenaImportada;
use modelo::{
    Abertura, Id, LadoReferencia, Material, Medida, Movel, ObjetoMalha, Papel, Parede,
    ParteDaMalha, PerfilPilar, Projeto, Recurso, Transformacao, Usinagem,
};

use crate::matematica::Caixa3;
use crate::realista::texturas::{ImagemDoCatalogo, TexturaCena};

use super::contorno::{
    LadoDaFrente, lado_da_frente, retangulos_como_poligonos, sobre_o_trecho_com_folga,
    subtrair_de_placas,
};
use super::geometria_da_obra::{
    malha_cilindro, malha_da_esquadria, malha_laje, recortes_da_parede,
};
use super::importada::{
    TrechoDeNo, grupos_internos, malha_da_decoracao, partes_em_quarentena_validas,
    partes_ocultas_validas, pecas_dos_trechos, posicao_do_modelo_livre, transformar_malha,
};
use super::malha::{EixoLocal, MalhaMundo};
use super::materiais::{
    COR_PADRAO_ESTRUTURA, COR_PADRAO_PAREDE, ChavesDasTexturas, ImagensDoCatalogo,
    RUGOSIDADE_PADRAO_PAREDE, aparencia_do_material, chave_da_imagem, cor_da_montagem,
};
use super::parede::{ParedesADemolir, faces_da_parede, malha_da_parede, paredes_juntas};
use super::tipos::{
    Aparencia, CenasImportadas, ChaveCena, IdAparencia, MalhasDoModeloLivre, PapelIa,
    RUGOSIDADE_PADRAO_DECORACAO, ReferenciaObjeto, TipoIa,
};
use super::{CenaVista, IdMalhaBase, PecaDoObjeto};

impl CenaVista {
    /// Monta a cena de um projeto: uma caixa por chapa e uma malha por decoração cuja cena
    /// importada esteja em `importadas`. Sem as fotos do catálogo (ver
    /// [`montar_com_imagens`](Self::montar_com_imagens)).
    pub fn montar(projeto: &Projeto, importadas: &CenasImportadas) -> Self {
        Self::montar_com_imagens(projeto, importadas, &ImagensDoCatalogo::new())
    }

    /// Como [`montar`](Self::montar), com os bytes (PNG ou JPEG) das fotos do catálogo por recurso
    /// (`Material::textura`). Cada material vira uma [`Aparencia`] com textura:
    ///
    /// 1. a **foto** do catálogo, se o recurso está em `imagens` (cobre a chapa inteira:
    ///    `[comprimento, largura]`; fita: `[1000, largura da fita]`; outro: `[600, 600]` mm);
    /// 2. senão o **padrão gerado** de [`modelo::AparenciaMaterial::padrao`];
    /// 3. senão uma regra pelo **nome** do material ([`padrao_pelo_nome`](super::padrao_pelo_nome));
    /// 4. senão, só a cor do material (liso).
    ///
    /// As chapas levam UV em mm com o veio no `Chapa::veio` e as bordas com fita levam a aparência
    /// da fita.
    pub fn montar_com_imagens(
        projeto: &Projeto,
        importadas: &CenasImportadas,
        imagens: &ImagensDoCatalogo,
    ) -> Self {
        Self::montar_com_cache(
            projeto,
            importadas,
            imagens,
            &MalhasDoModeloLivre::new(),
            &mut ChavesDasTexturas::new(),
        )
    }

    /// Como [`montar_com_imagens`](Self::montar_com_imagens), guardando em `chaves` a chave de cada
    /// imagem do modelo importado: quem refaz a cena a cada edição (a sessão) passa o mesmo `chaves`
    /// e não recalcula o FNV dos bytes. Ver [`ChavesDasTexturas`].
    pub fn montar_com_cache(
        projeto: &Projeto,
        importadas: &CenasImportadas,
        imagens: &ImagensDoCatalogo,
        modelos_livres: &MalhasDoModeloLivre,
        chaves: &mut ChavesDasTexturas,
    ) -> Self {
        Self::montar_da_obra(
            projeto,
            importadas,
            imagens,
            modelos_livres,
            chaves,
            ParedesADemolir::Contam,
        )
    }

    /// Como [`montar_com_cache`](Self::montar_com_cache), com o que será demolido por `a_demolir` (ver
    /// [`ParedesADemolir`]).
    pub fn montar_da_obra(
        projeto: &Projeto,
        importadas: &CenasImportadas,
        imagens: &ImagensDoCatalogo,
        modelos_livres: &MalhasDoModeloLivre,
        chaves: &mut ChavesDasTexturas,
        a_demolir: ParedesADemolir,
    ) -> Self {
        let mut cena = CenaVista::vazia();
        // Uma aparência por material do catálogo (e uma para "sem material").
        let mut por_material: HashMap<Option<Id<Material>>, IdAparencia> = HashMap::new();
        // A cor de cada material da montagem (a média da foto sai uma vez por material).
        let mut cores_por_material: HashMap<Id<Material>, [u8; 4]> = HashMap::new();
        let mut rotulos_dos_moveis: HashMap<Id<Movel>, String> = HashMap::new();
        let mut rotulos_usados: HashSet<String> = HashSet::new();
        let mut caixas_dos_moveis: HashMap<Id<Movel>, Caixa3> = HashMap::new();
        // Caixa de cada trecho do móvel (pela chave da chapa), para a bancada de móvel em L/U.
        let mut caixas_dos_trechos: HashMap<(Id<Movel>, u8), Caixa3> = HashMap::new();
        // Caixa das frentes de cada trecho: diz de que lado do trecho fica a frente (a bancada avança por ali).
        let mut frentes_dos_trechos: HashMap<(Id<Movel>, u8), Caixa3> = HashMap::new();
        let mut moveis_com_chapa_sem_trecho: HashSet<Id<Movel>> = HashSet::new();
        for (id_chapa, chapa) in projeto.chapas().iter() {
            let Some(movel) = projeto.obter(chapa.movel) else {
                continue;
            };
            let t = projeto
                .posicao_do_movel_na_obra(movel)
                .compor(&chapa.posicao);
            let cor = cor_da_montagem(
                &mut cores_por_material,
                projeto,
                chapa.material,
                imagens,
                chaves,
            );
            let mut aparencia_de = |cena: &mut CenaVista, id: Id<Material>| -> IdAparencia {
                *por_material
                    .entry(projeto.obter(id).map(|_| id))
                    .or_insert_with(|| {
                        // A cor vem do PRÓPRIO material (a fita preta num MDF branco é preta),
                        // nunca da chapa que pediu a aparência primeiro.
                        let a = aparencia_do_material(cena, projeto.obter(id), imagens, chaves);
                        cena.adicionar_aparencia(a)
                    })
            };
            let aparencia = aparencia_de(&mut cena, chapa.material);
            let (c, l, e) = (
                chapa.comprimento.mm(),
                chapa.largura.mm(),
                chapa.espessura.mm(),
            );
            // Sem recorte, a chapa inteira (uma caixa), sem passar pelas partes. Com recortes, as
            // partes retangulares (`partes_retangulares`) no mesmo objeto; a fita só nas faces que
            // estão sobre a borda. A comparação com a chapa inteira é em medidas inteiras (µm).
            let tem_recorte = chapa
                .usinagens
                .iter()
                .any(|u| matches!(u, Usinagem::Recorte { .. }));
            let partes_medidas = if tem_recorte {
                chapa.partes_retangulares()
            } else {
                Vec::new()
            };
            let inteira = [Medida::ZERO, chapa.comprimento, Medida::ZERO, chapa.largura];
            let com_recortes = !partes_medidas.is_empty() && partes_medidas != [inteira];
            let partes: Vec<[f64; 4]> = partes_medidas.iter().map(|p| p.map(|m| m.mm())).collect();
            let eixo_do_veio = EixoLocal::do_veio(chapa.veio);
            // Com contorno que não é retângulo (canto diagonal, L, furo, disco), as partes poligonais:
            // a chapa sai com a forma real, e a fita das faces laterais vem dos lados do contorno. Se
            // todas as partes são retângulos, o caminho de sempre.
            let contorno = contorno_da_chapa(chapa, &partes_medidas, tem_recorte);
            let com_contorno = contorno.is_some();
            let (malha, lados_do_contorno) = if let Some((poligonos_um, livre)) = &contorno {
                MalhaMundo::caixa_de_poligonos_veio(
                    &t,
                    c,
                    l,
                    e,
                    poligonos_um,
                    cor,
                    eixo_do_veio,
                    *livre,
                )
            } else if com_recortes {
                (
                    MalhaMundo::caixa_de_partes_veio(&t, c, l, e, &partes, cor, eixo_do_veio),
                    Vec::new(),
                )
            } else {
                (
                    MalhaMundo::caixa_orientada_veio(&t, c, l, e, cor, eixo_do_veio),
                    Vec::new(),
                )
            };
            let mut malha = malha.com_aparencia(aparencia);
            if com_contorno {
                // Cada lado do contorno: a fita da borda da chapa, se está sobre uma borda; senão, a
                // fita do recorte (a aresta de recorte com fita que contém o lado).
                let arestas_do_recorte = chapa.arestas_de_recorte();
                for lado in &lados_do_contorno {
                    let fita = match lado.borda {
                        Some(borda) => chapa.fitas.obter(borda),
                        None => arestas_do_recorte
                            .iter()
                            .filter(|(_, _, fita)| fita.is_some())
                            .find(|(p, q, _)| {
                                sobre_o_trecho_com_folga(
                                    lado.a,
                                    [i64::from(p.x.um()), i64::from(p.y.um())],
                                    [i64::from(q.x.um()), i64::from(q.y.um())],
                                ) && sobre_o_trecho_com_folga(
                                    lado.b,
                                    [i64::from(p.x.um()), i64::from(p.y.um())],
                                    [i64::from(q.x.um()), i64::from(q.y.um())],
                                )
                            })
                            .and_then(|(_, _, fita)| *fita),
                    };
                    let Some(fita) = fita.filter(|f| projeto.obter(*f).is_some()) else {
                        continue;
                    };
                    let da_fita = aparencia_de(&mut cena, fita);
                    for i in lado.triangulos {
                        malha.aparencias[i] = da_fita;
                    }
                }
            } else {
                for (borda, fita) in chapa.fitas.iter() {
                    let Some(fita) = fita.filter(|f| projeto.obter(*f).is_some()) else {
                        continue;
                    };
                    let da_fita = aparencia_de(&mut cena, fita);
                    let faces = if com_recortes {
                        MalhaMundo::triangulos_da_borda_nas_partes(&partes, c, l, borda)
                    } else {
                        MalhaMundo::triangulos_da_borda(borda).to_vec()
                    };
                    for i in faces {
                        malha.aparencias[i] = da_fita;
                    }
                }
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Chapa {
                    chapa: id_chapa,
                    movel: chapa.movel,
                },
                chapa.nome_exibido().to_string(),
                malha,
            );
            // Para os passes da IA: a peça pertence ao grupo do móvel (rótulo único), com as
            // medidas reais dela e a caixa do móvel no sistema do próprio móvel (a chapa inteira,
            // também com recortes).
            let rotulo = rotulos_dos_moveis
                .entry(chapa.movel)
                .or_insert_with(|| rotulo_unico(&movel.nome, "Móvel", &mut rotulos_usados))
                .clone();
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo.clone(),
                    tipo: TipoIa::Chapa,
                },
            );
            cena.definir_dimensoes(id_objeto, [c, l, e]);
            let cantos: Vec<[f64; 3]> = (0..8)
                .map(|k| {
                    [
                        if k & 1 == 0 { 0.0 } else { c },
                        if k & 2 == 0 { 0.0 } else { l },
                        if k & 4 == 0 { 0.0 } else { e },
                    ]
                })
                .collect();
            let caixa_local = caixas_dos_moveis
                .entry(chapa.movel)
                .or_insert(Caixa3::VAZIA);
            for canto in &cantos {
                caixa_local.incluir(chapa.posicao.aplicar(*canto));
            }
            match chapa.chave() {
                Some(chave) => {
                    let caixa_trecho = caixas_dos_trechos
                        .entry((chapa.movel, chave.trecho))
                        .or_insert(Caixa3::VAZIA);
                    for canto in &cantos {
                        caixa_trecho.incluir(chapa.posicao.aplicar(*canto));
                    }
                    if matches!(
                        chapa.papel,
                        Papel::Porta | Papel::FrenteGaveta | Papel::FrenteFixa
                    ) {
                        let caixa_frentes = frentes_dos_trechos
                            .entry((chapa.movel, chave.trecho))
                            .or_insert(Caixa3::VAZIA);
                        for canto in &cantos {
                            caixa_frentes.incluir(chapa.posicao.aplicar(*canto));
                        }
                    }
                }
                None => {
                    moveis_com_chapa_sem_trecho.insert(chapa.movel);
                }
            }
        }
        for (movel, caixa) in &caixas_dos_moveis {
            if let Some(rotulo) = rotulos_dos_moveis.get(movel)
                && !caixa.e_vazia()
            {
                cena.dimensoes_dos_grupos.insert(
                    rotulo.clone(),
                    [
                        caixa.max[0] - caixa.min[0],
                        caixa.max[1] - caixa.min[1],
                        caixa.max[2] - caixa.min[2],
                    ],
                );
            }
        }
        // Bancadas visuais sobre os móveis (estritamente visuais, sem gerar chapa).
        for (id_movel, movel) in projeto.moveis().iter() {
            let Some(bancada) = &movel.bancada else {
                continue;
            };
            let Some(caixa_geral) = caixas_dos_moveis.get(&id_movel) else {
                continue;
            };
            // Móvel em L ou U (mais de um trecho, todos com chave): uma placa por trecho, para
            // não cobrir o vazio interno. Os demais continuam com a caixa envolvente.
            let mut trechos_do_movel: Vec<(u8, Caixa3, Option<Caixa3>)> = caixas_dos_trechos
                .iter()
                .filter(|((m, _), _)| *m == id_movel)
                .map(|((_, trecho), caixa)| {
                    (
                        *trecho,
                        *caixa,
                        frentes_dos_trechos.get(&(id_movel, *trecho)).copied(),
                    )
                })
                .collect();
            trechos_do_movel.sort_by_key(|(trecho, _, _)| *trecho);
            let caixas_locais: Vec<(Caixa3, Option<Caixa3>)> =
                if trechos_do_movel.len() > 1 && !moveis_com_chapa_sem_trecho.contains(&id_movel) {
                    trechos_do_movel
                        .into_iter()
                        .map(|(_, caixa, frentes)| (caixa, frentes))
                        .collect()
                } else {
                    vec![(*caixa_geral, None)]
                };
            // A bancada vai com a posição do móvel na obra (a cota do piso do ambiente entra aqui).
            let posicao_na_obra = projeto.posicao_do_movel_na_obra(movel);
            // Placas já postas neste móvel, em [x0, x1, y0, y1] no sistema do móvel: cada placa nova
            // é cortada onde encontra uma delas (uma termina na face da outra, sem sobrepor no canto).
            let mut postas: Vec<[f64; 4]> = Vec::new();
            for (caixa_local, frentes) in &caixas_locais {
                if caixa_local.e_vazia() {
                    continue;
                }
                let av = bancada.avanco_frontal_mm;
                let [x0, x1, y0, y1] = [
                    caixa_local.min[0],
                    caixa_local.max[0],
                    caixa_local.min[1],
                    caixa_local.max[1],
                ];
                // A placa avança pelo lado da frente do trecho (o avanço não vai para a ponta).
                let inteira = match lado_da_frente(caixa_local, frentes.as_ref()) {
                    LadoDaFrente::MenosY => [x0, x1, y0 - av, y1],
                    LadoDaFrente::MaisY => [x0, x1, y0, y1 + av],
                    LadoDaFrente::MenosX => [x0 - av, x1, y0, y1],
                    LadoDaFrente::MaisX => [x0, x1 + av, y0, y1],
                };
                let dz = bancada.espessura_mm;
                for [px0, px1, py0, py1] in subtrair_de_placas(inteira, &postas) {
                    let (dx, dy) = (px1 - px0, py1 - py0);
                    if !(dx > 1e-6 && dy > 1e-6 && dz > 1e-6) {
                        continue;
                    }
                    postas.push([px0, px1, py0, py1]);
                    let origem_local = Transformacao::translacao(px0, py0, caixa_local.max[2]);
                    let t = posicao_na_obra.compor(&origem_local);
                    let mat = projeto.obter(bancada.material);
                    let cor = cor_da_montagem(
                        &mut cores_por_material,
                        projeto,
                        bancada.material,
                        imagens,
                        chaves,
                    );
                    let aparencia = *por_material
                        .entry(mat.map(|_| bancada.material))
                        .or_insert_with(|| {
                            let a = aparencia_do_material(&mut cena, mat, imagens, chaves);
                            cena.adicionar_aparencia(a)
                        });
                    let malha = MalhaMundo::caixa_orientada_veio(&t, dx, dy, dz, cor, EixoLocal::X)
                        .com_aparencia(aparencia);
                    let id_objeto = cena.adicionar(
                        ReferenciaObjeto::Bancada { movel: id_movel },
                        format!("Bancada — {}", movel.nome),
                        malha,
                    );
                    let rotulo = rotulos_dos_moveis
                        .get(&id_movel)
                        .cloned()
                        .unwrap_or_else(|| rotulo_unico(&movel.nome, "Móvel", &mut rotulos_usados));
                    cena.definir_papel(
                        id_objeto,
                        PapelIa {
                            grupo: rotulo,
                            tipo: TipoIa::Chapa,
                        },
                    );
                    cena.definir_dimensoes(id_objeto, [dx, dy, dz]);
                }
            }
        }
        // Paredes do projeto (sempre presentes para seleção 3D; faces sem material usam aparência padrão).
        // Cada parede é a caixa menos os vãos das suas aberturas (porta, janela, vão), como na planta.
        let mut aberturas_por_parede: HashMap<Id<Parede>, Vec<(Id<Abertura>, &Abertura)>> =
            HashMap::new();
        for (id_ab, ab) in projeto.aberturas().iter() {
            aberturas_por_parede
                .entry(ab.parede)
                .or_default()
                .push((id_ab, ab));
        }
        // Materiais e aparências das esquadrias: uma aparência por material e uma por papel (não uma por
        // esquadria), para que 200 esquadrias não inchem a tabela.
        let mut ap_esquadria_branca: Option<IdAparencia> = None;
        let mut ap_vidro_esquadria: Option<IdAparencia> = None;
        let mut ap_metal_esquadria: Option<IdAparencia> = None;
        let mut aparencia_parede_padrao: Option<IdAparencia> = None;
        let geos_juntas = paredes_juntas(projeto, a_demolir);
        for (id_parede, parede) in projeto.paredes().iter() {
            let dx = parede.fim.x - parede.inicio.x;
            let dy = parede.fim.y - parede.inicio.y;
            let comprimento = dx.hypot(dy);
            if !(comprimento > 1e-6 && parede.espessura > 1e-6 && parede.altura > 1e-6) {
                continue;
            }
            let u = [dx / comprimento, dy / comprimento];
            let n = [-u[1], u[0]];
            let f0 = match parede.lado_referencia {
                LadoReferencia::Esquerdo => -parede.espessura,
                LadoReferencia::Centro => -parede.espessura / 2.0,
                LadoReferencia::Direito => 0.0,
            };
            // I3: o nível efetivo da parede (o próprio, ou o do ambiente). T5: sem nível, é o mais
            // baixo do projeto, como na fachada (S3).
            let z0 = projeto.vista().cota_da_parede(parede);
            let t = Transformacao {
                rotacao: [[u[0], n[0], 0.0], [u[1], n[1], 0.0], [0.0, 0.0, 1.0]],
                translacao: [parede.inicio.x + n[0] * f0, parede.inicio.y + n[1] * f0, z0],
            };
            let ap_base = *aparencia_parede_padrao.get_or_insert_with(|| {
                cena.adicionar_aparencia(Aparencia::opaca(
                    "Parede",
                    [
                        COR_PADRAO_PAREDE[0],
                        COR_PADRAO_PAREDE[1],
                        COR_PADRAO_PAREDE[2],
                    ],
                    RUGOSIDADE_PADRAO_PAREDE,
                    0.0,
                ))
            });
            let aberturas_desta = aberturas_por_parede
                .get(&id_parede)
                .map_or(&[][..], Vec::as_slice);
            let vaos = recortes_da_parede(
                comprimento,
                parede.altura,
                &aberturas_desta
                    .iter()
                    .map(|(_, ab)| *ab)
                    .collect::<Vec<_>>(),
            );
            let mut malha = malha_da_parede(
                &t,
                geos_juntas.get(&id_parede),
                parede,
                comprimento,
                &vaos,
                COR_PADRAO_PAREDE,
            )
            .com_aparencia(ap_base);
            // Face direita (y = 0, normal -n) e esquerda (y = espessura, normal +n), pela normal.
            if let Some(mat_id) = parede.material_face_direita {
                let mat = projeto.obter(mat_id);
                let ap = *por_material.entry(mat.map(|_| mat_id)).or_insert_with(|| {
                    let a = aparencia_do_material(&mut cena, mat, imagens, chaves);
                    cena.adicionar_aparencia(a)
                });
                let cor =
                    cor_da_montagem(&mut cores_por_material, projeto, mat_id, imagens, chaves);
                for i in faces_da_parede(&malha, [-n[0], -n[1], 0.0]) {
                    malha.aparencias[i] = ap;
                    malha.cores[i] = cor;
                }
            }
            if let Some(mat_id) = parede.material_face_esquerda {
                let mat = projeto.obter(mat_id);
                let ap = *por_material.entry(mat.map(|_| mat_id)).or_insert_with(|| {
                    let a = aparencia_do_material(&mut cena, mat, imagens, chaves);
                    cena.adicionar_aparencia(a)
                });
                let cor =
                    cor_da_montagem(&mut cores_por_material, projeto, mat_id, imagens, chaves);
                for i in faces_da_parede(&malha, [n[0], n[1], 0.0]) {
                    malha.aparencias[i] = ap;
                    malha.cores[i] = cor;
                }
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Parede { parede: id_parede },
                "Parede".to_string(),
                malha,
            );
            let rotulo = rotulo_unico("Parede", "Parede", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
            cena.definir_dimensoes(id_objeto, [comprimento, parede.espessura, parede.altura]);
            // Esquadrias (PR 8): a porta ou a janela de cada abertura, no vão da parede, com a folha do tipo
            // dela. Vão sem folha não ganha esquadria. Abertura que não cabe inteira na parede sai recortada:
            // a parede e a esquadria ficam só com o pedaço que sobra dentro dela.
            for &(id_ab, ab) in aberturas_desta {
                let Some(malha) = malha_da_esquadria(
                    &mut cena,
                    projeto,
                    parede,
                    &t,
                    ab,
                    &mut por_material,
                    &mut cores_por_material,
                    imagens,
                    chaves,
                    [
                        &mut ap_esquadria_branca,
                        &mut ap_vidro_esquadria,
                        &mut ap_metal_esquadria,
                    ],
                ) else {
                    continue;
                };
                // Porta ou janela, com o nome do tipo (M5 da revisão do PR 8: a IA lê "Porta", não "Esquadria").
                let nome = match ab.tipo {
                    modelo::TipoAbertura::Porta => "Porta",
                    modelo::TipoAbertura::Janela => "Janela",
                    _ => "Vão",
                };
                let id_objeto = cena.adicionar(
                    ReferenciaObjeto::Abertura { abertura: id_ab },
                    nome.to_string(),
                    malha,
                );
                let rotulo = rotulo_unico(nome, nome, &mut rotulos_usados);
                cena.definir_papel(
                    id_objeto,
                    PapelIa {
                        grupo: rotulo,
                        tipo: TipoIa::Ambiente,
                    },
                );
                // Medidas próprias da esquadria (largura, espessura da parede, altura), como a parede tem.
                cena.definir_dimensoes(id_objeto, [ab.largura, parede.espessura, ab.altura]);
            }
        }
        // Aparências das decorações, por (recurso, material, textura da imagem): um triângulo com UV
        // e material com imagem que se lê usa a textura; os demais, só a cor. Cada imagem do modelo
        // vira **uma** textura da cena (por recurso e índice), por mais cópias que existam.
        type ChaveDaDecoracao = (Id<Recurso>, Option<usize>, Option<usize>);
        let mut por_cor: HashMap<ChaveDaDecoracao, IdAparencia> = HashMap::new();
        let mut texturas_do_modelo: HashMap<(Id<Recurso>, usize), u32> = HashMap::new();
        // Cópias de cada decoração por (recurso/unidade, partes omitidas). Só uma chave com duas ou
        // mais cópias vira malha-base compartilhada (instanciamento na GPU); a de uma cópia só entra
        // direto no objeto, sem guardar a base duas vezes.
        type ChaveBase = (ChaveCena, Vec<ParteDaMalha>);
        let mut decoracoes: Vec<(Id<ObjetoMalha>, &ObjetoMalha, ChaveBase)> = Vec::new();
        let mut copias_por_chave: HashMap<ChaveBase, usize> = HashMap::new();
        for (id_malha, objeto) in projeto.malhas_ativas() {
            let chave_cena = ChaveCena::do_objeto(objeto);
            let Some(importada) = importadas.get(&chave_cena) else {
                continue;
            };
            let partes = partes_ocultas_validas(importada, objeto);
            let em_quarentena = partes_em_quarentena_validas(importada, objeto);
            let mut omitidas = partes.validas;
            omitidas.extend(em_quarentena.isoladas);
            omitidas.sort_unstable();
            omitidas.dedup();
            let chave_base = (chave_cena, omitidas);
            *copias_por_chave.entry(chave_base.clone()).or_insert(0) += 1;
            decoracoes.push((id_malha, objeto, chave_base));
        }
        // Malha local de uma decoração, sem a posição da obra: a mesma para a malha-base e para a
        // cópia única. Cópia da montagem de material de `cena_vista_de_importada` (miniatura do
        // acervo): as duas têm de decidir igual. O teste `tests/decoracao_importada_igual_ao_projeto.rs`
        // compara. As aparências e as texturas entram na cena na ordem dos objetos, como antes.
        let mut malha_local_da_decoracao = |cena: &mut CenaVista,
                                            importada: &Arc<CenaImportada>,
                                            recurso: Id<Recurso>,
                                            omitidas: &[ParteDaMalha]|
         -> (MalhaMundo, Vec<TrechoDeNo>) {
            malha_da_decoracao(
                importada,
                &Transformacao::identidade(),
                omitidas,
                &mut |material, cor, com_uv| {
                    let textura = if com_uv {
                        material
                            .and_then(|i| importada.materiais.get(i))
                            .and_then(|m| m.textura_cor_base)
                            .filter(|&t| {
                                importada.texturas.get(t).is_some_and(|t| t.bytes.is_some())
                            })
                    } else {
                        None
                    };
                    let id = *por_cor
                        .entry((recurso, material, textura))
                        .or_insert_with(|| {
                            let mat_importado = material.and_then(|i| importada.materiais.get(i));
                            let nome = mat_importado
                                .and_then(|m| m.nome.as_deref())
                                .unwrap_or("Decoração");
                            let mut aparencia = if let Some(mat) = mat_importado.filter(|m| m.vidro)
                            {
                                // Decisão 6 (B08): material marcado `vidro` usa a aparência
                                // transparente do Axiordos (passe de vidro com Fresnel).
                                let transparencia = if mat.opacidade < 0.99 {
                                    (1.0 - mat.opacidade.clamp(0.0, 1.0) as f32).clamp(0.15, 0.95)
                                } else {
                                    0.85
                                };
                                let mut a =
                                    Aparencia::opaca(nome, [cor[0], cor[1], cor[2]], 0.05, 0.0);
                                a.cor_base[3] = cor[3];
                                a.transparencia = transparencia;
                                a
                            } else {
                                Aparencia::opaca(
                                    nome,
                                    [cor[0], cor[1], cor[2]],
                                    RUGOSIDADE_PADRAO_DECORACAO,
                                    0.0,
                                )
                            };
                            let imagem = textura.and_then(|t| {
                                let bytes = importada.texturas.get(t)?.bytes.as_ref()?;
                                Some((t, bytes))
                            });
                            if let Some((t, bytes)) = imagem {
                                // A imagem cobre 1 mm: os UV normalizados da malha valem como estão.
                                aparencia.textura_cor = Some(
                                    *texturas_do_modelo.entry((recurso, t)).or_insert_with(|| {
                                        let chave = chave_da_imagem(chaves, recurso, t, bytes);
                                        let imagem =
                                            ImagemDoCatalogo::com_chave(Arc::clone(bytes), chave);
                                        cena.adicionar_textura(TexturaCena::de_decoracao(imagem))
                                    }),
                                );
                            }
                            cena.adicionar_aparencia(aparencia)
                        });
                    (id, textura.is_some())
                },
            )
        };
        // A malha-base de cada chave e as peças dela (`None` = malha vazia, sem base).
        type BaseDaChave = Option<(IdMalhaBase, Arc<[PecaDoObjeto]>)>;
        let mut bases_por_chave: HashMap<ChaveBase, BaseDaChave> = HashMap::new();
        for (id_malha, objeto, chave_base) in decoracoes {
            let Some(importada) = importadas.get(&chave_base.0) else {
                continue;
            };
            let referencia = ReferenciaObjeto::Decoracao { malha: id_malha };
            let transformacao = projeto.posicao_da_malha_na_obra(objeto);
            let copias = copias_por_chave.get(&chave_base).copied().unwrap_or(0);
            let id_objeto = if copias < 2 {
                let (malha_local, trechos) =
                    malha_local_da_decoracao(&mut cena, importada, objeto.recurso, &chave_base.1);
                if malha_local.triangulos.is_empty() {
                    continue;
                }
                let grupos = grupos_internos(&trechos, &transformacao);
                let pecas = pecas_dos_trechos(importada, &trechos);
                let id = cena.adicionar_decoracao_unica(
                    referencia,
                    objeto.nome.clone(),
                    malha_local,
                    &transformacao,
                    grupos,
                );
                if let Some(o) = cena.objetos.last_mut() {
                    o.pecas = pecas;
                }
                id
            } else {
                let base = if let Some(existente) = bases_por_chave.get(&chave_base) {
                    existente.clone()
                } else {
                    let (malha_local, trechos) = malha_local_da_decoracao(
                        &mut cena,
                        importada,
                        objeto.recurso,
                        &chave_base.1,
                    );
                    let registrada = if malha_local.triangulos.is_empty() {
                        None
                    } else {
                        let pecas = pecas_dos_trechos(importada, &trechos);
                        Some((cena.registrar_malha_base(malha_local), pecas))
                    };
                    bases_por_chave.insert(chave_base, registrada.clone());
                    registrada
                };
                let Some((base, pecas)) = base else {
                    continue;
                };
                let id = cena.adicionar_instancia_decoracao(
                    referencia,
                    objeto.nome.clone(),
                    base,
                    transformacao,
                );
                if let Some(o) = cena.objetos.last_mut() {
                    o.pecas = pecas;
                }
                id
            };
            // Para os passes da IA: cada decoração é o seu próprio grupo, com rótulo único (o
            // mesmo conjunto dos móveis: uma decoração "Balcão" não cai no grupo do móvel
            // "Balcão"; duas cadeiras são dois grupos).
            let rotulo = rotulo_da_decoracao(projeto, id_malha, &objeto.nome, &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Decoracao,
                },
            );
        }
        // Modelos livres: a malha que o editor tesselou, levada à obra pela posição do objeto (com a cota do
        // piso do ambiente, como as demais peças). Modelagem do usuário: papel de chapa (trava forma e material).
        for (id_objeto, objeto) in projeto.modelos_livres().iter() {
            let Some(malha) = modelos_livres.get(&id_objeto) else {
                continue;
            };
            let mut mundo =
                transformar_malha(&malha.malha, &posicao_do_modelo_livre(projeto, objeto));
            // Aparência que vem de um material do projeto que ainda existe: a do catálogo, a mesma da chapa
            // (`por_material`). Material apagado ou sem referência: vale a aparência de reserva da malha.
            // A cor do material é calculada uma vez por aparência local (não por triângulo).
            let resolvidos: Vec<Option<(Id<Material>, [u8; 4])>> = (0..malha.aparencias.len())
                .map(|i| {
                    malha.do_projeto.get(i).copied().flatten().and_then(|id| {
                        projeto.obter(id).map(|_| {
                            let cor = cor_da_montagem(
                                &mut cores_por_material,
                                projeto,
                                id,
                                imagens,
                                chaves,
                            );
                            (id, cor)
                        })
                    })
                })
                .collect();
            let base: Vec<IdAparencia> = malha
                .aparencias
                .iter()
                .zip(&resolvidos)
                .map(|(a, r)| match r {
                    Some((id, _)) => *por_material.entry(Some(*id)).or_insert_with(|| {
                        let ap =
                            aparencia_do_material(&mut cena, projeto.obter(*id), imagens, chaves);
                        cena.adicionar_aparencia(ap)
                    }),
                    None => cena.adicionar_aparencia(a.clone()),
                })
                .collect();
            // A cor dos triângulos desse material é a do material agora (a cópia, nunca a malha guardada).
            for (i, ap) in mundo.aparencias.iter_mut().enumerate() {
                if *ap > 0 {
                    let local = *ap as usize - 1;
                    let do_material = resolvidos.get(local).copied().flatten();
                    if let (Some((_, cor)), Some(c)) = (do_material, mundo.cores.get_mut(i)) {
                        *c = cor;
                    }
                    *ap = base.get(local).copied().unwrap_or(0);
                }
            }
            let id_objeto_cena = cena.adicionar(
                ReferenciaObjeto::ModeloLivre { objeto: id_objeto },
                objeto.nome.clone(),
                mundo,
            );
            // As soltas vêm na mesma ordem de vértices da malha (`transformar_malha` só mexe nas posições).
            if let Some(o) = cena.objetos.last_mut() {
                o.soltas = malha.soltas.clone();
            }
            let rotulo = rotulo_unico(&objeto.nome, "Modelo livre", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto_cena,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Chapa,
                },
            );
        }
        let mut ap_estrutura =
            |cena: &mut CenaVista, mat: Option<Id<Material>>| -> ([u8; 4], IdAparencia) {
                let Some(id) = mat.filter(|id| projeto.obter(*id).is_some()) else {
                    return (COR_PADRAO_ESTRUTURA, 0);
                };
                let cor = cor_da_montagem(&mut cores_por_material, projeto, id, imagens, chaves);
                let ap = *por_material.entry(Some(id)).or_insert_with(|| {
                    let a = aparencia_do_material(cena, projeto.obter(id), imagens, chaves);
                    cena.adicionar_aparencia(a)
                });
                (cor, ap)
            };
        for (id_pilar, pilar) in projeto.pilares().iter() {
            let z0 = projeto.obter(pilar.nivel).map_or(0.0, |n| n.elevacao) + pilar.elevacao_base;
            let (cor, ap) = ap_estrutura(&mut cena, pilar.material);
            let malha = match pilar.perfil {
                PerfilPilar::Retangular {
                    centro,
                    largura,
                    profundidade,
                    angulo_graus,
                } => {
                    let t = Transformacao::translacao(centro.x, centro.y, z0)
                        .compor(&Transformacao::rotacao_z(angulo_graus))
                        .compor(&Transformacao::translacao(
                            -largura * 0.5,
                            -profundidade * 0.5,
                            0.0,
                        ));
                    MalhaMundo::caixa_orientada(&t, largura, profundidade, pilar.altura, cor)
                        .com_aparencia(ap)
                }
                PerfilPilar::Circular { centro, raio } => {
                    malha_cilindro([centro.x, centro.y, z0], raio, pilar.altura, 24, cor, ap)
                }
            };
            if malha.triangulos.is_empty() {
                continue;
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Pilar { pilar: id_pilar },
                pilar.nome.clone(),
                malha,
            );
            let rotulo = rotulo_unico(&pilar.nome, "Pilar", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
        }
        for (id_viga, viga) in projeto.vigas().iter() {
            let dx = viga.fim.x - viga.inicio.x;
            let dy = viga.fim.y - viga.inicio.y;
            let comp = dx.hypot(dy);
            if comp <= 1e-6 {
                continue;
            }
            let z0 = projeto.obter(viga.nivel).map_or(0.0, |n| n.elevacao) + viga.elevacao_base;
            let (cor, ap) = ap_estrutura(&mut cena, viga.material);
            let t = Transformacao::translacao(viga.inicio.x, viga.inicio.y, z0)
                .compor(&Transformacao::rotacao_z(dy.atan2(dx).to_degrees()))
                .compor(&Transformacao::translacao(0.0, -viga.largura * 0.5, 0.0));
            let malha = MalhaMundo::caixa_orientada(&t, comp, viga.largura, viga.altura, cor)
                .com_aparencia(ap);
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Viga { viga: id_viga },
                viga.nome.clone(),
                malha,
            );
            let rotulo = rotulo_unico(&viga.nome, "Viga", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
        }
        for (id_laje, laje) in projeto.lajes().iter() {
            let z1 = projeto.obter(laje.nivel).map_or(0.0, |n| n.elevacao) + laje.elevacao_topo;
            let z0 = z1 - laje.espessura;
            let (cor, ap) = ap_estrutura(&mut cena, laje.material);
            let malha = malha_laje(&laje.contorno, &laje.aberturas, z0, z1, cor, ap);
            if malha.triangulos.is_empty() {
                continue;
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Laje { laje: id_laje },
                laje.nome.clone(),
                malha,
            );
            let rotulo = rotulo_unico(&laje.nome, "Laje", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
        }
        crate::obra::acrescentar_objetos_de_obra(&mut cena, projeto);
        cena
    }
}

/// O contorno que não é retângulo de uma chapa, em µm inteiros, com `Chapa::tem_contorno_livre`
/// (a regra das quinas, ver `quinas_do_contorno`). `None` sem recorte ou quando as partes são só
/// retângulos: vale o caminho de sempre.
fn contorno_da_chapa(
    chapa: &modelo::Chapa,
    partes_medidas: &[[Medida; 4]],
    tem_recorte: bool,
) -> Option<(Vec<Vec<[i64; 2]>>, bool)> {
    if !tem_recorte {
        return None;
    }
    let poligonos = chapa.partes_poligonais();
    if poligonos.is_empty() || poligonos == retangulos_como_poligonos(partes_medidas) {
        return None;
    }
    let em_um = poligonos
        .iter()
        .map(|p| {
            p.iter()
                .map(|q| [i64::from(q.x.um()), i64::from(q.y.um())])
                .collect()
        })
        .collect();
    Some((em_um, chapa.tem_contorno_livre()))
}

/// O rótulo de grupo de um móvel ou de uma decoração: o nome (ou `padrao` se vazio) e, se já está
/// em `usados`, "Nome (2)", "Nome (3)"... O rótulo escolhido entra em `usados`: os de móveis e
/// decorações vêm do mesmo conjunto, então nunca se repetem.
fn rotulo_unico(nome: &str, padrao: &str, usados: &mut HashSet<String>) -> String {
    let base = nome.trim();
    let base = if base.is_empty() { padrao } else { base };
    let mut r = base.to_string();
    let mut n = 1;
    while usados.contains(&r) {
        n += 1;
        r = format!("{base} ({n})");
    }
    usados.insert(r.clone());
    r
}

/// O rótulo de uma decoração nos passes. A malha que é remessa do arquiteto ganha o prefixo "Modelo do
/// arquiteto: " antes do rótulo único, para que uma decoração comum de mesmo nome (ex.: "Cozinha") não vire
/// "Cozinha (2)".
fn rotulo_da_decoracao(
    projeto: &Projeto,
    malha: Id<ObjetoMalha>,
    nome: &str,
    usados: &mut HashSet<String>,
) -> String {
    let base = if projeto.remessa_da_malha(malha).is_some() {
        format!("Modelo do arquiteto: {nome}")
    } else {
        nome.to_owned()
    };
    rotulo_unico(&base, "Decoração", usados)
}

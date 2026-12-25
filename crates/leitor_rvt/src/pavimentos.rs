//! Leva a altura de cada pavimento para a posição dele no IFC que a `rvt` escreve.
//!
//! A biblioteca grava a altura só no atributo `Elevation` do `IfcBuildingStorey`: a posição
//! (`IfcLocalPlacement`) de todo pavimento fica no zero, e quem carrega a altura é a posição de cada
//! elemento. O `leitor_ifc` confia na posição do pavimento, como o IFC manda, e acharia que as paredes de
//! cima flutuam.
//!
//! [`levar_a_altura`] sobe a posição do pavimento até a `Elevation` e desce o mesmo tanto tudo o que tem
//! essa posição como **pai**, para nada sair do lugar:
//!
//! - Quem manda é o pai da posição (`PlacementRelTo`), e não a relação que diz em que pavimento o elemento
//!   está. O que é relativo a um elemento (o vão na parede, a conexão de uma peça) desce com ele e não é
//!   mexido de novo.
//! - O Z do filho é medido no eixo do pavimento, antes do giro do próprio filho: descontar no Z vale para
//!   qualquer rotação dele.
//! - Pontos e eixos são partilhados entre posições (a identidade é uma só no arquivo inteiro). Os de antes
//!   não mudam: as posições mexidas passam a citar pontos e eixos novos, escritos no fim dos dados.
//! - A `rvt` escreve com 6 casas, em metros, e a conta sai exata nelas.
//!
//! Tudo é conferido antes de mudar o primeiro byte. Com qualquer coisa fora do que a `rvt` escreve
//! ([`Parada::Inesperado`]), o IFC fica exatamente como estava: nunca sai corrigido pela metade.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::ops::Range;

use rvt::control::CancelToken;

use crate::malha_salva::numero_da_linha;

/// Por que a altura não foi levada. O IFC ficou como estava.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Parada {
    /// A leitura foi cancelada (tempo esgotado).
    Cancelada,
    /// O IFC passaria do tamanho máximo.
    Estourou,
    /// O IFC tem algo que a `rvt` não costuma escrever (o que é, em português).
    Inesperado(String),
}

/// Um `IfcLocalPlacement`: a linha dele é `#id=IFCLOCALPLACEMENT(#pai,#eixo);`.
struct Posicao {
    id: u64,
    /// `None` quando a posição é absoluta (`$`).
    pai: Option<u64>,
    eixo: u64,
    linha: Range<usize>,
}

/// Um `IfcAxis2Placement3D`: o ponto e as duas direções (`$` = a padrão).
struct Eixo {
    ponto: u64,
    /// O Z, quando declarado.
    z: Option<u64>,
    /// As duas direções como estão no texto: `#3,#4`.
    direcoes: String,
}

/// Leva a altura de cada pavimento que está no zero para a posição dele, sem mover nada. `limite` é o
/// tamanho máximo do IFC, em bytes. Devolve quantos pavimentos subiram ou desceram.
///
/// O IFC é o que a `rvt` acabou de escrever: uma entidade por linha, `#12=TIPO(...);`. A troca é feita no
/// próprio `ifc`; crescer o buffer pode realocá-lo.
pub(crate) fn levar_a_altura(
    ifc: &mut Vec<u8>,
    limite: u64,
    cancelar: &CancelToken,
) -> Result<usize, Parada> {
    let (trocas, pavimentos) = planejar(ifc, cancelar)?;
    // `planejar` garante que nenhum texto novo é menor que o trecho dele.
    let cresce: usize = trocas
        .iter()
        .map(|(trecho, novo)| novo.len() - trecho.len())
        .sum();
    if (ifc.len() + cresce) as u64 > limite {
        return Err(Parada::Estourou);
    }
    trocar(ifc, &trocas, cresce);
    Ok(pavimentos)
}

/// Os trechos a trocar, em ordem e sem sobreposição, com o texto novo de cada um.
type Trocas = Vec<(Range<usize>, String)>;

/// Confere o IFC e monta as trocas, sem mexer em nada. Devolve também quantos pavimentos mudam de altura.
fn planejar(ifc: &[u8], cancelar: &CancelToken) -> Result<(Trocas, usize), Parada> {
    let inesperado = |texto: String| Parada::Inesperado(texto);

    // 1ª volta: os pavimentos, todas as posições, o maior número e onde os dados acabam.
    let mut alturas: HashMap<u64, f64> = HashMap::new();
    let mut posicoes: Vec<Posicao> = Vec::new();
    let mut maior = 0;
    let mut fim_dos_dados = None;
    percorrer(ifc, cancelar, |linha, trecho| {
        let Some((id, corpo)) = numero_da_linha(linha) else {
            if linha.starts_with(b"ENDSEC;") {
                fim_dos_dados = Some(trecho.start);
            }
            return Ok(());
        };
        maior = maior.max(id);
        if corpo.starts_with(b"IFCBUILDINGSTOREY(") {
            let (posicao, altura) = pavimento(corpo)
                .ok_or_else(|| inesperado(format!("não entendi o pavimento #{id}")))?;
            if alturas.insert(posicao, altura).is_some() {
                return Err(inesperado(format!(
                    "a posição #{posicao} é de mais de um pavimento"
                )));
            }
        } else if corpo.starts_with(b"IFCLOCALPLACEMENT(") {
            let (pai, eixo) = posicao_local(corpo)
                .ok_or_else(|| inesperado(format!("não entendi a posição #{id}")))?;
            posicoes.push(Posicao {
                id,
                pai,
                eixo,
                linha: trecho,
            });
        }
        Ok(())
    })?;
    // No zero não há o que levar.
    alturas.retain(|_, altura| *altura != 0.0);
    if alturas.is_empty() {
        return Ok((Vec::new(), 0));
    }
    let fim_dos_dados =
        fim_dos_dados.ok_or_else(|| inesperado("o arquivo não tem o fim dos dados".into()))?;

    // 2ª volta: os eixos dessas posições, e quem mais usa a posição de um pavimento.
    let do_pavimento = |p: &Posicao| alturas.contains_key(&p.id);
    let do_filho = |p: &Posicao| p.pai.is_some_and(|pai| alturas.contains_key(&pai));
    let mut citados: HashSet<u64> = HashSet::new();
    let mut achados = 0;
    for posicao in &posicoes {
        match (do_pavimento(posicao), do_filho(posicao)) {
            (true, true) => {
                return Err(inesperado(format!(
                    "a posição #{} é de um pavimento dentro de outro",
                    posicao.id
                )));
            }
            (true, false) => achados += 1,
            (false, true) => {}
            (false, false) => continue,
        }
        citados.insert(posicao.eixo);
    }
    if achados != alturas.len() {
        return Err(inesperado(
            "um pavimento não tem a posição que o arquivo cita".into(),
        ));
    }
    let mut eixos: HashMap<u64, Eixo> = HashMap::with_capacity(citados.len());
    percorrer(ifc, cancelar, |linha, _| {
        let Some((id, corpo)) = numero_da_linha(linha) else {
            return Ok(());
        };
        if citados.contains(&id) {
            let eixo = eixo_3d(corpo)
                .ok_or_else(|| inesperado(format!("não entendi o eixo #{id} de uma posição")))?;
            eixos.insert(id, eixo);
        }
        // Já lidos na 1ª volta: citam a posição do pavimento por direito.
        let ja_lida =
            corpo.starts_with(b"IFCLOCALPLACEMENT(") || corpo.starts_with(b"IFCBUILDINGSTOREY(");
        // Um elemento posto direto na posição do pavimento subiria com ele.
        if !ja_lida && cita(corpo, &alturas) {
            return Err(inesperado(format!(
                "#{id} usa a posição de um pavimento como se fosse dele"
            )));
        }
        Ok(())
    })?;

    // 3ª volta: os pontos desses eixos, e as direções do Z dos pavimentos.
    let pontos: HashSet<u64> = eixos.values().map(|eixo| eixo.ponto).collect();
    let verticais: HashSet<u64> = posicoes
        .iter()
        .filter(|p| do_pavimento(p))
        .filter_map(|p| eixos.get(&p.eixo)?.z)
        .collect();
    let mut coordenadas: HashMap<u64, [String; 3]> = HashMap::with_capacity(pontos.len());
    let mut em_pe: HashSet<u64> = HashSet::new();
    percorrer(ifc, cancelar, |linha, _| {
        let Some((id, corpo)) = numero_da_linha(linha) else {
            return Ok(());
        };
        if pontos.contains(&id) {
            let ponto = tres_numeros(corpo, "IFCCARTESIANPOINT((")
                .ok_or_else(|| inesperado(format!("não entendi o ponto #{id} de uma posição")))?;
            coordenadas.insert(id, ponto);
        } else if verticais.contains(&id)
            && let Some([x, y, z]) = tres_numeros(corpo, "IFCDIRECTION((")
            && valor(&x) == Some(0.0)
            && valor(&y) == Some(0.0)
            && valor(&z).is_some_and(|z| z > 0.0)
        {
            em_pe.insert(id);
        }
        Ok(())
    })?;
    let ponto_do_eixo = |eixo: u64| -> Result<(&Eixo, &[String; 3]), Parada> {
        eixos
            .get(&eixo)
            .and_then(|e| Some((e, coordenadas.get(&e.ponto)?)))
            .ok_or_else(|| {
                inesperado(format!(
                    "falta o eixo #{eixo} de uma posição, ou o ponto dele"
                ))
            })
    };

    // Só muda o pavimento no zero. O que já está na altura fica como está; em outro lugar, não é o que a
    // `rvt` escreve.
    let mut no_zero: HashMap<u64, f64> = HashMap::new();
    for posicao in posicoes.iter().filter(|p| do_pavimento(p)) {
        let (eixo, ponto) = ponto_do_eixo(posicao.eixo)?;
        let altura = alturas[&posicao.id];
        let lugar = [0, 1, 2].map(|i| valor(&ponto[i]).unwrap_or(f64::NAN));
        if !eixo.z.is_none_or(|z| em_pe.contains(&z)) {
            return Err(inesperado(format!(
                "o pavimento da posição #{} não está em pé",
                posicao.id
            )));
        }
        if lugar == [0.0; 3] {
            no_zero.insert(posicao.id, altura);
        } else if lugar != [0.0, 0.0, altura] {
            return Err(inesperado(format!(
                "o pavimento da posição #{} já está fora do zero, e não na altura dele",
                posicao.id
            )));
        }
    }

    let mut trocas = Trocas::new();
    let mut novos = String::new();
    // Posições com o mesmo eixo e o mesmo pai (a porta e o vão dela) partilham o eixo novo.
    let mut feitos: HashMap<(u64, Option<u64>), u64> = HashMap::new();
    for posicao in &posicoes {
        let (sobe, chave) = if let Some(altura) = no_zero.get(&posicao.id) {
            // O pavimento tem o eixo só dele.
            (*altura, (posicao.id, None))
        } else if let Some(pai) = posicao.pai
            && let Some(altura) = no_zero.get(&pai)
        {
            (-altura, (posicao.eixo, Some(pai)))
        } else {
            continue;
        };
        let eixo_novo = match feitos.get(&chave) {
            Some(&feito) => feito,
            None => {
                let (eixo, [x, y, z]) = ponto_do_eixo(posicao.eixo)?;
                let z = valor(z).unwrap_or(f64::NAN) + sobe;
                if !z.is_finite() {
                    return Err(inesperado(format!(
                        "a altura da posição #{} não é um número",
                        posicao.id
                    )));
                }
                // Sem isto, a sobra da conta sairia como "-0.000000".
                let z = if z.abs() < 5e-7 { 0.0 } else { z };
                let (ponto_novo, eixo_novo) = (maior + 1, maior + 2);
                maior = eixo_novo;
                let _ = write!(
                    novos,
                    "#{ponto_novo}=IFCCARTESIANPOINT(({x},{y},{z:.6}));\n\
                     #{eixo_novo}=IFCAXIS2PLACEMENT3D(#{ponto_novo},{});\n",
                    eixo.direcoes
                );
                feitos.insert(chave, eixo_novo);
                eixo_novo
            }
        };
        let pai = posicao.pai.map_or("$".to_string(), |pai| format!("#{pai}"));
        trocas.push((
            posicao.linha.clone(),
            format!("#{}=IFCLOCALPLACEMENT({pai},#{eixo_novo});\n", posicao.id),
        ));
    }
    // O número novo é maior que todos os de antes, então a linha nunca encolhe.
    if trocas
        .iter()
        .any(|(trecho, novo)| novo.len() < trecho.len() || trecho.end > fim_dos_dados)
    {
        return Err(inesperado("uma posição está fora dos dados".into()));
    }
    trocas.push((fim_dos_dados..fim_dos_dados, novos));
    Ok((trocas, no_zero.len()))
}

/// Chama `ver` com cada linha (com a quebra) e o trecho dela, e para quando a leitura é cancelada.
fn percorrer(
    ifc: &[u8],
    cancelar: &CancelToken,
    mut ver: impl FnMut(&[u8], Range<usize>) -> Result<(), Parada>,
) -> Result<(), Parada> {
    let mut inicio = 0;
    for linha in ifc.split_inclusive(|&b| b == b'\n') {
        if cancelar.is_cancelled() {
            return Err(Parada::Cancelada);
        }
        let trecho = inicio..inicio + linha.len();
        inicio = trecho.end;
        ver(linha, trecho)?;
    }
    Ok(())
}

/// Troca cada trecho pelo texto novo, do fim para o começo, deslizando o que há entre eles. O resultado
/// tem `cresce` bytes a mais; nenhum texto novo é menor que o trecho dele.
fn trocar(bytes: &mut Vec<u8>, trocas: &[(Range<usize>, String)], cresce: usize) {
    let mut origem = bytes.len();
    bytes.reserve_exact(cresce);
    bytes.resize(origem + cresce, 0);
    let mut destino = bytes.len();
    for (trecho, novo) in trocas.iter().rev() {
        destino -= origem - trecho.end;
        bytes.copy_within(trecho.end..origem, destino);
        destino -= novo.len();
        bytes[destino..destino + novo.len()].copy_from_slice(novo.as_bytes());
        origem = trecho.start;
    }
}

/// A posição e a `Elevation` de um `IFCBUILDINGSTOREY(...)`. O nome é texto livre: pode ser vazio, repetido
/// ou ter vírgula e parêntese.
fn pavimento(corpo: &[u8]) -> Option<(u64, f64)> {
    let argumentos = argumentos(corpo)?;
    let [_, _, _, _, _, posicao, _, _, _, altura] = argumentos[..] else {
        return None;
    };
    Some((referencia(posicao)?, valor(altura)?))
}

/// O pai e o eixo de um `IFCLOCALPLACEMENT(#pai,#eixo);`.
fn posicao_local(corpo: &[u8]) -> Option<(Option<u64>, u64)> {
    let argumentos = argumentos(corpo)?;
    let [pai, eixo] = argumentos[..] else {
        return None;
    };
    let pai = match pai {
        "$" => None,
        _ => Some(referencia(pai)?),
    };
    Some((pai, referencia(eixo)?))
}

fn eixo_3d(corpo: &[u8]) -> Option<Eixo> {
    if !corpo.starts_with(b"IFCAXIS2PLACEMENT3D(") {
        return None;
    }
    let argumentos = argumentos(corpo)?;
    let [ponto, z, x] = argumentos[..] else {
        return None;
    };
    let direcao = |texto: &str| match texto {
        "$" => Some(None),
        _ => referencia(texto).map(Some),
    };
    direcao(x)?;
    Some(Eixo {
        ponto: referencia(ponto)?,
        z: direcao(z)?,
        direcoes: format!("{z},{x}"),
    })
}

/// Os três números de `TIPO((1.,2.,3.));`, como estão no texto. `None` se não forem três números.
fn tres_numeros(corpo: &[u8], comeco: &str) -> Option<[String; 3]> {
    let texto = std::str::from_utf8(corpo).ok()?.trim_end();
    let texto = texto.strip_prefix(comeco)?.strip_suffix("));")?;
    let numeros: Vec<&str> = texto.split(',').collect();
    let [x, y, z] = numeros[..] else {
        return None;
    };
    for numero in [x, y, z] {
        valor(numero)?;
    }
    Some([x, y, z].map(String::from))
}

/// O número, se for finito.
fn valor(texto: &str) -> Option<f64> {
    texto.parse().ok().filter(|v: &f64| v.is_finite())
}

/// `#12` → 12.
fn referencia(texto: &str) -> Option<u64> {
    texto.strip_prefix('#')?.parse().ok()
}

/// Os argumentos de `TIPO(a,b,(c,d),'e, f');`, sem abrir as listas. `None` se a linha não for assim.
fn argumentos(corpo: &[u8]) -> Option<Vec<&str>> {
    let texto = std::str::from_utf8(corpo).ok()?.trim_end();
    let abre = texto.find('(')?;
    let texto = texto[abre + 1..].strip_suffix(");")?;
    let (mut partes, mut inicio, mut dentro, mut em_texto) = (Vec::new(), 0, 0usize, false);
    for (i, b) in texto.bytes().enumerate() {
        match b {
            // Aspas dentro do texto vêm dobradas: fecha e abre de novo, sem nada no meio.
            b'\'' => em_texto = !em_texto,
            _ if em_texto => {}
            b'(' => dentro += 1,
            b')' => dentro = dentro.checked_sub(1)?,
            b',' if dentro == 0 => {
                partes.push(&texto[inicio..i]);
                inicio = i + 1;
            }
            _ => {}
        }
    }
    partes.push(&texto[inicio..]);
    (dentro == 0 && !em_texto).then_some(partes)
}

/// A entidade cita (`#12`, fora de texto) alguma das posições dadas.
fn cita(corpo: &[u8], posicoes: &HashMap<u64, f64>) -> bool {
    let mut em_texto = false;
    let mut i = 0;
    while i < corpo.len() {
        match corpo[i] {
            b'\'' => em_texto = !em_texto,
            b'#' if !em_texto => {
                let mut numero = 0u64;
                while let Some(digito) = corpo.get(i + 1).filter(|b| b.is_ascii_digit()) {
                    numero = numero
                        .saturating_mul(10)
                        .saturating_add(u64::from(digito - b'0'));
                    i += 1;
                }
                if posicoes.contains_key(&numero) {
                    return true;
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod testes {
    use std::collections::BTreeMap;

    use super::*;
    use rvt::ifc::entities::{Extrusion, IfcEntity};
    use rvt::ifc::step_writer::{StepOptions, write_step_with_options};
    use rvt::ifc::{IfcModel, SiteReference, Storey};

    const SEM_LIMITE: u64 = u64::MAX;

    /// Elemento de 10 x 0,5 x 8 pés.
    fn peca(
        tipo: &str,
        tag: &str,
        pavimento: Option<usize>,
        lugar: Option<[f64; 3]>,
        giro: Option<f64>,
    ) -> IfcEntity {
        IfcEntity::BuildingElement {
            ifc_type: tipo.into(),
            name: format!("peca {tag}, 'com' (tudo); #9"),
            type_guid: Some(tag.into()),
            predefined_type: None,
            storey_index: pavimento,
            material_index: None,
            property_set: None,
            location_feet: lugar,
            rotation_radians: giro,
            extrusion: Some(Extrusion::rectangle(10.0, 0.5, 8.0)),
            host_element_index: None,
            material_layer_set_index: None,
            material_profile_set_index: None,
            solid_shape: None,
            representation_map_index: None,
        }
    }

    fn hospedar(mut peca: IfcEntity, em: usize) -> IfcEntity {
        if let IfcEntity::BuildingElement {
            host_element_index,
            extrusion,
            ..
        } = &mut peca
        {
            *host_element_index = Some(em);
            *extrusion = Some(Extrusion::rectangle(3.0, 0.5, 6.0));
        }
        peca
    }

    /// Alturas em pés: térreo no zero, dois com o mesmo nome, um subsolo sem nome e um nome difícil.
    const ALTURAS: [f64; 5] = [0.0, 10.0, 21.333_333, -9.8765, 33.1];

    fn predio() -> IfcModel {
        let nomes = ["Térreo", "Superior", "Superior", "", "3º, 'Ático' (A); #12"];
        let entities = vec![
            peca("IFCWALL", "0", Some(0), Some([5.0, 6.0, 0.0]), None),
            peca("IFCWALL", "1", Some(1), Some([5.0, 6.0, 10.0]), None),
            peca("IFCWALL", "2", Some(2), Some([-7.5, 2.0, 21.0]), Some(0.7)),
            peca(
                "IFCWALL",
                "3",
                Some(3),
                Some([1.0, 2.0, -9.8765]),
                Some(3.0),
            ),
            peca("IFCSLAB", "4", Some(4), Some([1.0, 2.0, 33.1]), None),
            // Sem lugar: fica no eixo identidade, que é do arquivo inteiro.
            peca("IFCSLAB", "5", Some(1), None, None),
            peca("IFCSLAB", "6", Some(4), None, None),
            // Sem pavimento: é filho do prédio.
            peca("IFCWALL", "7", None, Some([40.0, 0.0, 12.0]), Some(1.0)),
            // A porta e o vão dela partilham o eixo; os recortes são filhos da parede.
            hospedar(
                peca("IFCDOOR", "8", Some(1), Some([5.0, 6.0, 10.0]), None),
                1,
            ),
            hospedar(
                peca("IFCDOOR", "9", Some(2), Some([-7.5, 2.0, 21.0]), Some(0.7)),
                2,
            ),
            IfcEntity::WallProfileOpening {
                host: 1,
                tag: "1".into(),
                name: "perfil".into(),
                outline_feet: vec![(3.0, -1.0), (6.0, -1.0), (6.0, 9.0), (3.0, 9.0)],
                axis_turn_radians: 0.0,
                plane_offset_feet: 0.0,
                thickness_feet: 0.5,
            },
            peca(
                "IFCSPACE",
                "10",
                Some(2),
                Some([0.0, 0.0, 21.333_333]),
                None,
            ),
        ];
        IfcModel {
            building_storeys: nomes
                .into_iter()
                .zip(ALTURAS)
                .map(|(name, elevation_feet)| Storey {
                    name: name.into(),
                    elevation_feet,
                })
                .collect(),
            entities,
            ..IfcModel::default()
        }
    }

    fn escrever(modelo: &IfcModel) -> Vec<u8> {
        write_step_with_options(modelo, &StepOptions { timestamp: Some(0) }).into_bytes()
    }

    /// O prédio, com uma grade de eixos no segundo pavimento. A `rvt` não deixa montar a grade fora dela:
    /// as linhas são as que ela escreve (`IFCGRID` em `step_writer.rs`).
    fn escrever_com_grade(modelo: &IfcModel) -> Vec<u8> {
        let ifc = escrever(modelo);
        let linhas = linhas(&ifc);
        let posicao = linhas
            .values()
            .filter(|corpo| corpo.starts_with("IFCBUILDINGSTOREY("))
            .map(|corpo| argumentos(corpo.as_bytes()).expect("argumentos")[5])
            .nth(1)
            .expect("o segundo pavimento");
        let n = linhas.keys().max().expect("há linhas") + 1;
        let grade = format!(
            "#{n}=IFCCARTESIANPOINT((0.,0.,{:.6}));\n\
             #{}=IFCAXIS2PLACEMENT3D(#{n},$,$);\n\
             #{}=IFCLOCALPLACEMENT({posicao},#{});\n\
             #{}=IFCGRID('0000000000000000000001',$,'eixos',$,$,#{},$,(),(),$,$);\nENDSEC;\nEND-ISO",
            modelo.building_storeys[1].elevation_feet * 0.3048,
            n + 1,
            n + 2,
            n + 1,
            n + 3,
            n + 2,
        );
        let texto = String::from_utf8(ifc).expect("UTF-8");
        assert_eq!(texto.matches("ENDSEC;\nEND-ISO").count(), 1);
        texto.replace("ENDSEC;\nEND-ISO", &grade).into_bytes()
    }

    fn levar(ifc: &mut Vec<u8>) -> Result<usize, Parada> {
        levar_a_altura(ifc, SEM_LIMITE, &CancelToken::new())
    }

    fn linhas(ifc: &[u8]) -> BTreeMap<u64, String> {
        ifc.split(|&b| b == b'\n')
            .filter_map(numero_da_linha)
            .map(|(id, corpo)| (id, String::from_utf8(corpo.to_vec()).expect("UTF-8")))
            .collect()
    }

    /// Origem e eixos X e Z no mundo, em metros.
    type Lugar = [[f64; 3]; 3];

    /// O lugar de uma posição no mundo, compondo os pais. Conta à parte da de produção.
    fn no_mundo(linhas: &BTreeMap<u64, String>, posicao: u64) -> Lugar {
        let numeros = |id: u64| -> [f64; 3] {
            let texto = &linhas[&id];
            let dentro = texto.split("((").nth(1).expect("lista");
            let dentro = dentro.split("))").next().expect("lista");
            let v: Vec<f64> = dentro
                .split(',')
                .map(|n| n.parse().expect("número"))
                .collect();
            v.try_into().expect("três")
        };
        let refs = |id: u64| -> Vec<Option<u64>> {
            let texto = &linhas[&id];
            let dentro = texto.split_once('(').expect("abre").1;
            let dentro = dentro.strip_suffix(");").expect("fecha");
            dentro
                .split(',')
                .map(|a| a.strip_prefix('#').map(|n| n.parse().expect("ref")))
                .collect()
        };
        let [pai, eixo] = refs(posicao)[..] else {
            panic!("posição")
        };
        let [ponto, z, x] = refs(eixo.expect("eixo"))[..] else {
            panic!("eixo")
        };
        let origem = numeros(ponto.expect("ponto"));
        let z = z.map_or([0.0, 0.0, 1.0], numeros);
        let x = x.map_or([1.0, 0.0, 0.0], numeros);
        let Some(pai) = pai else {
            return [origem, x, z];
        };
        let [po, px, pz] = no_mundo(linhas, pai);
        let py = [
            pz[1] * px[2] - pz[2] * px[1],
            pz[2] * px[0] - pz[0] * px[2],
            pz[0] * px[1] - pz[1] * px[0],
        ];
        let girar = |v: [f64; 3]| [0, 1, 2].map(|i| v[0] * px[i] + v[1] * py[i] + v[2] * pz[i]);
        let o = girar(origem);
        [[0, 1, 2].map(|i| po[i] + o[i]), girar(x), girar(z)]
    }

    /// Todo produto do IFC (o que tem posição): o tipo com o número, e o lugar dele no mundo.
    fn produtos(ifc: &[u8]) -> BTreeMap<String, Lugar> {
        let linhas = linhas(ifc);
        linhas
            .iter()
            .filter_map(|(id, corpo)| {
                let argumentos = argumentos(corpo.as_bytes())?;
                let posicao = referencia(argumentos.get(5)?)?;
                linhas
                    .get(&posicao)?
                    .starts_with("IFCLOCALPLACEMENT(")
                    .then(|| {
                        let tipo = corpo.split('(').next().expect("tipo");
                        (format!("{tipo} #{id}"), no_mundo(&linhas, posicao))
                    })
            })
            .collect()
    }

    /// A caixa de cada elemento com malha no `leitor_ifc`, em mm.
    fn caixas(ifc: Vec<u8>) -> BTreeMap<String, [f64; 6]> {
        let opcoes = leitor_ifc::Opcoes {
            gerar_geometria: true,
            // Os testes deste binário leem ao mesmo tempo.
            leituras_simultaneas_maximas: usize::MAX,
            ..leitor_ifc::Opcoes::default()
        };
        let lido = leitor_ifc::ler_bytes(ifc, &opcoes).expect("o leitor_ifc abre o IFC");
        lido.malhas
            .iter()
            .map(|m| {
                let (a, b) = (m.caixa_mm.minimo, m.caixa_mm.maximo);
                (
                    format!("{} {}", m.tipo_ifc, m.global_id),
                    [a[0], a[1], a[2], b[0], b[1], b[2]],
                )
            })
            .collect()
    }

    fn conferir_lugares(antes: &[u8], depois: &[u8]) {
        let (antes, depois) = (produtos(antes), produtos(depois));
        assert_eq!(
            antes.keys().collect::<Vec<_>>(),
            depois.keys().collect::<Vec<_>>()
        );
        for (nome, era) in &antes {
            if nome.starts_with("IFCBUILDINGSTOREY") {
                continue;
            }
            let ficou = &depois[nome];
            for (a, b) in era.iter().flatten().zip(ficou.iter().flatten()) {
                assert!((a - b).abs() < 1e-9, "{nome}: {era:?} e {ficou:?}");
            }
        }
    }

    #[test]
    fn pavimento_vai_para_a_altura_e_nada_sai_do_lugar() {
        for site_reference in [None, Some(SiteReference::new(-23.5, -46.6, 33.0))] {
            let modelo = IfcModel {
                site_reference,
                ..predio()
            };
            let antes = escrever_com_grade(&modelo);
            let mut ifc = antes.clone();
            assert_eq!(levar(&mut ifc), Ok(4), "todos menos o térreo");
            conferir_lugares(&antes, &ifc);

            let alturas = |ifc: &[u8]| -> Vec<f64> {
                produtos(ifc)
                    .iter()
                    .filter(|(nome, _)| nome.starts_with("IFCBUILDINGSTOREY"))
                    .map(|(_, lugar)| lugar[0][2])
                    .collect()
            };
            assert_eq!(alturas(&antes), [0.0; 5]);
            for (altura, pes) in alturas(&ifc).iter().zip(ALTURAS) {
                assert!((altura - pes * 0.3048).abs() < 1e-6, "{altura} e {pes} pés");
            }

            // O que o `leitor_ifc` desenha não muda, com os vãos cortados.
            let (era, ficou) = (caixas(antes), caixas(ifc));
            assert!(era.len() >= 9, "{era:?}");
            assert_eq!(
                era.keys().collect::<Vec<_>>(),
                ficou.keys().collect::<Vec<_>>()
            );
            for (nome, a) in &era {
                let b = &ficou[nome];
                assert!(
                    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.1),
                    "{nome}: {a:?} e {b:?}"
                );
            }
        }
    }

    /// Só mudam as posições dos pavimentos e dos filhos diretos deles: os pontos e eixos partilhados, e o
    /// que é relativo a um elemento, saem como a `rvt` escreveu.
    #[test]
    fn so_mudam_as_posicoes_e_o_resto_e_acrescentado_no_fim() {
        let antes = escrever_com_grade(&predio());
        let mut ifc = antes.clone();
        levar(&mut ifc).expect("leva");
        let (era, ficou) = (linhas(&antes), linhas(&ifc));
        let mudaram: Vec<u64> = era
            .iter()
            .filter(|(id, corpo)| ficou[id] != **corpo)
            .map(|(id, _)| *id)
            .collect();
        assert!(
            mudaram
                .iter()
                .all(|id| era[id].starts_with("IFCLOCALPLACEMENT("))
        );
        // 4 pavimentos; paredes 1, 2 e 3; lajes 4, 5 e 6; 2 portas e 2 vãos; o cômodo; a grade.
        assert_eq!(mudaram.len(), 4 + 3 + 3 + 4 + 1 + 1);
        // A porta e o vão dela continuam com um eixo só; os números novos não repetem os de antes.
        let novos: Vec<&String> = ficou
            .iter()
            .filter(|(id, _)| !era.contains_key(id))
            .map(|(_, corpo)| corpo)
            .collect();
        let eixos = novos.iter().filter(|c| c.starts_with("IFCAXIS2")).count();
        assert_eq!((novos.len(), eixos), (2 * 14, 14));
        assert!(ficou.keys().min() == era.keys().min() && ficou.len() == era.len() + 28);
        // O texto em volta é o mesmo, na mesma ordem.
        let resto = |ifc: &[u8]| -> Vec<String> {
            String::from_utf8(ifc.to_vec())
                .expect("UTF-8")
                .split_inclusive('\n')
                .filter(|l| {
                    numero_da_linha(l.as_bytes())
                        .is_none_or(|(id, _)| era.contains_key(&id) && !mudaram.contains(&id))
                })
                .map(String::from)
                .collect()
        };
        assert_eq!(resto(&antes), resto(&ifc));
        assert!(novos.iter().all(|corpo| !corpo.contains("-0.000000")));

        // De novo: os pavimentos já estão na altura, e nada mais muda.
        let uma_vez = ifc.clone();
        assert_eq!(levar(&mut ifc), Ok(0));
        assert_eq!(ifc, uma_vez);
    }

    #[test]
    fn no_leitor_ifc_a_parede_de_cima_passa_a_ficar_no_piso_dela() {
        let nativas = |ifc: Vec<u8>| {
            let conversao = leitor_ifc::conversao::converter_bytes(
                ifc,
                &leitor_ifc::Opcoes {
                    leituras_simultaneas_maximas: usize::MAX,
                    ..leitor_ifc::Opcoes::default()
                },
                &leitor_ifc::OpcoesConversao {
                    leituras_simultaneas_maximas: usize::MAX,
                    ..leitor_ifc::OpcoesConversao::default()
                },
            )
            .expect("converte");
            let cotas: Vec<i64> = conversao
                .niveis
                .iter()
                .map(|(_, nivel)| nivel.elevacao.round() as i64)
                .collect();
            (conversao.paredes.len(), cotas)
        };
        let modelo = IfcModel {
            building_storeys: vec![
                Storey {
                    name: "Térreo".into(),
                    elevation_feet: 0.0,
                },
                Storey {
                    name: "Superior".into(),
                    elevation_feet: 10.0,
                },
            ],
            entities: vec![
                peca("IFCWALL", "0", Some(0), Some([5.0, 6.0, 0.0]), None),
                peca("IFCWALL", "1", Some(1), Some([5.0, 6.0, 10.0]), None),
            ],
            ..IfcModel::default()
        };
        let mut ifc = escrever(&modelo);
        assert_eq!(nativas(ifc.clone()).0, 1, "a de cima flutua");
        levar(&mut ifc).expect("leva");
        assert_eq!(nativas(ifc), (2, vec![0, 3048]));
    }

    #[test]
    fn sem_pavimento_ou_com_todos_no_zero_nao_muda_nada() {
        for alturas in [vec![], vec![0.0], vec![0.0, -0.0]] {
            let modelo = IfcModel {
                building_storeys: alturas
                    .iter()
                    .map(|&elevation_feet| Storey {
                        name: "Térreo".into(),
                        elevation_feet,
                    })
                    .collect(),
                entities: vec![peca("IFCWALL", "0", Some(0), Some([1.0, 2.0, 3.0]), None)],
                ..IfcModel::default()
            };
            let antes = escrever(&modelo);
            let mut ifc = antes.clone();
            assert_eq!(levar(&mut ifc), Ok(0));
            assert_eq!(ifc, antes);
        }
    }

    /// Um pavimento a 3 m (posição #5) e uma parede com um vão nele.
    const TEXTO: &str = "DATA;\n\
        #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
        #2=IFCDIRECTION((0.,0.,1.));\n\
        #3=IFCAXIS2PLACEMENT3D(#1,#2,$);\n\
        #4=IFCLOCALPLACEMENT($,#3);\n\
        #5=IFCLOCALPLACEMENT(#4,#3);\n\
        #6=IFCBUILDINGSTOREY('P',#9,'a, #5 (''b''',$,$,#5,$,'',.ELEMENT.,3.000000);\n\
        #7=IFCCARTESIANPOINT((1.500000,-2.000000,4.250000));\n\
        #8=IFCAXIS2PLACEMENT3D(#7,$,$);\n\
        #10=IFCLOCALPLACEMENT(#5,#8);\n\
        #11=IFCWALL('W',#9,'no texto, #5 não conta',$,$,#10,$,'1',$);\n\
        #12=IFCLOCALPLACEMENT(#10,#8);\n\
        #13=IFCOPENINGELEMENT('V',#9,'',$,$,#12,$,$,$);\n\
        ENDSEC;\nEND-ISO-10303-21;\n";

    #[test]
    fn a_conta_no_texto() {
        let mut ifc = TEXTO.as_bytes().to_vec();
        assert_eq!(levar(&mut ifc), Ok(1));
        let esperado = TEXTO
            .replace(
                "#5=IFCLOCALPLACEMENT(#4,#3)",
                "#5=IFCLOCALPLACEMENT(#4,#15)",
            )
            .replace(
                "#10=IFCLOCALPLACEMENT(#5,#8)",
                "#10=IFCLOCALPLACEMENT(#5,#17)",
            )
            .replace(
                "ENDSEC;",
                "#14=IFCCARTESIANPOINT((0.,0.,3.000000));\n\
                 #15=IFCAXIS2PLACEMENT3D(#14,#2,$);\n\
                 #16=IFCCARTESIANPOINT((1.500000,-2.000000,1.250000));\n\
                 #17=IFCAXIS2PLACEMENT3D(#16,$,$);\n\
                 ENDSEC;",
            );
        assert_eq!(String::from_utf8(ifc).expect("UTF-8"), esperado);
    }

    #[test]
    fn posicao_partilhada_por_dois_elementos_desce_uma_vez_so() {
        let texto = TEXTO.replace(
            "ENDSEC;",
            "#20=IFCDOOR('D',#9,'',$,$,#10,$,$,$,$,$,$,$);\nENDSEC;",
        );
        let antes = texto.into_bytes();
        let mut ifc = antes.clone();
        assert_eq!(levar(&mut ifc), Ok(1));
        conferir_lugares(&antes, &ifc);
        assert_eq!(produtos(&ifc)["IFCDOOR #20"][0], [1.5, -2.0, 4.25]);
    }

    /// Com dois pavimentos, um já na altura: só o outro muda, e o filho do que já está nela não desce.
    #[test]
    fn pavimento_que_ja_esta_na_altura_fica_como_esta() {
        let texto = TEXTO.replace(
            "ENDSEC;",
            "#20=IFCCARTESIANPOINT((0.,0.,6.));\n\
             #21=IFCAXIS2PLACEMENT3D(#20,#2,$);\n\
             #22=IFCLOCALPLACEMENT(#4,#21);\n\
             #23=IFCBUILDINGSTOREY('Q',#9,'',$,$,#22,$,'',.ELEMENT.,6.000000);\n\
             #24=IFCLOCALPLACEMENT(#22,#8);\n\
             #25=IFCWALL('X',#9,'',$,$,#24,$,'1',$);\n\
             ENDSEC;",
        );
        let antes = texto.into_bytes();
        let mut ifc = antes.clone();
        assert_eq!(levar(&mut ifc), Ok(1));
        conferir_lugares(&antes, &ifc);
        let lugares = produtos(&ifc);
        assert_eq!(lugares["IFCBUILDINGSTOREY #6"][0][2], 3.0);
        assert_eq!(lugares["IFCBUILDINGSTOREY #23"][0][2], 6.0);
        assert_eq!(lugares["IFCWALL #25"][0][2], 10.25);
    }

    #[test]
    fn arquivo_inesperado_fica_como_estava() {
        // O que troca no texto, e o que a recusa diz.
        let casos = [
            (
                "#5=IFCLOCALPLACEMENT(#4,#3)",
                "#5=IFCLOCALPLACEMENT(#4,#8)",
                "fora do zero",
            ),
            ("$,$,#10,$,'1'", "$,$,#5,$,'1'", "como se fosse dele"),
            ("(0.,0.,1.)", "(0.,1.,0.)", "não está em pé"),
            ("(0.,0.,1.)", "(0.,0.,-1.)", "não está em pé"),
            ("3.000000);", "$);", "o pavimento #6"),
            ("3.000000);", "NaN);", "o pavimento #6"),
            (",.ELEMENT.", "", "o pavimento #6"),
            ("$,$,#5,$", "$,$,#99,$", "não tem a posição"),
            ("$,$,#5,$", "$,$,$,$", "o pavimento #6"),
            (
                "#8=IFCAXIS2PLACEMENT3D",
                "#8=IFCAXIS1PLACEMENT",
                "o eixo #8",
            ),
            (
                "#8=IFCAXIS2PLACEMENT3D",
                "#80=IFCAXIS2PLACEMENT3D",
                "falta o eixo #8",
            ),
            (
                "#7=IFCCARTESIANPOINT",
                "#70=IFCCARTESIANPOINT",
                "falta o eixo #8",
            ),
            (",4.250000", "", "o ponto #7"),
            ("4.250000", "4,250000", "o ponto #7"),
            (
                "#5=IFCLOCALPLACEMENT(#4,#3)",
                "#5=IFCLOCALPLACEMENT(#4)",
                "a posição #5",
            ),
            ("ENDSEC;\n", "", "fim dos dados"),
            (
                "ENDSEC;",
                "#20=IFCBUILDINGSTOREY('Q',#9,'',$,$,#5,$,'',.ELEMENT.,6.000000);\nENDSEC;",
                "mais de um pavimento",
            ),
            (
                "ENDSEC;",
                "#20=IFCBUILDINGSTOREY('Q',#9,'',$,$,#10,$,'',.ELEMENT.,6.000000);\nENDSEC;",
                "dentro de outro",
            ),
        ];
        for (de, para, diz) in casos {
            let texto = TEXTO.replacen(de, para, 1);
            assert_ne!(texto, TEXTO, "{de}");
            let mut ifc = texto.clone().into_bytes();
            match levar(&mut ifc) {
                Err(Parada::Inesperado(motivo)) => {
                    assert!(motivo.contains(diz), "{para}: {motivo}");
                }
                outro => panic!("{para}: {outro:?}"),
            }
            assert_eq!(String::from_utf8(ifc).expect("UTF-8"), texto);
        }
    }

    #[test]
    fn respeita_o_limite_e_o_cancelamento() {
        let mut pronto = TEXTO.as_bytes().to_vec();
        levar(&mut pronto).expect("leva");
        let cabe = pronto.len() as u64;
        let mut ifc = TEXTO.as_bytes().to_vec();
        let cancelar = CancelToken::new();
        assert_eq!(
            levar_a_altura(&mut ifc, cabe - 1, &cancelar),
            Err(Parada::Estourou)
        );
        assert_eq!(ifc, TEXTO.as_bytes());
        cancelar.cancel();
        assert_eq!(
            levar_a_altura(&mut ifc, cabe, &cancelar),
            Err(Parada::Cancelada)
        );
        assert_eq!(ifc, TEXTO.as_bytes());
        assert_eq!(levar_a_altura(&mut ifc, cabe, &CancelToken::new()), Ok(1));
        assert_eq!(ifc, pronto);
    }
}

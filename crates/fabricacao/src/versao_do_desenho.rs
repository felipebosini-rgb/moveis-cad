//! Código curto para conferir a versão das peças de cada móvel.
//!
//! O texto do desenho usa as medidas finais e as usinagens locais do projeto. O código é
//! calculado independentemente do perfil de saída e serve para conferência visual.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use modelo::{Chapa, Face, Id, Material, Movel, Ponto2, Projeto, TipoMaterial, Usinagem, Veio};
use sha2::{Digest, Sha256};

/// A versão do desenho de um móvel na conferência e no resumo da exportação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersaoDoMovel {
    pub numero: String,
    pub nome: String,
    pub codigo: String,
}

/// Código de quatro caracteres de cada móvel com chapa e ambiente no projeto.
pub fn versoes_do_desenho(projeto: &Projeto) -> BTreeMap<Id<Movel>, String> {
    let mut por_movel = BTreeMap::<_, Vec<_>>::new();
    for (_, chapa) in projeto.chapas().iter() {
        por_movel.entry(chapa.movel).or_default().push(chapa);
    }
    por_movel
        .into_iter()
        .filter_map(|(id, chapas)| {
            let movel = projeto.moveis().obter(id)?;
            projeto.ambientes().obter(movel.ambiente)?;
            let desenho = texto_do_desenho(projeto, movel, &chapas);
            Some((id, codigo_curto(desenho.as_bytes())))
        })
        .collect()
}

/// Versões na ordem de código do ambiente, número e nome do móvel, com desempate por identificador.
pub fn lista_de_versoes(projeto: &Projeto) -> Vec<VersaoDoMovel> {
    let mut linhas: Vec<_> = versoes_do_desenho(projeto)
        .into_iter()
        .filter_map(|(id, codigo)| {
            let movel = projeto.moveis().obter(id)?;
            let ambiente = projeto.ambientes().obter(movel.ambiente)?;
            Some(((ambiente.codigo, movel.numero, &movel.nome, id), codigo))
        })
        .collect();
    linhas.sort_unstable_by_key(|(ordem, _)| *ordem);
    linhas
        .into_iter()
        .map(|((ambiente, numero, nome, _), codigo)| VersaoDoMovel {
            numero: modelo::numero_do_movel(ambiente, numero),
            nome: nome.clone(),
            codigo,
        })
        .collect()
}

fn codigo_curto(texto: &[u8]) -> String {
    const ALFABETO: &[u8; 25] = b"23456789CDFGHJKMNPQRTVWXY";
    let hash = Sha256::digest(texto);
    let primeiros = hash[..8].try_into().expect("o SHA-256 tem 32 bytes");
    let mut numero = u64::from_be_bytes(primeiros) % 390_625;
    let mut codigo = ['2'; 4];
    for letra in codigo.iter_mut().rev() {
        *letra = char::from(ALFABETO[(numero % 25) as usize]);
        numero /= 25;
    }
    codigo.into_iter().collect()
}

fn texto_do_desenho(projeto: &Projeto, movel: &Movel, chapas: &[&Chapa]) -> String {
    let limite = match &movel.receita {
        None => "-".to_owned(),
        Some(receita) => match receita.padrao.fita.desconta_a_partir_de {
            None => "nunca".to_owned(),
            Some(medida) => medida.um().to_string(),
        },
    };
    let mut texto = format!("versao-do-desenho 1\nlimite {limite}\n");
    let mut blocos: Vec<_> = chapas
        .iter()
        .map(|chapa| {
            (
                chapa.numero == 0,
                chapa.numero,
                texto_da_chapa(projeto, chapa),
            )
        })
        .collect();
    blocos.sort_unstable();
    for (_, _, bloco) in blocos {
        texto.push_str(&bloco);
    }
    texto
}

fn texto_da_chapa(projeto: &Projeto, chapa: &Chapa) -> String {
    let material = projeto
        .materiais()
        .obter(chapa.material)
        .map_or_else(|| "?".to_owned(), texto_do_material);
    let veio = match chapa.veio {
        Veio::Comprimento => 'c',
        Veio::Largura => 'l',
        Veio::Indiferente => 'i',
    };
    let mut texto = format!(
        "chapa {};{};{};{};{material};{veio}",
        chapa.numero,
        chapa.comprimento.um(),
        chapa.largura.um(),
        chapa.espessura.um(),
    );
    for (_, fita) in chapa.fitas.iter() {
        let _ = write!(texto, ";{}", texto_da_fita(projeto, fita));
    }
    texto.push('\n');

    let mut usinagens: Vec<_> = chapa
        .usinagens
        .iter()
        .map(|u| texto_da_usinagem(projeto, u))
        .collect();
    usinagens.sort_unstable();
    for usinagem in usinagens {
        let _ = writeln!(texto, "{usinagem}");
    }
    texto
}

fn texto_do_material(material: &Material) -> String {
    let (prefixo, chave) = if material.codigo.trim().is_empty() {
        ('n', &material.nome)
    } else {
        ('c', &material.codigo)
    };
    format!("{prefixo}{}:{chave}", chave.len())
}

fn texto_da_fita(projeto: &Projeto, fita: Option<Id<Material>>) -> String {
    let Some(id) = fita else {
        return "-".to_owned();
    };
    let Some(material) = projeto.materiais().obter(id) else {
        return "?".to_owned();
    };
    let TipoMaterial::Fita { espessura, .. } = material.tipo else {
        return "?".to_owned();
    };
    format!("{},{}", texto_do_material(material), espessura.um())
}

fn texto_da_face(face: Face) -> &'static str {
    match face {
        Face::Principal => "principal",
        Face::Verso => "verso",
        Face::C1 => "c1",
        Face::C2 => "c2",
        Face::L1 => "l1",
        Face::L2 => "l2",
    }
}

fn texto_do_ponto(ponto: &Ponto2) -> String {
    format!("{},{}", ponto.x.um(), ponto.y.um())
}

fn texto_do_contorno(contorno: &[Ponto2]) -> String {
    contorno
        .iter()
        .map(texto_do_ponto)
        .collect::<Vec<_>>()
        .join(" ")
}

fn texto_da_usinagem(projeto: &Projeto, usinagem: &Usinagem) -> String {
    match usinagem {
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            profundidade,
            passante,
            escareado,
            ..
        } => format!(
            "furo {};{};{};{};{};{};{}",
            texto_da_face(*face),
            x.um(),
            y.um(),
            diametro.um(),
            profundidade.um(),
            u8::from(*passante),
            u8::from(*escareado),
        ),
        Usinagem::Rasgo {
            face,
            de,
            ate,
            largura,
            profundidade,
            ..
        } => format!(
            "rasgo {};{};{};{};{}",
            texto_da_face(*face),
            texto_do_ponto(de),
            texto_do_ponto(ate),
            largura.um(),
            profundidade.um(),
        ),
        Usinagem::Rebaixo {
            face,
            contorno,
            profundidade,
            ..
        } => format!(
            "rebaixo {};{};{}",
            texto_da_face(*face),
            profundidade.um(),
            texto_do_contorno(contorno),
        ),
        Usinagem::Recorte { contorno, fita, .. } => format!(
            "recorte {};{}",
            texto_da_fita(projeto, *fita),
            texto_do_contorno(contorno),
        ),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::{cena, mm};
    use modelo::{Fitas, OrigemUsinagem};

    const DESENHO_DE_EXEMPLO: &str = concat!(
        "versao-do-desenho 1\n",
        "limite 1000\n",
        "chapa 4;764000;562000;18000;c5:MDF18;c;c3:F22,1000;-;-;-\n",
        "furo principal;37000;50000;5000;12000;0;0\n",
    );

    #[test]
    fn vetores_do_codigo_curto() {
        assert_eq!(codigo_curto(b""), "4QN4");
        assert_eq!(codigo_curto(b"abc"), "GT4Y");
        assert_eq!(codigo_curto(b"versao-do-desenho 1\n"), "JC9Q");
        assert_eq!(codigo_curto(DESENHO_DE_EXEMPLO.as_bytes()), "VGDF");
    }

    #[test]
    fn o_texto_do_desenho_usa_medidas_locais_e_unidades_inteiras() {
        let mut cena = cena();
        cena.projeto
            .transacao("definir códigos e limite", |tx| {
                tx.alterar(cena.mdf18, |m| m.codigo = "MDF18".into())?;
                tx.alterar(cena.fita1, |m| m.codigo = "F22".into())?;
                tx.alterar(cena.movel, |m| {
                    m.receita
                        .as_mut()
                        .expect("receita")
                        .padrao
                        .fita
                        .desconta_a_partir_de = Some(mm(1.0));
                })
            })
            .expect("definir códigos e limite");
        let mut chapa = cena.chapa(
            1,
            764.0,
            562.0,
            18.0,
            Fitas {
                c1: Some(cena.fita1),
                ..Fitas::default()
            },
        );
        chapa.numero = 4;
        chapa.veio = Veio::Comprimento;
        chapa.usinagens.push(Usinagem::Furo {
            face: Face::Principal,
            x: mm(37.0),
            y: mm(50.0),
            diametro: mm(5.0),
            profundidade: mm(12.0),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        });
        let movel = cena.projeto.moveis().obter(cena.movel).expect("móvel");
        assert_eq!(
            texto_do_desenho(&cena.projeto, movel, &[&chapa]),
            DESENHO_DE_EXEMPLO
        );
    }
}

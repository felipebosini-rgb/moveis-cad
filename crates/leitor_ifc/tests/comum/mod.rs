//! Peças comuns dos testes do leitor de IFC: arquivos do corpus público, exportação do nosso
//! projeto de exemplo (o mesmo do exportador) e gravação de `.ifczip` nos testes.
#![allow(dead_code)]

pub mod eixo;
pub mod oraculo;

/// O projeto de exemplo e os perfis do exportador (`crates/ifc/tests/comum`).
#[path = "../../../ifc/tests/comum/mod.rs"]
pub mod projetos_ifc;

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use leitor_ifc::{Conversao, Opcoes};
use modelo::Projeto;

/// Instante fixo para a exportação (o mesmo do exemplo do exportador).
pub const INSTANTE: i64 = 1_796_434_386;

/// Pasta com o corpus pequeno (copiado do buildingSMART, CC BY 4.0; ver `ATRIBUICAO.md`).
pub fn pasta_publica() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dados/publico")
}

/// Arquivos `.ifc` do corpus pequeno, em ordem.
pub fn arquivos_publicos() -> Vec<PathBuf> {
    let mut lista: Vec<PathBuf> = std::fs::read_dir(pasta_publica())
        .expect("corpus público")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "ifc"))
        .collect();
    lista.sort();
    lista
}

/// Opções de teste: os limites do produto, com a geometria ligada se pedido, e sem a trava de
/// leituras simultâneas (os testes de um mesmo binário rodam em paralelo; a trava é testada em
/// `ocupado.rs`, um binário com um único teste).
pub fn opcoes(geometria: bool) -> Opcoes {
    Opcoes {
        gerar_geometria: geometria,
        leituras_simultaneas_maximas: usize::MAX,
        ..Opcoes::default()
    }
}

/// Exporta o projeto de exemplo com o perfil de fábrica `indice` (0: completo; 1: leve) e devolve
/// o `modelo.ifc`, o projeto, o perfil e a exportação (contagens e avisos).
pub fn exportar_exemplo(
    indice: usize,
) -> (Vec<u8>, modelo::Projeto, ifc::PerfilIfc, ifc::ExportacaoIfc) {
    let projeto = projetos_ifc::projeto_completo();
    let perfil = ifc::perfis_de_fabrica().remove(indice);
    let exportacao = ifc::exportar(&projeto, &perfil, INSTANTE).expect("exportar o exemplo");
    let ifc_bytes = exportacao.arquivos["modelo.ifc"].clone();
    (ifc_bytes, projeto, perfil, exportacao)
}

/// Monta um `.ifczip` com as entradas dadas (nome, conteúdo), em deflate.
pub fn zip_com(entradas: &[(&str, &[u8])]) -> Vec<u8> {
    let mut escritor = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opcoes = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (nome, dados) in entradas {
        escritor.start_file(*nome, opcoes).expect("entrada do zip");
        escritor.write_all(dados).expect("escrever entrada");
    }
    escritor.finish().expect("fechar o zip").into_inner()
}

/// Um `.ifc` mínimo e válido: uma parede (sem geometria) e o cabeçalho completo.
pub fn ifc_minimo() -> Vec<u8> {
    b"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\nFILE_NAME('minimo.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'Projeto',$,$,$,$,$,$);\n#2=IFCWALL('1uvZtXNMH1pOIkI7U4_LGR',$,'Parede',$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n".to_vec()
}

/// Posição da última ocorrência de `padrao` em `texto`.
pub fn encontrar_ultimo(texto: &[u8], padrao: &[u8]) -> Option<usize> {
    texto.windows(padrao.len()).rposition(|w| w == padrao)
}

/// Copia do `modelo.ifc` com as entidades da seção DATA repetidas `copias` vezes, com os
/// números `#n` deslocados a cada cópia (arquivo sintético de tamanho controlado: só para medir
/// tempo e memória; as cópias repetem projeto e GlobalIds, o que um modelo real não faz).
pub fn repetir_dados(modelo: &[u8], copias: usize) -> Vec<u8> {
    let inicio = encontrar_inicio_dados(modelo).expect("seção DATA");
    let fim = encontrar_ultimo(modelo, b"ENDSEC;").expect("fim da seção DATA");
    let cabecalho = &modelo[..inicio];
    let dados = std::str::from_utf8(&modelo[inicio..fim]).expect("texto");
    let maior = dados
        .split('#')
        .skip(1)
        .filter_map(|t| {
            t.split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse::<u64>()
                .ok()
        })
        .max()
        .unwrap_or(0);
    let mut saida = cabecalho.to_vec();
    for c in 0..copias {
        let deslocamento = (c as u64) * (maior + 1);
        let mut resto = dados;
        while let Some(p) = resto.find('#') {
            saida.extend_from_slice(&resto.as_bytes()[..p]);
            let depois = &resto[p + 1..];
            let digitos: String = depois
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect();
            if digitos.is_empty() {
                saida.push(b'#');
                resto = depois;
                continue;
            }
            let numero: u64 = digitos.parse().expect("número");
            saida.extend_from_slice(format!("#{}", numero + deslocamento).as_bytes());
            resto = &depois[digitos.len()..];
        }
        saida.extend_from_slice(resto.as_bytes());
    }
    saida.extend_from_slice(&modelo[fim..]);
    saida
}

/// Posição logo depois da linha `DATA;` (a seção de dados).
pub fn encontrar_inicio_dados(texto: &[u8]) -> Option<usize> {
    let p = texto.windows(5).position(|w| w == b"DATA;")?;
    Some(p + 5)
}

/// Um `.ifc` com um único elemento (`IFCBUILDINGELEMENTPROXY`) cuja representação tem `n`
/// `IfcMappedItem`, todos apontando para o mesmo mapa: uma grade de `m` por `m` quadrados, com
/// dois triângulos cada (2·m² triângulos por item). Texto STEP gerado aqui; nada vem de fora.
pub fn mapeado(n: usize, m: usize) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut d = String::new();
    d.push_str(
        "#100=IFCPROJECT('0xScRe4drECQ4DMSqUjd6d',$,'p',$,$,$,$,(#201),#301);\n\
#201=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.0E-5,#210,$);\n\
#202=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#201,$,.MODEL_VIEW.,$);\n\
#210=IFCAXIS2PLACEMENT3D(#901,$,$);\n\
#301=IFCUNITASSIGNMENT((#311));\n\
#311=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
#511=IFCLOCALPLACEMENT($,#512);\n#512=IFCAXIS2PLACEMENT3D(#901,$,$);\n\
#901=IFCCARTESIANPOINT((0.,0.,0.));\n",
    );
    let mut pts = String::new();
    for i in 0..=m {
        for j in 0..=m {
            if !pts.is_empty() {
                pts.push(',');
            }
            write!(pts, "({i}.,{j}.,0.)").expect("texto");
        }
    }
    let mut idx = String::new();
    let linha = m + 1;
    for i in 0..m {
        for j in 0..m {
            let a = i * linha + j + 1;
            let b = a + 1;
            let c = a + linha;
            let dd = c + 1;
            if !idx.is_empty() {
                idx.push(',');
            }
            write!(idx, "({a},{b},{dd}),({a},{dd},{c})").expect("texto");
        }
    }
    write!(
        d,
        "#2000=IFCCARTESIANPOINTLIST3D(({pts}));\n#2001=IFCTRIANGULATEDFACESET(#2000,$,.F.,({idx}),$);\n\
#2002=IFCSHAPEREPRESENTATION(#202,'Body','Tessellation',(#2001));\n#2003=IFCREPRESENTATIONMAP(#210,#2002);\n\
#2004=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#901,1.,$);\n"
    )
    .expect("texto");
    let mut itens = String::new();
    for k in 0..n {
        let id = 3000 + k;
        writeln!(d, "#{id}=IFCMAPPEDITEM(#2003,#2004);").expect("texto");
        if !itens.is_empty() {
            itens.push(',');
        }
        write!(itens, "#{id}").expect("texto");
    }
    write!(
        d,
        "#1010=IFCPRODUCTDEFINITIONSHAPE($,$,(#1020));\n#1020=IFCSHAPEREPRESENTATION(#202,'Body','MappedRepresentation',({itens}));\n\
#1000=IFCBUILDINGELEMENTPROXY('1kTvXnbbzCWw8lcMd1dR4o',$,'P',$,$,#511,#1010,$,$);\n"
    )
    .expect("texto");
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('mapeado.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{d}ENDSEC;\nEND-ISO-10303-21;\n"
    )
    .into_bytes()
}

/// Um `.ifc` com um prisma de base poligonal de `lados` lados como `IfcFacetedBrep`: `lados + 2`
/// faces (as laterais e as duas tampas). Com 64 faces ou mais, a triangulação das faces passa
/// pelo caminho paralelo (rayon) da `ifc-lite-geometry` (`PAR_FACE_THRESHOLD = 64`).
pub fn brep_prisma(lados: usize) -> Vec<u8> {
    use std::fmt::Write as _;
    let n = lados;
    let mut d = String::new();
    let mut id = 100u32;
    let mut nova = |d: &mut String, corpo: String| -> u32 {
        id += 1;
        writeln!(d, "#{id}={corpo};").expect("texto");
        id
    };
    let mut pontos = Vec::new();
    for i in 0..2 * n {
        // Base no plano z = 0 e topo em z = 10, com a base em polígono convexo (círculo).
        let angulo = (i % n) as f64 / n as f64 * std::f64::consts::TAU;
        let z = if i < n { 0.0 } else { 10.0 };
        let v = nova(
            &mut d,
            format!(
                "IFCCARTESIANPOINT(({:.6}E0,{:.6}E0,{z:.1}E0))",
                1000.0 * angulo.cos(),
                1000.0 * angulo.sin()
            ),
        );
        pontos.push(v);
    }
    let mut faces = Vec::new();
    let mut face = |d: &mut String, ids: &[u32]| -> u32 {
        let lista: Vec<String> = ids.iter().map(|i| format!("#{i}")).collect();
        let loop_ = nova(d, format!("IFCPOLYLOOP(({}))", lista.join(",")));
        let bound = nova(d, format!("IFCFACEOUTERBOUND(#{loop_},.T.)"));
        nova(d, format!("IFCFACE((#{bound}))"))
    };
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(face(
            &mut d,
            &[pontos[i], pontos[j], pontos[n + j], pontos[n + i]],
        ));
    }
    let base: Vec<u32> = (0..n).rev().map(|i| pontos[i]).collect();
    faces.push(face(&mut d, &base));
    let topo: Vec<u32> = (0..n).map(|i| pontos[n + i]).collect();
    faces.push(face(&mut d, &topo));
    let lista: Vec<String> = faces.iter().map(|i| format!("#{i}")).collect();
    let casca = nova(&mut d, format!("IFCCLOSEDSHELL(({}))", lista.join(",")));
    let brep = nova(&mut d, format!("IFCFACETEDBREP(#{casca})"));
    let mut texto = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('brep.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
#2=IFCUNITASSIGNMENT((#1));\n\
#3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);\n\
#4=IFCAXIS2PLACEMENT3D(#5,$,$);\n\
#5=IFCCARTESIANPOINT((0.,0.,0.));\n\
#6=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#3,$,.MODEL_VIEW.,$);\n\
#7=IFCLOCALPLACEMENT($,#4);\n\
#8=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'p',$,$,$,$,(#3),#2);\n",
    );
    texto.push_str(&d);
    writeln!(
        texto,
        "#9001=IFCSHAPEREPRESENTATION(#6,'Body','Brep',(#{brep}));\n#9002=IFCPRODUCTDEFINITIONSHAPE($,$,(#9001));\n#9003=IFCBUILDINGELEMENTPROXY('1kTvXnbbzCWw8lcMd1dR4o',$,'P',$,$,#7,#9002,$,$);\nENDSEC;\nEND-ISO-10303-21;"
    )
    .expect("texto");
    texto.into_bytes()
}

/// Um `.ifc` com uma parede (100 m x 200 mm x 3 m, em mm) e `n` aberturas de 50 x 400 x 500 mm
/// espalhadas por ela, cada uma num `IfcRelVoidsElement` com a parede. Texto STEP gerado aqui. A
/// caixa da parede sem furos é [-50000, 50000] x [-100, 100] x [0, 3000] mm.
pub fn parede_com_aberturas(n: usize) -> Vec<u8> {
    parede_com_aberturas_deslocada(n, 0.0, 0.0)
}

/// Como [`parede_com_aberturas`], com o ponto de origem do projeto deslocado para `(ox, oy)` mm (o
/// modelo inteiro anda junto: a parede, as aberturas e o posicionamento). Para coordenadas grandes.
pub fn parede_com_aberturas_deslocada(n: usize, ox: f64, oy: f64) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut d = format!(
        "#100=IFCPROJECT('0xScRe4drECQ4DMSqUjd6d',$,'p',$,$,$,$,(#201),#301);\n\
#201=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.0E-5,#210,$);\n\
#202=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#201,$,.MODEL_VIEW.,$);\n\
#210=IFCAXIS2PLACEMENT3D(#900,$,$);\n\
#301=IFCUNITASSIGNMENT((#311));\n\
#311=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
#511=IFCLOCALPLACEMENT($,#512);\n#512=IFCAXIS2PLACEMENT3D(#901,$,$);\n\
#900=IFCCARTESIANPOINT((0.,0.,0.));\n\
#901=IFCCARTESIANPOINT(({ox:.3},{oy:.3},0.));\n#902=IFCDIRECTION((0.,0.,1.));\n#903=IFCDIRECTION((1.,0.,0.));\n\
#4000=IFCCARTESIANPOINT((0.,0.));\n#4001=IFCAXIS2PLACEMENT2D(#4000,$);\n\
#4002=IFCRECTANGLEPROFILEDEF(.AREA.,$,#4001,100000.,200.);\n\
#4003=IFCEXTRUDEDAREASOLID(#4002,#210,#902,3000.);\n\
#4004=IFCSHAPEREPRESENTATION(#202,'Body','SweptSolid',(#4003));\n\
#4005=IFCPRODUCTDEFINITIONSHAPE($,$,(#4004));\n\
#4100=IFCWALL('1kTvXnbbzCWw8lcMd1dR4o',$,'W',$,$,#511,#4005,$,$);\n\
#4010=IFCRECTANGLEPROFILEDEF(.AREA.,$,#4001,50.,400.);\n\
#4011=IFCEXTRUDEDAREASOLID(#4010,#210,#902,500.);\n\
#4012=IFCSHAPEREPRESENTATION(#202,'Body','SweptSolid',(#4011));\n\
#4013=IFCPRODUCTDEFINITIONSHAPE($,$,(#4012));\n",
    );
    for a in 0..n {
        let base = 10_000 + a * 10;
        let x = 100.0 + (a as f64) * (99_800.0 / n.max(1) as f64);
        let z = 500.0 + ((a % 3) as f64) * 600.0;
        write!(
            d,
            "#{p}=IFCCARTESIANPOINT(({x:.3},0.,{z:.1}));\n#{q}=IFCAXIS2PLACEMENT3D(#{p},$,$);\n#{l}=IFCLOCALPLACEMENT(#511,#{q});\n\
#{o}=IFCOPENINGELEMENT('2kTvXnbbzCWw8l{a:08}',$,'O',$,$,#{l},#4013,$,.OPENING.);\n\
#{r}=IFCRELVOIDSELEMENT('3kTvXnbbzCWw8l{a:08}',$,$,$,#4100,#{o});\n",
            p = base,
            q = base + 1,
            l = base + 2,
            o = base + 3,
            r = base + 4
        )
        .expect("texto");
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('parede.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{d}ENDSEC;\nEND-ISO-10303-21;\n"
    )
    .into_bytes()
}

/// Registrador de .glb em memória (o do teste): o hash é o SHA-256 do conteúdo, e o recurso leva a
/// extensão `glb` e o nome do arquivo. No app, o registrador é `Documento::adicionar_recurso`.
pub fn registrar_em_memoria(
    bytes: &[u8],
    nome: &str,
) -> Result<modelo::Recurso, std::convert::Infallible> {
    use sha2::{Digest, Sha256};
    // SHA-256 em hexadecimal minúsculo, como o pacote `arquivo` (a reimportação compara com ele).
    let hash: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(modelo::Recurso {
        hash,
        extensao: "glb".into(),
        nome_original: nome.into(),
    })
}

/// `Conversao::aplicar` com o registrador de memória; o erro do registro não existe aqui.
pub fn aplicar_em_memoria(
    c: &Conversao,
    tx: &mut modelo::Tx<'_>,
) -> Result<leitor_ifc::ResumoAplicacao, modelo::Erro> {
    c.aplicar(tx, &mut registrar_em_memoria)
        .map_err(|e| match e {
            leitor_ifc::ErroAplicacao::Modelo(m) => m,
            leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
        })
}

/// Aplica a conversão num projeto vazio e valida o resultado com o modelo (teste 9 do briefing):
/// `Err` com o rótulo e o motivo se a aplicação ou a validação recusar.
pub fn aplicar_e_validar(rotulo: &str, c: &Conversao) -> Result<(), String> {
    let mut projeto = Projeto::novo("teste");
    match projeto.transacao("importar IFC", |tx| aplicar_em_memoria(c, tx)) {
        Ok(_) => projeto
            .validar()
            .map_err(|e| format!("{rotulo}: validar depois de aplicar: {e:?}")),
        Err(e) => Err(format!("{rotulo}: aplicar a transação: {e:?}")),
    }
}

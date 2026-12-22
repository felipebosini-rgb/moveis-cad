//! Malhas 3D dos objetos de obra: laje, cobertura (águas planas + platibanda) e escada/rampa.

use modelo::{
    Agua, ApoioDoPonto, Cobertura, Escada, Ponto, PontoPlanta, Projeto, TipoDeEscada,
    Transformacao, area_com_sinal, resolver_escada,
};

use crate::cena::{
    Aparencia, CenaVista, IdAparencia, MalhaMundo, PapelIa, ReferenciaObjeto, TipoIa,
};
use crate::matematica::V3;
use crate::quarentena::COR_CAIXA_QUARENTENA;

const COR_COBERTURA: [u8; 4] = [155, 86, 62, 255];
/// Água sem caimento ("A DEFINIR") no 3D: laranja de alerta, a mesma da quarentena (I6). No Realista, a
/// aparência própria "Água A DEFINIR" (opaca, laranja) é que aparece: a cor do vértice só vale fora dela (R6).
const COR_AGUA_A_DEFINIR: [u8; 4] = COR_CAIXA_QUARENTENA;
const COR_PLATIBANDA: [u8; 4] = [212, 208, 200, 255];
const COR_ESCADA: [u8; 4] = [196, 188, 174, 255];
const ESPESSURA_TELHADO_MM: f64 = 120.0;
const ESPESSURA_PLATIBANDA_MM: f64 = 150.0;
const ESPESSURA_PATAMAR_MM: f64 = 150.0;
const COR_PONTO: [u8; 4] = [226, 110, 40, 255];
const LADO_MARCADOR_MM: f64 = 80.0;

/// Acrescenta todas as coberturas e escadas do projeto à cena 3D (lajes são geradas em `cena.rs`).
pub(crate) fn acrescentar_objetos_de_obra(cena: &mut CenaVista, projeto: &Projeto) {
    acrescentar_pontos(cena, projeto);
    if !projeto.coberturas().is_empty() {
        let ap_cobertura =
            cena.adicionar_aparencia(Aparencia::opaca("Cobertura", [155, 86, 62], 0.78, 0.0));
        let ap_platibanda =
            cena.adicionar_aparencia(Aparencia::opaca("Platibanda", [212, 208, 200], 0.82, 0.0));
        // R6: a água sem caimento sai com aparência própria, laranja, para aparecer no Realista. S6: só
        // existe quando alguma água do projeto não tem caimento; sem ela a cena não ganha aparência sem uso.
        let tem_agua_a_definir = projeto
            .coberturas()
            .iter()
            .any(|(_, cob)| cob.aguas.iter().any(|a| a.caimento.is_none()));
        let ap_a_definir = tem_agua_a_definir.then(|| {
            cena.adicionar_aparencia(Aparencia::opaca(
                "Água A DEFINIR",
                [235, 115, 20],
                0.78,
                0.0,
            ))
        });
        for (id, cob) in projeto.coberturas().iter() {
            let Some(nivel) = projeto.obter(cob.nivel) else {
                continue;
            };
            let z_base = nivel.elevacao + nivel.pe_direito;
            let malha = malha_da_cobertura(cob, z_base, ap_cobertura, ap_platibanda, ap_a_definir);
            if malha.triangulos.is_empty() {
                continue;
            }
            let oid = cena.adicionar(
                ReferenciaObjeto::Cobertura { cobertura: id },
                "Cobertura".into(),
                malha,
            );
            cena.definir_papel(
                oid,
                PapelIa {
                    grupo: "Cobertura".into(),
                    tipo: TipoIa::Ambiente,
                },
            );
        }
    }

    if !projeto.escadas().is_empty() {
        let ap_escada =
            cena.adicionar_aparencia(Aparencia::opaca("Escada", [196, 188, 174], 0.80, 0.0));
        for (id, esc) in projeto.escadas().iter() {
            let (Some(n_saida), Some(n_chegada)) = (
                projeto.obter(esc.nivel_saida),
                projeto.obter(esc.nivel_chegada),
            ) else {
                continue;
            };
            let malha =
                malha_da_escada(esc, n_saida.elevacao, n_chegada.elevacao).com_aparencia(ap_escada);
            if malha.triangulos.is_empty() {
                continue;
            }
            let nome = match esc.tipo {
                TipoDeEscada::Escada => "Escada",
                TipoDeEscada::Rampa => "Rampa",
            };
            let oid = cena.adicionar(ReferenciaObjeto::Escada { escada: id }, nome.into(), malha);
            cena.definir_papel(
                oid,
                PapelIa {
                    grupo: nome.into(),
                    tipo: TipoIa::Ambiente,
                },
            );
        }
    }
}

/// Cor dos pisos e dos forros (acabamento neutro; o material de cada um não entra aqui).
const COR_PISO: [u8; 4] = [196, 184, 166, 255];
const COR_FORRO: [u8; 4] = [246, 245, 241, 255];

/// Os pisos e os forros dos cômodos: uma laje fina sobre o contorno do cômodo (ou sobre a região
/// do piso/forro, quando tem). A cota do nível é o piso acabado: o piso fica abaixo dela, com a
/// espessura dele. O forro vai da altura dele (medida do piso do nível) para cima. Espessura zero
/// não tem volume e não se desenha.
/// Acrescenta à cena os pisos e forros do projeto. Fica fora de `CenaVista::montar` de propósito:
/// só o modo Arquitetura os mostra, e quem monta a cena decide.
pub fn acrescentar_pisos_e_forros(cena: &mut CenaVista, projeto: &Projeto) {
    if !projeto.pisos().is_empty() {
        let ap = cena.adicionar_aparencia(Aparencia::opaca("Piso", [196, 184, 166], 0.80, 0.0));
        for (id, piso) in projeto.pisos().iter() {
            let Some(comodo) = projeto.comodos().obter(piso.comodo) else {
                continue;
            };
            let Some(nivel) = projeto.niveis().obter(comodo.nivel) else {
                continue;
            };
            let contorno = piso.contorno.as_deref().unwrap_or(&comodo.contorno);
            let z1 = nivel.elevacao;
            let malha =
                crate::cena::malha_laje(contorno, &[], z1 - piso.espessura, z1, COR_PISO, ap);
            if malha.triangulos.is_empty() {
                continue;
            }
            let oid = cena.adicionar(
                ReferenciaObjeto::Piso { piso: id },
                piso.acabamento.clone(),
                malha,
            );
            cena.definir_papel(
                oid,
                PapelIa {
                    grupo: "Piso".into(),
                    tipo: TipoIa::Ambiente,
                },
            );
        }
    }

    if !projeto.forros().is_empty() {
        let ap = cena.adicionar_aparencia(Aparencia::opaca("Forro", [246, 245, 241], 0.90, 0.0));
        for (id, forro) in projeto.forros().iter() {
            let Some(comodo) = projeto.comodos().obter(forro.comodo) else {
                continue;
            };
            let Some(nivel) = projeto.niveis().obter(comodo.nivel) else {
                continue;
            };
            let contorno = forro.contorno.as_deref().unwrap_or(&comodo.contorno);
            let z0 = nivel.elevacao + forro.altura;
            let malha =
                crate::cena::malha_laje(contorno, &[], z0, z0 + forro.espessura, COR_FORRO, ap);
            if malha.triangulos.is_empty() {
                continue;
            }
            let oid = cena.adicionar(
                ReferenciaObjeto::Forro { forro: id },
                forro.acabamento.clone(),
                malha,
            );
            cena.definir_papel(
                oid,
                PapelIa {
                    grupo: "Forro".into(),
                    tipo: TipoIa::Ambiente,
                },
            );
        }
    }
}

/// Desenha cada ponto técnico como um marcador pequeno (cubo de [`LADO_MARCADOR_MM`]) na posição
/// dele: no piso, na parede ou no forro do cômodo, na altura do ponto acima do piso do nível. Ponto
/// sem altura ("a definir") fica rente ao piso do nível.
fn acrescentar_pontos(cena: &mut CenaVista, projeto: &Projeto) {
    if projeto.pontos().is_empty() {
        return;
    }
    let ap = cena.adicionar_aparencia(Aparencia::opaca("Ponto técnico", [226, 110, 40], 0.60, 0.0));
    for (id, ponto) in projeto.pontos().iter() {
        let Some((centro, cota)) = posicao_do_ponto(projeto, ponto) else {
            continue;
        };
        let meia = LADO_MARCADOR_MM * 0.5;
        let quadrado = [
            PontoPlanta::novo(centro.x - meia, centro.y - meia),
            PontoPlanta::novo(centro.x + meia, centro.y - meia),
            PontoPlanta::novo(centro.x + meia, centro.y + meia),
            PontoPlanta::novo(centro.x - meia, centro.y + meia),
        ];
        let malha =
            crate::cena::malha_laje(&quadrado, &[], cota, cota + LADO_MARCADOR_MM, COR_PONTO, ap);
        let oid = cena.adicionar(
            ReferenciaObjeto::Ponto { ponto: id },
            ponto.tipo.nome().to_owned(),
            malha,
        );
        cena.definir_papel(
            oid,
            PapelIa {
                grupo: "Ponto técnico".into(),
                tipo: TipoIa::Ambiente,
            },
        );
    }
}

/// Planta e cota (mm) de um ponto técnico, ou `None` quando o apoio não existe mais.
fn posicao_do_ponto(projeto: &Projeto, ponto: &Ponto) -> Option<(PontoPlanta, f64)> {
    let altura = ponto.altura.unwrap_or(0.0);
    match ponto.apoio {
        ApoioDoPonto::Piso {
            comodo,
            ponto: no_piso,
        }
        | ApoioDoPonto::Forro {
            comodo,
            ponto: no_piso,
        } => {
            let c = projeto.comodos().obter(comodo)?;
            let nivel = projeto.niveis().obter(c.nivel)?;
            Some((no_piso, nivel.elevacao + altura))
        }
        ApoioDoPonto::Parede {
            parede, posicao, ..
        } => {
            let p = projeto.paredes().obter(parede)?;
            let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
            let comprimento = dx.hypot(dy);
            if comprimento <= 0.0 {
                return None;
            }
            let t = posicao / comprimento;
            let centro = PontoPlanta::novo(p.inicio.x + dx * t, p.inicio.y + dy * t);
            // Sem nível (parede avulsa de um projeto de um nível só), a cota é zero, como a parede.
            let nivel_id = p
                .nivel
                .or_else(|| projeto.ambientes().obter(p.ambiente).and_then(|a| a.nivel));
            let elevacao = nivel_id
                .and_then(|id| projeto.niveis().obter(id))
                .map_or(0.0, |n| n.elevacao);
            Some((centro, elevacao + altura))
        }
    }
}

/// Gera a malha 3D de uma cobertura: cada água é uma placa inclinada apoiada na sua `aresta_baixa`,
/// mais a platibanda no contorno quando presente. Água sem caimento ("A DEFINIR") usa a média dos
/// caimentos definidos das outras águas e sai com a aparência "Água A DEFINIR" (`ap_a_definir`, que
/// existe quando há alguma água sem caimento); só fica plana quando nenhuma água tem caimento (I6).
fn malha_da_cobertura(
    cob: &Cobertura,
    z_base: f64,
    ap_cob: IdAparencia,
    ap_plat: IdAparencia,
    ap_a_definir: Option<IdAparencia>,
) -> MalhaMundo {
    // S1: cada triângulo leva a sua aparência já na sopa. Assim a malha não depende da posição dos
    // triângulos depois de `de_sopa_com_aparencia` descartar os degenerados.
    let mut sopa: Vec<([V3; 3], [u8; 4], IdAparencia)> = Vec::new();
    let n = cob.contorno.len();
    if n < 3 {
        return MalhaMundo::de_sopa_com_aparencia(sopa);
    }

    // Sem águas, uma placa plana. Com águas, cada água é a região que o modelo calcula
    // (`Cobertura::regiao_da_agua`, esqueleto reto): a superfície sobe `caimento x distância` até a
    // cumeeira ou o rincão, e a aresta de beiral desce para fora na mesma inclinação. Assim o 3D
    // usa a mesma cumeeira que o corte, a fachada e o IFC.
    // S1 e S6: sem esqueleto reto (contorno não convexo com 2 ou mais águas, ou beira de uma água
    // cortando o contorno): sai uma placa plana no contorno,
    // com a espessura do telhado, e nenhuma água é desenhada.
    let plana = cob.telhado_sem_esqueleto();
    // I6: as regiões, normais e caimentos saem da cópia de desenho (água sem caimento com a média).
    let desenho = cob.para_o_desenho();
    let aguas: &[Agua] = if plana {
        &desenho.aguas[..0]
    } else {
        &desenho.aguas
    };
    if cob.aguas.is_empty() || plana {
        // Sem águas, a laje sai com o beiral (`contorno_sem_aguas`); a plana (S1 ou S6) fica no contorno.
        let m = extrudir_poligono(
            &cob.contorno_de_desenho(),
            z_base,
            z_base + ESPESSURA_TELHADO_MM,
            COR_COBERTURA,
        );
        for ti in 0..m.triangulos.len() {
            sopa.push((m.vertices_do_triangulo(ti), COR_COBERTURA, ap_cob));
        }
    }

    let dz = v3(0.0, 0.0, ESPESSURA_TELHADO_MM);

    for (indice, agua) in aguas.iter().enumerate() {
        let (ia, ib) = agua.aresta_baixa;
        if ia >= n || ib >= n {
            continue;
        }
        let Some(mut regiao) = desenho.regiao_da_agua(indice) else {
            continue;
        };
        // Triângulos anti-horários (normal para cima na face de cima), qualquer que seja o sentido
        // em que o contorno foi desenhado.
        if area_com_sinal(&regiao) < 0.0 {
            regiao.reverse();
        }
        // Normal da aresta de beiral apontando para dentro: a do modelo (a mesma reta da região).
        let pa = cob.contorno[ia];
        let pb = cob.contorno[ib];
        if (pb.x - pa.x).hypot(pb.y - pa.y) <= 1e-6 {
            continue;
        }
        let Some((nx, ny)) = desenho.normal_da_agua(indice) else {
            continue;
        };
        let incl = agua.caimento.unwrap_or(0.0) / 100.0;
        let cor = if cob.aguas[indice].caimento.is_none() {
            COR_AGUA_A_DEFINIR
        } else {
            COR_COBERTURA
        };
        // A região já vem com o beiral (`contorno_afastado`): cada ponto dela é o (x, y) final, e a
        // altura sai do plano da própria água: `z = z_base + d * incl`, com d a distância à reta de
        // beiral (negativa na borda, onde o beiral desceu). Todo ponto da região está nesse plano.
        let no_plano = |p: PontoPlanta| -> V3 {
            let d = (p.x - pa.x) * nx + (p.y - pa.y) * ny;
            v3(p.x, p.y, z_base + d * incl)
        };
        let ap = if cor == COR_AGUA_A_DEFINIR {
            ap_a_definir.unwrap_or(ap_cob)
        } else {
            ap_cob
        };
        for (i0, i1, i2) in triangular_poligono(&regiao) {
            let a0 = no_plano(regiao[i0]);
            let a1 = no_plano(regiao[i1]);
            let a2 = no_plano(regiao[i2]);
            sopa.push(([somar(a0, dz), somar(a1, dz), somar(a2, dz)], cor, ap));
            sopa.push(([a0, a2, a1], cor, ap));
        }
    }

    // Platibanda ao longo de cada aresta do contorno, para dentro da planta: à esquerda da aresta
    // quando o contorno é anti-horário, à direita quando é horário.
    if let Some(h_plat) = cob.platibanda {
        let horario = area_com_sinal(&cob.contorno) < 0.0;
        for i in 0..n {
            let a = cob.contorno[i];
            let b = cob.contorno[(i + 1) % n];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let comp = dx.hypot(dy);
            if comp <= 1e-6 {
                continue;
            }
            // `rotacao_z` recebe graus. No horário a caixa parte de `b` e aponta para o outro lado
            // da aresta (girada 180°).
            let graus = dy.atan2(dx).to_degrees();
            let t = if horario {
                Transformacao::translacao(b.x, b.y, z_base)
                    .compor(&Transformacao::rotacao_z(graus + 180.0))
            } else {
                Transformacao::translacao(a.x, a.y, z_base).compor(&Transformacao::rotacao_z(graus))
            };
            let caixa = MalhaMundo::caixa_orientada(
                &t,
                comp,
                ESPESSURA_PLATIBANDA_MM,
                h_plat,
                COR_PLATIBANDA,
            );
            for ti in 0..caixa.triangulos.len() {
                sopa.push((caixa.vertices_do_triangulo(ti), COR_PLATIBANDA, ap_plat));
            }
        }
    }

    MalhaMundo::de_sopa_com_aparencia(sopa)
}

/// Gera a malha 3D de uma escada (degraus em cada lance útil) ou rampa inclinada. A conta vem de
/// `resolver_escada` (A): é a mesma da planta, do corte e do IFC.
fn malha_da_escada(esc: &Escada, z_saida: f64, z_chegada: f64) -> MalhaMundo {
    let desnivel = z_chegada - z_saida;
    if desnivel <= 1e-6 {
        return MalhaMundo::de_sopa(Vec::new());
    }
    let resolvida = resolver_escada(esc, z_saida, z_chegada);
    if resolvida.lances.iter().all(|l| l.comprimento() <= 1e-6) {
        return MalhaMundo::de_sopa(Vec::new());
    }

    let mut sopa: Vec<([V3; 3], [u8; 4])> = Vec::new();
    match esc.tipo {
        TipoDeEscada::Escada => {
            // Cada lance tem os seus pisos, e o degrau k do lance tem o topo em
            // `z_saida_do_lance + k * espelho`. O patamar ganha a sua laje.
            let espelho = resolvida.espelho;
            for lance in &resolvida.lances {
                let comp = lance.comprimento();
                if lance.pisos == 0 || lance.piso <= 1e-6 || comp <= 1e-6 {
                    continue;
                }
                let (ux, uy) = (
                    (lance.fim.x - lance.inicio.x) / comp,
                    (lance.fim.y - lance.inicio.y) / comp,
                );
                let ang = uy.atan2(ux);
                for k in 0..lance.pisos {
                    let d0 = f64::from(k) * lance.piso;
                    let d1 = (f64::from(k + 1) * lance.piso).min(comp);
                    let p0 = PontoPlanta::novo(lance.inicio.x + ux * d0, lance.inicio.y + uy * d0);
                    let z_topo = lance.z_saida + f64::from(k + 1) * espelho;
                    let altura = (z_topo - z_saida).max(espelho);
                    let t = Transformacao::translacao(p0.x, p0.y, z_saida)
                        .compor(&Transformacao::rotacao_z(ang.to_degrees()))
                        .compor(&Transformacao::translacao(0.0, -esc.largura / 2.0, 0.0));
                    let caixa = MalhaMundo::caixa_orientada(
                        &t,
                        (d1 - d0).max(1.0),
                        esc.largura,
                        altura,
                        COR_ESCADA,
                    );
                    for ti in 0..caixa.triangulos.len() {
                        sopa.push((caixa.vertices_do_triangulo(ti), COR_ESCADA));
                    }
                }
            }
            if let Some(patamar) = &resolvida.patamar {
                let m = extrudir_poligono(
                    &patamar.contorno,
                    patamar.z - ESPESSURA_PATAMAR_MM,
                    patamar.z,
                    COR_ESCADA,
                );
                for ti in 0..m.triangulos.len() {
                    sopa.push((m.vertices_do_triangulo(ti), COR_ESCADA));
                }
            }
        }
        TipoDeEscada::Rampa => {
            // Cada lance útil sobe do próprio z de saída ao de chegada; o patamar (L e U) é a laje
            // plana entre eles.
            let espessura = 150.0;
            for lance in &resolvida.lances {
                let (a, b) = (lance.inicio, lance.fim);
                let dx = b.x - a.x;
                let dy = b.y - a.y;
                let comp = dx.hypot(dy);
                if comp <= 1e-6 {
                    continue;
                }
                let nx = -dy / comp * (esc.largura / 2.0);
                let ny = dx / comp * (esc.largura / 2.0);
                let z0 = lance.z_saida;
                let z1 = lance.z_chegada;

                let a_esq = v3(a.x + nx, a.y + ny, z0);
                let a_dir = v3(a.x - nx, a.y - ny, z0);
                let b_esq = v3(b.x + nx, b.y + ny, z1);
                let b_dir = v3(b.x - nx, b.y - ny, z1);
                let dz = v3(0.0, 0.0, -espessura);
                // Face superior e inferior da rampa.
                sopa.push(([a_esq, a_dir, b_dir], COR_ESCADA));
                sopa.push(([a_esq, b_dir, b_esq], COR_ESCADA));
                sopa.push((
                    [somar(a_esq, dz), somar(b_dir, dz), somar(a_dir, dz)],
                    COR_ESCADA,
                ));
                sopa.push((
                    [somar(a_esq, dz), somar(b_esq, dz), somar(b_dir, dz)],
                    COR_ESCADA,
                ));
            }
            if let Some(patamar) = &resolvida.patamar {
                let m = extrudir_poligono(
                    &patamar.contorno,
                    patamar.z - ESPESSURA_PATAMAR_MM,
                    patamar.z,
                    COR_ESCADA,
                );
                for ti in 0..m.triangulos.len() {
                    sopa.push((m.vertices_do_triangulo(ti), COR_ESCADA));
                }
            }
        }
    }
    MalhaMundo::de_sopa(sopa)
}

/// Extrude um polígono 2D simples de `z0` até `z1` usando triangulação por orelhas (ear clipping).
pub(crate) fn extrudir_poligono(
    contorno: &[PontoPlanta],
    z0: f64,
    z1: f64,
    cor: [u8; 4],
) -> MalhaMundo {
    let n = contorno.len();
    if n < 3 || (z1 - z0).abs() <= 1e-6 {
        return MalhaMundo::de_sopa(Vec::new());
    }
    let (zb, zt) = if z0 < z1 { (z0, z1) } else { (z1, z0) };
    let tris = triangular_poligono(contorno);
    let mut sopa = Vec::with_capacity(tris.len() * 2 + n * 2);

    for &(i0, i1, i2) in &tris {
        let (p0, p1, p2) = (contorno[i0], contorno[i1], contorno[i2]);
        // Topo (CCW visto de cima).
        sopa.push((
            [v3(p0.x, p0.y, zt), v3(p1.x, p1.y, zt), v3(p2.x, p2.y, zt)],
            cor,
        ));
        // Base (invertido).
        sopa.push((
            [v3(p0.x, p0.y, zb), v3(p2.x, p2.y, zb), v3(p1.x, p1.y, zb)],
            cor,
        ));
    }

    // Laterais.
    for i in 0..n {
        let a = contorno[i];
        let b = contorno[(i + 1) % n];
        let a0 = v3(a.x, a.y, zb);
        let b0 = v3(b.x, b.y, zb);
        let a1 = v3(a.x, a.y, zt);
        let b1 = v3(b.x, b.y, zt);
        sopa.push(([a0, b0, b1], cor));
        sopa.push(([a0, b1, a1], cor));
    }

    MalhaMundo::de_sopa(sopa)
}

/// Triangula um polígono simples 2D em índices `(i0, i1, i2)` orientados no sentido anti-horário.
fn triangular_poligono(pts: &[PontoPlanta]) -> Vec<(usize, usize, usize)> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    // Área com sinal para garantir orientação CCW.
    let mut area2 = 0.0;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        area2 += a.x * b.y - b.x * a.y;
    }
    let mut indices: Vec<usize> = if area2 >= 0.0 {
        (0..n).collect()
    } else {
        (0..n).rev().collect()
    };

    let mut tris = Vec::with_capacity(n - 2);
    let mut guarda = n * n;
    while indices.len() > 3 && guarda > 0 {
        guarda -= 1;
        let m = indices.len();
        let mut cortou = false;
        for i in 0..m {
            let prev = indices[(i + m - 1) % m];
            let curr = indices[i];
            let next = indices[(i + 1) % m];
            let (a, b, c) = (pts[prev], pts[curr], pts[next]);
            if cruz2(a, b, c) <= 1e-9 {
                continue;
            }
            let algum_dentro = indices.iter().any(|&k| {
                k != prev && k != curr && k != next && ponto_no_triangulo(pts[k], a, b, c)
            });
            if !algum_dentro {
                tris.push((prev, curr, next));
                indices.remove(i);
                cortou = true;
                break;
            }
        }
        if !cortou {
            break;
        }
    }
    if indices.len() == 3 {
        tris.push((indices[0], indices[1], indices[2]));
    }
    tris
}

fn cruz2(a: PontoPlanta, b: PontoPlanta, c: PontoPlanta) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn ponto_no_triangulo(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta, c: PontoPlanta) -> bool {
    let c1 = cruz2(a, b, p);
    let c2 = cruz2(b, c, p);
    let c3 = cruz2(c, a, p);
    c1 >= -1e-9 && c2 >= -1e-9 && c3 >= -1e-9
}

#[inline]
fn v3(x: f64, y: f64, z: f64) -> V3 {
    [x, y, z]
}

#[inline]
fn somar(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[cfg(test)]
mod testes_pisos_e_forros {
    use modelo::{Comodo, Fase, Forro, Nivel, Piso, PontoPlanta, Projeto};

    use super::acrescentar_pisos_e_forros;

    use crate::cena::CenasImportadas;
    use crate::cena::{CenaVista, ReferenciaObjeto};

    fn retangulo(l: f64, p: f64) -> Vec<PontoPlanta> {
        vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(l, 0.0),
            PontoPlanta::novo(l, p),
            PontoPlanta::novo(0.0, p),
        ]
    }

    #[test]
    fn piso_e_forro_do_comodo_entram_na_cena_na_altura_certa() {
        let mut projeto = Projeto::novo("pisos");
        let ((piso, forro, sem_espessura), _) = projeto
            .transacao("obra", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 100.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let comodo = tx.inserir(Comodo {
                    nome: "Sala".into(),
                    nivel,
                    ambiente: None,
                    contorno: retangulo(4000.0, 3000.0),
                    pe_direito: None,
                    etiquetas: Vec::new(),
                });
                let piso = tx.inserir(Piso {
                    comodo,
                    acabamento: "Porcelanato".into(),
                    material: None,
                    espessura: 10.0,
                    contorno: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                let forro = tx.inserir(Forro {
                    comodo,
                    acabamento: "Gesso".into(),
                    material: None,
                    altura: 2500.0,
                    espessura: 20.0,
                    contorno: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                // Espessura zero: não tem volume, por isso não é desenhado.
                let outro = tx.inserir(Comodo {
                    nome: "Hall".into(),
                    nivel,
                    ambiente: None,
                    contorno: retangulo(1000.0, 1000.0),
                    pe_direito: None,
                    etiquetas: Vec::new(),
                });
                let sem_espessura = tx.inserir(Piso {
                    comodo: outro,
                    acabamento: "Nada".into(),
                    material: None,
                    espessura: 0.0,
                    contorno: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok((piso, forro, sem_espessura))
            })
            .unwrap();

        let mut cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        acrescentar_pisos_e_forros(&mut cena, &projeto);
        let obj_piso = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Piso { piso })
            .expect("piso na cena");
        assert!(!obj_piso.malha.triangulos.is_empty());
        // Cota do nível 100: o piso acabado fica de 90 a 100 (abaixo da cota, com 10 de espessura).
        assert!((obj_piso.caixa.min[2] - 90.0).abs() < 1e-6);
        assert!((obj_piso.caixa.max[2] - 100.0).abs() < 1e-6);

        let obj_forro = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Forro { forro })
            .expect("forro na cena");
        assert!((obj_forro.caixa.min[2] - 2600.0).abs() < 1e-6);
        assert!((obj_forro.caixa.max[2] - 2620.0).abs() < 1e-6);

        assert!(cena.objetos.iter().all(|o| o.referencia
            != ReferenciaObjeto::Piso {
                piso: sem_espessura
            }));
    }
}

#[cfg(test)]
mod testes_cobertura {
    use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta};

    use super::{
        COR_AGUA_A_DEFINIR, COR_COBERTURA as COR_COBERTURA_DO_TESTE, COR_PLATIBANDA,
        ESPESSURA_TELHADO_MM, malha_da_cobertura, triangular_poligono,
    };

    fn retangulo(l: f64, p: f64) -> Vec<PontoPlanta> {
        vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(l, 0.0),
            PontoPlanta::novo(l, p),
            PontoPlanta::novo(0.0, p),
        ]
    }

    fn cobertura(contorno: Vec<PontoPlanta>, aguas: Vec<Agua>) -> Cobertura {
        Cobertura {
            nivel: Id::<Nivel>::novo(),
            contorno,
            aguas,
            beiral: 0.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        }
    }

    /// A4: as quatro águas de 30% num retângulo de 10 x 6 m sobem só até a cumeeira de 900 mm.
    /// Antes, as águas de testa chegavam a 1500 mm.
    #[test]
    fn cobertura_de_quatro_aguas_sobe_so_ate_a_cumeeira_de_900() {
        let aguas = (0..4)
            .map(|i| Agua {
                aresta_baixa: (i, (i + 1) % 4),
                caimento: Some(30.0),
            })
            .collect();
        let cob = cobertura(retangulo(10_000.0, 6_000.0), aguas);
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        let zmax = (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .map(|v| v[2])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (zmax - (900.0 + ESPESSURA_TELHADO_MM)).abs() < 1e-6,
            "topo da cobertura em {zmax} mm (esperado {})",
            900.0 + ESPESSURA_TELHADO_MM
        );
    }

    /// B7: contorno desenhado no sentido horário. As faces de cima continuam voltadas para cima.
    #[test]
    fn contorno_horario_mantem_as_faces_de_cima_voltadas_para_cima() {
        let horario = vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(0.0, 6_000.0),
            PontoPlanta::novo(10_000.0, 6_000.0),
            PontoPlanta::novo(10_000.0, 0.0),
        ];
        let cob = cobertura(
            horario,
            vec![Agua {
                aresta_baixa: (0, 1),
                caimento: None,
            }],
        );
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        let mut vistos = 0;
        for ti in 0..m.triangulos.len() {
            let [a, b, c] = m.vertices_do_triangulo(ti);
            let nz = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            let plana_de_cima = [a, b, c]
                .iter()
                .all(|v| (v[2] - ESPESSURA_TELHADO_MM).abs() < 1e-6);
            let plana_de_baixo = [a, b, c].iter().all(|v| v[2].abs() < 1e-6);
            if plana_de_cima {
                vistos += 1;
                assert!(nz > 0.0, "face de cima voltada para baixo");
            } else if plana_de_baixo {
                assert!(nz < 0.0, "face de baixo voltada para cima");
            }
        }
        assert!(vistos > 0, "nenhuma face de cima foi gerada");
    }

    /// R1 (revisão do PR 130): o telhado de 4 águas desenhado no sentido horário tem a mesma
    /// cumeeira de 900 mm que o anti-horário, e nenhuma água sobe fora dela.
    #[test]
    fn r1_quatro_aguas_horario_tem_a_mesma_cumeeira() {
        let mut horario = retangulo(10_000.0, 6_000.0);
        horario.reverse();
        let aguas = (0..4)
            .map(|i| Agua {
                aresta_baixa: (i, (i + 1) % 4),
                caimento: Some(30.0),
            })
            .collect();
        let cob = cobertura(horario, aguas);
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        let zmax = (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .map(|v| v[2])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (zmax - (900.0 + ESPESSURA_TELHADO_MM)).abs() < 1e-6,
            "topo do telhado horário em {zmax} mm (esperado {})",
            900.0 + ESPESSURA_TELHADO_MM
        );
    }

    /// R9 (revisão do PR 130): a platibanda fica dentro do contorno nos dois sentidos. Antes, no
    /// horário ela saía para fora, e o ângulo era passado em radianos onde `rotacao_z` pede graus.
    #[test]
    fn r9_platibanda_fica_dentro_do_contorno_nos_dois_sentidos() {
        let anti = retangulo(10_000.0, 6_000.0);
        let mut horario = anti.clone();
        horario.reverse();
        for contorno in [anti, horario] {
            let mut cob = cobertura(contorno.clone(), vec![]);
            cob.platibanda = Some(1_000.0);
            let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
            let (mut x_min, mut x_max, mut y_min, mut y_max) =
                (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
            for ti in 0..m.triangulos.len() {
                for v in m.vertices_do_triangulo(ti) {
                    x_min = x_min.min(v[0]);
                    x_max = x_max.max(v[0]);
                    y_min = y_min.min(v[1]);
                    y_max = y_max.max(v[1]);
                }
            }
            assert!(
                x_min > -1e-6 && x_max < 10_000.0 + 1e-6 && y_min > -1e-6 && y_max < 6_000.0 + 1e-6,
                "contorno {contorno:?}: a malha sai do contorno: x [{x_min}, {x_max}], y [{y_min}, {y_max}]"
            );
        }
    }

    /// S1: contorno em L com 2 ou mais águas não tem esqueleto. A malha é uma placa plana no contorno,
    /// com a espessura do telhado: nenhum vértice fica entre a base e a espessura.
    #[test]
    fn s1_contorno_em_l_com_varias_aguas_sai_placa_plana_na_espessura() {
        let l = [
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(10_000.0, 0.0),
            PontoPlanta::novo(10_000.0, 4_000.0),
            PontoPlanta::novo(4_000.0, 4_000.0),
            PontoPlanta::novo(4_000.0, 10_000.0),
            PontoPlanta::novo(0.0, 10_000.0),
        ];
        let aguas = (0..6)
            .map(|i| Agua {
                aresta_baixa: (i, (i + 1) % 6),
                caimento: Some(30.0),
            })
            .collect();
        let cob = cobertura(l.to_vec(), aguas);
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        assert!(!m.triangulos.is_empty());
        let zs: Vec<f64> = (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .map(|v| v[2])
            .collect();
        assert!(
            zs.iter()
                .all(|z| z.abs() < 1e-6 || (z - ESPESSURA_TELHADO_MM).abs() < 1e-6),
            "placa com inclinação inventada: alturas {zs:?}"
        );
    }

    /// S6: uma água de contorno em L cuja beira corta o contorno (aresta do braço de cima). Sem
    /// esqueleto reto: a malha é a placa plana no contorno, na espessura do telhado, sem água
    /// inclinada.
    #[test]
    fn s6_beira_que_corta_o_contorno_sai_placa_plana_sem_agua_inclinada() {
        let l = [
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(10_000.0, 0.0),
            PontoPlanta::novo(10_000.0, 4_000.0),
            PontoPlanta::novo(4_000.0, 4_000.0),
            PontoPlanta::novo(4_000.0, 10_000.0),
            PontoPlanta::novo(0.0, 10_000.0),
        ];
        let cob = cobertura(
            l.to_vec(),
            vec![Agua {
                aresta_baixa: (2, 3),
                caimento: Some(30.0),
            }],
        );
        assert!(cob.beira_corta_o_contorno());
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        assert!(!m.triangulos.is_empty());
        let zs: Vec<f64> = (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .map(|v| v[2])
            .collect();
        assert!(
            zs.iter()
                .all(|z| z.abs() < 1e-6 || (z - ESPESSURA_TELHADO_MM).abs() < 1e-6),
            "placa com água inclinada no S6: alturas {zs:?}"
        );
    }

    /// Convexo com 2 águas de caimentos diferentes: a normal da aresta de beiral é a do modelo, então
    /// a água sobe para dentro (o topo da malha passa de zero) e não desce.
    #[test]
    fn normal_da_agua_vem_do_modelo_e_sobe_para_dentro() {
        let cob = cobertura(
            retangulo(10_000.0, 6_000.0),
            vec![
                Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                },
                Agua {
                    aresta_baixa: (2, 3),
                    caimento: Some(30.0),
                },
            ],
        );
        let (nx, ny) = cob.normal_da_agua(0).expect("normal");
        assert!(
            nx.abs() < 1e-9 && (ny - 1.0).abs() < 1e-9,
            "normal da aresta y=0: ({nx}, {ny})"
        );
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        let zmax = (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .map(|v| v[2])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(zmax > 1_000.0, "a água não subiu: topo em {zmax}");
    }

    /// I5: telhado de 4 águas (8000 x 6000, caimento 30%, beiral 600). Antes, cada água empurrava o
    /// canto do beiral só na própria normal: a sul punha o canto em (0, -600) e a oeste em (-600, 0),
    /// e abria uma fenda ao longo de cada espigão. Agora os cantos vão para a esquadria, (-600, -600).
    /// R9: a conferência é por água, sem `any` na malha inteira. A malha sai com as águas em ordem, cada
    /// uma com 2 triângulos por triângulo da sua região; cada água tem de ter os dois cantos da sua
    /// aresta de beiral na própria faixa, na altura -180 (beiral x 30%).
    #[test]
    fn i5_beiral_de_4_aguas_fecha_nos_cantos() {
        let aguas = (0..4)
            .map(|i| Agua {
                aresta_baixa: (i, (i + 1) % 4),
                caimento: Some(30.0),
            })
            .collect();
        let mut cob = cobertura(retangulo(8_000.0, 6_000.0), aguas);
        cob.beiral = 600.0;
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        // Cantos do beiral de cada água, em ordem: sul, leste, norte e oeste.
        let cantos_de_cada_agua = [
            [(-600.0, -600.0), (8_600.0, -600.0)],
            [(8_600.0, -600.0), (8_600.0, 6_600.0)],
            [(8_600.0, 6_600.0), (-600.0, 6_600.0)],
            [(-600.0, 6_600.0), (-600.0, -600.0)],
        ];
        let z_beiral = -600.0 * 0.30;
        let mut inicio = 0;
        for (i, cantos) in cantos_de_cada_agua.iter().enumerate() {
            let fim = inicio + 2 * triangular_poligono(&cob.regiao_da_agua(i).unwrap()).len();
            let da_agua: Vec<[f64; 3]> = (inicio..fim)
                .flat_map(|ti| m.vertices_do_triangulo(ti))
                .collect();
            inicio = fim;
            for &(x, y) in cantos {
                assert!(
                    da_agua.iter().any(|v| (v[0] - x).abs() < 0.01
                        && (v[1] - y).abs() < 0.01
                        && (v[2] - z_beiral).abs() < 0.01),
                    "a água {i} não tem o canto do beiral ({x}, {y}, {z_beiral}) na própria faixa: \
                     as águas vizinhas se separam"
                );
            }
        }
        assert_eq!(
            inicio,
            m.triangulos.len(),
            "sobram triângulos fora das faixas das águas"
        );
    }

    /// Todos os vértices da malha (as duas faces de cada triângulo), como lista de [x, y, z].
    fn vertices_da_malha(m: &crate::cena::MalhaMundo) -> Vec<[f64; 3]> {
        (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .collect()
    }

    /// R1 (revisão do PR 144): telhado de 1 água com empena: a aresta sul é o beiral e as laterais (x = 0
    /// e x = 8000) são empenas, sem água do outro lado. Os cantos do beiral caem na normal, (0, -600) e
    /// (8000, -600), e nada sai da faixa x em [0, 8000]. Antes, o canto ia para (-600, -600).
    #[test]
    fn r1_uma_agua_com_empena_nao_sai_da_largura_do_telhado() {
        let mut cob = cobertura(
            retangulo(8_000.0, 6_000.0),
            vec![Agua {
                aresta_baixa: (0, 1),
                caimento: Some(30.0),
            }],
        );
        cob.beiral = 600.0;
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        let vs = vertices_da_malha(&m);
        let (xmin, xmax) = vs
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v[0]), hi.max(v[0]))
            });
        assert!(
            xmin > -0.01 && xmax < 8_000.01,
            "a água de 1 aresta sai da largura do telhado: x de {xmin} a {xmax} (esperado 0 a 8000)"
        );
        for (x, y) in [(0.0, -600.0), (8_000.0, -600.0)] {
            assert!(
                vs.iter().any(|v| (v[0] - x).abs() < 0.01
                    && (v[1] - y).abs() < 0.01
                    && (v[2] + 180.0).abs() < 0.01),
                "canto do beiral ({x}, {y}, -180) não está na malha"
            );
        }
    }

    /// R1: telhado de 2 águas (beiral sul e norte, empenas a leste e a oeste). As empenas não se movem: a
    /// faixa em x continua em [0, 8000], e os cantos do beiral ficam na normal, (0, -600), (8000, -600),
    /// (0, 6600) e (8000, 6600), na altura -180 (beiral x 30%).
    #[test]
    fn r1_duas_aguas_com_empenas_nao_sai_da_largura_do_telhado() {
        let mut cob = cobertura(
            retangulo(8_000.0, 6_000.0),
            vec![
                Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                },
                Agua {
                    aresta_baixa: (2, 3),
                    caimento: Some(30.0),
                },
            ],
        );
        cob.beiral = 600.0;
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        let vs = vertices_da_malha(&m);
        let (xmin, xmax) = vs
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v[0]), hi.max(v[0]))
            });
        assert!(
            xmin > -0.01 && xmax < 8_000.01,
            "as empenas de 2 águas saíram da largura do telhado: x de {xmin} a {xmax}"
        );
        for (x, y) in [
            (0.0, -600.0),
            (8_000.0, -600.0),
            (0.0, 6_600.0),
            (8_000.0, 6_600.0),
        ] {
            assert!(
                vs.iter().any(|v| (v[0] - x).abs() < 0.01
                    && (v[1] - y).abs() < 0.01
                    && (v[2] + 180.0).abs() < 0.01),
                "canto do beiral ({x}, {y}, -180) não está na malha"
            );
        }
    }

    /// I5: a área projetada das águas (só as faces de cima, que têm sentido anti-horário) é a do
    /// contorno afastado 600 mm: 9200 x 7200. Fenda diminui a área; sobreposição aumenta.
    #[test]
    fn i5_area_projetada_das_aguas_e_o_contorno_expandido_pelo_beiral() {
        let aguas = (0..4)
            .map(|i| Agua {
                aresta_baixa: (i, (i + 1) % 4),
                caimento: Some(30.0),
            })
            .collect();
        let mut cob = cobertura(retangulo(8_000.0, 6_000.0), aguas);
        cob.beiral = 600.0;
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        let area_do_topo: f64 = (0..m.triangulos.len())
            .map(|ti| {
                let [a, b, c] = m.vertices_do_triangulo(ti);
                ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0
            })
            .filter(|area| *area > 0.0)
            .sum();
        let esperada = 9_200.0 * 7_200.0;
        assert!(
            (area_do_topo - esperada).abs() < 1.0,
            "área projetada {area_do_topo} mm² (esperado {esperada} mm²)"
        );
    }

    fn quatro_aguas_com_caimento(caimento_sul: Option<f64>) -> Cobertura {
        let mut aguas: Vec<Agua> = (0..4)
            .map(|i| Agua {
                aresta_baixa: (i, (i + 1) % 4),
                caimento: Some(30.0),
            })
            .collect();
        aguas[0].caimento = caimento_sul;
        cobertura(retangulo(8_000.0, 6_000.0), aguas)
    }

    /// I6: água sem caimento ("A DEFINIR") usa a média dos caimentos das outras águas no 3D. Com
    /// todas as outras a 30%, a média é 30%: a malha tem exatamente os mesmos vértices que a versão
    /// com 30% na água sul, então ela encontra as vizinhas nos mesmos pontos (espigão e cumeeira).
    #[test]
    fn i6_agua_sem_caimento_usa_a_media_e_encontra_as_vizinhas() {
        let a_definir = malha_da_cobertura(&quatro_aguas_com_caimento(None), 0.0, 0, 0, None);
        let definida = malha_da_cobertura(&quatro_aguas_com_caimento(Some(30.0)), 0.0, 0, 0, None);
        let vertices = |m: &crate::cena::MalhaMundo| -> Vec<[i64; 3]> {
            let mut v: Vec<[i64; 3]> = (0..m.triangulos.len())
                .flat_map(|ti| m.vertices_do_triangulo(ti))
                .map(|p| {
                    [
                        (p[0] * 100.0).round() as i64,
                        (p[1] * 100.0).round() as i64,
                        (p[2] * 100.0).round() as i64,
                    ]
                })
                .collect();
            v.sort();
            v.dedup();
            v
        };
        assert_eq!(
            vertices(&a_definir),
            vertices(&definida),
            "a água sem caimento não encontra as vizinhas no espigão"
        );
    }

    /// I6: a água sem caimento sai em laranja de alerta; as outras águas seguem na cor da cobertura.
    #[test]
    fn i6_agua_sem_caimento_sai_em_laranja_so_ela() {
        let m = malha_da_cobertura(&quatro_aguas_com_caimento(None), 0.0, 0, 0, None);
        let laranja = crate::quarentena::COR_CAIXA_QUARENTENA;
        let mut laranjas = 0;
        for ti in 0..m.triangulos.len() {
            let cor = m.cores[ti];
            if cor == laranja {
                laranjas += 1;
                let [a, b, c] = m.vertices_do_triangulo(ti);
                let y_medio = (a[1] + b[1] + c[1]) / 3.0;
                assert!(
                    y_medio < 3_000.0,
                    "faixa laranja fora da água sul: y {y_medio}"
                );
            } else {
                assert_eq!(
                    cor, COR_COBERTURA_DO_TESTE,
                    "cor fora do padrão na água com caimento"
                );
            }
        }
        assert!(laranjas > 0, "a água sem caimento não saiu em laranja");
    }

    /// I6: sem nenhum caimento definido na cobertura, a água sem caimento segue plana (como antes),
    /// só que em laranja.
    #[test]
    fn i6_sem_nenhum_caimento_definido_sai_plana_e_laranja() {
        let mut cob = quatro_aguas_com_caimento(None);
        for agua in cob.aguas.iter_mut() {
            agua.caimento = None;
        }
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        let zmax = (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .map(|v| v[2])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (zmax - ESPESSURA_TELHADO_MM).abs() < 1e-6,
            "água plana subiu: topo em {zmax}"
        );
        assert!(
            m.cores
                .iter()
                .all(|c| *c == crate::quarentena::COR_CAIXA_QUARENTENA)
        );
    }

    /// R2: no canto de duas águas de caimentos diferentes (30% e 50%, beiral 600), todo vértice da malha
    /// está no plano mais baixo entre as águas: a face de baixo tem `z` = mínimo dos planos, e a de cima é
    /// essa mais a espessura. Se algum vértice saísse do próprio plano, a água dobraria. Antes, o canto
    /// tinha dois valores (-180 e -300) e sobrava degrau.
    #[test]
    fn r2_malha_do_telhado_segue_o_envelope_dos_planos() {
        let mut cob = cobertura(
            retangulo(8_000.0, 6_000.0),
            vec![
                Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                },
                Agua {
                    aresta_baixa: (3, 0),
                    caimento: Some(50.0),
                },
            ],
        );
        cob.beiral = 600.0;
        let m = malha_da_cobertura(&cob, 0.0, 0, 0, None);
        let vertices = vertices_da_malha(&m);
        assert!(!vertices.is_empty());
        for v in vertices {
            let q = PontoPlanta::novo(v[0], v[1]);
            let envelope = (0..cob.aguas.len())
                .map(|j| cob.altura_da_agua_em(j, q).expect("altura"))
                .fold(f64::INFINITY, f64::min);
            let embaixo = (v[2] - envelope).abs() < 1e-6;
            let em_cima = (v[2] - envelope - ESPESSURA_TELHADO_MM).abs() < 1e-6;
            assert!(embaixo || em_cima, "vértice {v:?}: envelope {envelope}");
        }
    }

    /// Retângulo `l x p` girado `graus` (sentido anti-horário) e deslocado para `(ox, oy)`.
    fn retangulo_girado(l: f64, p: f64, graus: f64, ox: f64, oy: f64) -> Vec<PontoPlanta> {
        let (seno, cosseno) = graus.to_radians().sin_cos();
        [(0.0, 0.0), (l, 0.0), (l, p), (0.0, p)]
            .into_iter()
            .map(|(x, y)| {
                PontoPlanta::novo(ox + x * cosseno - y * seno, oy + x * seno + y * cosseno)
            })
            .collect()
    }

    /// S1 (revisão da 2ª rodada): telhados de 4 águas com coordenadas não inteiras ou giradas. Antes, a
    /// malha dava pânico ao dar a aparência "Água A DEFINIR" pelo índice da sopa, porque `de_sopa` descarta
    /// triângulos degenerados. Agora a aparência de cada triângulo bate com a cor dele, sem pânico.
    #[test]
    fn s1_quatro_aguas_nao_inteiras_montam_sem_panico_e_aparencia_bate_com_a_cor() {
        let formas: [(&str, Vec<PontoPlanta>); 3] = [
            (
                "quadrado 8000 na origem (1234,567; 987,654)",
                retangulo_girado(8_000.0, 8_000.0, 0.0, 1_234.567, 987.654),
            ),
            (
                "retângulo 8000x6000 girado 12,5°",
                retangulo_girado(8_000.0, 6_000.0, 12.5, 0.0, 0.0),
            ),
            (
                "quadrado 8000 girado 30°",
                retangulo_girado(8_000.0, 8_000.0, 30.0, 0.0, 0.0),
            ),
        ];
        let (ap_cob, ap_plat, ap_a_definir) = (1, 2, 3);
        for (nome, contorno) in formas {
            for platibanda in [None, Some(300.0)] {
                for com_a_definir in [false, true] {
                    let aguas: Vec<Agua> = (0..4)
                        .map(|i| Agua {
                            aresta_baixa: (i, (i + 1) % 4),
                            caimento: if com_a_definir && i == 0 {
                                None
                            } else {
                                Some(30.0)
                            },
                        })
                        .collect();
                    let mut cob = cobertura(contorno.clone(), aguas);
                    cob.beiral = 600.0;
                    cob.platibanda = platibanda;
                    let m = malha_da_cobertura(&cob, 0.0, ap_cob, ap_plat, Some(ap_a_definir));
                    let caso = format!(
                        "{nome}, platibanda {platibanda:?}, água A DEFINIR {com_a_definir}"
                    );
                    let mut com_aparencia_a_definir = 0;
                    for i in 0..m.triangulos.len() {
                        let cor = m.cores[i];
                        let esperada = if cor == COR_AGUA_A_DEFINIR {
                            com_aparencia_a_definir += 1;
                            ap_a_definir
                        } else if cor == COR_PLATIBANDA {
                            ap_plat
                        } else {
                            assert_eq!(
                                cor, COR_COBERTURA_DO_TESTE,
                                "{caso}: cor {i} fora do padrão"
                            );
                            ap_cob
                        };
                        assert_eq!(
                            m.aparencia_do_triangulo(i),
                            esperada,
                            "{caso}: triângulo {i}"
                        );
                    }
                    assert_eq!(
                        com_aparencia_a_definir > 0,
                        com_a_definir,
                        "{caso}: água A DEFINIR com a aparência própria"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod testes_agua_a_definir {
    use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta, Projeto};

    use super::{COR_AGUA_A_DEFINIR, triangular_poligono};
    use crate::cena::{CenaVista, CenasImportadas, IdAparencia, ReferenciaObjeto};

    /// Telhado de 2 águas, 8000 x 6000 com beiral 600: a sul (aresta 0) com `caimento_sul`, a norte com
    /// 30%.
    fn projeto_de_dois_aguas(caimento_sul: Option<f64>) -> (Projeto, Id<Cobertura>) {
        let mut projeto = Projeto::novo("A DEFINIR");
        let (cob_id, _) = projeto
            .transacao("telhado", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 3000.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                Ok(tx.inserir(Cobertura {
                    nivel,
                    contorno: vec![
                        PontoPlanta::novo(0.0, 0.0),
                        PontoPlanta::novo(8_000.0, 0.0),
                        PontoPlanta::novo(8_000.0, 6_000.0),
                        PontoPlanta::novo(0.0, 6_000.0),
                    ],
                    aguas: vec![
                        Agua {
                            aresta_baixa: (0, 1),
                            caimento: caimento_sul,
                        },
                        Agua {
                            aresta_baixa: (2, 3),
                            caimento: Some(30.0),
                        },
                    ],
                    beiral: 600.0,
                    platibanda: None,
                    material: None,
                    acabamento: String::new(),
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
            .expect("telhado");
        (projeto, cob_id)
    }

    /// R6 (revisão do PR 144): a água sem caimento tem aparência própria, "Água A DEFINIR", opaca e
    /// laranja. Sem ela, o Realista desenha a aparência da cobertura (terracota) e a água A DEFINIR não
    /// aparece nas imagens. Telhado de 2 águas: a sul é A DEFINIR (aresta 0), a norte tem 30%.
    #[test]
    fn r6_agua_a_definir_tem_aparencia_laranja_propria_no_realista() {
        let (projeto, cob_id) = projeto_de_dois_aguas(None);
        let cob = projeto.obter(cob_id).expect("cobertura").clone();
        // S7: a cena já traz a cobertura (`CenaVista::montar` chama `acrescentar_objetos_de_obra`).
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let obj = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Cobertura { cobertura: cob_id })
            .expect("cobertura na cena");
        let pos = cena
            .aparencias
            .iter()
            .position(|a| a.nome == "Água A DEFINIR")
            .expect("aparência própria da água A DEFINIR");
        let id_ap = (pos + 1) as IdAparencia;
        let com_a_definir: Vec<usize> = (0..obj.malha.aparencias.len())
            .filter(|&i| obj.malha.aparencias[i] == id_ap)
            .collect();
        // A faixa da água A DEFINIR: 2 triângulos (topo e base) por triângulo da sua região no desenho.
        let regiao = cob
            .para_o_desenho()
            .regiao_da_agua(0)
            .expect("região da água A DEFINIR");
        let esperados = 2 * triangular_poligono(&regiao).len();
        assert_eq!(
            com_a_definir.len(),
            esperados,
            "os triângulos da água A DEFINIR devem ter a aparência própria"
        );
        assert!(
            com_a_definir
                .iter()
                .all(|&i| obj.malha.cores[i] == COR_AGUA_A_DEFINIR),
            "a aparência é laranja, e a cor do vértice também"
        );
        let aparencia = &cena.aparencias[pos];
        assert_eq!(aparencia.cor_base, [235, 115, 20, 255]);
    }

    /// S6: a aparência "Água A DEFINIR" só entra na cena quando há água sem caimento. Telhado com todos
    /// os caimentos definidos não ganha uma aparência sem uso (e os ids das outras não mudam).
    #[test]
    fn s6_sem_agua_a_definir_a_cena_nao_ganha_a_aparencia() {
        let (projeto, _) = projeto_de_dois_aguas(Some(30.0));
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        assert!(
            cena.aparencias.iter().all(|a| a.nome != "Água A DEFINIR"),
            "sem água A DEFINIR não há aparência própria: {:?}",
            cena.aparencias
                .iter()
                .map(|a| a.nome.as_str())
                .collect::<Vec<_>>()
        );
    }
}

#[cfg(test)]
mod testes_escada {
    use modelo::{CaminhoDaEscada, Escada, Fase, Id, Nivel, PontoPlanta, TipoDeEscada};

    use super::malha_da_escada;

    /// B1: as divisas dos degraus de uma reta de 2800 mm com 16 degraus caem no piso calculado
    /// (186,7 mm), e não no passo do comprimento total (175 mm).
    #[test]
    fn degraus_do_3d_seguem_o_piso_calculado() {
        let esc = Escada {
            nivel_saida: Id::<Nivel>::novo(),
            nivel_chegada: Id::<Nivel>::novo(),
            caminho: CaminhoDaEscada::Reta {
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(2800.0, 0.0),
            },
            largura: 1000.0,
            degraus: 16,
            tipo: TipoDeEscada::Escada,
            fase: Fase::Existente,
            etiquetas: vec![],
        };
        let m = malha_da_escada(&esc, 0.0, 2800.0);
        let xs: Vec<f64> = (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .map(|v| v[0])
            .collect();
        let piso = 2800.0 / 15.0;
        for k in 1..15 {
            let x = f64::from(k) * piso;
            assert!(
                xs.iter().any(|v| (v - x).abs() < 1e-6),
                "falta a divisa do degrau {k} em x = {x:.3}"
            );
        }
    }

    /// Distância de `p` ao segmento `a`-`b`.
    fn distancia_ao_segmento(p: [f64; 3], a: (f64, f64), b: (f64, f64)) -> f64 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((p[0] - a.0) * dx + (p[1] - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (p[0] - (a.0 + dx * t)).hypot(p[1] - (a.1 + dy * t))
    }

    /// I-1 (com a conta do PR 3, A): em L com 17 espelhos e lances iguais (3000 mm, patamar de 1000),
    /// os lances úteis têm 2500 mm cada e 15 pisos no todo: 8 no primeiro e 7 no segundo. O primeiro
    /// degrau do segundo lance começa exatamente na emenda (2500 mm do primeiro lance útil), e tem de
    /// ficar no segundo lance, a partir de (3000, 500) e com a faixa de 1000 mm (x de 2500 a 3500), e
    /// não no fim do primeiro, em cima do patamar. Todo degrau fica a no máximo meia largura dos
    /// lances úteis; o patamar é conferido pelo próprio contorno.
    #[test]
    fn degrau_da_emenda_fica_no_segundo_lance_e_nao_em_cima_do_patamar() {
        let caminho = CaminhoDaEscada::EmL {
            inicio: PontoPlanta::novo(0.0, 0.0),
            canto: PontoPlanta::novo(3000.0, 0.0),
            fim: PontoPlanta::novo(3000.0, 3000.0),
            patamar: 1000.0,
        };
        let contorno = caminho.contorno_do_patamar(1000.0).expect("patamar");
        let esc = Escada {
            nivel_saida: Id::<Nivel>::novo(),
            nivel_chegada: Id::<Nivel>::novo(),
            caminho,
            largura: 1000.0,
            degraus: 17,
            tipo: TipoDeEscada::Escada,
            fase: Fase::Existente,
            etiquetas: vec![],
        };
        let m = malha_da_escada(&esc, 0.0, 2800.0);
        let vertices: Vec<[f64; 3]> = (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .collect();
        // Os lances úteis: o primeiro vai até 2500 mm, o segundo começa 500 mm antes do canto.
        let uteis = [
            ((0.0, 0.0), (2500.0, 0.0)),
            ((3000.0, 500.0), (3000.0, 3000.0)),
        ];
        for v in &vertices {
            let no_patamar = contorno
                .iter()
                .any(|q| (v[0] - q.x).hypot(v[1] - q.y) < 1e-6);
            if no_patamar {
                continue;
            }
            let longe = uteis
                .iter()
                .map(|&(a, b)| distancia_ao_segmento(*v, a, b))
                .fold(f64::INFINITY, f64::min);
            assert!(
                longe <= 500.0 + 1e-6,
                "degrau fora dos lances úteis (a {longe:.1} mm): {v:?}"
            );
        }
        // O segundo lance começa na emenda: o degrau de lá tem o canto (3500, 500) no chão.
        assert!(
            vertices.iter().any(|v| (v[0] - 3500.0).abs() < 1e-6
                && (v[1] - 500.0).abs() < 1e-6
                && v[2].abs() < 1e-6),
            "falta o canto (3500, 500) no chão: o segundo lance começa com um vão"
        );
    }
}

#[cfg(test)]
mod testes_escada_em_y_e_na_diagonal {
    use modelo::{CaminhoDaEscada, Escada, Fase, Id, Nivel, PontoPlanta, TipoDeEscada};

    use super::malha_da_escada;

    /// B1: os degraus de uma reta ficam na faixa do eixo (a meia largura para cada lado) e entre
    /// as pontas, na direção da planta. Com o giro em radianos, saíam espalhados fora da faixa.
    fn confere_degraus_na_faixa(a: PontoPlanta, b: PontoPlanta, largura: f64) {
        let esc = Escada {
            nivel_saida: Id::<Nivel>::novo(),
            nivel_chegada: Id::<Nivel>::novo(),
            caminho: CaminhoDaEscada::Reta { inicio: a, fim: b },
            largura,
            degraus: 16,
            tipo: TipoDeEscada::Escada,
            fase: Fase::Existente,
            etiquetas: vec![],
        };
        let m = malha_da_escada(&esc, 0.0, 2800.0);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let comp = dx.hypot(dy);
        let (ux, uy) = (dx / comp, dy / comp);
        let (mut menor, mut maior) = (f64::INFINITY, f64::NEG_INFINITY);
        for ti in 0..m.triangulos.len() {
            for v in m.vertices_do_triangulo(ti) {
                let (px, py) = (v[0] - a.x, v[1] - a.y);
                let ao_longo = px * ux + py * uy;
                let lateral = -px * uy + py * ux;
                assert!(
                    lateral.abs() <= largura / 2.0 + 1e-6,
                    "degrau fora da faixa do eixo: {v:?}"
                );
                assert!(
                    ao_longo >= -1e-6 && ao_longo <= comp + 1e-6,
                    "degrau fora do trecho: {v:?}"
                );
                menor = menor.min(ao_longo);
                maior = maior.max(ao_longo);
            }
        }
        assert!(
            menor.abs() < 1e-6,
            "os degraus não começam na ponta: {menor}"
        );
        assert!(
            (maior - comp).abs() < 1e-6,
            "os degraus não chegam à outra ponta: {maior} de {comp}"
        );
    }

    #[test]
    fn escada_reta_em_y_fica_na_faixa_do_eixo() {
        confere_degraus_na_faixa(
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(0.0, 2800.0),
            1000.0,
        );
    }

    #[test]
    fn escada_reta_na_diagonal_fica_na_faixa_do_eixo() {
        confere_degraus_na_faixa(
            PontoPlanta::novo(500.0, -300.0),
            PontoPlanta::novo(2500.0, 1700.0),
            900.0,
        );
    }
}

#[cfg(test)]
mod testes_patamar_na_malha {
    use modelo::{CaminhoDaEscada, Escada, Fase, Id, Nivel, PontoPlanta, TipoDeEscada};

    use super::malha_da_escada;

    /// I5: cada canto do contorno do patamar (o que o modelo devolve) aparece como vértice da
    /// malha 3D da escada. Em L e em U o patamar antigo perdia cantos, e no U saía sem área.
    fn confere_patamar_na_malha(caminho: CaminhoDaEscada, largura: f64) {
        let contorno = caminho
            .contorno_do_patamar(largura)
            .expect("o caminho tem patamar");
        let esc = Escada {
            nivel_saida: Id::<Nivel>::novo(),
            nivel_chegada: Id::<Nivel>::novo(),
            caminho,
            largura,
            degraus: 16,
            tipo: TipoDeEscada::Escada,
            fase: Fase::Existente,
            etiquetas: vec![],
        };
        let m = malha_da_escada(&esc, 0.0, 2800.0);
        let vertices: Vec<[f64; 3]> = (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .collect();
        for q in &contorno {
            assert!(
                vertices
                    .iter()
                    .any(|v| (v[0] - q.x).hypot(v[1] - q.y) < 1e-6),
                "falta o canto {q:?} do patamar na malha 3D"
            );
        }
    }

    #[test]
    fn patamar_em_l_com_patamar_maior_que_a_largura_esta_na_malha() {
        confere_patamar_na_malha(
            CaminhoDaEscada::EmL {
                inicio: PontoPlanta::novo(0.0, 0.0),
                canto: PontoPlanta::novo(3000.0, 0.0),
                fim: PontoPlanta::novo(3000.0, 3000.0),
                patamar: 1500.0,
            },
            1000.0,
        );
    }

    #[test]
    fn patamar_em_l_com_patamar_menor_que_a_largura_esta_na_malha() {
        confere_patamar_na_malha(
            CaminhoDaEscada::EmL {
                inicio: PontoPlanta::novo(0.0, 0.0),
                canto: PontoPlanta::novo(3000.0, 0.0),
                fim: PontoPlanta::novo(3000.0, 3000.0),
                patamar: 600.0,
            },
            1000.0,
        );
    }

    #[test]
    fn patamar_em_u_esta_na_malha() {
        confere_patamar_na_malha(
            CaminhoDaEscada::EmU {
                inicio: PontoPlanta::novo(0.0, 0.0),
                canto1: PontoPlanta::novo(0.0, 3000.0),
                canto2: PontoPlanta::novo(2000.0, 3000.0),
                fim: PontoPlanta::novo(2000.0, 0.0),
                patamar: 1500.0,
            },
            1000.0,
        );
    }
}

#[cfg(test)]
mod testes_cobertura_reentrante {
    use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta, area_poligono};

    use super::triangular_poligono;

    /// L no sentido anti-horário, com o reentrante em (4000, 4000).
    const L: [(f64, f64); 6] = [
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 4_000.0),
        (4_000.0, 4_000.0),
        (4_000.0, 10_000.0),
        (0.0, 10_000.0),
    ];

    /// Uma água na aresta `i` do L, com beiral de 600 mm e caimento de 30%.
    fn cobertura_com_agua_na_aresta(i: usize) -> Cobertura {
        let contorno: Vec<PontoPlanta> = L.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect();
        Cobertura {
            nivel: Id::<Nivel>::novo(),
            contorno,
            aguas: vec![Agua {
                aresta_baixa: (i, (i + 1) % 6),
                caimento: Some(30.0),
            }],
            beiral: 600.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        }
    }

    /// Confere que a triangulação da região da água `indice` cobre a região: a soma das áreas dos
    /// triângulos é a área da região.
    fn confere_triangulacao_da_regiao(cob: &Cobertura, indice: usize, rotulo: &str) {
        let regiao = cob.regiao_da_agua(indice).expect("região");
        let tris = triangular_poligono(&regiao);
        assert_eq!(tris.len(), regiao.len() - 2, "{rotulo}: triângulos");
        let soma: f64 = tris
            .iter()
            .map(|&(a, b, c)| {
                let (p, q, r) = (regiao[a], regiao[b], regiao[c]);
                ((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)).abs() / 2.0
            })
            .sum();
        let area = area_poligono(&regiao);
        assert!(
            (soma - area).abs() <= 1e-6 * area,
            "{rotulo}: soma {soma} x área {area}"
        );
    }

    /// A triangulação da região do L (com o beiral) cobre a região, com a água na aresta de baixo. As
    /// outras duas arestas do L cortam o contorno (S6): o telhado sai plano, sem região a triangular.
    #[test]
    fn triangulacao_do_l_com_beiral_soma_a_area_da_regiao() {
        confere_triangulacao_da_regiao(&cobertura_com_agua_na_aresta(0), 0, "aresta 0");
    }

    /// Beira curta entre duas empenas que convergem para fora (hexágono convexo, com a água de baixo e
    /// a de cima, de 1000 mm). O contorno afastado sai pela interseção de semiplanos, e a região de
    /// cada água cobre a sua parte dessa área.
    #[test]
    fn triangulacao_do_hexagono_com_beira_curta_soma_a_area_da_regiao() {
        let vertices: [(f64, f64); 6] = [
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 1_500.0),
            (5_500.0, 6_000.0),
            (4_500.0, 6_000.0),
            (0.0, 1_500.0),
        ];
        let cob = Cobertura {
            nivel: Id::<Nivel>::novo(),
            contorno: vertices
                .iter()
                .map(|&(x, y)| PontoPlanta::novo(x, y))
                .collect(),
            aguas: vec![
                Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                },
                Agua {
                    aresta_baixa: (3, 4),
                    caimento: Some(30.0),
                },
            ],
            beiral: 600.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        };
        confere_triangulacao_da_regiao(&cob, 0, "água de baixo");
        confere_triangulacao_da_regiao(&cob, 1, "água de cima");
    }
}

#[cfg(test)]
mod testes_escada_resolvida_3d {
    use modelo::{CaminhoDaEscada, Escada, Fase, Id, Nivel, PontoPlanta, TipoDeEscada};

    use super::malha_da_escada;

    /// L de 3000 + 3000 com patamar de 1000, 18 espelhos e 2880 de desnível (espelho de 160).
    /// Cada lance útil tem 2500 mm e 8 pisos de 312,5 mm. O patamar fica em 1440 (9 espelhos).
    fn escada_em_l(tipo: TipoDeEscada) -> Escada {
        Escada {
            nivel_saida: Id::<Nivel>::novo(),
            nivel_chegada: Id::<Nivel>::novo(),
            caminho: CaminhoDaEscada::EmL {
                inicio: PontoPlanta::novo(0.0, 0.0),
                canto: PontoPlanta::novo(3000.0, 0.0),
                fim: PontoPlanta::novo(3000.0, 3000.0),
                patamar: 1000.0,
            },
            largura: 1000.0,
            degraus: 18,
            tipo,
            fase: Fase::Existente,
            etiquetas: vec![],
        }
    }

    fn vertices(m: &crate::cena::MalhaMundo) -> Vec<[f64; 3]> {
        (0..m.triangulos.len())
            .flat_map(|ti| m.vertices_do_triangulo(ti))
            .collect()
    }

    fn tem(vs: &[[f64; 3]], x: f64, y: f64, z: f64) -> bool {
        vs.iter()
            .any(|v| (v[0] - x).abs() < 1e-6 && (v[1] - y).abs() < 1e-6 && (v[2] - z).abs() < 1e-6)
    }

    /// Os degraus de cada lance saem do próprio piso (312,5 mm) e do próprio topo (espelho de 160),
    /// e não do piso de n - 1 (que daria 294,1 mm e 1600 de topo em tudo).
    #[test]
    fn degraus_de_cada_lance_seguem_os_pisos_e_os_topos_do_lance() {
        let m = malha_da_escada(&escada_em_l(TipoDeEscada::Escada), 0.0, 2880.0);
        let vs = vertices(&m);
        for j in 0..8 {
            let z = 160.0 * f64::from(j + 1);
            let x = 312.5 * f64::from(j + 1);
            assert!(
                tem(&vs, x, 500.0, z),
                "lance 1, degrau {j}: falta a quina ({x}, 500, {z})"
            );
        }
        for j in 0..8 {
            let z = 1440.0 + 160.0 * f64::from(j + 1);
            let y = 500.0 + 312.5 * f64::from(j + 1);
            assert!(
                tem(&vs, 3500.0, y, z) || tem(&vs, 2500.0, y, z),
                "lance 2, degrau {j}: falta a quina em y {y} e z {z}"
            );
        }
    }

    /// O patamar é uma laje de 150 mm que vai de 1290 a 1440, nos cantos do contorno dele.
    #[test]
    fn patamar_fica_na_cota_do_nono_espelho_com_a_espessura_do_3d() {
        let esc = escada_em_l(TipoDeEscada::Escada);
        let contorno = esc.caminho.contorno_do_patamar(1000.0).expect("patamar");
        let m = malha_da_escada(&esc, 0.0, 2880.0);
        let vs = vertices(&m);
        for q in &contorno {
            assert!(
                tem(&vs, q.x, q.y, 1440.0),
                "falta a quina de cima do patamar em {q:?}"
            );
            assert!(
                tem(&vs, q.x, q.y, 1290.0),
                "falta a quina de baixo do patamar em {q:?}"
            );
        }
    }

    /// Rampa em L: cada lance sobe do próprio z (0 a 1440 e 1440 a 2880), com o patamar plano em 1440.
    #[test]
    fn rampa_em_l_sobe_nos_lances_com_patamar_plano_em_1440() {
        let m = malha_da_escada(&escada_em_l(TipoDeEscada::Rampa), 0.0, 2880.0);
        let vs = vertices(&m);
        assert!(tem(&vs, 2500.0, 500.0, 1440.0) || tem(&vs, 2500.0, -500.0, 1440.0));
        assert!(tem(&vs, 2500.0, 3000.0, 2880.0) || tem(&vs, 3500.0, 3000.0, 2880.0));
        assert!(tem(&vs, 2500.0, 500.0, 1440.0) || tem(&vs, 3500.0, 500.0, 1440.0));
    }
}

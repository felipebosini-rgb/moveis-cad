//! Caixas esperadas, calculadas a partir do **nosso modelo** (não a partir do IFC escrito), com
//! as regras de geometria do exportador: paredes pelo eixo e pela faixa do lado de referência;
//! aberturas (vazio e folha) no trecho e na altura da parede; cômodos pelo contorno e pé-direito;
//! pisos e forros pela espessura e pela altura; chapas (corpo único ou partes) pelas
//! transformações do móvel e da chapa. Casar com o arquivo é por GlobalId.

use std::collections::BTreeMap;

use ifc::{ModoMoveis, PerfilIfc, guid_ifc, step::guid_derivado};
use modelo::{LadoReferencia, Projeto, TOLERANCIA_POLIGONO, Transformacao};

/// Uma caixa esperada (mm), com o tipo IFC e o GlobalId do elemento.
#[derive(Debug, Clone, PartialEq)]
pub struct Esperado {
    pub tipo: &'static str,
    pub global_id: String,
    pub minimo: [f64; 3],
    pub maximo: [f64; 3],
}

/// Acumula uma caixa a partir de pontos.
#[derive(Default, Clone, Copy)]
struct Acumulada {
    minimo: Option<[f64; 3]>,
    maximo: Option<[f64; 3]>,
}

impl Acumulada {
    fn com(&mut self, p: [f64; 3]) {
        let mn = self.minimo.get_or_insert(p);
        for i in 0..3 {
            mn[i] = mn[i].min(p[i]);
        }
        let mx = self.maximo.get_or_insert(p);
        for i in 0..3 {
            mx[i] = mx[i].max(p[i]);
        }
    }

    fn caixa(&self) -> Option<([f64; 3], [f64; 3])> {
        Some((self.minimo?, self.maximo?))
    }
}

/// Faixa (distâncias assinadas ao eixo, ao longo da normal à esquerda) do lado de referência.
fn faixa(lado: LadoReferencia, espessura: f64) -> (f64, f64) {
    match lado {
        LadoReferencia::Centro => (-espessura / 2.0, espessura / 2.0),
        LadoReferencia::Esquerdo => (-espessura, 0.0),
        LadoReferencia::Direito => (0.0, espessura),
    }
}

/// Aplica uma transformação do modelo a um ponto: `rotacao * p + translacao`.
fn aplica(t: &Transformacao, p: [f64; 3]) -> [f64; 3] {
    let r = t.rotacao;
    [
        t.translacao[0] + r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2],
        t.translacao[1] + r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2],
        t.translacao[2] + r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2],
    ]
}

fn caixa_de_cubo(origem: [f64; 3], dx: f64, dy: f64, dz: f64) -> Acumulada {
    let mut a = Acumulada::default();
    for x in [0.0, dx] {
        for y in [0.0, dy] {
            for z in [0.0, dz] {
                a.com([origem[0] + x, origem[1] + y, origem[2] + z]);
            }
        }
    }
    a
}

/// Os elementos com corpo que o exportador deve escrever, e quantos não têm corpo, por motivo.
pub fn esperados(
    projeto: &Projeto,
    perfil: &PerfilIfc,
) -> (Vec<Esperado>, BTreeMap<&'static str, usize>) {
    let tol = TOLERANCIA_POLIGONO;
    let mut saida = Vec::new();
    let mut sem_corpo: BTreeMap<&'static str, usize> = BTreeMap::new();
    let nivel_de = |nivel: Option<modelo::Id<modelo::Nivel>>| -> f64 {
        nivel
            .and_then(|n| projeto.obter(n))
            .map_or(0.0, |n| n.elevacao)
    };

    // Paredes e aberturas.
    let mut paredes_com_corpo = BTreeMap::new();
    for (id, p) in projeto.paredes().iter() {
        let ambiente = projeto.obter(p.ambiente);
        let nivel = nivel_de(ambiente.and_then(|a| a.nivel));
        let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
        let comprimento = dx.hypot(dy);
        if !(comprimento > tol && p.espessura > tol && p.altura > tol) {
            *sem_corpo.entry("parede sem corpo").or_default() += 1;
            continue;
        }
        let u = [dx / comprimento, dy / comprimento];
        let n = [-u[1], u[0]];
        let (f0, f1) = faixa(p.lado_referencia, p.espessura);
        let mut a = Acumulada::default();
        for x in [0.0, comprimento] {
            for y in [f0, f1] {
                for z in [0.0, p.altura] {
                    a.com([
                        p.inicio.x + x * u[0] + y * n[0],
                        p.inicio.y + x * u[1] + y * n[1],
                        nivel + z,
                    ]);
                }
            }
        }
        paredes_com_corpo.insert(id, (comprimento, f0, f1, p.altura, nivel));
        if perfil.incluir.paredes {
            let (mn, mx) = a.caixa().expect("parede com corpo");
            saida.push(Esperado {
                tipo: "IFCWALL",
                global_id: guid_ifc(*id.uuid().as_bytes()),
                minimo: mn,
                maximo: mx,
            });
        }
    }
    if perfil.incluir.paredes && perfil.incluir.aberturas {
        for (id, ab) in projeto.aberturas().iter() {
            let Some(&(comprimento, f0, f1, altura_parede, nivel)) =
                paredes_com_corpo.get(&ab.parede)
            else {
                continue;
            };
            let p = projeto.obter(ab.parede).expect("parede da abertura");
            let s0 = ab.posicao;
            let s1 = (ab.posicao + ab.largura).min(comprimento);
            if s1 <= s0 {
                *sem_corpo.entry("abertura sem trecho").or_default() += 1;
                continue;
            }
            let topo = (ab.peitoril + ab.altura).min(altura_parede);
            let alt = topo - ab.peitoril;
            if s1 - s0 <= tol || alt <= tol {
                *sem_corpo
                    .entry("abertura sem largura ou altura")
                    .or_default() += 1;
                continue;
            }
            // Os eixos da parede: u e n saem do próprio trecho (mesma conta de `esperados`).
            let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
            let u = [dx / comprimento, dy / comprimento];
            let n = [-u[1], u[0]];
            let ponto = |x: f64, y: f64, z: f64| -> [f64; 3] {
                [
                    p.inicio.x + x * u[0] + y * n[0],
                    p.inicio.y + x * u[1] + y * n[1],
                    nivel + z,
                ]
            };
            // Vazio: a faixa inteira da parede.
            let mut vazio = Acumulada::default();
            for x in [s0, s1] {
                for y in [f0, f1] {
                    for z in [ab.peitoril, topo] {
                        vazio.com(ponto(x, y, z));
                    }
                }
            }
            let (mn, mx) = vazio.caixa().expect("vazio");
            // Vão sem folha: o vazio leva o GlobalId da própria abertura (o Id dela).
            let guid_do_vazio = match ab.tipo {
                modelo::TipoAbertura::Vao => guid_ifc(*id.uuid().as_bytes()),
                _ => guid_derivado(*id.uuid().as_bytes(), "vazio"),
            };
            saida.push(Esperado {
                tipo: "IFCOPENINGELEMENT",
                global_id: guid_do_vazio,
                minimo: mn,
                maximo: mx,
            });
            let tipo = match ab.tipo {
                modelo::TipoAbertura::Porta => "IFCDOOR",
                modelo::TipoAbertura::Janela => "IFCWINDOW",
                modelo::TipoAbertura::Vao => continue,
            };
            // Folha: centrada na faixa, com a espessura da folha (ou a da parede, se for menor).
            let espessura = f1 - f0;
            let folha = perfil.espessura_da_folha_mm.min(espessura);
            let c = (f0 + f1) / 2.0;
            let mut fl = Acumulada::default();
            for x in [s0, s1] {
                for y in [c - folha / 2.0, c + folha / 2.0] {
                    for z in [ab.peitoril, topo] {
                        fl.com(ponto(x, y, z));
                    }
                }
            }
            let (mn, mx) = fl.caixa().expect("folha");
            saida.push(Esperado {
                tipo,
                global_id: guid_ifc(*id.uuid().as_bytes()),
                minimo: mn,
                maximo: mx,
            });
        }
    }

    // Cômodos (espaços): contorno, do nível até o pé-direito efetivo.
    if perfil.incluir.comodos {
        for (id, c) in projeto.comodos().iter() {
            let Some(pe) = projeto.pe_direito_efetivo(id) else {
                *sem_corpo.entry("cômodo sem pé-direito").or_default() += 1;
                continue;
            };
            if pe <= tol || c.contorno.len() < 3 {
                *sem_corpo
                    .entry("cômodo sem pé-direito ou contorno")
                    .or_default() += 1;
                continue;
            }
            let nivel = nivel_de(Some(c.nivel));
            let mut a = Acumulada::default();
            for p in &c.contorno {
                a.com([p.x, p.y, nivel]);
                a.com([p.x, p.y, nivel + pe]);
            }
            let (mn, mx) = a.caixa().expect("cômodo");
            saida.push(Esperado {
                tipo: "IFCSPACE",
                global_id: guid_ifc(*id.uuid().as_bytes()),
                minimo: mn,
                maximo: mx,
            });
        }
    }

    // Pisos (acabamento sobre o nível: de -espessura a 0) e forros (de altura a altura+espessura).
    if perfil.incluir.pisos {
        for (id, piso) in projeto.pisos().iter() {
            let Some(comodo) = projeto.obter(piso.comodo) else {
                continue;
            };
            let contorno = piso.contorno.as_deref().unwrap_or(&comodo.contorno);
            if piso.espessura <= tol || contorno.len() < 3 {
                *sem_corpo.entry("piso sem espessura").or_default() += 1;
                continue;
            }
            let nivel = nivel_de(Some(comodo.nivel));
            let mut a = Acumulada::default();
            for p in contorno {
                a.com([p.x, p.y, nivel - piso.espessura]);
                a.com([p.x, p.y, nivel]);
            }
            let (mn, mx) = a.caixa().expect("piso");
            saida.push(Esperado {
                tipo: "IFCCOVERING",
                global_id: guid_ifc(*id.uuid().as_bytes()),
                minimo: mn,
                maximo: mx,
            });
        }
    }
    if perfil.incluir.forros {
        for (id, forro) in projeto.forros().iter() {
            let Some(comodo) = projeto.obter(forro.comodo) else {
                continue;
            };
            let contorno = forro.contorno.as_deref().unwrap_or(&comodo.contorno);
            if forro.espessura <= tol || contorno.len() < 3 {
                // Forro de espessura zero: o exportador avisa (IF004) e grava sem corpo.
                *sem_corpo.entry("forro de espessura zero").or_default() += 1;
                continue;
            }
            let nivel = nivel_de(Some(comodo.nivel));
            let mut a = Acumulada::default();
            for p in contorno {
                a.com([p.x, p.y, nivel + forro.altura]);
                a.com([p.x, p.y, nivel + forro.altura + forro.espessura]);
            }
            let (mn, mx) = a.caixa().expect("forro");
            saida.push(Esperado {
                tipo: "IFCCOVERING",
                global_id: guid_ifc(*id.uuid().as_bytes()),
                minimo: mn,
                maximo: mx,
            });
        }
    }

    // Móveis e chapas: cada chapa é um IFCPLATE (partes) ou um sólido do corpo do móvel (corpo único).
    if perfil.incluir.moveis {
        for (id_movel, movel) in projeto.moveis().iter() {
            let Some(ambiente) = projeto.obter(movel.ambiente) else {
                continue;
            };
            let nivel = nivel_de(ambiente.nivel);
            let mut corpo = Acumulada::default();
            let mut escritas = 0usize;
            for (id_chapa, chapa) in projeto.chapas_do_movel(id_movel) {
                let (c, l, e) = (
                    chapa.comprimento.mm(),
                    chapa.largura.mm(),
                    chapa.espessura.mm(),
                );
                if c <= tol || l <= tol || e <= tol {
                    *sem_corpo.entry("chapa de medida zero").or_default() += 1;
                    continue;
                }
                escritas += 1;
                // Caixa da chapa no sistema do nível: o retângulo [0,c]x[0,l] e a espessura e.
                let mut a = Acumulada::default();
                for x in [0.0, c] {
                    for y in [0.0, l] {
                        for z in [0.0, e] {
                            let no_movel = aplica(&chapa.posicao, [x, y, z]);
                            let no_nivel = aplica(&movel.posicao, no_movel);
                            a.com([no_nivel[0], no_nivel[1], nivel + no_nivel[2]]);
                        }
                    }
                }
                let (mn, mx) = a.caixa().expect("chapa");
                match perfil.moveis {
                    ModoMoveis::Partes => {
                        saida.push(Esperado {
                            tipo: "IFCPLATE",
                            global_id: guid_ifc(*id_chapa.uuid().as_bytes()),
                            minimo: mn,
                            maximo: mx,
                        });
                    }
                    ModoMoveis::CorpoUnico => {
                        // Em corpo único, o sólido da chapa é o corpo do próprio móvel.
                        corpo.com(mn);
                        corpo.com(mx);
                    }
                }
            }
            if matches!(perfil.moveis, ModoMoveis::CorpoUnico) && escritas > 0 {
                let (mn, mx) = corpo.caixa().expect("corpo do móvel");
                saida.push(Esperado {
                    tipo: "IFCFURNITURE",
                    global_id: guid_ifc(*id_movel.uuid().as_bytes()),
                    minimo: mn,
                    maximo: mx,
                });
            }
        }
    }
    (saida, sem_corpo)
}

//! Leitura dos arquivos de materiais (`.mtl`) que o OBJ referencia com `mtllib`.
//!
//! Só interessa o que o importador usa: cor difusa (`Kd`), transparência (`d` e `Tr`) e
//! o mapa da cor difusa (`map_Kd`, com as opções que mudam o significado das
//! coordenadas de textura). O resto é ignorado. Linhas mal formadas são puladas e
//! contadas, para o leitor avisar o usuário.

use super::linhas::{Linhas, aparar, tokens};
use std::collections::HashMap;

/// O que o MTL diz de um material.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct DefMaterial {
    /// Cor difusa (RGB, 0 a 1); `[1, 1, 1]` se o MTL não diz.
    pub cor: [f64; 3],
    /// Opacidade (0 a 1); 1 se o MTL não diz.
    pub alfa: f64,
    /// Arquivo da textura de cor difusa, como escrito no MTL.
    pub textura: Option<String>,
    /// A textura mantém a direção de U (escala igual e positiva nos dois eixos); se
    /// não, as coordenadas de textura não servem para deduzir o veio.
    pub u_confiavel: bool,
}

impl Default for DefMaterial {
    fn default() -> Self {
        Self {
            cor: [1.0, 1.0, 1.0],
            alfa: 1.0,
            textura: None,
            u_confiavel: true,
        }
    }
}

/// O conteúdo lido de um MTL.
#[derive(Debug, Default)]
pub(super) struct Mtl {
    /// Materiais por nome (se o nome se repete, vale o primeiro).
    pub materiais: HashMap<String, DefMaterial>,
    /// Quantas linhas mal formadas foram puladas.
    pub ignoradas: usize,
}

/// Lê um MTL. Nunca falha: o que não se entende é pulado.
pub(super) fn ler_mtl(bytes: &[u8]) -> Mtl {
    let mut mtl = Mtl::default();
    let mut atual: Option<(String, DefMaterial)> = None;
    for (_, linha) in Linhas::novas(bytes) {
        let linha = aparar(&linha);
        if linha.first() == Some(&b'#') {
            continue;
        }
        let fim = linha
            .iter()
            .position(|b| b.is_ascii_whitespace())
            .unwrap_or(linha.len());
        let (diretiva, resto) = linha.split_at(fim);
        let resto = aparar(resto);
        if diretiva.eq_ignore_ascii_case(b"newmtl") {
            guardar(&mut mtl, atual.take());
            let nome = String::from_utf8_lossy(resto).into_owned();
            if nome.is_empty() {
                mtl.ignoradas += 1;
            } else {
                atual = Some((nome, DefMaterial::default()));
            }
            continue;
        }
        let Some((_, def)) = atual.as_mut() else {
            continue;
        };
        let valido = if diretiva.eq_ignore_ascii_case(b"kd") {
            ler_kd(resto, def)
        } else if diretiva.eq_ignore_ascii_case(b"d") {
            let valor = ultimo_numero(resto);
            if let Some(v) = valor {
                def.alfa = v.clamp(0.0, 1.0);
            }
            valor.is_some()
        } else if diretiva.eq_ignore_ascii_case(b"tr") {
            let valor = ultimo_numero(resto);
            if let Some(v) = valor {
                def.alfa = (1.0 - v).clamp(0.0, 1.0);
            }
            valor.is_some()
        } else if diretiva.eq_ignore_ascii_case(b"map_kd") {
            ler_mapa(&String::from_utf8_lossy(resto), def)
        } else {
            true
        };
        if !valido {
            mtl.ignoradas += 1;
        }
    }
    guardar(&mut mtl, atual);
    mtl
}

fn guardar(mtl: &mut Mtl, material: Option<(String, DefMaterial)>) {
    if let Some((nome, def)) = material {
        mtl.materiais.entry(nome).or_insert(def);
    }
}

fn numero(token: &[u8]) -> Option<f64> {
    let v: f64 = std::str::from_utf8(token).ok()?.parse().ok()?;
    v.is_finite().then_some(v)
}

/// O último número da linha (`d -halo 0.5` vale 0,5).
fn ultimo_numero(resto: &[u8]) -> Option<f64> {
    numero(tokens(resto).last()?)
}

/// `Kd r g b` (ou só `Kd v`, que vale cinza). Valores fora de 0 a 1 são cortados.
fn ler_kd(resto: &[u8], def: &mut DefMaterial) -> bool {
    let valores: Option<Vec<f64>> = tokens(resto).take(3).map(numero).collect();
    match valores.as_deref() {
        Some([v]) => def.cor = [v.clamp(0.0, 1.0); 3],
        Some([r, g, b]) => def.cor = [r, g, b].map(|v| v.clamp(0.0, 1.0)),
        _ => return false,
    }
    true
}

/// Quantos argumentos uma opção do `map_Kd` leva.
enum Argumentos {
    /// Sempre este tanto.
    Fixos(usize),
    /// De 1 a 3 números (`-o`, `-s`, `-t`: `u [v [w]]`).
    Numeros,
}

fn argumentos_da_opcao(opcao: &str) -> Option<Argumentos> {
    match opcao {
        "-blendu" | "-blendv" | "-cc" | "-clamp" | "-texres" | "-bm" | "-boost" | "-imfchan"
        | "-type" => Some(Argumentos::Fixos(1)),
        "-mm" => Some(Argumentos::Fixos(2)),
        "-o" | "-s" | "-t" => Some(Argumentos::Numeros),
        _ => None,
    }
}

/// `map_Kd [opções] arquivo`: o nome do arquivo é o que sobra depois das opções (pode ter
/// espaços). `-s` com U e V diferentes, ou não positivos, tira a confiança no U.
fn ler_mapa(resto: &str, def: &mut DefMaterial) -> bool {
    let mut texto = resto.trim();
    let mut confiavel = true;
    loop {
        let fim = texto.find(char::is_whitespace).unwrap_or(texto.len());
        let Some(argumentos) = argumentos_da_opcao(&texto[..fim]) else {
            break;
        };
        let opcao = &texto[..fim];
        texto = texto[fim..].trim_start();
        let mut valores: Vec<Option<f64>> = Vec::new();
        let maximo = match argumentos {
            Argumentos::Fixos(n) => n,
            Argumentos::Numeros => 3,
        };
        while valores.len() < maximo {
            let fim = texto.find(char::is_whitespace).unwrap_or(texto.len());
            if fim == 0 {
                break;
            }
            let valor = numero(&texto.as_bytes()[..fim]);
            // O primeiro argumento de `-o`, `-s` e `-t` sempre é consumido (mesmo
            // inválido); os demais só se forem números.
            if matches!(argumentos, Argumentos::Numeros) && valor.is_none() && !valores.is_empty() {
                break;
            }
            valores.push(valor);
            texto = texto[fim..].trim_start();
        }
        if opcao == "-s" {
            confiavel = match valores.as_slice() {
                [Some(u), rest @ ..] => {
                    let v = rest.first().copied().flatten().unwrap_or(1.0);
                    *u > 0.0 && v > 0.0 && (u - v).abs() <= 1e-9 * u.max(v)
                }
                _ => false,
            };
        }
    }
    if texto.is_empty() {
        return false;
    }
    def.textura = Some(texto.to_string());
    def.u_confiavel = confiavel;
    true
}

#[cfg(test)]
mod testes {
    use super::*;

    fn def(mtl: &str, nome: &str) -> DefMaterial {
        ler_mtl(mtl.as_bytes()).materiais[nome].clone()
    }

    #[test]
    fn le_cor_alfa_e_textura() {
        let d = def("newmtl A\nKd 0.1 0.2 0.3\nd 0.5\nmap_Kd a.png\n", "A");
        assert_eq!(d.cor, [0.1, 0.2, 0.3]);
        assert_eq!(d.alfa, 0.5);
        assert_eq!(d.textura.as_deref(), Some("a.png"));
        assert!(d.u_confiavel);
    }

    #[test]
    fn o_primeiro_material_com_o_mesmo_nome_vale() {
        let mtl = ler_mtl(b"newmtl A\nKd 1 0 0\nnewmtl A\nKd 0 1 0\n");
        assert_eq!(mtl.materiais["A"].cor, [1.0, 0.0, 0.0]);
        assert_eq!(mtl.materiais.len(), 1);
    }

    #[test]
    fn nome_do_material_pode_ter_espacos_e_comandos_antes_do_newmtl_sao_ignorados() {
        let mtl = ler_mtl(b"Kd 0 0 1\nnewmtl Madeira clara\nKd 1 1 1\n");
        assert!(mtl.materiais.contains_key("Madeira clara"));
        assert_eq!(mtl.ignoradas, 0);
    }

    #[test]
    fn kd_com_um_valor_e_cinza_e_valores_sao_cortados() {
        assert_eq!(def("newmtl A\nKd 0.5\n", "A").cor, [0.5; 3]);
        assert_eq!(def("newmtl A\nKd 2 -1 0.5\n", "A").cor, [1.0, 0.0, 0.5]);
    }

    #[test]
    fn linhas_mal_formadas_sao_contadas() {
        let mtl = ler_mtl(b"newmtl A\nKd x\nKd 1 2\nd\nmap_Kd\nmap_Kd -s 1 1\nnewmtl\n");
        assert_eq!(mtl.ignoradas, 6);
    }

    #[test]
    fn escala_da_textura() {
        assert!(def("newmtl A\nmap_Kd -s 2 2 2 a.png\n", "A").u_confiavel);
        assert!(def("newmtl A\nmap_Kd -s 1 a.png\n", "A").u_confiavel);
        assert!(!def("newmtl A\nmap_Kd -s 2 a.png\n", "A").u_confiavel);
        assert!(!def("newmtl A\nmap_Kd -s 1 2 1 a.png\n", "A").u_confiavel);
        assert!(!def("newmtl A\nmap_Kd -s -1 -1 a.png\n", "A").u_confiavel);
        assert!(!def("newmtl A\nmap_Kd -s x a.png\n", "A").u_confiavel);
        // Só o -s conta: -o e -t movem a textura sem virar o U.
        assert!(def("newmtl A\nmap_Kd -o 0.3 0.3 -t 1 1 a.png\n", "A").u_confiavel);
    }

    #[test]
    fn nome_de_textura_numerico_depois_de_opcao_fixa() {
        let d = def("newmtl A\nmap_Kd -clamp on 12.png\n", "A");
        assert_eq!(d.textura.as_deref(), Some("12.png"));
    }
}

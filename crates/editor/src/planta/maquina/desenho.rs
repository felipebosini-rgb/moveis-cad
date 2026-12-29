//! Os comandos de desenho: linha, polilinha, círculo, arco, retângulo, cota e hachura.

use cad2d::comandos::desenho::PontoDaCota;
use cad2d::comandos::{Comando, NomeDoComando, Pedido, TipoDePedido, numero_em_texto};
use modelo::Ponto2D;

use super::{
    Acao, ContextoDaMaquina, Destino, Evento, Maquina, ModoDePedido, Pergunta, Saida, Segmento,
    dist, segmentos_do_circulo,
};

type T = TipoDePedido;

impl Maquina {
    /// O pedido de um comando do `cad2d`.
    pub(super) fn pergunta_cad(&self, n: NomeDoComando, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        use NomeDoComando as N;
        match n {
            N::Linha => self.pergunta_linha(),
            N::Polilinha => self.pergunta_polilinha(),
            N::Circulo => self.pergunta_circulo(ctx),
            N::Arco => self.pergunta_arco(),
            N::Retangulo => self.pergunta_retangulo(),
            N::CotaLinear | N::CotaAlinhada => self.pergunta_cota(n),
            N::Hachura => self.pergunta_hachura(),
            N::Copiar | N::Girar | N::Escalar => self.pergunta_copiar_girar_escalar(n, ctx),
            N::Deslocar => self.pergunta_deslocar(ctx),
            N::Aparar | N::Estender => self.pergunta_aparar(n, ctx),
            N::Concordar | N::Chanfrar => self.pergunta_concordar(n, ctx),
            N::Quebrar => self.pergunta_quebrar(),
            N::Alongar => self.pergunta_alongar(),
            N::IgualarPropriedades => self.pergunta_igualar(),
            _ => self.pergunta_linear(n, ctx),
        }
    }

    /// Um evento de um comando do `cad2d`.
    pub(super) fn avancar_cad(
        &mut self,
        n: NomeDoComando,
        ev: Evento,
        ctx: &ContextoDaMaquina<'_>,
    ) -> Saida {
        use NomeDoComando as N;
        match n {
            N::Linha => self.avancar_linha(ev),
            N::Polilinha => self.avancar_polilinha(ev),
            N::Circulo => self.avancar_circulo(ev, ctx),
            N::Arco => self.avancar_arco(ev),
            N::Retangulo => self.avancar_retangulo(ev, ctx),
            N::CotaLinear | N::CotaAlinhada => self.avancar_cota(n, ev, ctx),
            N::Hachura => self.avancar_hachura(ev),
            N::Copiar => self.avancar_copiar(ev, ctx),
            N::Girar | N::Escalar => self.avancar_girar_ou_escalar(n, ev, ctx),
            N::Deslocar => self.avancar_deslocar(ev, ctx),
            N::Aparar | N::Estender => self.avancar_aparar(n, ev, ctx),
            N::Concordar | N::Chanfrar => self.avancar_concordar(n, ev, ctx),
            N::Quebrar => self.avancar_quebrar(ev),
            N::Alongar => self.avancar_alongar(ev),
            N::IgualarPropriedades => self.avancar_igualar(ev),
            N::Mover | N::Esticar => self.avancar_mover_ou_esticar(n, ev, ctx),
            _ => self.avancar_linear(n, ev, ctx),
        }
    }

    /// O rastro de cada comando, do último ponto ao cursor.
    pub(super) fn previa_cad(&self, cursor: Ponto2D) -> Vec<Segmento> {
        use NomeDoComando as N;
        match self.verbo {
            super::Verbo::Parede | super::Verbo::Abertura => self.previa_construcao(cursor),
            super::Verbo::Ligar => self.previa_ligar(cursor),
            super::Verbo::Cad(N::Linha) => {
                let mut v: Vec<Segmento> = self.pts.windows(2).map(|w| (w[0], w[1])).collect();
                if let Some(u) = self.pts.last() {
                    v.push((*u, cursor));
                }
                v
            }
            super::Verbo::Cad(N::Polilinha) => {
                let mut v: Vec<Segmento> =
                    self.vertices.windows(2).map(|w| (w[0].0, w[1].0)).collect();
                if let Some((u, _)) = self.vertices.last() {
                    v.push((*u, cursor));
                }
                v
            }
            super::Verbo::Cad(N::Circulo) if self.variante == 0 && self.etapa == 1 => {
                match self.pts.first() {
                    Some(c) => {
                        let mut v = segmentos_do_circulo(*c, dist(*c, cursor));
                        v.push((*c, cursor));
                        v
                    }
                    None => Vec::new(),
                }
            }
            super::Verbo::Cad(N::Retangulo) if self.etapa >= 1 && self.sub.is_none() => {
                match self.pts.first() {
                    Some(a) => {
                        let (b, c) = (Ponto2D::novo(cursor.x, a.y), Ponto2D::novo(a.x, cursor.y));
                        vec![(*a, b), (b, cursor), (cursor, c), (c, *a)]
                    }
                    None => Vec::new(),
                }
            }
            _ => match self.pts.last() {
                Some(u) if self.sub.is_none() => vec![(*u, cursor)],
                _ => Vec::new(),
            },
        }
    }

    // ------------------------------------------------------------------ LINHA

    fn pergunta_linha(&self) -> Pergunta {
        if self.pts.is_empty() {
            return Pergunta::nova(
                Pedido::novo(T::Ponto, "Primeiro ponto"),
                ModoDePedido::Ponto { base: None },
            );
        }
        let ops: &[&'static str] = if self.pts.len() >= 3 {
            &["Fechar", "Desfazer"]
        } else {
            &["Desfazer"]
        };
        Pergunta::nova(
            Pedido::novo(T::Ponto, "Próximo ponto").com_opcoes(ops),
            ModoDePedido::Ponto {
                base: self.pts.last().copied(),
            },
        )
    }

    fn avancar_linha(&mut self, ev: Evento) -> Saida {
        match ev {
            Evento::Ponto { ponto, .. } => {
                if self.pts.last().is_some_and(|u| dist(*u, ponto) <= 0.0) {
                    return Saida::aviso(
                        "Ponto igual ao anterior: o segmento teria comprimento zero.",
                    );
                }
                self.pts.push(ponto);
                Saida::continua()
            }
            Evento::Opcao(i) => {
                let rotulo = self.pergunta_linha().pedido.opcoes.get(i).map(|o| o.rotulo);
                match rotulo {
                    Some("Desfazer") => {
                        if self.pts.len() > 1 {
                            self.pts.pop();
                            Saida::continua()
                        } else {
                            Saida::aviso("Não há segmento para desfazer.")
                        }
                    }
                    Some("Fechar") => {
                        let primeiro = self.pts[0];
                        self.pts.push(primeiro);
                        self.terminar_linha()
                    }
                    _ => Saida::continua(),
                }
            }
            Evento::Enter => self.terminar_linha(),
            _ => Saida::aviso("Marque um ponto."),
        }
    }

    fn terminar_linha(&mut self) -> Saida {
        let comandos: Vec<Comando> = self
            .pts
            .windows(2)
            .map(|w| Comando::Linha { a: w[0], b: w[1] })
            .collect();
        if comandos.is_empty() {
            return Saida::terminar();
        }
        Saida::terminar_com(Acao::Executar {
            nome: "Linha",
            comandos,
        })
    }

    // ------------------------------------------------------------------ POLILINHA

    fn pergunta_polilinha(&self) -> Pergunta {
        if self.vertices.is_empty() {
            return Pergunta::nova(
                Pedido::novo(T::Ponto, "Ponto inicial"),
                ModoDePedido::Ponto { base: None },
            );
        }
        let mut ops: Vec<&'static str> = vec![if self.marcas.arco { "Linha" } else { "Arco" }];
        if self.vertices.len() >= 3 {
            ops.push("Fechar");
        }
        ops.push("Desfazer");
        let texto = if self.marcas.arco {
            "Ponto final do arco"
        } else {
            "Próximo ponto"
        };
        Pergunta::nova(
            Pedido::novo(T::Ponto, texto).com_opcoes(&ops),
            ModoDePedido::Ponto {
                base: self.vertices.last().map(|v| v.0),
            },
        )
    }

    fn avancar_polilinha(&mut self, ev: Evento) -> Saida {
        match ev {
            Evento::Ponto { ponto, .. } => {
                let Some(&(ultimo, _)) = self.vertices.last() else {
                    self.vertices.push((ponto, 0.0));
                    return Saida::continua();
                };
                if dist(ultimo, ponto) <= 0.0 {
                    return Saida::aviso("Ponto igual ao anterior.");
                }
                let corda = (ponto.y - ultimo.y).atan2(ponto.x - ultimo.x);
                if self.marcas.arco {
                    // Arco tangente ao segmento anterior (ou ao eixo X, no primeiro): o ângulo entre a
                    // tangente e a corda é metade do ângulo central, e o bojo é tan(central / 4).
                    let t0 = self.tangente.unwrap_or(0.0);
                    let mut alfa = corda - t0;
                    while alfa > std::f64::consts::PI {
                        alfa -= std::f64::consts::TAU;
                    }
                    while alfa <= -std::f64::consts::PI {
                        alfa += std::f64::consts::TAU;
                    }
                    if alfa.abs() > 179.0_f64.to_radians() {
                        return Saida::aviso(
                            "O arco tangente não existe para esse ponto (volta sobre o segmento anterior).",
                        );
                    }
                    if let Some(u) = self.vertices.last_mut() {
                        u.1 = (alfa / 2.0).tan();
                    }
                    self.tangente = Some(corda + alfa);
                } else {
                    self.tangente = Some(corda);
                }
                self.vertices.push((ponto, 0.0));
                Saida::continua()
            }
            Evento::Opcao(i) => {
                let rotulo = self
                    .pergunta_polilinha()
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo);
                match rotulo {
                    Some("Arco") => {
                        self.marcas.arco = true;
                        Saida::continua()
                    }
                    Some("Linha") => {
                        self.marcas.arco = false;
                        Saida::continua()
                    }
                    Some("Desfazer") => {
                        if self.vertices.pop().is_none() {
                            return Saida::aviso("Não há vértice para desfazer.");
                        }
                        if let Some(u) = self.vertices.last_mut() {
                            u.1 = 0.0;
                        }
                        // A tangente passa a ser a do segmento que sobrou.
                        self.tangente = match self.vertices.as_slice() {
                            [.., (a, _), (b, _)] => Some((b.y - a.y).atan2(b.x - a.x)),
                            _ => None,
                        };
                        Saida::continua()
                    }
                    Some("Fechar") => self.terminar_polilinha(true),
                    _ => Saida::continua(),
                }
            }
            Evento::Enter => self.terminar_polilinha(false),
            _ => Saida::aviso("Marque um ponto."),
        }
    }

    fn terminar_polilinha(&mut self, fechada: bool) -> Saida {
        if self.vertices.len() < 2 {
            return Saida::terminar();
        }
        Saida::terminar_com(Acao::Executar {
            nome: "Polilinha",
            comandos: vec![Comando::Polilinha {
                vertices: std::mem::take(&mut self.vertices),
                fechada,
            }],
        })
    }

    // ------------------------------------------------------------------ CÍRCULO

    /// `variante`: 0 centro e raio; 1 três pontos; 2 dois pontos.
    fn pergunta_circulo(&self, ctx: &ContextoDaMaquina<'_>) -> Pergunta {
        match (self.variante, self.etapa) {
            (0, 0) => Pergunta::nova(
                Pedido::novo(T::Ponto, "Centro do círculo").com_opcoes(&["3P", "2P"]),
                ModoDePedido::Ponto { base: None },
            ),
            (0, _) => Pergunta::nova(
                Pedido::novo(T::Distancia, "Raio do círculo")
                    .com_opcoes(&["Diâmetro"])
                    .com_valor(numero_em_texto(ctx.memoria.raio_do_circulo)),
                ModoDePedido::Distancia {
                    base: self.pts.first().copied(),
                },
            ),
            (1, k) => Pergunta::nova(
                Pedido::novo(
                    T::Ponto,
                    [
                        "Primeiro ponto do círculo",
                        "Segundo ponto do círculo",
                        "Terceiro ponto do círculo",
                    ][k.min(2)],
                ),
                ModoDePedido::Ponto {
                    base: self.pts.last().copied(),
                },
            ),
            (_, k) => Pergunta::nova(
                Pedido::novo(
                    T::Ponto,
                    [
                        "Primeira extremidade do diâmetro",
                        "Segunda extremidade do diâmetro",
                    ][k.min(1)],
                ),
                ModoDePedido::Ponto {
                    base: self.pts.last().copied(),
                },
            ),
        }
    }

    fn avancar_circulo(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        let pergunta = self.pergunta_circulo(ctx);
        match (self.variante, self.etapa, ev) {
            (0, 0, Evento::Ponto { ponto, .. }) => {
                self.pts.push(ponto);
                self.etapa = 1;
                Saida::continua()
            }
            (0, 0, Evento::Opcao(i)) => {
                match pergunta.pedido.opcoes.get(i).map(|o| o.rotulo) {
                    Some("3P") => self.variante = 1,
                    Some("2P") => self.variante = 2,
                    _ => {}
                }
                Saida::continua()
            }
            (0, 1, Evento::Numero(r)) => self.finalizar_circulo(r),
            (0, 1, Evento::Enter) => self.finalizar_circulo(ctx.memoria.raio_do_circulo),
            (0, 1, Evento::Opcao(_)) => self.perguntar(
                Destino::DiametroDoCirculo,
                Pergunta::nova(
                    Pedido::novo(T::Distancia, "Diâmetro do círculo")
                        .com_valor(numero_em_texto(ctx.memoria.raio_do_circulo * 2.0)),
                    ModoDePedido::Distancia {
                        base: self.pts.first().copied(),
                    },
                ),
            ),
            (0, 1, Evento::Ponto { ponto, .. }) => {
                let c = self.pts[0];
                self.finalizar_circulo(dist(c, ponto))
            }
            (v @ (1 | 2), _, Evento::Ponto { ponto, .. }) => {
                if self.pts.iter().any(|p| dist(*p, ponto) <= 0.0) {
                    return Saida::aviso("Ponto repetido: marque um ponto diferente.");
                }
                self.pts.push(ponto);
                let precisa = if v == 1 { 3 } else { 2 };
                if self.pts.len() < precisa {
                    self.etapa += 1;
                    return Saida::continua();
                }
                let c = if v == 1 {
                    Comando::Circulo3P {
                        a: self.pts[0],
                        b: self.pts[1],
                        c: self.pts[2],
                    }
                } else {
                    Comando::Circulo2P {
                        a: self.pts[0],
                        b: self.pts[1],
                    }
                };
                Saida::terminar_com(Acao::Executar {
                    nome: "Círculo",
                    comandos: vec![c],
                })
            }
            _ => Saida::aviso("Marque um ponto ou digite o raio."),
        }
    }

    pub(super) fn finalizar_circulo(&mut self, raio: f64) -> Saida {
        let Some(&centro) = self.pts.first() else {
            return Saida::cancelar();
        };
        Saida::terminar_com(Acao::Executar {
            nome: "Círculo",
            comandos: vec![Comando::CirculoCentroRaio { centro, raio }],
        })
    }

    // ------------------------------------------------------------------ ARCO

    /// `variante`: 0 três pontos; 1 centro, início, fim; 2 início, centro, fim.
    fn pergunta_arco(&self) -> Pergunta {
        let (texto, ops): (&'static str, &[&'static str]) = match (self.variante, self.etapa) {
            (0, 0) => ("Primeiro ponto do arco", &["Centro"]),
            (0, 1) => ("Segundo ponto do arco", &["Centro"]),
            (0, _) => ("Ponto final do arco", &[]),
            (1, 0) => ("Centro do arco", &[]),
            (1, 1) => ("Ponto inicial do arco", &[]),
            (2, 1) => ("Centro do arco", &[]),
            (_, _) => ("Ponto final do arco", &[]),
        };
        Pergunta::nova(
            Pedido::novo(T::Ponto, texto).com_opcoes(ops),
            ModoDePedido::Ponto {
                base: self.pts.last().copied(),
            },
        )
    }

    fn avancar_arco(&mut self, ev: Evento) -> Saida {
        match ev {
            Evento::Opcao(_) if self.variante == 0 && self.etapa == 0 => {
                self.variante = 1;
                Saida::continua()
            }
            Evento::Opcao(_) if self.variante == 0 && self.etapa == 1 => {
                self.variante = 2;
                Saida::continua()
            }
            Evento::Ponto { ponto, .. } => {
                if self.pts.iter().any(|p| dist(*p, ponto) <= 0.0) {
                    return Saida::aviso("Ponto repetido: marque um ponto diferente.");
                }
                self.pts.push(ponto);
                if self.pts.len() < 3 {
                    self.etapa += 1;
                    return Saida::continua();
                }
                let (a, b, c) = (self.pts[0], self.pts[1], self.pts[2]);
                let cmd = match self.variante {
                    0 => Comando::Arco3P { a, m: b, b: c },
                    1 => Comando::ArcoCentroInicioFim {
                        centro: a,
                        inicio: b,
                        fim: c,
                    },
                    _ => Comando::ArcoCentroInicioFim {
                        centro: b,
                        inicio: a,
                        fim: c,
                    },
                };
                Saida::terminar_com(Acao::Executar {
                    nome: "Arco",
                    comandos: vec![cmd],
                })
            }
            _ => Saida::aviso("Marque um ponto."),
        }
    }

    // ------------------------------------------------------------------ RETÂNGULO

    fn pergunta_retangulo(&self) -> Pergunta {
        match self.etapa {
            0 => Pergunta::nova(
                Pedido::novo(T::Ponto, "Primeiro canto").com_opcoes(&["Concordância"]),
                ModoDePedido::Ponto { base: None },
            ),
            1 => Pergunta::nova(
                Pedido::novo(T::Ponto, "Outro canto").com_opcoes(&["Dimensões"]),
                ModoDePedido::Ponto {
                    base: self.pts.first().copied(),
                },
            ),
            _ => Pergunta::nova(
                Pedido::novo(T::Ponto, "Para que lado (clique ou Enter)"),
                ModoDePedido::Ponto {
                    base: self.pts.first().copied(),
                },
            ),
        }
    }

    fn avancar_retangulo(&mut self, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        // O raio de concordância do retângulo (zero: canto vivo) fica em `nums[0]`; as dimensões, em
        // `nums[1]` e `nums[2]`.
        let raio = self.nums.first().copied().unwrap_or(0.0);
        match (self.etapa, ev) {
            (0, Evento::Ponto { ponto, .. }) => {
                self.pts.push(ponto);
                self.etapa = 1;
                Saida::continua()
            }
            (0, Evento::Opcao(_)) => self.perguntar(
                Destino::RaioDoRetangulo,
                Pergunta::nova(
                    Pedido::novo(T::Distancia, "Raio de concordância do retângulo")
                        .com_valor(numero_em_texto(raio)),
                    ModoDePedido::Distancia { base: None },
                ),
            ),
            (1, Evento::Ponto { ponto, .. }) => Saida::terminar_com(Acao::Executar {
                nome: "Retângulo",
                comandos: vec![Comando::Retangulo {
                    c1: self.pts[0],
                    c2: ponto,
                    raio_concordancia: raio,
                }],
            }),
            (1, Evento::Opcao(_)) => {
                // As dimensões ficam depois do raio: guarda o raio e limpa o resto.
                self.nums.truncate(1);
                if self.nums.is_empty() {
                    self.nums.push(0.0);
                }
                self.perguntar(
                    Destino::ComprimentoDoRetangulo,
                    Pergunta::nova(
                        Pedido::novo(T::Distancia, "Comprimento do retângulo (X)"),
                        ModoDePedido::Distancia { base: None },
                    ),
                )
            }
            (2, ev @ (Evento::Ponto { .. } | Evento::Enter)) => {
                let c1 = self.pts[0];
                let (sx, sy) = match ev {
                    Evento::Ponto { ponto, .. } => (
                        if ponto.x < c1.x { -1.0 } else { 1.0 },
                        if ponto.y < c1.y { -1.0 } else { 1.0 },
                    ),
                    _ => (1.0, 1.0),
                };
                let (comp, larg) = (
                    self.nums.get(1).copied().unwrap_or(0.0),
                    self.nums.get(2).copied().unwrap_or(0.0),
                );
                Saida::terminar_com(Acao::Executar {
                    nome: "Retângulo",
                    comandos: vec![Comando::Retangulo {
                        c1,
                        c2: Ponto2D::novo(c1.x + sx * comp, c1.y + sy * larg),
                        raio_concordancia: raio,
                    }],
                })
            }
            _ => {
                let _ = ctx;
                Saida::aviso("Marque um ponto.")
            }
        }
    }

    // ------------------------------------------------------------------ COTA

    fn pergunta_cota(&self, n: NomeDoComando) -> Pergunta {
        match self.etapa {
            0 => Pergunta::nova(
                Pedido::novo(T::Ponto, "Origem da primeira linha de extensão"),
                ModoDePedido::Ponto { base: None },
            ),
            1 => Pergunta::nova(
                Pedido::novo(T::Ponto, "Origem da segunda linha de extensão"),
                ModoDePedido::Ponto {
                    base: self.pts.first().copied(),
                },
            ),
            _ => {
                let ops: &[&'static str] = if n == NomeDoComando::CotaLinear {
                    &["Horizontal", "Vertical", "Rotacionada"]
                } else {
                    &[]
                };
                Pergunta::nova(
                    Pedido::novo(T::Ponto, "Posição da linha de cota").com_opcoes(ops),
                    ModoDePedido::Ponto {
                        base: self.pts.get(1).copied(),
                    },
                )
            }
        }
    }

    fn avancar_cota(&mut self, n: NomeDoComando, ev: Evento, ctx: &ContextoDaMaquina<'_>) -> Saida {
        match (self.etapa, ev) {
            (
                0 | 1,
                Evento::Ponto {
                    ponto,
                    entidade,
                    objeto,
                },
            ) => {
                if self.etapa == 1 && dist(self.pts[0], ponto) <= 0.0 {
                    return Saida::aviso("Os dois pontos são iguais: a medida seria zero.");
                }
                self.pts.push(ponto);
                self.ents.push(entidade);
                self.objetos.push(objeto);
                self.etapa += 1;
                Saida::continua()
            }
            (0, Evento::Enter) => Saida::aviso(
                "Selecionar um objeto ainda não está disponível: marque as duas origens.",
            ),
            (2, Evento::Opcao(i)) if n == NomeDoComando::CotaLinear => {
                match self.pergunta_cota(n).pedido.opcoes.get(i).map(|o| o.rotulo) {
                    Some("Horizontal") => self.rotacao_da_cota = Some(0.0),
                    Some("Vertical") => self.rotacao_da_cota = Some(90.0),
                    Some("Rotacionada") => {
                        return self.perguntar(
                            Destino::RotacaoDaCota,
                            Pergunta::nova(
                                Pedido::novo(T::Angulo, "Ângulo da linha de cota").com_valor("0"),
                                ModoDePedido::Angulo { base: None },
                            ),
                        );
                    }
                    _ => {}
                }
                Saida::continua()
            }
            (2, Evento::Ponto { ponto: linha, .. }) => {
                let (a, b) = (self.pts[0], self.pts[1]);
                let pa = PontoDaCota {
                    ponto: a,
                    entidade: self.ents.first().copied().flatten(),
                    objeto: self.objetos.first().copied().flatten(),
                };
                let pb = PontoDaCota {
                    ponto: b,
                    entidade: self.ents.get(1).copied().flatten(),
                    objeto: self.objetos.get(1).copied().flatten(),
                };
                let estilo = ctx.estilo_de_cota.to_owned();
                let comando = if n == NomeDoComando::CotaLinear {
                    // Sem escolha, horizontal se a linha de cota está mais acima ou abaixo do que ao
                    // lado das origens (como o AutoCAD decide pelo mouse).
                    let rotacao = self.rotacao_da_cota.unwrap_or_else(|| {
                        let meio = Ponto2D::novo((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                        let (dx, dy) = (
                            (linha.x - meio.x).abs() - (a.x - b.x).abs() / 2.0,
                            (linha.y - meio.y).abs() - (a.y - b.y).abs() / 2.0,
                        );
                        if dy >= dx { 0.0 } else { 90.0 }
                    });
                    Comando::CotaLinear {
                        a: pa,
                        b: pb,
                        linha,
                        rotacao,
                        estilo,
                    }
                } else {
                    Comando::CotaAlinhada {
                        a: pa,
                        b: pb,
                        linha,
                        estilo,
                    }
                };
                Saida::terminar_com(Acao::Executar {
                    nome: n.nome(),
                    comandos: vec![comando],
                })
            }
            _ => Saida::aviso("Marque um ponto."),
        }
    }

    // ------------------------------------------------------------------ HACHURA

    fn pergunta_hachura(&self) -> Pergunta {
        Pergunta::nova(
            Pedido::novo(T::Selecao, "Selecione os contornos fechados")
                .com_opcoes(&["Padrão", "Ângulo", "Escala"])
                .com_valor(format!(
                    "{}, ângulo {}, escala {}",
                    self.nome_do_padrao,
                    numero_em_texto(self.angulo_da_hachura),
                    numero_em_texto(self.escala_da_hachura)
                )),
            ModoDePedido::Objetos,
        )
    }

    fn avancar_hachura(&mut self, ev: Evento) -> Saida {
        match ev {
            Evento::Selecionados { ids, .. } => {
                if ids.is_empty() {
                    return Saida {
                        avisos: vec!["Nenhum contorno selecionado.".to_owned()],
                        ..Saida::cancelar()
                    };
                }
                Saida::terminar_com(Acao::Executar {
                    nome: "Hachura",
                    comandos: vec![Comando::Hachura {
                        contornos: ids,
                        padrao: self.padrao,
                    }],
                })
            }
            Evento::Opcao(i) => {
                match self
                    .pergunta_hachura()
                    .pedido
                    .opcoes
                    .get(i)
                    .map(|o| o.rotulo)
                {
                    Some("Padrão") => self.perguntar(
                        Destino::NomeDoPadrao,
                        Pergunta::nova(
                            Pedido::novo(T::Texto, "Nome do padrão [SOLID/ANSI31/ANSI37/USER]")
                                .com_valor(self.nome_do_padrao.clone()),
                            ModoDePedido::Texto,
                        ),
                    ),
                    Some("Ângulo") => self.perguntar(
                        Destino::AnguloDaHachura,
                        Pergunta::nova(
                            Pedido::novo(T::Angulo, "Ângulo do padrão")
                                .com_valor(numero_em_texto(self.angulo_da_hachura)),
                            ModoDePedido::Angulo { base: None },
                        ),
                    ),
                    Some("Escala") => self.perguntar(
                        Destino::EscalaDaHachura,
                        Pergunta::nova(
                            Pedido::novo(T::Numero, "Escala do padrão (espaçamento no USER)")
                                .com_valor(numero_em_texto(self.escala_da_hachura)),
                            ModoDePedido::Numero,
                        ),
                    ),
                    _ => Saida::continua(),
                }
            }
            _ => Saida::aviso("Selecione os contornos e tecle Enter."),
        }
    }
}

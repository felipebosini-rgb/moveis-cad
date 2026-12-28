# Objetos de obra A (laje, cobertura, escada e rampa, pavimentos)

Versão do formato `.axarq`: **17** (migração automática `de_16_para_17` cria as tabelas vazias `lajes`, `coberturas` e `escadas` sem alterar nenhum objeto existente).

## Tipos acrescentados em `crates/modelo/src/construcao.rs`

Todas as medidas estão em milímetros (`f64`). Todos os objetos carregam `fase: Fase` e `etiquetas: Vec<Id<Etiqueta>>`.

### `Laje`
- `nivel: Id<Nivel>`: nível de referência (deve existir no projeto).
- `contorno: Vec<PontoPlanta>`: polígono simples (3 a 5.000 vértices, coordenadas finitas até `1e9` mm).
- `espessura: f64`: espessura da laje entre `80.0` e `400.0` mm.
- `elevacao_topo: f64`: cota da face superior em relação ao piso do nível (`0.0` = laje de piso; `pe_direito` = laje de teto). O nome no código é `elevacao_topo` (o arquivo já grava esse nome, então não se renomeia).
- A faixa de 80 a 400 mm vale na criação (`Tx::inserir_laje`, `ESPESSURA_LAJE_MIN_MM`/`ESPESSURA_LAJE_MAX_MM`). A validação geral do projeto exige só espessura positiva, para não recusar arquivo antigo; laje fora da faixa aparece em `Projeto::lajes_fora_da_faixa()` para o aviso ao abrir (PR 4, A9/M4).

### `Cobertura` e `Agua`
- `nivel: Id<Nivel>`: nível de apoio da cobertura (deve existir no projeto).
- `contorno: Vec<PontoPlanta>`: projeção em planta (polígono simples, mesmas regras do cômodo).
- `aguas: Vec<Agua>`: cada água referencia `aresta_baixa: (usize, usize)` (dois índices consecutivos do contorno) e `caimento: Option<f64>` (inclinação em %, entre `5.0` e `100.0`; `None` significa **A DEFINIR**, desenhada plana até o usuário preencher).
- `beiral: f64`: projeção do beiral entre `0.0` e `2000.0` mm.
- `platibanda: Option<f64>`: altura da platibanda entre `100.0` e `3000.0` mm, quando houver.
- `material: Option<Id<Material>>` e `acabamento: String`.

### `Escada`, `CaminhoDaEscada` e `TipoDeEscada`
- `nivel_saida: Id<Nivel>` e `nivel_chegada: Id<Nivel>`: níveis distintos e existentes com `chegada.elevacao > saida.elevacao`.
- `caminho: CaminhoDaEscada`:
  - `Reta { inicio, fim }`
  - `EmL { inicio, canto, fim, patamar }` (`patamar` em `600.0..=5000.0` mm)
  - `EmU { inicio, canto1, canto2, fim, patamar }` (`patamar` em `600.0..=5000.0` mm)
- `largura: f64`: largura útil entre `600.0` e `5000.0` mm.
- `degraus: u32`: quantidade de degraus entre `2` e `60` (ignorado quando `tipo == TipoDeEscada::Rampa`).
- `tipo: TipoDeEscada`: `Escada` ou `Rampa`.

### Pavimentos (`VistaProjeto::nivel_de_cima`)
- `nivel_de_cima(nivel: Id<Nivel>) -> Option<Id<Nivel>>`: devolve o próximo nível acima pela `elevacao` (sem alterar a estrutura de `Nivel`).

## Cálculos puros e avisos (sem bloquear gravação)

`modelo::calcular_escada(escada, desnivel_mm) -> CalculoEscada`:
- `espelho = desnivel / degraus` e `piso = comprimento_util / (degraus - 1)`.
- Avisos (não são erros de validação):
  - Fórmula de Blondel (`2 * espelho + piso`) fora de `630..=650` mm.
  - `espelho > 180` mm.
  - `piso < 280` mm.
  - Rampa com inclinação superior a `8.33%` (NBR 9050).

## Integração

- **3D (`vista3d` / `render-cena`)**: extrusão de contornos para `Laje`, águas inclinadas/planas e platibanda para `Cobertura`, degraus e laje inclinada para `Escada`/`Rampa`.
- **CAD 2D (`cad2d::vistas`)**: laje com hachura de concreto e cobertura no corte (`AX-LAJE`, `AX-COBERTURA`); escada na planta com degraus, linha de corte a 1.500 mm e seta de subida (`AX-ESCADA`), e perfil em degraus/rampa no corte. Pilares e vigas do nível aparecem cortados pelo plano (`AX-PILAR`, `AX-VIGA`, camadas opcionais); a fachada ainda não os desenha, porque o modelo não diz se ficam à frente ou atrás da parede (a definir).
- **IFC4 (`ifc::arquitetura`)**: `IfcSlab` (laje), `IfcRoof` agregado a `IfcSlab` por água (cobertura), `IfcStair` / `IfcRamp` (escada e rampa).

## Registros e caminho da tubulação

Desde o formato 29, em `crates/modelo/src/construcao.rs`, os pontos ganham dois tipos e um campo novo.

- **Tipos:** `TipoDePonto::RegistroDeAgua` (sigla `RA`, nome "Registro de água") e `TipoDePonto::RegistroDeGas` (sigla `RG`, nome "Registro de gás"). São os últimos do enum; as 19 siglas são todas diferentes.
- **Campo `cano`** em `Ponto`, logo depois de `altura`: lista de caminhos da tubulação (`Vec<CaminhoDoCano>`). Cada caminho é uma lista de trechos (`TrechoDoCano`): `sentido` (`cima`, `baixo`, `inicio` ou `fim`) e `comprimento` em mm, de centro a centro. Vazio quando não há caminho gravado; nesse caso a chave não é gravada.

Forma gravada, num ponto de parede com três trechos e duas curvas:

```json
"cano":[{"trechos":[{"sentido":"cima","comprimento":500.0},{"sentido":"inicio","comprimento":800.0},{"sentido":"cima"}]}]
```

O trecho sem `comprimento` é o último ou um que ainda espera a medida.

**Regras** (`motivo_de_cano_invalido`, caminho por caminho, devolve o primeiro motivo):

1. Caminho vazio: "o caminho da tubulação está vazio".
2. Mais de 4 curvas (mais de 5 trechos): "o caminho da tubulação aceita até 4 curvas".
3. Dois trechos seguidos ambos em pé (`cima`, `baixo`) ou ambos deitados (`inicio`, `fim`): "a curva da tubulação só vira para o lado".
4. Último trecho com medida: "o último trecho da tubulação vai até a borda e não tem medida".
5. Medida não finita, menor que 1 mm ou maior que 100.000 mm: "a medida da tubulação vai de 1 a 100000 mm".
6. Outro caminho que já sai do mesmo lado (mesmo primeiro sentido): "só um caminho da tubulação sai de cada lado".

A validação do projeto aplica essas regras só a ponto de parede. Cano em ponto de forro ou de piso é recusado ("só ponto de parede tem caminho da tubulação"). Caminho mais comprido que a parede não é recusado.

**Por que o sentido é relativo à parede.** `cima`, `baixo`, `inicio` e `fim` são em relação à parede do ponto: `inicio` e `fim` são as pontas gravadas dela. A "esquerda" de um lado da parede é a "direita" do outro, e o arquivo não sabe de que lado a pessoa está; por isso não grava esquerda nem direita.

Na planta e na elevação, o registro sai com o símbolo de válvula: dois triângulos ponta com ponta, com a haste até a parede, e o rótulo com a sigla. O caminho da tubulação não é desenhado na prancha.

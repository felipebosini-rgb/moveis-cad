# Objetos de construção (Modo Arquitetura, etapa 1)

Acrescenta ao modelo do projeto os objetos que descrevem a obra em si, além da marcenaria: níveis, cômodos, pisos e
forros, mais a fase de reforma (demolir e construir) em paredes e aberturas. É a **versão 2** do formato de arquivo.
Código: `crates/modelo/src/construcao.rs`; conversão: `crates/arquivo/src/conversao.rs`.

Medidas em milímetros decimais (`f64`), como parede e abertura. Todo número precisa ser finito. Identificadores,
referências e etiquetas seguem as regras do [modelo do projeto](2026-12-04-modelo-do-projeto.md): referência
quebrada é recusada, e remover um objeto que ainda é usado falha a transação inteira.

## Objetos

**Fase** (`Fase`, no JSON `"existente"`, `"demolir"` ou `"construir"`). Campo `fase` de parede, abertura, piso e forro.
Serve para mostrar a reforma em cores. Padrão de tudo o que já existia: `existente`.

**Nível** (`Nivel`, tabela `niveis`). Um pavimento.

| Campo | Regra |
| --- | --- |
| `nome` | Texto |
| `elevacao` | Cota do piso acabado em relação ao zero da obra, mm. Finita, pode ser negativa |
| `pe_direito` | mm, maior que zero |
| `ordem` | Ordem de exibição |
| `etiquetas` | Etiquetas existentes |

**Ambiente** ganha `nivel: Option<Id<Nivel>>`. `None` é o nível implícito de elevação zero. Se houver, o nível precisa
existir. Remover um ambiente em cascata não apaga os cômodos que apontam para ele: eles ficam sem ambiente.

**Cômodo** (`Comodo`, tabela `comodos`). O espaço delimitado por um contorno na planta. Não é o ambiente: o ambiente é
o rótulo da marcenaria (rateio de custo), e o cômodo pode apontar para ele.

| Campo | Regra |
| --- | --- |
| `nome` | Texto |
| `nivel` | Obrigatório, precisa existir |
| `ambiente` | Opcional, precisa existir se houver |
| `contorno` | Polígono fechado simples (ver abaixo) |
| `pe_direito` | Opcional, maior que zero. `None`: vale o do nível |
| `etiquetas` | Etiquetas existentes |
| `medidas_travadas` | Opcional, lista vazia por padrão (desde o formato 25). Cada medida tem duas pontas (`de`, `ate`) finitas e dentro de `COORDENADA_MAXIMA`, distância maior que zero, no máximo `MAX_PONTOS_CONTORNO` medidas, sem repetida. Não é conferida contra o contorno: a trava pode ficar vencida (ver `MedidaTravada`) |

**Piso** (`Piso`, tabela `pisos`). Revestimento de piso de um cômodo.

| Campo | Regra |
| --- | --- |
| `comodo` | Obrigatório, precisa existir |
| `acabamento` | Descrição livre ("Porcelanato 90x90") |
| `material` | Opcional, material existente (qualquer tipo) |
| `espessura` | mm, não negativa |
| `contorno` | Opcional. `None`: o cômodo inteiro. Se houver, mesmas regras de polígono do cômodo |
| `fase` | `Fase` |

**Forro** (`Forro`, tabela `forros`). Como o piso, mais `altura`: do piso do nível até a face de baixo do forro, mm,
maior que zero, e `espessura` (mm, não negativa). A regra é **`altura + espessura <= pé-direito efetivo do cômodo`**:
o forro não pode atravessar a laje (altura igual ao pé-direito só serve com espessura zero). A validação roda no
projeto inteiro: baixar o pé-direito do nível ou do cômodo abaixo de um forro existente também é recusado.

## Contorno (polígono)

- Pontos em mm na planta; o último liga ao primeiro, sem repetir o primeiro no fim. Sentido horário ou anti-horário.
- De 3 a `MAX_PONTOS_CONTORNO` = 5000 pontos, todos finitos. O teto existe porque a conferência de polígono simples
  é quadrática e roda em toda transação; é recusado antes de rodá-la. Com a caixa envolvente por par de arestas como
  pré-filtro, um círculo de 5000 pontos leva cerca de 21 ms em release (cerca de 280 ms em debug).
- Coordenadas com `|x|` e `|y|` até `COORDENADA_MAXIMA` = 10⁹ mm (1.000 km). Acima disso o contorno é recusado
  (`CoordenadaForaDoLimite`): os quadrados das conferências estourariam e produziriam NaN ou área infinita.
- Nenhuma aresta de comprimento zero (pontos consecutivos iguais, contando do último ao primeiro).
- Polígono simples: nenhuma aresta cruza ou toca outra que não seja vizinha; vizinhas só se encontram no vértice
  comum e não se sobrepõem em linha reta (dobrar de volta é recusado). Vértices colineares no meio de uma aresta são
  aceitos.
- Área finita e maior que zero. A área (fórmula do cadarço) e os cruzamentos são calculados com as coordenadas
  relativas ao primeiro ponto, para não perder precisão longe da origem (UTM em mm). Distância não numérica conta
  como toque.
- Nas mensagens de erro os pontos são numerados a partir de 1; quando o último ponto repete o primeiro, a mensagem
  diz isso e que o contorno já é fechado sozinho.
- Tolerância das conferências: `TOLERANCIA_POLIGONO` = 0,001 mm (1 µm). Pontos mais próximos que isso são o mesmo
  ponto; um ponto a menos que isso de uma aresta está sobre ela.

Funções livres em `geometria.rs`: `area_poligono`, `perimetro_poligono`, `poligono_simples`.

## Área e perímetro são calculados

Nada disso é gravado: sai sempre do contorno, para não existir cópia que possa discordar do desenho.

- `Comodo::area()` (mm²), `Comodo::area_m2()` (m²) e `Comodo::perimetro()` (mm).
- `VistaProjeto::pe_direito_efetivo(comodo)`: o pé-direito do cômodo, ou o do nível (também em `Projeto`).
- `VistaProjeto::area_efetiva_piso(piso)` e `area_efetiva_forro(forro)` (mm²): a da região própria, ou a do cômodo.

## Conversão da versão 1 para a 2

No pacote `arquivo`, sobre o JSON do `projeto.json`, antes de o modelo ler:

1. Acrescenta as tabelas vazias `niveis`, `comodos`, `pisos` e `forros`.
2. Em cada parede e abertura, `"fase": "existente"`.
3. Em cada ambiente, `"nivel": null`.
4. `meta.versao_formato` passa para 2 (o `manifesto.json` é atualizado pela cadeia).

Antes de mexer em qualquer coisa, exige `meta.versao_formato == 1` no `projeto.json` (o manifesto já disse que o
arquivo é da versão 1): se divergir ou faltar, falha dizendo que manifesto e projeto discordam. Também falha com texto
claro se faltar `meta`, uma das tabelas `ambientes`, `paredes` ou `aberturas`, se algum objeto delas
não for um objeto JSON, ou se o arquivo já tiver uma das tabelas novas. O diário de recuperação não é convertido: um
diário de outra versão do formato continua sendo guardado ao lado, intacto, e nunca aplicado. O exemplo
`tests/dados/exemplo-v1.axarq` nunca é regravado e abre pela conversão; o exemplo da versão 2 é
`tests/dados/exemplo-v2.axarq`.

## Correspondência futura com IFC4

| Objeto | IFC4 |
| --- | --- |
| Nível | `IfcBuildingStorey` (`elevacao` vira `Elevation`) |
| Cômodo | `IfcSpace` (`ambiente` fica como rótulo do rateio) |
| Piso | `IfcCovering`, `PredefinedType = FLOORING` |
| Forro | `IfcCovering`, `PredefinedType = CEILING` |

## Decisões e limitações conhecidas (não validadas por ora)

- O cômodo pode estar em um nível diferente do nível do seu ambiente (`Comodo::nivel` e `Ambiente::nivel` não são
  conferidos entre si).
- O pé-direito do ambiente (marcenaria) e o do nível coexistem; o do cômodo (ou, na falta, o do nível) vale para a
  arquitetura (forro), e o do ambiente continua valendo para a marcenaria. Não há conferência entre eles.
- Abertura com fase `construir` em parede com fase `demolir` é aceita.
- O diário de recuperação da versão 1 não é convertido: fica guardado ao lado, intacto. A interface deve avisar o
  usuário disso (pendência).
- A interface ainda não é avisada de que o arquivo foi convertido da versão 1 para a 2. Pendência: expor a versão
  lida e guardar uma cópia do arquivo original antes de gravar por cima.

## Pendências

- Laje, cobertura, escada, pilar e viga.

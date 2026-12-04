# Exportador do SketchUp para o Axiordos Arq (Etapa 1)

Extensão Ruby para o SketchUp desktop com um botão que grava o modelo aberto
(ou só a seleção) em **um único arquivo `.glb`** (glTF 2.0) com malhas,
materiais, texturas, hierarquia de grupos e componentes, e os nossos dados
extras em `extras.axiordos_arq`. O arquivo é lido depois por um programa em
Rust. Esta etapa cuida da aparência e da estrutura; chapas, furos, rasgos e
sentido do veio ficam para as etapas 2 e 3.

O plugin é somente leitura: nunca altera o modelo do usuário. As texturas são
gravadas só em um diretório temporário, removido ao final.

## Instalar

1. Gere o pacote (veja "Desenvolvimento") ou use o `furniture_cad_exporter-<versão>.rbz` pronto.
2. No SketchUp: **Extensões > Gerenciador de Extensões > Instalar extensão** e escolha o `.rbz`.
3. Reinicie o SketchUp se ele pedir.

Alvo principal: SketchUp 2024 ou mais novo no Windows (Ruby 3.2). O código usa
só a stdlib e evita sintaxe exclusiva do Ruby 3, para rodar a partir do SketchUp 2021 (Ruby 2.7).

## Usar

Menu **Extensões > Exportar para o Axiordos Arq** ou o botão da barra
"Axiordos Arq".

- Com algo selecionado, só a seleção é exportada. Sem seleção, o modelo inteiro.
- O SketchUp pergunta onde salvar (o nome sugerido é o título do modelo com `.glb`). Se o código acrescentar o `.glb` ao nome digitado e o arquivo já existir, o plugin pergunta antes de substituir.
- Ao final aparece um resumo com as contagens e até 5 avisos.
- Se não houver nenhuma face visível, aparece "nada para exportar" e nenhum arquivo é gravado.
- O arquivo é gravado em um temporário e renomeado: um erro nunca trunca um arquivo que já existia.

## O que é exportado

- Faces visíveis, triangularizadas, com normais, em metros, Y para cima (coordenadas convertidas direto nos dados, sem nó raiz de rotação).
- Grupos e componentes como nós, com matriz de transformação preservada (espelhamento e escala não uniforme incluídos). Cópias da mesma definição compartilham a malha.
- Materiais: cor (convertida de sRGB para linear), transparência e textura embutida (PNG ou JPEG). Formatos que o glTF não aceita (bmp, tif, tga) viram PNG.
- Material herdado: face sem pintura dentro de componente pintado por fora recebe a cor do componente, em qualquer nível de aninhamento.
- Material do verso: só o nome, e só quando é diferente da frente, em `extras.axiordos_arq.back_material` da primitiva. O verso também herda o material do componente. Ele não entra na lista de materiais nem tem textura gravada.
- Matriz que o glTF não aceita como `matrix` de nó (cisalhamento, por exemplo escala não uniforme aplicada depois de uma rotação): a transformação é embutida nos vértices de uma malha própria daquela instância, o nó fica sem matriz e a mesma transformação acumulada vale para toda a subárvore. Essas malhas não são compartilhadas entre cópias. Espelhamento e escala não uniforme "limpa" continuam como `matrix`.
- Etiquetas: uma entidade só é exportada se a etiqueta e todas as pastas de etiquetas acima dela estão visíveis. O campo `tag` dos extras é o `layer.name` (a etiqueta padrão sai com o nome que o SketchUp der a ela).
- Comprimentos de atributos dinâmicos (`Length`) saem como números em **polegadas**, sem conversão.
- Só o que está visível: entidades ocultas ou em etiqueta (layer) desligada ficam de fora.
- Faces soltas no nível de topo viram um nó "Geometria solta" (`kind: "loose_geometry"`).
- Dados extras (`extras.axiordos_arq`): ver o contrato abaixo.

### Não é exportado

Imagens (`Sketchup::Image`), textos, cotas e arestas soltas, linhas-guia,
câmeras, luzes, sombras, estilos, cenas, imagens de fundo, e geometria em
etiquetas ocultas (ou em pastas de etiquetas ocultas).
Texturas que o SketchUp não conseguir gravar saem só com a cor, com um aviso no resumo.

### Limites conhecidos

- Se a seleção foi feita com um grupo aberto para edição, a transformação dos grupos pais não é aplicada.
- Hierarquias com mais de 64 níveis são cortadas, com aviso.
- Vértices não são unificados entre faces (arquivo maior, mas sem perder normais e UVs por face).

### Contrato dos extras (`schema_version` 1)

Tudo sob `extras.axiordos_arq` (constante `EXTRAS_KEY`):

Regras para quem lê o arquivo:

- Nó sem `matrix` vale como identidade.
- Nó espelhado mantém a `matrix` com determinante negativo. Quem lê deve inverter a ordem dos vértices dos triângulos quando o determinante da matriz acumulada for negativo, como manda o glTF.
- Nó cuja transformação original era cisalhada sai sem `matrix`, com a transformação já aplicada aos vértices (e o sentido dos triângulos já corrigido).


| Onde | Chaves |
| --- | --- |
| `asset.extras` | `schema_version`, `exporter_version`, `sketchup_version`, `model_units` (`in`, `ft`, `mm`, `cm`, `m`, `yd`), `model_name`, `scope` (`model` ou `selection`) |
| `nodes[i].extras` | `kind` (`group`, `component`, `loose_geometry`), `definition_name`, `instance_name`, `persistent_id`, `tag`, `bbox_mm` (caixa local da definição, mm), `dynamic_attributes` (só valores escalares; comprimentos em polegadas; omitido se vazio) |
| `materials[i].extras` | `name`, `display_name`, e só com textura: `texture_size_mm`, `colorized` |
| `meshes[i].primitives[j].extras` | `back_material` (quando existe e difere da frente) |

## Desenvolvimento

Tudo roda fora do SketchUp, com dublês da API em `test/fakes/`. Precisa de Ruby 3.x (ou 2.7+) com minitest e rake; o plugin em si só usa a stdlib.

```
rake test       # testes (minitest)
rake package    # gera dist/furniture_cad_exporter-<versão>.rbz
rake validate   # gera dist/exemplo.glb com dublês e roda o gltf-validator
```

Para o `rake validate`, instale o validador uma vez (precisa de Node.js):

```
cd tools && npm install --no-save gltf-validator
```

O script `tools/validate_glb.mjs` imprime erros e avisos e sai com código 1 se houver erro.

Estrutura:

- `furniture_cad_exporter.rb`: carregador (só registra a extensão).
- `furniture_cad_exporter/scene_reader.rb`: único arquivo que conversa com a API do SketchUp; devolve uma `Scene` neutra.
- `furniture_cad_exporter/scene.rb`, `coords.rb`, `glb_writer.rb`: Ruby puro. `GlbWriter` converte a `Scene` em bytes GLB.
- `furniture_cad_exporter/exporter.rb`: `FurnitureCad::SketchupExporter.export(model, path)`, sem interface gráfica.
- `furniture_cad_exporter/main.rb`: menu, barra, diálogo de salvar e resumo.
- `furniture_cad_exporter/strings.rb`: textos da interface (português; inglês se o idioma do SketchUp não começar com `pt`).

## O que conferir no SketchUp real

Estes pontos vêm da documentação da API e dos dublês; só o SketchUp real
confirma. Rode cada um e anote o resultado:

a. `face.mesh(5).uv_at(i, true).to_a` em: uma face pintada com textura; uma face sem material dentro de um grupo pintado com textura; e uma face com textura distorcida (posicionada com pinos). Confirmar que o UVQ é normalizado no primeiro caso e em polegadas no segundo, e como o `q` aparece no terceiro.
b. `Texture#write` com textura `.bmp` e `.tif`: ver os primeiros bytes do arquivo gravado (PNG começa com `89 50 4E 47`, JPEG com `FF D8 FF`) e o valor devolvido. O plugin decide o tipo da imagem por esses bytes.
c. `inst.transformation.to_a` depois de `Geom::Transformation.scaling(2)`: o índice 15 fica 1 (escala nos 3 primeiros elementos da diagonal) ou o SketchUp usa o índice 15 como divisor? O plugin divide a matriz toda por esse valor quando ele não é 0 nem 1.
d. `layer.visible?` de uma etiqueta dentro de uma pasta de etiquetas oculta (e `layer.folder`, `folder.visible?`, `folder.folder`).
e. Exportar com um grupo aberto para edição, com e sem seleção interna, e comparar com o grupo fechado (posição, escala e hierarquia).
f. Produto vetorial dos triângulos de `PolygonMesh#polygons` contra `normal_at`, inclusive numa face com furo: o sentido dos triângulos é coerente com a normal da frente?
g. Salvar o `.glb` em uma conta do Windows com acento no nome da pasta do usuário (e usar `Sketchup.temp_dir` com acento).
h. Classes dos valores de `dynamic_attributes` em um componente dinâmico real (`Float`, `String`, `Length`, outras).
i. O ícone SVG aparece na barra no Windows; a barra aparece na primeira execução e respeita o estado salvo depois (`get_last_state`, `restore`).

Também vale conferir:

- `UI.savepanel`: o diálogo abre com o nome sugerido `<título>.glb`?
- `UI.messagebox(texto, MB_YESNO)` devolve `IDYES` (6) ou `IDNO` (7).
- `Group#definition` existe (SketchUp 2015+) e `instance.definition` devolve o mesmo objeto Ruby a cada chamada (o cache por definição usa a identidade do objeto; se vier um objeto novo a cada chamada, só perde o reaproveitamento de malhas).
- `Material#materialType == 2` para textura colorizada, `Material#alpha` entre 0 e 1.
- Orientação e escala do modelo aberto em um visualizador glTF externo (Y para cima, metros, faces espelhadas).

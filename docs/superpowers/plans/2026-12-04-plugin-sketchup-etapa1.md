# Plugin SketchUp, Etapa 1 (aparência e estrutura) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Uma extensão Ruby para SketchUp desktop com um botão que grava o modelo (ou a seleção) em um único `.glb` com malhas, materiais, texturas, hierarquia e os nossos dados em `extras`.

**Architecture:** Três camadas. `SceneReader` (única parte que toca a API do SketchUp) converte o modelo em uma cena neutra de objetos Ruby simples (`Scene`). `GlbWriter` (Ruby puro, só stdlib) converte a `Scene` em bytes GLB. `main.rb` liga menu, barra, diálogo de salvar e resumo. Tudo é somente leitura sobre o modelo do usuário.

**Tech Stack:** Ruby compatível com 2.7+ (SketchUp 2021+; alvo principal SketchUp 2024+ em Windows, Ruby 3.2). Só stdlib (`json`, `tmpdir`, `fileutils`). Testes com minitest, fora do SketchUp, com dublês da API. Empacotamento `.rbz` com o comando `zip`. Validação com o pacote npm `gltf-validator` (só desenvolvimento).

**Spec:** Claude Doc "Desenho do plugin de migração do SketchUp", https://claude.ai/artifact/W48i2KpXnH77f1YGz7adVf (aprovado por Felipe em 2026-12-04). O contrato de arquivo está resumido em "Global Constraints" abaixo.

## Global Constraints

- Diretório do plugin: `plugin-sketchup/`. Todos os caminhos abaixo são relativos a ele.
- Namespace Ruby: `FurnitureCad::SketchupExporter`. Chave dos extras: constante única `EXTRAS_KEY = 'furniture_cad'`. `SCHEMA_VERSION = 1`. Nome visível provisório em constante única `PRODUCT_NAME = 'CAD de Móveis'`.
- Sem dependências em tempo de execução além da stdlib e da API do SketchUp. Sem sintaxe exclusiva do Ruby 3 (sem pattern matching, sem `it`, sem endless methods, sem `Hash#except` obrigatório).
- O plugin nunca altera o modelo: nenhuma chamada a `start_operation`, `entities.add_*`, `erase!`, `material=`, etc. Texturas são gravadas só em diretório temporário (`Dir.mktmpdir`), removido ao final.
- Saída: um único `.glb`, glTF 2.0, texturas embutidas (PNG ou JPEG), metros, Y para cima, sem `extensionsRequired`. Deve passar no `gltf-validator` sem erros.
- Conversão de coordenadas, embutida nos dados (não em um nó raiz): ponto SketchUp `(x, y, z)` em polegadas vira glTF `(x*S, z*S, -y*S)` com `S = 0.0254`. Uma transformação SketchUp `T` (4x4) vira `C * T * C⁻¹`, com `C` = essa mudança de eixos com escala `S`. Normais usam só a rotação de `C`.
- Só entra o que está visível: ignorar entidades com `hidden?` verdadeiro ou cuja etiqueta (`layer`) não esteja `visible?`.
- Escopo: se `model.selection` não estiver vazia, exporta as entidades selecionadas; senão `model.entities` (ou `model.active_entities` se o usuário estiver editando dentro de um grupo: usar sempre `model.entities` quando não há seleção).
- Textos de interface em português, em uma tabela única (`strings.rb`), com inglês como alternativa quando `Sketchup.get_locale` não começa com `pt`.
- Sem mensagens técnicas ao usuário: qualquer exceção vira uma caixa de mensagem curta e o arquivo de destino não é criado nem truncado (gravar em temporário e renomear).

### Contrato dos extras (schema_version 1)

Tudo sob `extras.furniture_cad`:

- `asset.extras.furniture_cad`: `schema_version` (1), `exporter_version` (string), `sketchup_version` (string), `model_units` (`"in"|"ft"|"mm"|"cm"|"m"`), `model_name` (string), `scope` (`"model"|"selection"`).
- nó (`nodes[i].extras.furniture_cad`): `kind` (`"group"|"component"|"loose_geometry"`), `definition_name`, `instance_name`, `persistent_id` (inteiro), `tag` (nome da etiqueta), `bbox_mm` (`[x, y, z]`, tamanho da caixa envolvente local da definição nos eixos locais do SketchUp, em mm), `dynamic_attributes` (objeto com os pares escalares do dicionário `dynamic_attributes` da instância, mesclados sobre os da definição; omitido se vazio).
- material (`materials[i].extras.furniture_cad`): `name` (nome interno), `display_name`, `texture_size_mm` (`[largura, altura]`, só com textura), `colorized` (bool, só com textura).
- primitiva (`meshes[i].primitives[j].extras.furniture_cad`): `back_material` (nome do material do verso, quando existe e é diferente do da frente; senão omitido).

Etapas 2 e 3 (chapas, furos, rasgos, sentido do veio) acrescentam chaves sem quebrar estas; por isso nada fora desta lista entra agora.

## Review Focus

1. Modelo vazio, ou seleção só com arestas/texto: deve mostrar "nada para exportar" e não gravar arquivo.
2. Face sem material dentro de componente pintado por fora (material herdado), inclusive aninhado em dois níveis: a cor certa deve aparecer, e duas cópias da mesma definição com cores herdadas diferentes devem sair com cores diferentes.
3. Componente espelhado (escala negativa) e componente com escala não uniforme: a matriz do nó preserva a transformação; nada de normalizar.
4. Textura em formato que o glTF não aceita (bmp, tif, tga) ou cuja gravação falha: converter para PNG pela extensão de destino; se a gravação falhar, exportar o material só com a cor e registrar um aviso no resumo.
5. Nomes com acentos, aspas e emoji em definições, materiais e etiquetas: JSON em UTF-8 válido, bloco JSON alinhado em 4 bytes medido em bytes, não em caracteres.

---

## File Structure

- `furniture_cad_exporter.rb`: carregador. Registra a `SketchupExtension`. Nada além disso.
- `furniture_cad_exporter/constants.rb`: `EXTRAS_KEY`, `SCHEMA_VERSION`, `PRODUCT_NAME`, `EXPORTER_VERSION`, `INCH_TO_M`.
- `furniture_cad_exporter/strings.rb`: tabela de textos e `Strings.t(key, *args)`.
- `furniture_cad_exporter/scene.rb`: classes de dados da cena neutra (Ruby puro).
- `furniture_cad_exporter/coords.rb`: conversão de pontos, vetores e matrizes (Ruby puro).
- `furniture_cad_exporter/glb_writer.rb`: `Scene` → bytes GLB (Ruby puro).
- `furniture_cad_exporter/scene_reader.rb`: modelo SketchUp → `Scene`.
- `furniture_cad_exporter/main.rb`: menu, barra, comando, diálogo, resumo.
- `furniture_cad_exporter/icons/export.svg`: ícone simples da barra.
- `test/test_helper.rb`, `test/fakes/sketchup.rb`: dublês mínimos da API (`Sketchup::Face`, `Group`, `ComponentInstance`, `ComponentDefinition`, `Material`, `Texture`, `Layer`, `Geom::Point3d`, `Geom::Vector3d`, `Geom::Transformation`, `Geom::PolygonMesh`).
- `test/test_coords.rb`, `test/test_glb_writer.rb`, `test/test_scene_reader.rb`, `test/test_end_to_end.rb`.
- `Rakefile`: `rake test`, `rake package` (gera `dist/furniture_cad_exporter-<versão>.rbz`), `rake validate` (gera um `.glb` de exemplo pelos dublês e roda o `gltf-validator`).
- `tools/validate_glb.mjs`: script Node que roda o validador e sai com código 1 se houver erro.
- `README.md`: instalação, uso, como testar, limites.

---

### Task 1: Cena neutra, coordenadas e escritor GLB

**Files:**
- Create: `furniture_cad_exporter/constants.rb`, `scene.rb`, `coords.rb`, `glb_writer.rb`
- Test: `test/test_helper.rb`, `test/test_coords.rb`, `test/test_glb_writer.rb`
- Create: `Rakefile` (tarefa `test`)

**Interfaces (Produces):**

```ruby
module FurnitureCad::SketchupExporter
  # scene.rb — Structs com keyword_init: true
  Scene     = Struct.new(:nodes, :root_indices, :meshes, :materials, :textures, :asset_extras, :warnings)
  Node      = Struct.new(:name, :matrix, :mesh_index, :children, :extras)   # matrix: 16 floats, ordem coluna-maior glTF, ou nil (identidade)
  Mesh      = Struct.new(:name, :primitives)
  Primitive = Struct.new(:positions, :normals, :uvs, :indices, :material_index, :extras)
              # positions/normals: Array plano de floats (3 por vértice), já em metros e Y para cima
              # uvs: Array plano (2 por vértice) ou nil; indices: Array de inteiros (triângulos)
  Material  = Struct.new(:name, :base_color, :texture_index, :extras)       # base_color: [r,g,b,a] LINEAR 0..1
  Texture   = Struct.new(:name, :mime_type, :bytes)                         # 'image/png' | 'image/jpeg'

  module Coords
    def self.point(x, y, z)        # polegadas SketchUp -> [x,y,z] metros glTF
    def self.vector(x, y, z)       # direção -> [x,y,z] glTF, sem escala, normalizada
    def self.matrix(su_16)         # Array de 16 (Transformation#to_a, coluna-maior, polegadas) -> 16 floats glTF
    def self.srgb_to_linear(c255)  # 0..255 -> 0.0..1.0 linear
  end

  class GlbWriter
    def initialize(scene); end
    def to_bytes   # String ASCII-8BIT com o GLB completo
    def write(path) # grava em "#{path}.tmp" e renomeia
  end
end
```

Decisões do escritor: índices sempre `UNSIGNED_INT` (5125); cada accessor em seu próprio bufferView alinhado em 4 bytes; `min`/`max` em todo accessor `POSITION`; `target` 34962 para atributos e 34963 para índices; imagens em bufferView com `mimeType`; um `sampler` único (REPEAT, LINEAR_MIPMAP_LINEAR / LINEAR); materiais com `doubleSided: true`, `metallicFactor: 0.0`, `roughnessFactor: 0.8`, `alphaMode: "BLEND"` quando alfa < 1; material com textura usa `baseColorFactor [1,1,1,alfa]`; primitivas sem triângulos são descartadas, malhas sem primitivas são descartadas e o nó fica sem `mesh`; `matrix` é omitida quando é a identidade (tolerância 1e-9); uma única cena `scenes[0]` com `root_indices`; `asset: {version: "2.0", generator: "FurnitureCad SketchUp Exporter <versão>"}`; chaves `extras` omitidas quando vazias; arrays vazios de nível superior (`meshes`, `materials`, `textures`, `images`, `samplers`, `buffers`, `bufferViews`, `accessors`) omitidos, pois o glTF proíbe arrays vazios.

- [ ] **Step 1: Testes de `Coords`** em `test/test_coords.rb`:
  - `Coords.point(1, 2, 3)` ≈ `[0.0254, 0.0762, -0.0508]`.
  - `Coords.vector(0, 0, 1)` ≈ `[0, 1, 0]`; `Coords.vector(0, 5, 0)` ≈ `[0, 0, -1]`.
  - identidade → identidade; translação SketchUp `(10, 20, 30)` pol → translação glTF `(0.254, 0.762, -0.508)` (elementos 12..14).
  - propriedade: para uma matriz com rotação em Z de 90° + translação + escala -1 em X, e um ponto `p`, `Coords.point(*(T*p))` ≈ `Coords.matrix(T) * Coords.point(*p)`.
  - `srgb_to_linear(255) == 1.0`, `srgb_to_linear(0) == 0.0`, `srgb_to_linear(128)` ≈ `0.2158` (±1e-3).
- [ ] **Step 2: Rodar `rake test`**, esperado: falha por constantes indefinidas.
- [ ] **Step 3: Implementar `constants.rb`, `scene.rb`, `coords.rb`.**
- [ ] **Step 4: Testes de `GlbWriter`** em `test/test_glb_writer.rb`, com um helper `parse_glb(bytes)` → `[json_hash, bin_string]` que confere o cabeçalho:
  - cabeçalho: magic `glTF`, versão 2, comprimento total == `bytes.bytesize`; chunk 0 tipo `JSON`, chunk 1 tipo `BIN\0`; ambos com tamanho múltiplo de 4.
  - cena com um triângulo: `accessors` de POSITION com `count 3`, `min`/`max` corretos; índices `componentType 5125`; `bufferViews` com `byteOffset % 4 == 0`; `buffers[0].byteLength == bin.bytesize`.
  - cena vazia (sem nós): JSON válido sem chaves de arrays vazios, exceto `scenes[0].nodes` ausente; sem chunk BIN.
  - material com textura PNG de 1x1 (bytes fixos no teste): `images[0].mimeType == 'image/png'`, bytes recuperados do BIN idênticos; `baseColorFactor == [1,1,1,1]`.
  - material com alfa 0.5 → `alphaMode == 'BLEND'`.
  - nome `"Armário “João” 🪚"` em nó e material: JSON reparseado devolve o mesmo texto; chunk JSON com `bytesize % 4 == 0`.
  - extras: `asset.extras.furniture_cad.schema_version == 1`; nó com extras vazios não tem a chave `extras`.
  - nó com matriz identidade não tem `matrix`; com translação tem os 16 valores.
  - `write(path)`: arquivo final existe, `path + '.tmp'` não existe; se `to_bytes` levantar exceção, um arquivo pré-existente em `path` fica intacto.
- [ ] **Step 5: Rodar, ver falhar, implementar `glb_writer.rb`, rodar até passar.**
- [ ] **Step 6: Commit** `feat(plugin): cena neutra e escritor GLB`.

### Task 2: Leitor do modelo SketchUp

**Files:**
- Create: `furniture_cad_exporter/scene_reader.rb`
- Create: `test/fakes/sketchup.rb`, `test/test_scene_reader.rb`

**Interfaces:**
- Consumes: structs e `Coords` da Task 1.
- Produces:

```ruby
class SceneReader
  # model: Sketchup::Model (ou dublê). tmp_dir: diretório para gravar texturas.
  def initialize(model, tmp_dir:); end
  def read            # -> Scene
  def self.nothing_to_export?(scene)  # true quando nenhuma malha tem triângulos
end
```

API do SketchUp que o leitor usa (os dublês implementam exatamente isto, nada mais): `model.selection` (`empty?`, `to_a`), `model.entities`, `model.title`, `model.options['UnitsOptions']['LengthUnit']` (0 in, 1 ft, 2 mm, 3 cm, 4 m), `Sketchup.version`; em entidades: `is_a?(Sketchup::Face | Group | ComponentInstance)`, `hidden?`, `layer` (`name`, `visible?`), `material`, `back_material`, `persistent_id`, `name`; em instâncias e grupos: `definition`, `transformation.to_a`, `attribute_dictionary('dynamic_attributes')` (enumerável de pares); em definições: `name`, `entities`, `bounds` (`width`, `height`, `depth` em polegadas), `persistent_id`, `attribute_dictionary`; em faces: `mesh(5)` (1 = UVQ da frente, 4 = normais) devolvendo `Geom::PolygonMesh` com `polygons` (índices 1-based, possivelmente negativos: usar `abs`), `point_at(i)`, `uv_at(i, true)` (ponto UVQ: `u = x/z`, `v = y/z`), `normal_at(i)`; em materiais: `name`, `display_name`, `color` (`red/green/blue` 0..255), `alpha` (0..1), `texture`, `materialType` (2 = textura colorizada); em texturas: `filename`, `width`, `height` (polegadas), `write(path, colorize)` → bool.

Regras (decisões que o código não deduz sozinho):
- Cada grupo ou instância visível vira um `Node`. `name` = nome da instância, ou nome da definição se vazio. `matrix` = `Coords.matrix(transformation.to_a)`.
- As faces diretas de uma definição formam uma `Mesh`; grupos e instâncias aninhados viram filhos. Faces soltas no escopo de topo viram um nó extra `kind: "loose_geometry"` sem matriz.
- Material efetivo de uma face = `face.material || material_herdado`; o herdado desce: para os filhos de uma instância vale `instancia.material || herdado_do_pai`.
- Cache de malhas por chave `[id da definição, nome do material herdado]`, mas a parte do herdado só entra na chave se a definição tem alguma face direta sem material; assim definições totalmente pintadas são compartilhadas entre cópias.
- Dentro de uma malha, uma `Primitive` por par (material efetivo da frente, material do verso). Sem deduplicação de vértices entre faces.
- UV: `u = x/q`, `v_gltf = 1 - y/q`. Quando o material efetivo veio por herança (face sem material próprio) e tem textura, dividir antes `u` por `texture.width` e `v` por `texture.height` (a malha devolve polegadas nesse caso). Material sem textura: `uvs = nil`.
- Texturas: uma por material com textura, gravada em `tmp_dir`; extensão de destino `.jpg` se `filename` termina em `.jpg`/`.jpeg` (sem diferenciar maiúsculas), senão `.png`; `colorize = (materialType == 2)`. Se `write` devolver falso ou levantar exceção: material só com cor e `scene.warnings << Strings.t(:texture_failed, nome)`.
- Cor: `base_color = [linear(r), linear(g), linear(b), alpha]`.
- `bbox_mm` = `[bounds.width, bounds.height, bounds.depth].map { |v| (v * 25.4).round(3) }`.
- `dynamic_attributes`: só valores `String`, `Numeric`, `true/false`; chaves que começam com `_` ficam de fora, exceto `_name`.
- Ciclos não existem no SketchUp, mas limitar a profundidade em 64 e, se passar, parar a descida com um aviso.

- [ ] **Step 1: Escrever os dublês** em `test/fakes/sketchup.rb`, com construtores simples (`Fakes.face(points, material: nil, back_material: nil, uvs: nil)`, `Fakes.definition(name, entities)`, `Fakes.instance(definition, transformation: IDENTITY, material: nil, name: '')`, `Fakes.group(...)`, `Fakes.model(entities, selection: [], units: 2)`). `Fakes.face` triangula em leque e calcula a normal pela regra da mão direita.
- [ ] **Step 2: Testes** em `test/test_scene_reader.rb`:
  - caixa de 6 faces como componente na raiz, transladada 100 mm em X: 1 nó, 1 malha, 12 triângulos, translação glTF `[0.1, 0, 0]`, `kind == 'component'`, `bbox_mm` correto.
  - duas instâncias da mesma definição totalmente pintada → `scene.meshes.size == 1` e os dois nós com o mesmo `mesh_index`.
  - duas instâncias da mesma definição sem pintura, uma com material vermelho e outra azul na instância → 2 malhas, cada uma com o material herdado certo.
  - herança em dois níveis: instância pintada contém grupo sem pintura que contém face sem pintura → a face usa o material da instância externa.
  - face com frente e verso diferentes → primitiva com `extras['back_material']`.
  - face `hidden?` e instância em etiqueta invisível ficam de fora.
  - seleção com uma única instância entre duas → só ela é exportada, `asset_extras['scope'] == 'selection'`; sem seleção → `'model'`.
  - faces soltas na raiz → nó `loose_geometry`.
  - textura: material com textura `madeira.JPG` → `mime_type 'image/jpeg'`, `texture_size_mm` correto; textura `x.bmp` → gravada como PNG; `write` devolvendo falso → material sem `texture_index` e um aviso em `scene.warnings`.
  - UV herdada é dividida pelo tamanho da textura; UV de face pintada não é.
  - instância espelhada (escala -1 em X): matriz do nó com determinante negativo.
  - `dynamic_attributes` filtrados conforme a regra.
  - modelo só com arestas → `SceneReader.nothing_to_export?(scene) == true`.
  - unidades: `LengthUnit` 2 → `model_units == 'mm'`.
- [ ] **Step 3: Rodar, ver falhar, implementar `scene_reader.rb`, rodar até passar.**
- [ ] **Step 4: Commit** `feat(plugin): leitor do modelo SketchUp`.

### Task 3: Interface, empacotamento, validação e README

**Files:**
- Create: `furniture_cad_exporter.rb`, `furniture_cad_exporter/main.rb`, `strings.rb`, `icons/export.svg`
- Create: `test/test_end_to_end.rb`, `tools/validate_glb.mjs`, `README.md`
- Modify: `Rakefile` (tarefas `package`, `validate`)

**Interfaces:**
- Consumes: `SceneReader#read`, `SceneReader.nothing_to_export?`, `GlbWriter#write`.
- Produces: `FurnitureCad::SketchupExporter.export(model, path)` → `Hash` de resumo `{nodes:, meshes:, triangles:, materials:, textures:, warnings: [...]}`; levanta `NothingToExport` quando não há geometria. Esta função não usa `UI` e é a que o teste de ponta a ponta chama.

Decisões:
- `furniture_cad_exporter.rb` só faz `require 'sketchup.rb'`, `require 'extensions.rb'`, cria `SketchupExtension.new(PRODUCT_NAME + ' – Exportador', 'furniture_cad_exporter/main')`, preenche `version`, `description`, `creator`, e chama `Sketchup.register_extension(ext, true)`. Os arquivos puros são carregados com `require_relative` dentro de `main.rb`; `constants.rb` também pelo carregador.
- `main.rb`: tudo dentro de `unless file_loaded?(__FILE__)`: um `UI::Command` com texto `Strings.t(:menu_export)` = "Exportar para o CAD de Móveis", ícone SVG, adicionado ao menu `Extensions` e a uma `UI::Toolbar`. O comando: `UI.savepanel` com nome sugerido `<título do modelo ou "modelo">.glb`; acrescenta `.glb` se faltar; `Sketchup.status_text` durante a exportação; ao final `UI.messagebox` com o resumo e até 5 avisos; `NothingToExport` → mensagem `:nothing_to_export`; qualquer outra exceção → mensagem `:export_failed` com `e.message`, e `puts` do backtrace no console Ruby.
- `strings.rb`: chaves `:menu_export`, `:toolbar_name`, `:save_title`, `:exporting`, `:summary` (com contagens), `:warnings_header`, `:nothing_to_export`, `:export_failed`, `:texture_failed`, `:too_deep`. Fora do SketchUp (constante `Sketchup` indefinida ou sem `get_locale`), usar português.
- `rake package`: zip com `furniture_cad_exporter.rb` e a pasta `furniture_cad_exporter/` na raiz do zip, sem `test/`, `tools/`, `dist/`; saída `dist/furniture_cad_exporter-<EXPORTER_VERSION>.rbz`.
- `rake validate`: gera `dist/exemplo.glb` a partir de um modelo de dublês (armário simples: duas laterais, base, tampo, uma porta com textura, uma cópia espelhada) e roda `node tools/validate_glb.mjs dist/exemplo.glb`. O script usa `gltf-validator` (instalar com `npm install --no-save gltf-validator` dentro de `tools/`), imprime erros e avisos e sai com 1 se `issues.numErrors > 0`.
- `README.md` em português: o que é, como instalar o `.rbz` (Extensões > Gerenciador de Extensões > Instalar extensão), como usar, o que é exportado e o que não é, como rodar testes, e uma lista "o que conferir no SketchUp de verdade" (ver abaixo).

- [ ] **Step 1: Teste de ponta a ponta** em `test/test_end_to_end.rb`: `export(modelo_dublê, caminho)` grava um GLB reparseável cujo JSON tem `asset.extras.furniture_cad.schema_version == 1`, o número de nós esperado e o resumo com contagens corretas; modelo vazio levanta `NothingToExport` e não cria arquivo; o diretório temporário de texturas não existe mais depois da chamada.
- [ ] **Step 2: Rodar, ver falhar, implementar `export`, `strings.rb`, `main.rb`, o carregador e o ícone.** `main.rb` e o carregador devem poder ser carregados sob um teste que define dublês mínimos de `UI`, `SketchupExtension`, `Sketchup.register_extension` e `file_loaded?`, só para pegar erro de sintaxe e de nome (`test/test_loads.rb`).
- [ ] **Step 3: `rake package`** e conferir com `unzip -l` que a estrutura do `.rbz` está certa.
- [ ] **Step 4: `rake validate`**: zero erros do validador. Corrigir o que aparecer no escritor, com teste novo na Task 1 para cada erro.
- [ ] **Step 5: Verificar compatibilidade de sintaxe**: `ruby -wc` em todos os arquivos, sem avisos; revisar à mão se nada usa sintaxe posterior ao Ruby 2.7.
- [ ] **Step 6: README e commit** `feat(plugin): interface, pacote rbz e validação`.

## O que só o SketchUp real confirma (vai para o README e para o teste do Felipe)

Estes pontos vêm da documentação da API e não podem ser executados aqui:

1. `Face#mesh(5)` e `uv_at(i, true)` devolvem UVQ normalizado para faces pintadas e em polegadas para faces com material herdado.
2. `Texture#write(caminho, colorize)` converte o formato pela extensão do destino.
3. O ícone SVG aparece na barra no Windows.
4. `Group#definition` existe (SketchUp 2015+).
5. Orientação e escala do modelo aberto em um visualizador glTF externo.

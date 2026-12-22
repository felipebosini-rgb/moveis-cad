# Prova de gravação em DWG (G0)

## O que é

Prova automática de que o desenho 2D do programa vira DWG sem outra perda além das listadas aqui, nas versões 2000, 2010, 2013 e 2018, usando a biblioteca `acadrust`. Nenhuma tela chama este caminho: ele serve só à prova e ao exemplo que gera os arquivos de conferência.

Esta prova **não** afirma que o AutoCAD abre os arquivos gerados. Isso ainda não foi testado.

## Caminho da ponte

`Documento2D` → DXF (`cad2d::gravar_dxf_com_cotas`) → `CadDocument` da `acadrust` (leitura do DXF, com o complemento de camadas congeladas por janela) → DWG (`acadrust::DwgWriter`).

Código: `crates/leitor_dwg/src/gravacao.rs`, com `montar_ponte` e `gravar_dwg_sem_protecao`. Não há `catch_unwind`, tempo máximo nem gravação atômica: isso é a etapa G1.

## Complemento de camada congelada

O DXF guarda a camada congelada de cada janela no grupo 341 da entidade `VIEWPORT`, mas a leitura da `acadrust` só entende o grupo 331. O complemento lê o 341 pelo handle da janela e da camada e preenche `Viewport::frozen_layers`. Janela ou camada que não existe no documento lido vira aviso.

## Curvas spline

O DWG guarda, de cada spline, os pontos de ajuste ou os pontos de controle, nunca os dois. Os pontos de ajuste são os lugares por onde a curva passa; muitas curvas diferentes passam pelos mesmos pontos, e quem abre o arquivo precisa recalcular uma delas. Os pontos de controle, com os nós, definem uma curva só. Quando a spline tem os dois, e a quantidade de nós e de pesos bate com o grau e os pontos de controle, a ponte manda os de controle, para a forma chegar exata. O que se perde é editar a curva pelos pontos de ajuste, e a ponte avisa. Spline que só tem pontos de ajuste vai com eles.

A spline periódica (a que fecha sem quina) tem outra regra: no DWG ela usa uma lista de nós mais curta que a do DXF. Quando os nós das pontas são repetidos (nós presos), a ponte grava a mesma curva como fechada, com os mesmos nós e pontos de controle. A forma não muda; muda só a etiqueta, e a ponte avisa.

## Como a comparação funciona

Cada DWG lido é comparado com o DXF da ponte (`tests/gravacao_ponte.rs`) e com o documento de origem. Tabelas (camadas, tipos de linha, estilos de texto, estilos de cota e blocos) são comparadas por nome: toda entrada da origem tem de estar no DWG, com o mesmo conteúdo. A única entrada extra aceita no DWG é o bloco anônimo de cota (`*D<n>`); outra entrada a mais, ou repetida, é diferença. Entidades do modelo, dos blocos e das folhas são comparadas por inteiro e na ordem.

Nas amostras `prancha` e `janelas`, `tests/gravacao_janelas.rs` confere também cada folha (pelo nome) e cada janela (pelo número) com o documento de origem: centro da vista (x e y), alvo, direção, altura da vista e giro, com tolerância de 1e-6. O giro da origem está em graus e o do DWG em radianos. A janela 1, que é a da própria folha, fica de fora dos dois lados.

O mesmo arquivo confere a configuração de impressão de cada folha dessas duas amostras, campo a campo, contra a ponte e contra a origem: papel, impressora, tabela de penas, margens (cada uma no seu lado), origem, janela de plotagem, escala, giro, opções, limites e extensão.

O alvo do contorno de cada janela e o da anotação de cada chamada são conferidos pela posição na lista de entidades, em todas as amostras.

## Diferenças aceitas

Cada item está em `crates/leitor_dwg/tests/comum/ponte.rs`, com o motivo no comentário. Qualquer outra diferença deixa o teste vermelho.

### Valem contra o DXF da ponte e contra a origem

| Diferença | Tratamento e motivo |
|---|---|
| `versao_lida` | Fora da comparação. O teste `versao_lida_e_o_codigo_da_versao_pedida` confere o código da versão pedida. |
| `camada_atual` | Fora da comparação. O teste `janelas_travadas_e_camada_atual_conferem_no_viewport_e_no_cabecalho` confere `header.current_layer_name` contra a ponte. |
| Blocos anônimos de cota `*D<n>` | Renumerados pela ordem da tabela de blocos, nos dois lados. O `nome_bloco` das cotas acompanha, para o vínculo continuar conferido. |
| Variáveis de estilo de cota | O DWG traz o conjunto completo. Toda variável da referência tem de existir no DWG com o mesmo valor (1e-9). Variável que sobra no DWG tem de ser igual ao padrão do AutoCAD (lista fixa em `VARIAVEIS_PADRAO_DO_ACAD`). |
| `estado` da janela | Só importa desligada (0) ou ligada. Ver "O que o DWG não guarda". |
| `travada` da janela | Fora da comparação. A trava é conferida em `Viewport::status.locked`, porque o leitor de DWG do programa não a preenche no documento. |
| `^ ` no DXF | Vira `^` nos campos de texto dos dois lados. A `acadrust` troca, na leitura, os códigos `^ `, `^J`, `^M` e `^I`; `x^2` chega intacto. |
| `cor_da_chamada` | 0 e 256 são tratados como iguais (sem cor própria). Outra cor continua comparada. |
| `altura_anotacao` e `largura_anotacao` da chamada | Fora da comparação só de 2010 em diante, porque o DWG deixou de guardar as duas. No 2000 são comparadas. |
| Spline guardada | Do grupo 70 comparam-se fechada (ou periódica) e racional. As tolerâncias (42, 43 e 44) saem. Os pontos e as tangentes de ajuste saem só quando há pontos de controle. Grau, nós, pontos de controle e pesos são comparados. |
| Grupos 210, 220 e 230 de entidade guardada | Retirados quando valem 0, 0 e 1 (extrusão padrão, com tolerância de 1e-9). |
| `grupos` de folhas e de janelas | Retirados dos dois lados. O DWG guarda a configuração de impressão; o nosso leitor é que não a devolve no documento. A das folhas de `prancha` e `janelas` é conferida em `tests/gravacao_janelas.rs`. |

### Valem só contra o documento de origem

| Diferença | Tratamento e motivo |
|---|---|
| Origem sem folhas | O gravador cria uma folha vazia, sem janela, e `folha_ativa` 0. Essa folha não é diferença. Folha com outra entidade continua sendo diferença. |
| `\U+XXXX` | Decodificado nos dois lados antes da comparação. De 2010 em diante o DWG guarda o caractere. No 2000, o que não cabe na página de código continua como `\U+XXXX` e é decodificado na leitura. |
| Ponto 15 e ponto 16 de cota linear ou alinhada | Não comparados. Só a cota angular e a de raio ou diâmetro têm esses pontos, e o DXF não os grava nos tipos linear e alinhada. |
| Origem sem associação (`tem_associacao` falso) | Tiram-se `tem_associacao` e `ligacoes` das cotas dos dois lados. As pontas são conferidas contra o DXF da ponte (teste `cotas_ligadas_continuam_ligadas_nas_quatro_versoes`). |
| Cor RGB de entidade | Só `cor_rgb` é ignorado. A entidade sai com a cor de tabela que já tinha. A cor escolhida em RGB no programa tem "por camada" na tabela, então a entidade sai com a cor da camada. |
| Cor RGB de camada e de atributo | Só `cor_rgb` é ignorado. A `cor` de tabela continua comparada. |

### Avisos da ponte

O teste `avisos_da_ponte_sao_os_esperados` fixa a lista de avisos de cada amostra; qualquer outro aviso reprova. Além dos avisos do gravador de DXF, a ponte conta:

- camadas e atributos com cor RGB, que vão com a cor de tabela;
- camadas congeladas em janela que não existem no desenho e ficam de fora;
- splines gravadas pelos pontos de controle;
- splines periódicas gravadas como fechadas.

## O que o DWG não guarda

- **Grupo 68 do DXF (`dxf_status`, o estado da janela).** Não existe no DWG de 2000 a 2018: o DWG guarda só a situação ligada ou desligada. Por isso o `estado` é comparado só como ligado ou desligado.
- **Vínculo da cota com a parede do programa (`ligacoes[].objeto`).** Não existe em DXF nem em DWG. A prova confere só as pontas da cota, pela posição na lista.
- **Gancho da chamada (`com_gancho`).** Depois do R14 o DWG não guarda essa opção: quem abre a deduz. Há gancho quando a chamada é reta, tem texto e o último trecho faz mais de 15 graus com a horizontal.
- **Altura e largura da anotação da chamada**, de 2010 em diante.
- **Cor própria da chamada (`cor_da_chamada`)**, de 2000 em diante.

As três perdas da chamada ainda não geram aviso. O aviso entra na etapa G1.

## Limites

- A mesma biblioteca grava e lê. Se ela gravar errado e ler errado do mesmo jeito, estes testes não percebem; só o AutoCAD mostra.
- A auditoria da biblioteca não confere hachura, layout nem janela.
- O DWG não guarda o número da janela: a leitura o refaz pela ordem.
- No DWG 2000, a `VIEWPORT` sai com o ponteiro para o `VIEWPORT ENT HEADER` nulo. É um ponto a observar no AUDIT dessa versão.
- Das variáveis de cabeçalho, só a camada atual é conferida.
- Os `grupos` das janelas (opções de vista que o programa só guarda) não são conferidos.
- Casos raros de spline que nenhuma amostra cobre, deduzidos do código da biblioteca e não medidos. A etapa G1 tem de tratar ou avisar:
  - periódica com nós não presos vai como está;
  - com quantidade de nós ou de pesos incoerente vai como está e, se tiver pontos de ajuste, o DWG pode levar só eles;
  - só de ajuste e periódica perde a marca de periódica;
  - só de ajuste e com parametrização própria (bit 256 do grupo 70) perde os pontos de ajuste de 2013 em diante, ou seja, a curva toda.
- `^J`, `^M` e `^I` escritos num texto viram caractere de controle, porque é assim que o DXF os define.

## Amostras

Oito amostras, definidas em `crates/leitor_dwg/tests/comum/amostras.rs` (função `todas`). Todas são geradas no código do teste ou vêm dos arquivos de teste do `cad2d`:

1. `planta-cotada`: paredes, hachuras, textos com acento, cotas lineares e alinhadas, bloco com atributo, cor RGB e camadas desligada, congelada e travada.
2. `rico`: desenho de teste da `acadrust`, convertido, com o contorno da hachura fechado.
3. `prancha`: duas pranchas (A3 e A4), com janela travada, janela com camada congelada só nela, janela girada com contorno circular e janela desligada.
4. `cotas-ligadas`: `autocad-2020-cad22-r2018.dxf` do `cad2d`.
5. `janelas`: `autocad-2020-cad17-r2018.dxf` do `cad2d`.
6. `todas-as-cotas`: `autocad-2020-cad3-r2018.dxf` do `cad2d`, com os sete tipos de cota.
7. `curvas`: `autocad-2020-cad12-r2018.dxf` do `cad2d`, com hachuras, elipses e spline.
8. `formas`: chamadas ligadas a textos, sólido, ponto, RAY, XLINE, TRACE, 3DFACE, nomes de camada e de bloco com acento e duas janelas recortadas por polilinhas.

O exemplo grava 8 DXF e 32 DWG (8 amostras × 4 versões), 40 arquivos, mais o `manifesto.csv`.

## Como rodar

```bash
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo test -p leitor_dwg --locked --test gravacao_ponte
cargo test -p leitor_dwg --locked --test gravacao_janelas
cargo run -p leitor_dwg --release --example gerar_prova_dwg -- /tmp/prova-dwg
```

O exemplo grava, numa pasta nova, os DXF e os DWG das amostras e um `manifesto.csv`. Uma pasta que já exista e não esteja vazia é recusada.

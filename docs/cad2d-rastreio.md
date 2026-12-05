# CAD 2D, etapa 1: rastreio dos testes do Pascal

Este documento liga cada teste do original em Pascal a um teste do `cad2d` e diz o que foi
portado, o que ficou para as etapas 2 e 3 e o que difere do original.

## Origem

- Original: **CAD-Consultoria, commit `6083bc8`** (só como especificação de comportamento; o
  código em Pascal não foi traduzido linha a linha). Unidades usadas: `Cad.Documento`,
  `Cad.Dxf`, `Cad.Geometria` e os testes de `teste.dxf.pas` (`TTesteDxf`).
- Não existem nessa base `Cad.Cotas`, `Cad.Setas` (etapa 2) nem `Cad.Edicao` (etapa 3). O
  que dependia delas está nos pontos de extensão `Ganchos` (`crates/cad2d/src/documento.rs`) e
  os testes que as exigem **não foram portados**, nem com `#[ignore]`: ficam na tabela como
  "etapa 2" ou "etapa 3", com o motivo.
- `TTesteDxf` tem **75** testes publicados (`published`), mais 8 auxiliares
  (`ConferirCad2` ... `ConferirCad17`, `ConferirAutoCad`, `Pasta`). O briefing falava em 82;
  o número conferido no arquivo é 75.
- Regra de nome: o teste portado tem o mesmo nome em `snake_case` e, na linha de cima, o
  comentário `// Pascal: TTesteDxf.NomeOriginal`.

## Diferenças intencionais em relação ao Pascal

1. **`Id` no lugar de ponteiro.** No Pascal a cota ligada a uma entidade (DIMASSOC) e a janela
   recortada por um contorno guardavam o ponteiro do objeto. No Rust são `Id<Entidade2D>`
   (UUID tipado, serializável em JSON); o contorno da janela tem de estar na mesma folha.
2. **Entidades guardadas.** ELLIPSE, SPLINE, 3DFACE, RAY, XLINE e TRACE entram como
   `Forma2D::Guardada { tipo, grupos }` (uma variante do enum, sem classe própria): grupos
   sem handle, dono, reatores nem dados estendidos; o gravador põe os seus.
3. **Tipos no `modelo`.** Os tipos do documento (`Documento2D`, `Entidade2D`, `Forma2D`,
   `Cota`, `Janela`, `Folha` ...) ficam em `modelo::desenho2d`, para o `Desenho2D` do projeto
   usar o mesmo tipo sem ciclo de dependência. `cad2d::documento` os reexporta e acrescenta a
   lógica (limites, texto simples do MTEXT, ligações de cota, ganchos). O formato do arquivo do
   projeto passou de 2 para 3 (a main já o tinha subido de 1 para 2 com o Modo Arquitetura): a
   conversão 2 → 3 em `arquivo` troca o `conteudo` (texto opaco das versões 1 e 2) do desenho
   pelo `documento`; texto vazio vira documento vazio, texto não vazio vira documento vazio com
   o texto em `Documento2D::legado_texto`. Um arquivo da versão 1 passa pela cadeia 1 → 2 → 3.
4. **`Result` no lugar de exceção.** `ler_dxf` e `gravar_dxf` devolvem `Result<_, ErroDxf>`.
   Entrada truncada ou corrompida dá erro ou aviso, nunca pânico (testes em `robustez.rs`);
   contagens declaradas no arquivo (vértices, laços) são limitadas ao que sobra nele.
5. **Avisos no resultado.** `Leitura { documento, avisos }` e `Gravacao { bytes, avisos }`,
   sem repetição, no lugar do `Doc.Avisos` mutável.
6. **A gravação não muda o documento.** O gravador trabalha numa cópia (no Pascal a
   conferência antes de gravar inseria a janela 1 e tirava janelas do modelo no próprio
   documento). `folha_criada_no_programa` confere isso.
7. **Ponto fixo por repetição.** Valores derivados (limites do desenho, vetor de direção do
   MTEXT) são contas sobre coordenadas de 15 algarismos; a conta sobre o que foi relido pode
   mudar o último algarismo. `gravar_dxf_com` repete (grava, relê, grava, até 6 vezes) até os
   bytes pararem de mudar, e os avisos são os de todas as passadas (a conferência da primeira, que olha o documento dado, mais a releitura e a regravação das seguintes, sem repetição). Com isso gravar, ler e
   gravar de novo dá os mesmos bytes nos 47 arquivos de referência.
8. **Ganchos.** `Ganchos` (`redesenhar_cota`, `gerar_bloco_cota`, `garantir_bloco_de_seta`,
   `nome_da_seta`, `ligacao_por_posicao`) com o padrão da etapa 1: nada é redesenhado nem
   criado. Cota sem bloco `*D` não é gravada (aviso); cota marcada como `desatualizada` é
   gravada com o desenho antigo (aviso).
9. **Texto 1252 ambíguo.** Ver o item 1 de "Comportamento herdado".
10. **Polilinha antiga, descrição do bloco, estilo de texto da cota** (casos A1, A8 e A6, ver a
    seção dos casos): o Pascal não lia a `POLYLINE` com `VERTEX`, nem guardava o grupo 4 do
    `BLOCK`, nem o `DIMTXSTY`. Os campos novos (`Bloco::descricao`, `EstiloCota::estilo_texto`)
    têm valor padrão no JSON e não são escritos quando vazios ou `Standard`: o formato v3 já criado
    continua abrindo e voltando com os mesmos bytes.
11. **Leitura com recuperação** (caso A12): `OpcoesLeitura { recuperar }`; o padrão é estrito.

## Resumo

| Situação | Testes |
|---|---|
| portado | 42 |
| portado em parte (o resto é da etapa 2) | 4 |
| etapa 2 (precisa de `Cad.Cotas` ou `Cad.Setas`) | 29 |
| etapa 3 (precisa de `Cad.Edicao`) | 0 |
| não se aplica | 0 |
| **Total** | **75** |

Não há teste do `TTesteDxf` que dependa de `Cad.Edicao`: o único gancho da etapa 3,
`ligacao_por_posicao`, é coberto pelo padrão (nenhuma ligação) nos testes de ida e volta.

## Tabela

| Pascal (`TTesteDxf.`) | Rust (`crates/cad2d/tests/`) | Situação | Observação |
|---|---|---|---|
| `LeR2018DoAutoCad` | `dxf_basico::le_r2018_do_autocad` | portado |  |
| `LeR2000DoAutoCad` | `dxf_basico::le_r2000_do_autocad` | portado |  |
| `GravaR2000ComCabecalhoEHandles` | `dxf_basico::grava_r2000_com_cabecalho_e_handles` | portado |  |
| `IdaEVoltaMantemTudo` | `dxf_basico::ida_e_volta_mantem_tudo` | portado |  |
| `IdaEVoltaDoArquivoDoAutoCad` | `dxf_basico::ida_e_volta_do_arquivo_do_autocad` | portado |  |
| `AcentoVira1252EForaViraU` | `dxf_basico::acento_vira_1252_e_fora_vira_u` | portado |  |
| `LeUtf8EmArquivoAntigo` | `dxf_basico::le_utf8_em_arquivo_antigo` | portado |  |
| `NumeroInvariante` | `dxf_basico::numero_invariante` | portado |  |
| `RecusaBinarioEIncompleto` | `dxf_basico::recusa_binario_e_incompleto` | portado |  |
| `AvisaEntidadeNaoLida` | `dxf_basico::avisa_entidade_nao_lida` | portado |  |
| `InsercaoSemBlocoNaoEGravada` | `dxf_basico::insercao_sem_bloco_nao_e_gravada` | portado |  |
| `LimitesComBlocoGirado` | `dxf_basico::limites_com_bloco_girado` | portado |  |
| `LeHachuraEMTextR2018` | `hachura_e_mtext::le_hachura_e_mtext_r2018` | portado |  |
| `LeHachuraEMTextR2000` | `hachura_e_mtext::le_hachura_e_mtext_r2000` | portado |  |
| `IdaEVoltaHachuraEMText` | `hachura_e_mtext::ida_e_volta_hachura_e_mtext` | portado |  |
| `TextoSimplesTiraCodigos` | `hachura_e_mtext::texto_simples_tira_codigos` | portado |  |
| `MTextLongoNaoParteCodigo` | `hachura_e_mtext::mtext_longo_nao_parte_codigo` | portado |  |
| `HachuraDoUsuarioIgualAoAutoCad` | `hachura_e_mtext::hachura_do_usuario_igual_ao_autocad` | portado |  |
| `HachuraCriadaNoProgramaVolta` | `hachura_e_mtext::hachura_criada_no_programa_volta` | portado |  |
| `LimitesDeHachuraEMText` | `hachura_e_mtext::limites_de_hachura_e_mtext` | portado |  |
| `LeCotasR2018` | `cotas::le_cotas_r2018` | portado |  |
| `LeCotasR2000` | `cotas::le_cotas_r2000` | portado |  |
| `IdaEVoltaCotas` | `cotas::ida_e_volta_cotas` | portado |  |
| `CotaLinearCriadaNoPrograma` | | etapa 2 | `NovaCotaLinear` e `TextoDaCota` (Cad.Cotas). |
| `CotaSemBlocoGanhaBloco` | | etapa 2 | no original o gravador gera o bloco da cota linear/alinhada sem bloco (Cad.Cotas). Na etapa 1, com os ganchos padrão, a cota sem bloco não é gravada e avisa: `cota_sem_bloco_nao_e_gravada_e_avisa` e `cota_sem_bloco_e_de_tipo_qualquer_nao_e_gravada`. |
| `LeAjustesDeCotaR2018` | `cotas::le_ajustes_de_cota_r2018` | portado |  |
| `LeAjustesDeCotaR2000` | `cotas::le_ajustes_de_cota_r2000` | portado |  |
| `IdaEVoltaAjustesDeCota` | `cotas::ida_e_volta_ajustes_de_cota` | portado |  |
| `AjusteValeMaisQueOEstilo` | | etapa 2 | usa `GerarBlocoCota` (Cad.Cotas). A parte do modelo (`Ajustar` troca o valor em vez de repetir) está em `cota_sem_bloco_nao_e_gravada_e_avisa`. |
| `NumeroDaCotaIgualAoAutoCadR2000` | | etapa 2 | `TextoDaCota` e `GerarBlocoCota` contra o MTEXT do AutoCAD (cad6, cad4). |
| `NumeroDaCotaIgualAoAutoCadR2018` | | etapa 2 | idem, R2018. |
| `TextoMovidoEmLinhaVertical` | | etapa 2 | `GerarBlocoCota` com texto movido. |
| `TextoMovidoSemChamada` | | etapa 2 | `GerarBlocoCota` com DIMTMOVE 1. |
| `TextoNaLinhaDeChamada` | | etapa 2 | `GerarBlocoCota` e `LarguraDoTexto`. |
| `TextoForaDaLinhaComTad2NaoParalelo` | | etapa 2 | `GerarBlocoCota` com DIMTAD 2 e texto não paralelo. |
| `LinhaInteiraComToflESoxd` | | etapa 2 | `GerarBlocoCota` com os ajustes DIMTOFL e DIMSOXD. |
| `TextoDaCotaIgualAoAutoCadR2000` | | etapa 2 | `TextoDaCota` contra o do AutoCAD. |
| `TextoDaCotaIgualAoAutoCadR2018` | | etapa 2 | idem, R2018. |
| `CotaQueNaoCabeIgualAoAutoCadR2000` | | etapa 2 | compara o bloco refeito com o do AutoCAD (cad8). |
| `CotaQueNaoCabeIgualAoAutoCadR2018` | | etapa 2 | idem, R2018. |
| `CotaPendenteIgualAoAutoCadR2000` | | etapa 2 | compara o bloco refeito com o do AutoCAD (cad10); a cota 50 é uma divergência conhecida do original. |
| `CotaPendenteIgualAoAutoCadR2018` | | etapa 2 | idem, R2018. |
| `CotaDaRevisaoIgualAoAutoCadR2000` | | etapa 2 | compara o texto/bloco refeito por `GerarBlocoCota` com o do AutoCAD (cad11). |
| `CotaDaRevisaoIgualAoAutoCadR2018` | | etapa 2 | idem, R2018. |
| `CotaRestanteIgualAoAutoCadR2000` | | etapa 2 | compara o bloco refeito com o do AutoCAD (cad19); há 20 divergências conhecidas do original. |
| `CotaRestanteIgualAoAutoCadR2018` | | etapa 2 | idem, R2018. |
| `StandardAntigoGanhaTextoAcima` | `cotas::standard_antigo_ganha_texto_acima` | portado |  |
| `CaixaDoTextoPelaFonte` | | etapa 2 | `MetadeCaixaDoTexto` e `LarguraDoTexto` são do Cad.Cotas (métricas da fonte Arial). |
| `LarguraDoTextoSemCodigos` | | etapa 2 | `XDoTextoComJustificado` usa `GerarBlocoCota` e `LarguraDoTexto`. |
| `TextoSuprimidoENaoCortaALinha` | | etapa 2 | `NovaCotaLinear` e `GerarBlocoCota`. |
| `TextoDaCotaDoProgramaFicaAcima` | | etapa 2 | `NovaCotaLinear` e `TextoDaCota`. |
| `NumeroDaCotaCriadaNoPrograma` | | etapa 2 | `TextoDaCota` e `TextoDeCotaNova`. |
| `LeSetasR2018` | `cotas::le_setas_r2018` | portado |  |
| `LeSetasR2000` | `cotas::le_setas_r2000` | portado |  |
| `IdaEVoltaSetas` | `cotas::ida_e_volta_setas` | portado |  |
| `BlocosDeSetaIguaisAoAutoCad` | | etapa 2 | compara os 19 blocos de seta de `GarantirBlocoDeSeta` (Cad.Setas) com os do AutoCAD. |
| `CotaComSetasDoPrograma` | | etapa 2 | `NovaCotaLinear` e `GerarBlocoCota` (Cad.Cotas e Cad.Setas). |
| `SetaQueNaoExisteViraCheia` | `cotas::seta_que_nao_existe_vira_cheia` | portado em parte | a gravação avisa e tira do estilo e do ajuste da cota a seta que não existe; o desenho da cota nova (`NovaCotaLinear`) é da etapa 2 |
| `PadroesAusentesIguaisAoAutoCad` | `cotas::padroes_ausentes_iguais_ao_autocad` | portado em parte | só o que o AutoCAD gravou (estilos sem variável, texto de 0,18); a comparação com o bloco refeito (`GerarBlocoCota`) é da etapa 2 |
| `StandardDoProgramaLevaOsMm` | `cotas::standard_do_programa_leva_os_mm` | portado em parte | os mm do Standard do programa e a volta; o desenho da cota nova e o estilo `VAZIO` com cota criada são da etapa 2 |
| `DimlfacNoLeitorEIdaEVolta` | `cotas::dimlfac_no_leitor_e_ida_e_volta` | portado em parte | o leitor divide o 42 pelo fator, o gravador multiplica, o MTEXT do bloco do AutoCAD confere; o `TextoDaCota` do programa e a cota criada no programa são da etapa 2 |
| `ArredondamentoComNumeroGrande` | | etapa 2 | usa `TextoDeCotaNova` (Cad.Cotas): arredondamento do número da cota. |
| `GravaSemStandardQuandoOArquivoNaoTinha` | | etapa 2 | usa `NovaCotaLinear`. As partes do estilo estão em `documento_novo_grava_o_standard` e `arquivo_sem_standard_continua_sem`. |
| `LeFolhasR2018` | `folhas_e_janelas::le_folhas_r2018` | portado |  |
| `LeFolhasR2000` | `folhas_e_janelas::le_folhas_r2000` | portado |  |
| `LayoutSemBlocoAvisa` | `folhas_e_janelas::layout_sem_bloco_avisa` | portado |  |
| `IdaEVoltaFolhas` | `folhas_e_janelas::ida_e_volta_folhas` | portado |  |
| `FolhaCriadaNoPrograma` | `folhas_e_janelas::folha_criada_no_programa` | portado |  |
| `DocumentoSemFolhaGravaLayout1` | `folhas_e_janelas::documento_sem_folha_grava_layout1` | portado |  |
| `GravaExemplosParaOAutoCad` | `folhas_e_janelas::grava_exemplos_para_o_autocad` | portado |  |
| `LeJanelasCad17R2018` | `folhas_e_janelas::le_janelas_cad17_r2018` | portado |  |
| `LeJanelasCad17R2000` | `folhas_e_janelas::le_janelas_cad17_r2000` | portado |  |
| `IdaEVoltaJanelasCad17` | `folhas_e_janelas::ida_e_volta_janelas_cad17` | portado |  |
| `JanelaComContornoForaDaFolhaGravaRetangulo` | `folhas_e_janelas::janela_com_contorno_fora_da_folha_grava_retangulo` | portado |  |
| `AvisoDoContornoDiferenciaOMotivo` | `folhas_e_janelas::aviso_do_contorno_diferencia_o_motivo` | portado |  |

## Testes que só existem no Rust

| Rust | O que confere |
|---|---|
| `todos_os_dxf::ida_e_volta_de_todos_os_dxf` | os 47 `.dxf` de referência: ler, gravar, reler, mesmo conteúdo (contagens por tipo, blocos, folhas, camadas, estilos, cotas) e mesmos bytes ao gravar de novo; sem aviso ao reler o que foi gravado |
| `robustez::*` (erros) | entrada vazia, DXF binário, código ou número inválido, seção sem nome, arquivo que acaba no meio de um par, número não finito, arquivo que não existe |
| `robustez::arquivo_truncado_nunca_da_panico`, `arquivo_corrompido_nunca_da_panico`, `contagem_enorme_nao_estoura_a_memoria`, `bytes_quaisquer_nao_dao_panico` | nenhum pânico com entrada truncada, com bytes trocados ou com contagens absurdas |
| `robustez::documento_vai_e_volta_pelo_json` | JSON de `Documento2D` (serde): mesmo documento e mesmos bytes de DXF |
| `robustez::entidade_guardada_*` | guardadas voltam com os grupos; não levam handle nem dono do arquivo de origem |
| `robustez::cota_desatualizada_chama_o_gancho_de_redesenho`, `ganchos_padrao_so_aceitam_seta_que_existe`, `cota_sem_bloco_e_de_tipo_qualquer_nao_e_gravada` | pontos de extensão das etapas 2 e 3 |
| `robustez::documento_qualquer_vai_e_volta`, `texto_qualquer_volta_igual` (proptest) | documentos pequenos quaisquer (linha, círculo, arco, polilinha, texto, hachura, inserção de bloco, cota linear e guardada) e textos com acento do 1252 e de fora dele; o que volta é comparado campo a campo com o que foi dado (tolerância relativa de 1e-9), sem aviso |
| `revisao_pr18::*` | regressões da revisão do PR 18 (seção "Revisão do PR 18" abaixo) |
| `cotas::cota_sem_bloco_nao_e_gravada_e_avisa`, `documento_novo_grava_o_standard`, `arquivo_sem_standard_continua_sem` | o que o Pascal conferia com `Cad.Cotas`, na parte que não depende dele |
| `folhas_e_janelas::contorno_da_janela_e_um_id_da_mesma_folha` | o contorno da janela é um `Id` da mesma folha |
| `casos_especificacao::*` | os 20 testes dos casos A1 a A14 da especificação de comportamento (seção abaixo) |
| testes de unidade em `src/` (`texto`, `documento`) | número do DXF, `\U+XXXX`, texto 1252 ambíguo, linhas do texto, DIMLFAC |

Também há, fora do `cad2d`, os testes das conversões do formato (1 → 2 da main e 2 → 3 do
CAD 2D, em cadeia, com um exemplo real de cada versão em `crates/arquivo/tests/dados/`) e do
`Desenho2D` (`modelo`).

## Auditoria com ezdxf

O CI (Linux) instala `ezdxf==1.4.5`, grava os 47 arquivos de referência e os 4 de
`tests/dxf/casos` (A1, A6, A7/A8 e A10) com `cargo run -p cad2d --example gravar_referencias` e
roda
`crates/cad2d/tests/auditar_ezdxf.py`: cada arquivo tem de abrir, ser R2000 (`AC1015`) e ter
**zero erros** em `doc.audit()` (51 arquivos, zero erros e zero correções). O ezdxf é só ferramenta
de teste.

## Casos da especificação de comportamento (A1 a A14)

Fonte: `especificacao-comportamento.md`, seção 12 (a especificação de comportamento escrita em
palavras próprias, por sala limpa; nenhum código de terceiros foi aberto). Cada caso tem um teste em
`crates/cad2d/tests/casos_especificacao.rs`, com o comentário `// Caso A<n> da especificação de
comportamento`. Os DXF de teste são montados no próprio teste ou ficam em `tests/dxf/casos/`.

| Caso | O que pede | Situação | Teste (`casos_especificacao::`) | Observação |
|---|---|---|---|---|
| A1 | POLYLINE 2D antiga vira polilinha leve | feito | `caso_a1_polilinha_2d_antiga_vira_polilinha_leve`, `caso_a1_polilinha_3d_malha_e_ajuste_continuam_nao_lidas` | vértices, bojo (42), larguras (40, 41; as da polilinha valem para o vértice sem largura), fechada (bit 1 do 70) e elevação (30). 3D, malha, polyface e ajuste de curva ou spline continuam não lidas, com aviso `POLYLINE: n` |
| A2 | booleano 290 a 299 lido como booleano | feito | `caso_a2_booleano_290_volta_verdadeiro` | grupos 290 a 299 das entidades guardadas e do LAYOUT e da janela são normalizados para `0`/`1` (`1`, ` 1`, `1.0` valem o mesmo; o que não é número fica como veio); o 290 da camada (`imprime`) já era booleano. HELIX não existe no R2000: avisado e não lido |
| A3 | inclinação do estilo de texto em graus | já funcionava; teste novo | `caso_a3_inclinacao_do_estilo_vai_em_graus` | grupo 50 do STYLE em graus, 15 vai e volta 15, e 5 repetições de gravar e ler dão os mesmos bytes (sem acúmulo) |
| A4 | camada de fundo (underlay) girada, sem acumular | **fora da etapa 1** (depois do MVP) | `caso_a4_camada_de_fundo_e_avisada_e_nao_derruba_a_leitura` | PDFUNDERLAY, DWFUNDERLAY e DGNUNDERLAY são avisadas e não lidas; o resto do arquivo abre. A rotação em graus (nunca em radianos) fica registrada para quando entrar |
| A5 | chamada (LEADER) com direção e ligação ao texto | **fora da etapa 1** (etapa 2, junto com as cotas) | `caso_a5_chamada_e_avisada_e_nao_derruba_a_leitura` | LEADER avisada e não lida; a ligação (340) e os vetores (211 a 213) entram com o redesenho |
| A6 | estilo de cota guarda o estilo de texto pelo nome | feito | `caso_a6_estilo_de_cota_guarda_o_estilo_de_texto_pelo_nome`, `caso_a6_estilo_de_texto_inexistente_vira_standard_com_aviso`, `caso_a6_a8_json_antigo_sem_os_campos_novos_continua_abrindo` | `EstiloCota::estilo_texto` (DIMTXSTY): o handle do grupo 340 do DIMSTYLE vira o nome na leitura (o mapa handle-nome é montado varrendo o arquivo, então a ordem das tabelas não importa) e volta com o handle do STYLE na gravação. O ajuste 340 do XDATA DSTYLE da cota (1070 340, 1005 handle) é guardado como `ajustes[340] = nome`. Estilo que não existe: `Standard` com aviso, no estilo de cota e no ajuste. "ROMANS" volta "ROMANS" |
| A7 | ATTDEF invisível e constante, centralizado, largura 0,8, inclinação | já funcionava; teste novo | `caso_a7_definicao_de_atributo_volta_igual` | 70, 72, 74, 11, 41 e 51 voltam iguais, no ATTDEF e no valor do atributo da inserção |
| A8 | descrição do bloco (grupo 4) | feito | `caso_a8_descricao_do_bloco_volta_igual` | `Bloco::descricao`; o grupo 4 só é escrito se não está vazia |
| A9 | tabela com células mescladas | **fora da etapa 1** (depois do MVP) | `caso_a9_tabela_e_avisada_e_nao_derruba_a_leitura` | TABLE avisada e não lida |
| A10 | 35 entidades, uma de cada tipo, com lista fixa de diferenças | feito | `caso_a10_uma_entidade_de_cada_tipo_na_ida_e_volta`, `caso_a10_a_lista_fixa_acusa_diferenca_nova_e_diferenca_que_sumiu` | `tests/dxf/casos/a10-entidades.dxf` (gerado por `gerar-a10.py`): 60 entidades de 51 tipos (os do DXF R2000 a R2018: 14 lidos, 6 guardados, 31 não lidos; as cotas são uma de cada um dos 7 tipos). A lista `DIFERENCAS_CONHECIDAS` tem 31 itens, todos "não lida"; o teste falha se aparecer diferença nova (tipo não lido, contagem ou campo que muda na ida e volta) ou se uma conhecida sumir |
| A11 | fonte ausente: abre com fonte substituta e avisa | **exibição na etapa 2**; leitura e gravação feitas | `caso_a11_estilo_com_fonte_inexistente_abre_e_volta` | STYLE com fonte (e fonte grande) inexistente é lido e regravado sem erro, com o nome da fonte; a fonte substituta e o aviso de exibição dependem do desenho do texto (etapa 2) |
| A12 | registro estragado: recuperação, relatório, o resto abre | feito, como **opção** | `caso_a12_registro_estragado_e_pulado_no_modo_de_recuperacao`, `caso_a12_tabela_e_estrutura_no_modo_de_recuperacao` | ver abaixo |
| A13 | auditoria sem e com conserto, um único desfazer | feito | `caso_a13_auditar_nao_muda_e_consertar_tem_um_unico_desfazer`, `caso_a13_cada_problema_tem_o_seu_conserto` | `cad2d::auditoria::{auditar, consertar}`; o desfazer único é provado com o modelo (ver abaixo) |
| A14 | gravar por cima de arquivo que não é o aberto: recusado, salvo autorização | feito (no pacote); o "arquivo aberto" é do editor | `caso_a14_gravar_por_cima_de_arquivo_existente_e_recusado` | `gravar_dxf_arquivo(doc, caminho, Sobrescrever)`; ver abaixo |

**A12, a decisão.** `OpcoesLeitura { recuperar: bool }` (`ler_dxf_com`, `ler_dxf_de_arquivo_com`);
`ler_dxf` e `ler_dxf_de_arquivo` continuam estritos (o padrão), porque um arquivo que "abre
com buracos" sem o usuário saber é pior que um erro. No modo de recuperação, a entidade, o registro
de tabela ou o objeto DIMASSOC com valor numérico ilegível, ou com um grupo de código inválido
dentro dele, é pulado, e o relatório vai nos avisos: `Recuperação: item pulado, entidade LINE na
linha 12: Linha 16 do DXF: número inválido "abc" no grupo 10.` (a linha é a do nome do tipo; o motivo diz a
linha do problema). Código inválido fora de entidade vira um aviso com a quantidade. Continuam
sendo erro, nos dois modos: arquivo binário ou vazio, par incompleto, seção sem nome, valor
ilegível no cabeçalho e no cabeçalho de um bloco, e objeto LAYOUT estragado (esses dois últimos
poderiam ser tolerados também; não foi pedido).

**A13, o conserto e o desfazer.** `auditar(&Documento2D) -> RelatorioAuditoria { examinados, erros,
consertos, restantes, lista }` não muda nada; `consertar(&mut Documento2D)` conserta e devolve o
mesmo relatório (erros achados, consertos feitos, restantes após uma nova auditoria). Examinados:
as entidades de todas as listas, as camadas e os estilos de cota. Problemas e consertos: entidade
(ou atributo) em camada que não existe, ou sem nome de camada (cria a camada; nome vazio vai
para a `0`); inserção de bloco que não existe (remove, e solta as cotas ligadas a ela); tipo de
linha que não existe (por camada; na camada, `Continuous`); estilo de texto que não existe, no
texto, no MTEXT, no ATTDEF, no atributo, no estilo de cota e no ajuste 340 da cota (`Standard`,
criado se faltar); estilo de cota que não existe (`Standard`); ligação de cota ou contorno de
janela para entidade que não está na lista (solta). Em um `Projeto`, a ligação de cota para Id
inexistente já é recusada pela validação da transação; a auditoria serve ao documento solto
(aberto de DXF, antes de entrar no projeto). O "único desfazer" é uma propriedade do modelo, não
da função: o teste monta um `Projeto` com um `Desenho2D`, roda `tx.alterar(id, |d|
consertar(&mut d.documento))` numa transação, registra o `Registro` no `Historico`, e
`desfazer` devolve o projeto (e o documento) idêntico ao anterior, com um passo só; `refazer`
volta ao consertado.

**A14, o conceito de "arquivo aberto".** O pacote só sabe se o caminho existe: `Sobrescrever::Nao`
recusa com `ErroDxf::ArquivoExiste` sem tocar no arquivo, `Sobrescrever::Sim` troca. A gravação é
um temporário de nome único na mesma pasta (`.<nome>.<processo>.<n>.gravando`, criado só se não
existe), `sync_all` e então a colocação, então uma falha no meio deixa o arquivo antigo como
estava (o temporário é apagado) e uma queda de energia não deixa o arquivo vazio. `Sim` usa
`rename`; `Nao` usa `hard_link`, que falha se o destino existe (sem janela entre conferir e
criar; em sistema de arquivos sem ligação física volta a `exists` mais `rename`). Quem sabe qual
é o arquivo aberto é o editor: "Salvar" no arquivo aberto passa `Sim`; "Salvar como" num caminho
que existe e não é o aberto passa `Nao` e, se o usuário confirmar, `Sim`.

## Entidades que o leitor não lê

Entram na lista de "Entidades não lidas nesta versão (tipo: quantidade)" dos avisos e não são
gravadas:

- MLEADER, LEADER, MLINE, TOLERANCE, SHAPE;
- IMAGE, WIPEOUT, OLE2FRAME, PDF e outras referências externas;
- 3DSOLID e outros sólidos ACIS (REGION, BODY), MESH, LIGHT, proxies;
- POLYLINE 3D, malha poligonal ou de faces e polilinha com vértices de ajuste de curva ou de
  spline (bits 2, 4, 8, 16, 32 e 64 do grupo 70 da polilinha, ou vértices com os bits 1, 8, 16,
  32, 64 ou 128), avisadas como `POLYLINE: n`;
- HELIX, TABLE e camadas de fundo (PDFUNDERLAY, DWFUNDERLAY, DGNUNDERLAY), ver os casos A4 e A9;
- qualquer outro tipo fora das listas abaixo;
- VIEWPORT fora do espaço do papel (aviso "VIEWPORT fora do papel");
- entidade marcada como espaço do papel dentro de bloco comum (aviso com a quantidade);
- bloco de referência externa ou com nome repetido (aviso "Bloco ... não lido").

Lidas e interpretadas: LINE, LWPOLYLINE (e a POLYLINE 2D antiga, que vira polilinha leve), CIRCLE, ARC, TEXT, ATTDEF, ATTRIB (dentro de INSERT),
INSERT, MTEXT, HATCH, DIMENSION, POINT, SOLID, VIEWPORT. Lidas e guardadas como vieram:
ELLIPSE, SPLINE, 3DFACE, RAY, XLINE, TRACE.

## Comportamento herdado, conferir

Comportamentos do Pascal que parecem defeito (ou escolha provisória) e que o porte manteve ou
corrigiu; precisam de uma decisão:

1. **UTF-8 por valor em arquivo ANSI.** O leitor trata como UTF-8 todo texto cujos bytes são
   UTF-8 válido com acento, mesmo num arquivo `ANSI_1252` (é o que faz `le_utf8_em_arquivo_antigo`
   passar). Um texto 1252 legítimo cujos bytes formam UTF-8 válido (`Ø°` = D8 B0) seria lido
   como outro caractere. *O leitor foi mantido; o gravador do Rust escapa esse caso com
   `\U+XXXX` (achado pelo proptest). Conferir se o leitor deve decidir pelo `$DWGCODEPAGE`.*
2. **`NumeroDxf` zera valores pequenos.** Todo valor com módulo menor que `1e-12` é gravado
   como `0.0`, sem aviso, e os decimais são limitados a 15 casas (um valor de `1e-11` perde
   algarismos). Mantido; só atinge desenhos em unidades muito grandes.
3. **Papel fixo em 420 x 297.** `$LIMMAX` e os grupos 10/11 do `AcDbLayout` são sempre
   `0,0` a `420,297`, qualquer que seja o documento; a janela 1 que o gravador cria usa a
   caixa do desenho com 10% de folga (ou 297 x 210 se a folha é vazia), outro papel. Mantido.
4. **Cota que não é linear nem alinhada e está sem bloco não é gravada**, só avisa (raio,
   diâmetro, angular e ordenada precisam do bloco do AutoCAD). A cota some do arquivo.
5. **Migração do Standard antigo na leitura.** O `Standard` com exatamente DIMZIN, DIMDEC e
   DIMDSEP (78, 271, 278) ganha DIMTIH 0, DIMTOH 0 e DIMTAD 1; qualquer outro `Standard` não é
   mexido. É a regra por conteúdo do Pascal, mantida; se um arquivo do AutoCAD trouxesse só
   essas três variáveis ele seria migrado também.
6. **Divergências conhecidas do original (etapa 2).** Os testes `CotaPendente*` e
   `CotaRestante*` aceitam uma lista de cotas que o programa desenha diferente do AutoCAD
   (a 50 do cad10 e 20 do cad19, em que o AutoCAD decide a chamada "sem ordem"). Ficam para a
   etapa 2.

## Decisões técnicas da etapa 1

- Sem dependência nova: `cad2d` depende só de `modelo`; `proptest` e `serde_json` (já do
  workspace) só em `dev-dependencies`. O `Cargo.lock` só ganhou o pacote `cad2d`.
- Leitor sobre pares código/valor que são fatias da entrada (sem cópia); lê R12 a R2018
  (UTF-8 a partir do AC1021, antes ANSI_1252 com decodificação em cp1252) e grava só R2000.
- DXF de referência (47 arquivos, ~24 MB) em `crates/cad2d/tests/dxf`, commit à parte; os dos
  casos da especificação (4 arquivos pequenos e o gerador do a10) em `crates/cad2d/tests/dxf/casos`.
- `ler_dxf` e `ler_dxf_de_arquivo` seguem estritos; a recuperação é opção (`OpcoesLeitura`).
  `auditar` e `consertar` são funções livres sobre o `Documento2D` (o desfazer é do modelo).
- A suíte do `cad2d` leva poucos segundos em debug (o maior arquivo, o cad8 de 2,8 MB, vai e
  volta em menos de 2 s com as threads do teste), então não foi preciso `opt-level` nos testes.

## Revisão do PR 18: o que mudou e o que ficou

Achados da revisão independente do PR 18 e a decisão para cada um (testes em
`crates/cad2d/tests/revisao_pr18.rs`, salvo onde dito).

| Achado | Decisão |
|---|---|
| B1, memória quadrática na HATCH | Cada laço de itens (contornos, vértices, bordas, nós, controles, pontos de ajuste, linhas de padrão, traços, sementes) gasta de um orçamento por entidade igual ao número de pares dela, e o laço que não consome nenhum par é interrompido, com o aviso "Hachura com contagens maiores do que o arquivo traz". `b1_*` |
| B2, bloco que se insere a si mesmo | A caixa de cada bloco é calculada uma vez (busca em profundidade iterativa, ciclo marcado e cortado); o `NIVEL_MAXIMO` de 16 saiu. A leitura e a gravação avisam "Bloco X se insere a si mesmo". **Efeito**: numa inserção girada num ângulo que não é múltiplo de 90 graus, a caixa é a do retângulo do bloco inteiro girado, maior que a das entidades giradas uma a uma (o Pascal fazia por entidade). A diferença **cresce a cada nível de bloco girado aninhado**: a 45 graus o lado cresce até raiz de 2 vezes por nível (linha de 10 em blocos aninhados, todos a 45 graus: caixa de 7,07 de lado com 1 nível, 10 com 2, 14,14 com 3, 20 com 4 e 80 com 8; o exato dos 8 níveis é a própria linha de 10). A caixa nunca fica menor que a exata, então nada é cortado; só a vista inicial, `$EXTMIN`/`$EXTMAX` e a janela 1 criada com 10% de folga ficam folgadas demais. Sem giro, ou em múltiplos de 90, o resultado é o mesmo do Pascal. Melhoria possível (não feita): guardar por bloco os pontos extremos (fecho convexo dos cantos) em vez do retângulo e girar esses pontos em cada inserção, o que fica exato com o mesmo custo O(blocos + entidades) `b2_*` |
| B3, conflito com a main | Primeira mescla: `Cargo.toml` com `cad2d` e `fabricacao`; a main ainda estava na versão 1 do formato e os exemplos desta branch (então v2) foram regravados com os campos novos (`numero` do móvel, `proximo_numero_movel`, `pecas_por_unidade`, `conferido_em`). Segunda mescla (PR 15, Modo Arquitetura): a main subiu `VERSAO_FORMATO` para 2 com a conversão 1 → 2 dela. A conversão desta branch passou a ser a **2 → 3** (`VERSAO_FORMATO = 3`), a cadeia 1 → 2 → 3 funciona, e a conversão 1 → 2 e os exemplos v2 da main (`exemplo-v2.axarq`, `v2/`, `projeto-v2.json`, `registro-v2.json`, `projeto-completo-v2.json`) ficaram como estavam, sem regravar. Os exemplos desta branch que se chamavam v2 viraram v3 (`exemplo-v3.axarq`, `v3/`, `projeto-v3.json`, `registro-v3.json`) e foram regravados com os campos novos da main. `legado_v1` virou `legado_texto` (veio do campo reservado das versões 1 e 2). `exemplo-v1.axarq` e os exemplos v1 não foram tocados |
| I1, o ponto fixo apagava dado | A conferência (primeira passada) renomeia bloco vazio, reservado ou repetido (`NOME_2`), tira registro de camada, tipo de linha e estilos repetido ou sem nome (fica o primeiro) e tira guardada de tipo desconhecido, sempre com aviso. O ponto fixo acumula os avisos de todas as passadas e avisa se a releitura ou a regravação falham (o arquivo é o da última passada boa). `i1_*` e o teste de unidade `avisos_da_releitura_sao_propagados_e_a_falha_vira_aviso` |
| I2, grupos crus sem validação | `dxf/grupos.rs::grupo_valido`: recusa códigos de estrutura (0, 5, 102, 105, 330 a 369, 390 a 399, 480, 481, dados estendidos), quebra de linha, e valor que não bate com o tipo do código (real: 10 a 59, 110 a 149, 210 a 239, 460 a 469; inteiro: 60 a 99, 160 a 179, 270 a 289, 370 a 389, 400 a 409, 420 a 429, 440 a 459). Leitura: erro no modo estrito e entidade pulada no de recuperação (guardadas). Gravação: o grupo é descartado com aviso (guardadas, janelas, folhas e variáveis de estilo de cota). Booleanos (290 a 299) não são conferidos: o caso A2 manda o que não é número ficar como veio. `i2_*` |
| I3, `pip install --user` no Ubuntu 24.04 | `actions/setup-python@v5` (3.12) e `pip install ezdxf==1.4.5` no `ci.yml` |
| I4, testes fracos | `contagem_enorme_nao_estoura_a_memoria` agora tem `100 AcDbHatch` e confere o total de itens; o proptest compara o documento lido com o dado, campo a campo, e ganhou hachura, inserção, cota linear e guardada |
| M1, DIMLFAC minúsculo | Se a divisão estoura, a medida fica como veio, com aviso. Caixa dos limites ignora ponto não finito; a vista inicial cai no padrão, com aviso, se a largura ou o centro estouram. `m1_*` |
| M2, `gravar_dxf_arquivo` | `sync_all` antes de colocar o arquivo, temporário de nome único e criado só se não existe, `hard_link` no `Nao`. `m2_*` |
| M4 | `robustez.proptest-regressions` removido (a persistência está desligada) |
| M5 | Comentário no topo dos dois `.ps1` dizendo que os caminhos são do projeto de origem; o resto não mudou |
| M8 | Byte inválido em DXF UTF-8 é lido como 1252, com aviso (antes virava U+FFFD calado). `m8_*` |
| M9 | `versao_lida` comparada em maiúsculas ao decidir os dados de ajuste da spline. `m9_*` |

Não corrigidos:

- **M3, custo do ponto fixo** (até 6 ciclos de gravar e ler por gravação): mantido; a
  repetição é a verificação. Estabilizar os números derivados na origem fica para depois.
- **M6, `$LASTSAVEDBY` com o login do Windows nos DXF de referência**: decisão de manter (arquivos
  gravados pelo AutoCAD do autor); o cabeçalho de referência não foi limpo.
- **M7, recuperação pendente das versões 1 e 2 na primeira versão com o formato 3**: o mecanismo (pôr de
  lado o diário de outra `versao_formato`) já existia e não foi alterado. Como só o `Desenho2D`
  mudou nesta branch, os registros das versões 1 e 2 que não tocam desenho seriam válidos na 3
  e poderiam ser convertidos; a main decidiu não converter o diário (um diário de outra versão é
  guardado ao lado, intacto; testes `recuperacao_da_versao_1_...` e `..._2_...`). Isso mexe no
  pacote `arquivo` e fica para quando o formato 3 for publicado (decidir se a
  interface só explica o caso ou se converte o diário).
- **M10, precisão de `numero_dxf`**: herdado do Pascal, de propósito; já registrado em
  "Comportamento herdado, conferir" (item 2).
- **M11, a auditoria (`auditar`/`consertar`) não cobre nome de bloco ou de camada repetido, bloco
  recursivo nem guardada inválida** (a conferência da gravação já trata os três; ver a segunda passada): a conferência da gravação e a leitura já avisam desses
  casos (I1, I2, B2); incluí-los em `auditar` exige decidir o conserto de cada um (renomear,
  fundir ou remover) e fica para a etapa 2.

## Revisão do PR 18, segunda passada

Achados da segunda revisão (HEAD `9f88ad5`). Os testes novos estão em
`crates/cad2d/tests/revisao_pr18_segunda.rs` (leitura) e `revisao_pr18_segunda_gravacao.rs`
(gravação); o `m_n5` é um teste de unidade em `dxf/mod.rs`.

| Achado | Decisão |
|---|---|
| I-N1, a leitura estrita recusava a guardada com inteiro escrito como real (`70` / `8.0`) | Os grupos de código inteiro (60 a 99, 160 a 179, 270 a 289, 370 a 389, 400 a 409, 420 a 429, 440 a 459) seguem `val_inteiro_ou_real`, como o resto do leitor: `8.0`, `1e1` e ` 3.0 ` são aceitos e o valor guardado é o inteiro normalizado (`8`, `10`, `3`; a parte fracionária arredonda para o par mais próximo). O que não é número continua erro no modo estrito e pula a entidade no de recuperação. A gravação continua estrita (`grupo_valido`). `i_n1_*` |
| M-N1, DIMLFAC minúsculo zerava a medida na gravação | `medida_no_arquivo`: se o produto medida × fator não é finito, ou seria escrito como zero (menor que 1e-12) sendo a medida maior que isso, a medida vai como está, com aviso. A medida lida crua volta crua (ponto fixo). Ao reler, uma medida gravada assim é dividida de novo pelo fator: o valor de uma medida posta pela API com um DIMLFAC dessa ordem não sobrevive à ida e volta, e o aviso diz isso. `m_n1_*` |
| M-N2, guardada com grupo ruim saía sem o grupo | Valor que não bate com o tipo do código (`10 abc`, `70 1.5`, quebra de linha): a entidade inteira sai, com aviso. Grupo de estrutura (5, 330, 0...) continua saindo sozinho. Os grupos da janela e da folha continuam saindo um a um (não são geometria que fica malformada). `m_n2_*` |
| M-N3, variáveis de estilo de cota | `271 2.0` vira `271 2` na leitura. Valor que não é número: a variável é ignorada, com aviso (nos dois modos de leitura; não é erro, porque o resto do estilo é útil). `m_n3_*` |
| M-N4, caixa das inserções giradas aninhadas | **Só a documentação**: `limites` e a linha do B2 acima dizem o crescimento real (a 45 graus, até raiz de 2 por nível; 8 níveis dão 8 vezes o exato). O cálculo não mudou. A melhoria (pontos extremos por bloco) está descrita no B2 |
| M-N5, `Sobrescrever::Nao`: falha ao remover o temporário | Depois do `hard_link` o arquivo já existe: a remoção do temporário é melhor esforço e o erro é ignorado (`colocar_sem_sobrescrever`). Teste de unidade com uma remoção que falha |
| M-N6, bloco recursivo gravado | A conferência não grava a inserção que fecha o ciclo (aresta de volta de uma busca em profundidade sem recursão, na ordem dos blocos e das entidades), com aviso "fecharia um ciclo de blocos"; o resto do bloco fica. O ciclo por bloco de cota (que não se pode tirar) só avisa. O DXF `casos/bloco-que-se-insere.dxf` entra na auditoria do ezdxf no CI (antes: `104 Invalid block reference cycle`; agora 0 erros). A leitura continua só avisando ("Bloco X se insere a si mesmo"). `m_n6_*` |
| M-N7, ajuste de cota inválido sumia calado | A conferência descarta o ajuste (valor que não é número onde o código pede número, quebra de linha), com aviso. O inteiro escrito como real é aceito (o gravador arredonda). `m_n7_*` |
| Nits | Item 7 das decisões e a mensagem de `gravacao.rs` ("o arquivo é o da última passada boa"); o comentário de `grupos_da_entidade` voltou para a função certa; `exemplo_v3_axarq_nao_foi_regravado` confere o SHA-256 do `exemplo-v3.axarq` (v3 é a versão deste PR) |

Anotado, sem mudança: `crates/modelo/tests/dados/registro-v1.json` e `registro-v2.json` não são
mais lidos por nenhum teste (os `projeto-v1/v2.json` são conferidos só para ver que são
recusados); ficaram como estão, por serem históricos, junto com o `registro-v3.json` atual.

## Capacidade (decidir antes das etapas 2 e 3)

Medições da revisão do PR 18 (I5). Não bloqueia a etapa 1, que só importa e exporta, mas o
desenho 2D dentro do projeto cresce com as etapas 2 e 3 (edição) e hoje é guardado inteiro.

- O `Desenho2D.documento` vai para o `.axarq` em JSON "pretty" (`para_json` com
  `to_vec_pretty`, em `pacote.rs`), com limite de 64 MiB por entrada JSON
  (`Limites::default`, `pacote.rs:78-80`).
- A validação do projeto inteiro roda a cada transação (`validacao.rs`, que chama
  `documento_2d` para todos os desenhos).
- O registro de cada transação guarda o "antes" e o "depois" do objeto inteiro, e vai para o
  diário de recuperação e para o histórico.

Medidas (sondas s9 e s10):

| Medida | Resultado |
|---|---|
| DXF de referência (23,9 MB) em JSON | 55,0 MB (2,30 vezes) |
| 10 000 LINE | 558 bytes por linha no JSON, 3,94 vezes o DXF |
| 100 000 linhas: transação que não toca o desenho | 19,8 ms |
| 100 000 linhas: mover 1 linha | 103 ms |
| 100 000 linhas: registro da transação (vai para o diário) | 58 MB |

Por essa conta, um desenho passa de 64 MiB de JSON por volta de 120 mil linhas; daí em diante a
gravação do projeto inteiro falha (`EntradaGrande`), e cada edição de um desenho grande escreve
dezenas de MB no diário e no histórico.

Opções (nada foi implementado):

- `skip_serializing_if` nos valores padrão de `Propriedades` (reduz o JSON);
- JSON compacto (sem "pretty") para `desenhos/*.json`;
- registro por entidade, ou por diferença, para o `Desenho2D`, em vez do documento inteiro;
- validação incremental (só o que a transação tocou).

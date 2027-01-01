# CAD 2D, etapas 1, 2A, 2B, 3A, 3B e 3C: rastreio dos testes do Pascal

Este documento liga cada teste do original em Pascal a um teste do `cad2d` e diz o que foi
portado, o que ficou para a etapa 3 e o que difere do original. As seções "Etapa 2A" (cotas,
parte A), "Etapa 2B" (exibição, parte B), "Etapa 3A" (índice e seleção), "Etapa 3B" (edição) e
"Etapa 3C" (cota ligada) estão depois dos casos da especificação. **O quadro geral da etapa 3 está
no fim da "Etapa 3C".**

## Origem

- Original: **CAD-Consultoria, commit `6083bc8`** (só como especificação de comportamento; o
  código em Pascal não foi traduzido linha a linha). Unidades usadas: `Cad.Documento`,
  `Cad.Dxf`, `Cad.Geometria` e os testes de `teste.dxf.pas` (`TTesteDxf`).
- Não existem nessa base `Cad.Cotas`, `Cad.Setas` (etapa 2) nem `Cad.Edicao` (etapa 3). O
  que dependia delas está nos pontos de extensão `Ganchos` (`crates/cad2d/src/documento.rs`) e
  os testes que as exigem **não foram portados**, nem com `#[ignore]`: ficam na tabela como
  "etapa 2" ou "etapa 3", com o motivo. **Atualização da etapa 2A:** `Cad.Cotas` e `Cad.Setas`
  foram escritos (módulos `cotas`, `setas` e `fonte`), e os 29 testes "etapa 2" e os 4 "portado
  em parte" estão portados por inteiro (ver "Etapa 2A"). A base do Pascal da etapa 2A é o commit
  **`4bdf0eb`** (branch `dxf16-dimassoc`); o `TTesteDxf` dele tem os mesmos 75 testes do `6083bc8`.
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
   `nome_da_seta`, `ligacao_por_posicao`) com o padrão da etapa 1 (`GanchosPadrao`): nada é
   redesenhado nem criado. Cota sem bloco `*D` não é gravada (aviso); cota marcada como
   `desatualizada` é gravada com o desenho antigo (aviso). **Etapa 2A:** `cad2d::cotas::GanchosCotas`
   implementa os ganchos reais (redesenha, gera o bloco que falta, cria as setas); só
   `ligacao_por_posicao` continua o padrão (etapa 3). `GanchosPadrao` continua sendo o padrão de
   `gravar_dxf` e `gravar_dxf_arquivo`; `gravar_dxf_com_cotas` e `gravar_dxf_arquivo_com` são o
   caminho de alto nível com os ganchos reais.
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
| portado (etapa 1: 42; etapa 2A: 4 completados e 29 portados) | 75 |
| portado em parte | 0 |
| etapa 2 parte B (precisa de exibição) | 0 |
| etapa 3 (precisa de `Cad.Edicao`) | 0 |
| não se aplica | 0 |
| **Total** | **75** |

Não há teste do `TTesteDxf` que dependa de `Cad.Edicao`: o único gancho da etapa 3,
`ligacao_por_posicao`, era coberto pelo padrão (nenhuma ligação) nos testes de ida e volta; na
etapa 3C ele foi implementado (`GanchosCotas`) e nenhum desses testes mudou de resultado. Os totais
das outras unidades (`TTesteExibicao`, `TTesteSelecao`, `TTesteEdicao`) e o quadro geral estão em
"Etapa 3C", "Quadro geral da etapa 3".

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
| `CotaLinearCriadaNoPrograma` | `cotas_programa::cota_linear_criada_no_programa` | portado (etapa 2A) |  |
| `CotaSemBlocoGanhaBloco` | `cotas_programa::cota_sem_bloco_ganha_bloco` | portado (etapa 2A) | com os ganchos reais (`gravar_dxf_com_cotas`) a alinhada sem bloco ganha o bloco e o raio sem bloco cai, com aviso. Com os ganchos padrão da etapa 1 continua valendo `cotas::cota_sem_bloco_nao_e_gravada_e_avisa`. O aviso vem em `Gravacao::avisos`, não em `Doc.Avisos` |
| `LeAjustesDeCotaR2018` | `cotas::le_ajustes_de_cota_r2018` | portado |  |
| `LeAjustesDeCotaR2000` | `cotas::le_ajustes_de_cota_r2000` | portado |  |
| `IdaEVoltaAjustesDeCota` | `cotas::ida_e_volta_ajustes_de_cota` | portado |  |
| `AjusteValeMaisQueOEstilo` | `cotas_programa::ajuste_vale_mais_que_o_estilo` | portado (etapa 2A) |  |
| `NumeroDaCotaIgualAoAutoCadR2000` | `cotas_autocad::numero_da_cota_igual_ao_autocad_r2000` | portado (etapa 2A) | cad6 (59 cotas) e cad4 (4) |
| `NumeroDaCotaIgualAoAutoCadR2018` | `cotas_autocad::numero_da_cota_igual_ao_autocad_r2018` | portado (etapa 2A) | idem, R2018; o Standard do cad6 não diz DIMZIN nem DIMDEC |
| `TextoMovidoEmLinhaVertical` | `cotas_programa::texto_movido_em_linha_vertical` | portado (etapa 2A) |  |
| `TextoMovidoSemChamada` | `cotas_programa::texto_movido_sem_chamada` | portado (etapa 2A) |  |
| `TextoNaLinhaDeChamada` | `cotas_programa::texto_na_linha_de_chamada` | portado (etapa 2A) |  |
| `TextoForaDaLinhaComTad2NaoParalelo` | `cotas_programa::texto_fora_da_linha_com_tad2_nao_paralelo` | portado (etapa 2A) |  |
| `LinhaInteiraComToflESoxd` | `cotas_programa::linha_inteira_com_tofl_e_soxd` | portado (etapa 2A) |  |
| `TextoDaCotaIgualAoAutoCadR2000` | `cotas_autocad::texto_da_cota_igual_ao_autocad_r2000` | portado (etapa 2A) | cad7: 682 conferidas, 0 diferentes |
| `TextoDaCotaIgualAoAutoCadR2018` | `cotas_autocad::texto_da_cota_igual_ao_autocad_r2018` | portado (etapa 2A) | idem, R2018 |
| `CotaQueNaoCabeIgualAoAutoCadR2000` | `cotas_autocad::cota_que_nao_cabe_igual_ao_autocad_r2000` | portado (etapa 2A) | cad8: 907 conferidas, 0 diferentes |
| `CotaQueNaoCabeIgualAoAutoCadR2018` | `cotas_autocad::cota_que_nao_cabe_igual_ao_autocad_r2018` | portado (etapa 2A) | idem, R2018 |
| `CotaPendenteIgualAoAutoCadR2000` | `cotas_autocad::cota_pendente_igual_ao_autocad_r2000` | portado (etapa 2A) | cad10: 463 conferidas e a lista fechada `[50]` |
| `CotaPendenteIgualAoAutoCadR2018` | `cotas_autocad::cota_pendente_igual_ao_autocad_r2018` | portado (etapa 2A) | idem, R2018 |
| `CotaDaRevisaoIgualAoAutoCadR2000` | `cotas_autocad::cota_da_revisao_igual_ao_autocad_r2000` | portado (etapa 2A) | cad11: 72 conferidas, 0 diferentes |
| `CotaDaRevisaoIgualAoAutoCadR2018` | `cotas_autocad::cota_da_revisao_igual_ao_autocad_r2018` | portado (etapa 2A) | idem, R2018 |
| `CotaRestanteIgualAoAutoCadR2000` | `cotas_autocad::cota_restante_igual_ao_autocad_r2000` | portado (etapa 2A) | cad19: 258 conferidas e a lista fechada de 20 (G3) |
| `CotaRestanteIgualAoAutoCadR2018` | `cotas_autocad::cota_restante_igual_ao_autocad_r2018` | portado (etapa 2A) | idem, R2018 |
| `StandardAntigoGanhaTextoAcima` | `cotas::standard_antigo_ganha_texto_acima` | portado |  |
| `CaixaDoTextoPelaFonte` | `cotas_programa::caixa_do_texto_pela_fonte` | portado (etapa 2A) | os números são os da Arial; a tinta vem da tabela calibrada (ver "Liberation Sans x Arial") |
| `LarguraDoTextoSemCodigos` | `cotas_programa::largura_do_texto_sem_codigos` | portado (etapa 2A) |  |
| `TextoSuprimidoENaoCortaALinha` | `cotas_programa::texto_suprimido_e_nao_corta_a_linha` | portado (etapa 2A) |  |
| `TextoDaCotaDoProgramaFicaAcima` | `cotas_programa::texto_da_cota_do_programa_fica_acima` | portado (etapa 2A) |  |
| `NumeroDaCotaCriadaNoPrograma` | `cotas_programa::numero_da_cota_criada_no_programa` | portado (etapa 2A) | `texto_de_cota_nova` (o `TextoDeCotaNova`) está em `tests/comum/cotas.rs` |
| `LeSetasR2018` | `cotas::le_setas_r2018` | portado |  |
| `LeSetasR2000` | `cotas::le_setas_r2000` | portado |  |
| `IdaEVoltaSetas` | `cotas::ida_e_volta_setas` | portado |  |
| `BlocosDeSetaIguaisAoAutoCad` | `setas::blocos_de_seta_iguais_ao_autocad` | portado (etapa 2A) | os 19 blocos |
| `CotaComSetasDoPrograma` | `cotas_programa::cota_com_setas_do_programa` | portado (etapa 2A) |  |
| `SetaQueNaoExisteViraCheia` | `cotas_programa::seta_que_nao_existe_vira_cheia` | portado (etapa 2A) | completo; a parte da etapa 1 (cota lida do cad4, ganchos padrão) ficou como `cotas::seta_que_nao_existe_e_tirada_na_gravacao` |
| `PadroesAusentesIguaisAoAutoCad` | `cotas_programa::padroes_ausentes_iguais_ao_autocad` | portado (etapa 2A) | completo: o bloco refeito é comparado com o do AutoCAD (cad9, 3 cotas, R2000 e R2018) |
| `StandardDoProgramaLevaOsMm` | `cotas_programa::standard_do_programa_leva_os_mm` | portado (etapa 2A) | completo |
| `DimlfacNoLeitorEIdaEVolta` | `cotas_programa::dimlfac_no_leitor_e_ida_e_volta` | portado (etapa 2A) | completo: texto do programa, ida e volta e a cota criada no programa |
| `ArredondamentoComNumeroGrande` | `cotas_programa::arredondamento_com_numero_grande` | portado (etapa 2A) | o arquivo inteiro do cad9 (48 cotas) está em `cotas_autocad::arredondamento_com_numero_grande_no_arquivo_do_autocad` |
| `GravaSemStandardQuandoOArquivoNaoTinha` | `cotas_programa::grava_sem_standard_quando_o_arquivo_nao_tinha` | portado (etapa 2A) | a gravação do arquivo de exemplo `cad9-sem-standard.dxf` para o AutoCAD **não** foi portada (a auditoria é a do ezdxf); as partes do estilo também estão em `cotas::documento_novo_grava_o_standard` e `cotas::arquivo_sem_standard_continua_sem` |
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
| `cotas::cota_sem_bloco_nao_e_gravada_e_avisa`, `documento_novo_grava_o_standard`, `arquivo_sem_standard_continua_sem`, `seta_que_nao_existe_e_tirada_na_gravacao` | o que o Pascal conferia com `Cad.Cotas`, na parte que não depende dele (os ganchos padrão da etapa 1) |
| `folhas_e_janelas::contorno_da_janela_e_um_id_da_mesma_folha` | o contorno da janela é um `Id` da mesma folha |
| `casos_especificacao::*` | os testes dos casos A1 a A14 e C1 a C3 da especificação de comportamento (seções abaixo) |
| `exibicao_*::*` | os testes da exibição (etapa 2B): os 42 do `TTesteExibicao` e os novos, ver "Etapa 2B" |
| `todos_os_dxf::ida_e_volta_de_todos_os_dxf_com_os_ganchos_das_cotas` | os 47 arquivos de referência com `GanchosCotas`: mesma ida e volta, mesmos bytes e mesmos avisos dos ganchos padrão (a estabilidade da etapa 1 não quebrou) |
| `cotas_robustez::*` (proptest) | cota linear e alinhada com pontos (NaN, infinito, 1e300), rotação, ajustes e texto quaisquer: sem pânico, e o que sai grava e lê de volta; largura e caixa do texto finitas; cota sem bloco de qualquer tipo grava |
| `cotas_autocad::medida_so_da_fonte_difere_do_autocad_em_numeros_conhecidos` | quantas cotas de cada arquivo ainda saem iguais ao AutoCAD só com a Liberation Sans, sem a tabela calibrada (ver "Liberation Sans x Arial") |
| `cotas_programa::gravar_com_os_ganchos_redesenha_a_cota_desatualizada` | `gravar_dxf_com_cotas` redesenha a cota marcada, e o documento dado continua marcado |
| `setas::nome_da_seta_normaliza`, `seta_encurta_linha_e_garante_o_bloco` | nomes das setas do AutoCAD e criação do bloco que falta |
| testes de unidade em `src/fonte.rs` | avanço e contorno vêm da fonte, letra que falta, fonte substituta com aviso |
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
de teste. Na etapa 2A, `cargo run -p cad2d --example gravar_cotas_do_programa -- <saida>` grava 4
arquivos com cotas feitas pelo programa (cotas novas, uma por tipo de seta, cota sem bloco e cota
mudada e redesenhada ao gravar) e o mesmo auditor foi rodado neles (ezdxf 1.4.5 num ambiente
virtual fora do repositório): 4 arquivos, 0 reprovados, 0 erros, 0 correções; e nos 52 do
`gravar_referencias`, 0 reprovados. Na etapa 2B, com a LEADER lida e gravada,
`gravar_referencias` de novo: **52 arquivos, 0 com erro**, e `gravar_cotas_do_programa`: 4 arquivos, 0
reprovados (ezdxf 1.4.5 em ambiente virtual fora do repositório). O `a10-entidades.dxf` volta com 2
LEADER que o ezdxf lê (a chamada e a ligada ao texto) e 0 erros no AUDIT.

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
| A5 | chamada (LEADER) com direção e ligação ao texto | **feito** (etapa 2B) | `caso_a5_*` (leitura, ida e volta, ligação à anotação, ligação solta, JSON) em `casos_especificacao.rs`; o desenho está em `exibicao_entidades::chamada_*` | `Forma2D::Chamada` (estilo, bandeiras, vértices, direção horizontal, os dois deslocamentos 211 a 213 e a ligação 340 como `Id` da mesma lista). A leitura resolve o handle no fim e avisa se a anotação é de tipo não lido; a gravação reserva o handle e lista a chamada entre os reatores da anotação. Ver "Etapa 2B" |
| A6 | estilo de cota guarda o estilo de texto pelo nome | feito | `caso_a6_estilo_de_cota_guarda_o_estilo_de_texto_pelo_nome`, `caso_a6_estilo_de_texto_inexistente_vira_standard_com_aviso`, `caso_a6_a8_json_antigo_sem_os_campos_novos_continua_abrindo` | `EstiloCota::estilo_texto` (DIMTXSTY): o handle do grupo 340 do DIMSTYLE vira o nome na leitura (o mapa handle-nome é montado varrendo o arquivo, então a ordem das tabelas não importa) e volta com o handle do STYLE na gravação. O ajuste 340 do XDATA DSTYLE da cota (1070 340, 1005 handle) é guardado como `ajustes[340] = nome`. Estilo que não existe: `Standard` com aviso, no estilo de cota e no ajuste. "ROMANS" volta "ROMANS" |
| A7 | ATTDEF invisível e constante, centralizado, largura 0,8, inclinação | já funcionava; teste novo | `caso_a7_definicao_de_atributo_volta_igual` | 70, 72, 74, 11, 41 e 51 voltam iguais, no ATTDEF e no valor do atributo da inserção |
| A8 | descrição do bloco (grupo 4) | feito | `caso_a8_descricao_do_bloco_volta_igual` | `Bloco::descricao`; o grupo 4 só é escrito se não está vazia |
| A9 | tabela com células mescladas | **fora da etapa 1** (depois do MVP) | `caso_a9_tabela_e_avisada_e_nao_derruba_a_leitura` | TABLE avisada e não lida |
| A10 | 35 entidades, uma de cada tipo, com lista fixa de diferenças | feito | `caso_a10_uma_entidade_de_cada_tipo_na_ida_e_volta`, `caso_a10_a_lista_fixa_acusa_diferenca_nova_e_diferenca_que_sumiu` | `tests/dxf/casos/a10-entidades.dxf` (gerado por `gerar-a10.py`): 60 entidades de 51 tipos (os do DXF R2000 a R2018: 15 lidos (agora com a chamada), 6 guardados, 30 não lidos; as cotas são uma de cada um dos 7 tipos). A lista `DIFERENCAS_CONHECIDAS` tem 30 itens (a LEADER saiu quando passou a ser lida), todos "não lida"; o teste falha se aparecer diferença nova (tipo não lido, contagem ou campo que muda na ida e volta) ou se uma conhecida sumir |
| A11 | fonte ausente: abre com fonte substituta e avisa | feito (a escolha da fonte e o aviso; o desenho do texto e o aviso por estilo na exibição, etapa 2B) | `caso_a11_estilo_com_fonte_inexistente_abre_e_volta`, `caso_a11_fonte_ausente_usa_a_substituta_e_avisa` | STYLE com fonte (e fonte grande) inexistente é lido e regravado sem erro, com o nome da fonte. `fonte::resolver_fonte_do_estilo` devolve a Liberation Sans e o aviso "Fonte X não disponível no programa; usada a Liberation Sans no lugar." para `.shx` e para fonte que o programa não tem; `arial.ttf`, vazio e `LiberationSans` não avisam. Caractere que a fonte não tem usa o `.notdef` dela |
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

## Etapa 2A: exibição e cotas, parte A

A etapa 2 do CAD 2D foi dividida em duas. A **parte A** (esta) é tudo o que as cotas pedem sem
tela: a fonte (métricas do texto), as setas, o desenho e o número da cota, os ganchos reais e os
testes. A **parte B** (exibição: tipos de linha, hachura, MTEXT desenhado, texto empilhado,
janelas, LEADER) foi feita depois: ver "Etapa 2B". A base do Pascal é o commit `4bdf0eb` (branch
`dxf16-dimassoc`), usado só como especificação de comportamento; nada foi traduzido linha a linha
e o código de terceiros (OpenCADStudio) não foi aberto (só o texto de comportamento dos casos C1 a
C7).

Commits (um por assunto): `562c664` fonte, `5d28ad6` setas, `4f452c7` cotas e ganchos,
`e8eb37d` testes; depois deles, o exemplo de auditoria e esta documentação.

### Módulos: Pascal e Rust

| Pascal | Rust | Observação |
|---|---|---|
| métricas do texto (tabela de letras da Arial em `Cad.Cotas`) | `cad2d::fonte` (`Fonte`, `MedidasDaLetra`, `ModoDeMedida`, `resolver_fonte`) | `ttf-parser` (aprovada), Liberation Sans Regular 2.1.5 embutida em `crates/cad2d/assets/`, licença OFL ao lado e aviso em `docs/fonte-liberation-sans.md` |
| `NomesDeSeta`, `NomeDaSeta`, `SetaEncurtaLinha`, `GarantirBlocoDeSeta` (`Cad.Setas`) | `cad2d::setas` (`NOMES_DE_SETA`, `nome_da_seta`, `seta_encurta_linha`, `garantir_bloco_de_seta`) | os 19 blocos iguais aos do AutoCAD |
| `NovaCotaLinear`, `NovaCotaAlinhada` | `cotas::nova_cota_linear`, `nova_cota_alinhada` | devolvem `Result<CotaNova, ErroCota>` (`id` da cota no modelo e os avisos do desenho) |
| `GerarBlocoCota` | `cotas::gerar_bloco_cota` (bloco novo) e `redesenhar_bloco_cota` (mesmo bloco, mesmo lugar na lista) | só cota linear e alinhada; as outras precisam do bloco do AutoCAD |
| `TextoDaCota`, `FatorDeEscalaLinear` | `cotas::texto_da_cota`, `documento::fator_de_escala_linear` | DIMRND, DIMDEC, DIMZIN, DIMDSEP, DIMPOST, DIMLFAC |
| `MetadeCaixaDoTexto`, `LarguraDoTexto` | `cotas::metade_da_caixa_do_texto`, `largura_do_texto` | as variantes `_no_modo` escolhem como medir (ver "Liberation Sans x Arial") |
| `RedesenharCota` (variável global de procedimento) | `Ganchos::redesenhar_cota` e `cotas::GanchosCotas` | sem estado global |
| `Doc.AtualizarCotas` | `documento::atualizar_cotas(doc, &dyn Ganchos)` e `cotas::atualizar_cotas(doc)` | mesmas mensagens de aviso |
| gravar com o redesenho ligado | `cotas::gravar_dxf_com_cotas`, `gravar_dxf_arquivo_com` | a cota sem bloco ganha o bloco, a `desatualizada` é refeita, as setas que faltam são criadas |

### Testes de `TTesteExibicao` que são só de cota

Portados no que não precisa de tela (`crates/cad2d/tests/cotas_programa.rs`, comentário
`// Pascal: TTesteExibicao.Nome`); a parte que desenha na tela foi portada na parte B
(`exibicao_cotas.rs`, ver a tabela completa em "Etapa 2B").

| Pascal (`TTesteExibicao.`) | Rust (`cotas_programa::`) | Situação |
|---|---|---|
| `CotaLinearDoPrograma` | `cota_linear_do_programa` | portado no bloco (3 linhas, 2 setas, 3 pontos na Defpoints, MTEXT no ponto do grupo 11). **Parte B:** as 6 primitivas da tela e o centro do texto desenhado |
| `CotaComTextoNoMeioQuebraALinha` | `cota_com_texto_no_meio_quebra_a_linha` | portado no bloco (4 linhas). **Parte B:** os 4 segmentos na tela |
| `CotaGiradaEAlinhadaGiramOTexto` | `cota_girada_e_alinhada_giram_o_texto` | portado no bloco (ângulo e posição do MTEXT). **Parte B:** o ângulo e o centro do texto desenhado |
| `CotasDoAutoCadCad3`, `CotasDoAutoCadCad6` | `cotas_do_autocad_cad3`, `cotas_do_autocad_cad6` | só o dado (o texto `∅800` e `%%c5.0000` está no bloco). **Parte B:** primitivas por entidade e a troca de `%%c` por `Ø` na tela |
| `SetasPorInsercao` | `setas_por_insercao` | só o dado (`INSERT` de `_ClosedBlank` em (2000,-300), escala 40, giro 180; `_Dot` em 6000 e 7000). **Parte B:** os vértices das setas expandidos e os polígonos cheios do `_Dot` |
| `CotaLinearQueNaoSeRedesenhaAvisa` | `cota_linear_que_nao_se_redesenha_avisa` | portado, com `Ganchos` que falham |
| `CotaMudadaRedesenhaNaTelaENoArquivo` | `cota_mudada_redesenha_na_tela_e_no_arquivo` | portado sem a tela: `atualizar_cotas` faz o que `X.Montar` fazia e a linha de chamada é conferida no bloco. **Parte B:** `TemVerticalEm(X, ...)` |
| `CotaMudadaQueNaoSabeRedesenharAvisa` | `cota_mudada_que_nao_sabe_redesenhar_avisa` | portado |
| `CotaMudadaPeloTextoEPeloAjuste` | `cota_mudada_pelo_texto_e_pelo_ajuste` | portado (`atualizar_cotas` no lugar de `X.Montar`) |
| `CotaMudadaSemDiferencaNaoMarca` | `cota_mudada_sem_diferenca_nao_marca` | portado (bytes iguais com `gravar_dxf_com_cotas`) |
| `CotaMudadaSemRotinaDeRedesenhoAvisa` | `cota_mudada_sem_rotina_de_redesenho_avisa` | portado com `GanchosPadrao` |

### Totais das cotas: Pascal e Rust

Cada cota do arquivo do AutoCAD é refeita pelo programa e comparada (posição e ângulo do MTEXT,
grupo 11, linhas, setas; 0,001 mm, ou 0,002 mm nos arquivos que o Pascal já tratava assim). Os
números do Pascal são os dos testes (`Esperadas` e as listas de conhecidas).

| Arquivo | Cotas | Conferidas no Pascal | Conferidas no Rust | Conhecidas diferentes (Pascal e Rust) |
|---|---|---|---|---|
| cad7 (R2000 e R2018) | 682 | 682 | 682 | 0 |
| cad8 | 907 | 907 | 907 | 0 |
| cad10 | 464 | 463 | 463 | 1 (a 50) |
| cad11 | 72 | 72 | 72 | 0 |
| cad19 | 278 | 258 | 258 | 20 (G3) |
| cad6 e cad4 (só o número) | 59 e 4 | 59 e 4 | 59 e 4 | 0 |
| cad9 (só o número) | 48 | 48 | 48 | 0 |

### Lista fechada de divergências conhecidas

No Pascal os testes `CotaPendente*` e `CotaRestante*` contam as cotas diferentes e comparam só o
**número** com o das conhecidas. No Rust a lista é um oráculo fechado: o teste falha se aparecer
uma cota diferente que não está na lista, **ou** se uma da lista passar a conferir (então o
número de conferidas muda e a lista deixa de ser igual).

- **cad10: `[50]`** (E2, DIMGAP 0, 30 graus, DIMTMOVE 1): o AutoCAD não desenha a linha de
  chamada na cota 50, mas desenha na 49 (0 grau, mesmos valores).
- **cad19: `[155, 156, 157, 158, 159, 160, 161, 162, 165, 166, 167, 169, 172, 174, 176, 177, 178,
  180, 183, 185]`** (G3, DIMGAP 0, DIMTOH 0, DIMTMOVE 1): a chamada aparece ou some sem seguir um
  limite (DIMEXE 1,2, 1,4, 1,6, 1,7, 1,9 e 2,2 com chamada; 1,25, 1,3, 1,5, 1,8 e 2,0 sem). As que
  conferem são as que o limite do programa acerta por acaso: com DIMGAP 0 a subida do texto e o
  limite da chamada dão o mesmo valor, e o AutoCAD decide no arredondamento (empate numérico).
  O G4 (DIMTMOVE 1 sem chamada, DIMASZ 3 a 6, 0 a 90 graus) confere inteiro.

São as mesmas listas do Pascal; o programa Rust erra exatamente as mesmas cotas.

### Liberation Sans x Arial

O AutoCAD mediu as cotas com a Arial; a Arial não pode ser distribuída. A Liberation Sans
Regular (SIL OFL 1.1) tem os mesmos avanços (a largura de cada letra) da Arial, mas o **desenho**
das letras, e portanto a tinta (o primeiro e o último ponto pintado de cada letra), é outro. A
posição do texto da cota depende da tinta (centro da caixa, fim do texto, onde a linha de cota é
cortada). Medido, em unidades da fonte (1466 por altura de texto), Liberation e Arial:

| Letra | início da tinta | fim da tinta | base | topo | avanço |
|---|---|---|---|---|---|
| `0` | 80 e 85 | 1059 e 1041 | -20 e -25 | 1430 e 1472 | 1139 e 1139 |
| `1` | 156 e 223 | 1039 e 763 | 0 e 0 | 1409 e 1472 | 1139 e 1139 |
| `4` | 47 e 26 | 1079 e 1040 | 0 e 0 | 1409 e 1466 | 1139 e 1139 |
| `R` | 168 e 161 | 1384 e 1453 | 0 e 0 | 1409 e 1466 | 1479 e 1479 |
| `A` | 4 e -3 | 1362 e 1369 | 0 e 0 | 1409 e 1466 | 1366 e 1369 (o avanço efetivo é o maior entre o avanço e o fim da tinta) |
| `.` | 187 e 186 | 382 e 391 | 0 e 0 | 219 e 205 | 569 e 569 |
| `+` | 100 e 114 | 1095 e 1082 | 180 e 237 | 1182 e 1206 | 1196 e 1196 |

Decisão: **o modo padrão (`ModoDeMedida::CalibradoNoAutoCad`) usa, para os 26 caracteres que o
AutoCAD mediu nos arquivos de referência** (algarismos, `. , - + =`, `m x R L A B X`, espaço,
`°`, `±`, `Ø`; a tabela `fonte::CALIBRACAO_AUTOCAD`, a mesma tabela de letras do Pascal), **a
tinta medida no AutoCAD**, e o avanço da fonte; qualquer outro caractere vem só da Liberation
Sans. `ModoDeMedida::SoDaFonte` mede tudo só pela fonte embutida. Com a tabela, os totais acima
são os do Pascal; sem ela (`cotas_autocad::medida_so_da_fonte_difere_do_autocad_em_numeros_conhecidos`,
arquivos R2000, cotas **iguais** ao AutoCAD):

| Arquivo | Cotas | Iguais só pela fonte | Iguais com a tabela |
|---|---|---|---|
| cad7 | 682 | 5 | 682 |
| cad8 | 907 | 197 | 907 |
| cad10 | 464 | 35 | 463 |
| cad11 | 72 | 2 | 72 |
| cad19 | 278 | 64 | 258 |

O desvio da posição do texto (a primeira diferença de cada cota, no maior caso do arquivo) é de
0,145 mm em X e 0,07 mm em Y no cad7 e de 0,075 e 0,054 mm no cad11; quando a largura diferente
muda a decisão de o texto caber ou não entre as setas, o desvio é de milímetros ou dezenas de
milímetros (cad10: 4,4 mm; cad19: 20 mm; cad8: 24 mm). **Dúvida aberta:** um texto digitado
com letra fora dos 26 caracteres medidos (por exemplo `TIP.`) usa a tinta da Liberation e pode
desviar do AutoCAD na ordem de décimos de mm; ampliar a tabela exige medir mais letras no AutoCAD.

Outras regras do texto (testadas em `fonte`): o espaço e o caractere sem contorno têm a tinta do
ponto final na horizontal e nada na vertical (o que o AutoCAD mede no `TEXTBOX`); **caractere que
a fonte não tem** vale o `.notdef` dela (avanço e caixa do quadrado de "letra desconhecida"), sem
tabela de outra fonte; `U+F8FC` a `U+F8FE` (o que o AutoCAD cria ao explodir `%%c`, `%%p` e `%%d`)
valem `Ø`, `±` e `°`.

### Regra do ponto Q (DIMTMOVE 1 sem chamada)

Portada **como está** no Pascal, por decisão do Felipe. Com DIMTMOVE 1, sem linha de chamada,
DIMTAD 0 e texto horizontal, Q é o ponto em que a horizontal que passa pelo ponto do texto corta
a reta da linha de cota. Se Q fica entre as pontas, o texto fica encostado no ponto do texto, a 3
DIMGAP do lado da ponta, e a linha de cota sai inteira, sem pouso (regime 2). Se Q fica fora das
pontas e o ponto do texto está a pelo menos meia caixa mais DIMASZ de Q, o texto vai para além da
cauda da linha de cota, na altura dela, e a linha de chamada vai da horizontal do texto até Q e de
Q até a cauda (regime 1); se Q cai antes do fim da cauda, Q e o ponto do texto andam ao longo da
linha até Q chegar à cauda. Nos outros casos vale o texto de fora com pouso de DIMASZ. A regra foi
conferida contra as medidas do cad19 (G4) e do cad11, que conferem inteiros; fora de DIMTAD 0 e do
texto horizontal ela não foi medida.

### Diferenças intencionais da etapa 2A

1. **Fonte**: Liberation Sans no lugar da Arial, com a tabela calibrada (acima).
2. **`Result` no lugar de exceção ou de `False`**: `nova_cota_linear`, `nova_cota_alinhada`,
   `gerar_bloco_cota` e `redesenhar_bloco_cota` devolvem `Result<_, ErroCota>` (tipo que não se
   desenha, pontos iguais, cota que não existe). Pontos não finitos e números enormes não dão
   pânico (`cotas_robustez`).
3. **Avisos no resultado**: a seta que não existe e virou a cheia aparece em
   `CotaNova::bloco.avisos`/`BlocoGerado::avisos`; a gravação avisa em `Gravacao::avisos`; não há
   `Doc.Avisos`.
4. **A gravação não muda o documento**: `gravar_dxf_com_cotas` redesenha uma cópia; a cota marcada
   como `desatualizada` do documento dado **continua marcada** (o Pascal fazia
   `AssertFalse('gravar refaz', C.Desatualizada)`). Quem quer a cota refeita no documento chama
   `atualizar_cotas`.
5. **`gerar_bloco_cota` cria sempre um bloco novo** (`*D<n>` com o primeiro número livre); o
   redesenho (`redesenhar_bloco_cota`, usado pelos ganchos e por `atualizar_cotas`) refaz no
   mesmo bloco e na mesma posição da lista, então a cota mudada não deixa bloco órfão nem muda a
   ordem do arquivo.
6. **Pontos como `(f64, f64)`** no lugar de `TPonto2D`, e o estilo é um parâmetro obrigatório
   (`"Standard"` para o padrão).
7. **Arredondamento**: `Round` do Free Pascal arredonda o meio para o par; no Rust,
   `f64::round_ties_even` (por exemplo na redução do ângulo da cota alinhada).
8. **Estilo de texto do MTEXT da cota**: o `DIMTXSTY` do estilo se existe no documento; senão
   `Standard`.
9. **`TextoDeCotaNova`** (função auxiliar do teste) está em `tests/comum/cotas.rs`, junto com
   `cota_com_ajustes`, `conferir_texto_do_arquivo` e os outros ajudantes.
10. **`GravaSemStandardQuandoOArquivoNaoTinha`** não grava o arquivo de exemplo para o AutoCAD
    (`bin\exemplos\cad9-sem-standard.dxf`); a auditoria do formato é a do ezdxf.

### O que ficou para depois

- **Etapa 2 parte B** (exibição): **feita**, ver "Etapa 2B" (tipos de linha, hachura, MTEXT
  desenhado, texto empilhado, janelas, LEADER, `%%c` por `Ø` na tela, primitivas das cotas, caso C6
  e as partes de tela dos testes `TTesteExibicao`).
- **Etapa 3, parte C** (cota ligada): **feita**, ver "Etapa 3C" (`ligacao_por_posicao`, mover a
  ponta da linha com a cota ligada, a regra de associatividade do C1 e do C2). Os casos C4, C5 e C7
  estão feitos na 3B.
- Cotas de raio, diâmetro, angular e ordenada **sem** bloco do AutoCAD (o programa só desenha a
  linear e a alinhada; as outras caem do arquivo, com aviso).
- DIMTOL, DIMLIM, DIMALT, DIMLUNIT diferente de decimal.

### Casos C1 a C7 da especificação de comportamento

| Caso | O que pede | Situação | Teste (`casos_especificacao::`) |
|---|---|---|---|
| C1 | cota alinhada entre as pontas de uma linha de 100; a ponta vai a 120 | **feito no redesenho**: marca, `atualizar_cotas`, o bloco mostra 120 e o arquivo traz 120. Mover a ponta arrastando e a associatividade 2 são da etapa 3 | `caso_c1_cota_associada_mostra_120_depois_de_mover_a_ponta` |
| C2 | a mesma cota com associatividade 1 | **feito no redesenho**: a cota não marcada não é refeita, continua 100 | `caso_c2_cota_nao_associada_continua_100` |
| C3 | texto `<> TIP.` numa medida de 25 | feito: "25 TIP." no texto da cota, no bloco e depois da ida e volta | `caso_c3_texto_com_marcador_mostra_25_tip` |
| C4 | apagar ou renomear a camada 0 | **feito** (etapa 3B): recusado, documento igual | `caso_c4_camada_zero_nao_se_apaga_nem_se_renomeia` |
| C5 | congelar a camada atual | **feito** (etapa 3B): recusado; a atual também não se apaga | `caso_c5_camada_atual_nao_se_congela` |
| C6 | objeto da camada 0 num bloco, inserido na camada PAREDE | **feito** (etapa 2B): o desenho herda a camada, a cor e o tipo de linha da inserção; o objeto da camada `0` com cor e tipo "por bloco" também | `exibicao_entidades::caso_c6_objeto_da_camada_0_herda_a_parede` |
| C7 | escala global de tipo de linha 0 ou negativa | **feito** (etapa 3B): recusada (e NaN, infinito) | `caso_c7_escala_de_tipo_de_linha_zero_ou_negativa_e_recusada` |

## Etapa 2B: exibição, parte B

A **parte B** da etapa 2 é o módulo `cad2d::exibicao`: a montagem das primitivas que a tela
desenha, sem depender de tela nenhuma (segmentos, arcos, polígonos preenchidos e textos, cada um
com camada, cor RGB, espessura, origem e recorte). `Desenho::montar` leva as primitivas a
segmentos e triângulos prontos para qualquer biblioteca gráfica. A base do Pascal é a mesma da 2A
(`4bdf0eb`, `cad.exibicao.pas` e `teste.exibicao.pas`), só como especificação de comportamento;
nada foi traduzido linha a linha e o OpenCADStudio (GPL) não foi aberto.

Commits (um por assunto): `99037b3` LEADER (caso A5), `515dfe5` módulo, `94c2135` testes de cota,
texto, entidades e C6, `7d4ebd4` testes de hachura, folhas e benchmark, `6497bf1` proptest de
robustez (e duas correções que ele achou), `f2ab032` teste do desenho da chamada (LEADER: retas e
seta cheia) e `a1ef6be` esta documentação. As correções da revisão do PR 32 vêm depois, na seção
"Correções da revisão do PR 32".

### Módulos: Pascal e Rust

| Pascal (`Cad.Exibicao`) | Rust (`cad2d::exibicao`) | Observação |
|---|---|---|
| `TExibicao` (`Montar`, `MontarFolha`, `Acrescentar`, contagens) | `Exibicao::{montar, montar_folha, montar_atualizando, montar_com_cotas, acrescentar, quantos, quantidade, limites}`, `OpcoesExibicao`, `Primitiva`, `FormaPrimitiva` | sem estado global; os avisos vão em `Exibicao::avisos` |
| inserção, camada, cor, espessura e tipo "por bloco/camada" | `montador` (cache de camada, bloco e tipo) e `cores` (`rgb_do_aci`) | o caso C6 sai daqui |
| hachura com ilhas, linhas do padrão | `hachura::calcular` | contagem geométrica de ilhas, votação otimizada |
| tipo de linha (o original só desenhava contínuo) | `tracejado` (`Padrao`, `Tracejador`, `Peca`) | contínuo pelo caminho inteiro |
| `TrechosDoMText`, texto simples, `%%` | `mtexto` (`trechos_do_mtext`, `trecho_do_texto_simples`, `trocar_porcentos`) | |
| janelas do papel, recorte por contorno | `janelas` (`ajustar_janelas_do_contorno`, `desfazer_ajuste_das_janelas`, `caixa_do_contorno`, `poligono_do_contorno`, `dentro_do_recorte`, `matriz_da_janela`) | |
| (a tela) | `desenho` (`Desenho::montar`, `contornos_do_texto`, `triangular`) | segmentos e triângulos par-ímpar; contornos das letras da Liberation Sans |

### Tabela de `TTesteExibicao`

O original tem **42** testes publicados (mais o auxiliar `ConferirCotasDoArquivo`). **Todos os 42
estão portados** (nenhum com `#[ignore]`), com o comentário `// Pascal: TTesteExibicao.Nome` na
linha de cima. Os 12 que são só de cota foram portados em dois pedaços: o dado (bloco, na 2A, em
`cotas_programa.rs`) e o que a tela mostra (2B, em `exibicao_cotas.rs`).

| Pascal (`TTesteExibicao.`) | Rust | Situação |
|---|---|---|
| `CotaLinearDoPrograma` | `exibicao_cotas::cota_linear_do_programa` | portado (as 6 primitivas e o centro do texto) |
| `CotaComTextoNoMeioQuebraALinha` | `exibicao_cotas::cota_com_texto_no_meio_quebra_a_linha` | portado |
| `CotaGiradaEAlinhadaGiramOTexto` | `exibicao_cotas::cota_girada_e_alinhada_giram_o_texto` | portado |
| `CotasDoAutoCadCad3` | `exibicao_cotas::cotas_do_autocad_cad3` | portado |
| `CotasDoAutoCadCad6` | `exibicao_cotas::cotas_do_autocad_cad6` | portado |
| `SetasPorInsercao` | `exibicao_cotas::setas_por_insercao` | portado |
| `CotaLinearQueNaoSeRedesenhaAvisa` | `cotas_programa::cota_linear_que_nao_se_redesenha_avisa` | portado na 2A (só ganchos, sem tela) |
| `CotaMudadaRedesenhaNaTelaENoArquivo` | `exibicao_cotas::cota_mudada_redesenha_na_tela_e_no_arquivo` | portado; o "gravar refaz" não vale (a gravação não muda o documento, diferença 4 da 2A) |
| `CotaMudadaQueNaoSabeRedesenharAvisa` | `exibicao_cotas::cota_mudada_que_nao_sabe_redesenhar_avisa_na_tela` | portado |
| `CotaMudadaPeloTextoEPeloAjuste` | `exibicao_cotas::cota_mudada_pelo_texto_e_pelo_ajuste` | portado |
| `CotaMudadaSemDiferencaNaoMarca` | `cotas_programa::cota_mudada_sem_diferenca_nao_marca` | portado na 2A (compara bytes; não tem tela) |
| `CotaMudadaSemRotinaDeRedesenhoAvisa` | `cotas_programa::cota_mudada_sem_rotina_de_redesenho_avisa` | portado na 2A (`GanchosPadrao`; não tem tela) |
| `TextoMultilinhaMontado` | `exibicao_texto::texto_multilinha_montado` | portado |
| `TextoEmpilhado` | `exibicao_texto::texto_empilhado` | portado |
| `CodigosDoMText` | `exibicao_texto::codigos_do_mtext` | portado |
| `TextoAlinhadoAjustaAAltura` | `exibicao_texto::texto_alinhado_ajusta_a_altura` | portado |
| `AtributoPorBloco` | `exibicao_texto::atributo_por_bloco` | portado |
| `EmpilhadoDoAutoCadCad13` | `exibicao_texto::empilhado_do_autocad_cad13` | portado (bate com o MTEXT explodido pelo AutoCAD 2020) |
| `EmpilhadoDoAutoCadCad18` | `exibicao_texto::empilhado_do_autocad_cad18` | portado, **com os desvios do y travados** (ver "Pendências") |
| `SimbolosNoEmpilhadoCad18` | `exibicao_texto::simbolos_no_empilhado_cad18` | portado |
| `InsercaoAninhadaComEspelho` | `exibicao_entidades::insercao_aninhada_com_espelho` | portado |
| `Cores` | `exibicao_entidades::cores` | portado |
| `PaletaAci` | `exibicao_entidades::paleta_aci` | portado |
| `HachuraEExtrusaoFicamDeFora` | `exibicao_entidades::hachura_e_extrusao_ficam_de_fora` | portado (a hachura sem contorno e a entidade com extrusão fora de (0,0,1) não são desenhadas, com um aviso cada) |
| `SolidoDeQuatroCantos` | `exibicao_entidades::solido_de_quatro_cantos` | portado |
| `PolilinhaComBojoELargura` | `exibicao_entidades::polilinha_com_bojo_e_largura` | portado (bojo em arco por tolerância) |
| `CamadaDesligadaOuCongeladaNaInsercao` | `exibicao_entidades::camada_desligada_ou_congelada_na_insercao` | portado |
| `BlocoQueInsereASiMesmo` | `exibicao_entidades::bloco_que_insere_a_si_mesmo` | portado |
| `LimitesDoArco` | `exibicao_entidades::limites_do_arco` | portado |
| `HachurasDoAutoCadCad12` | `exibicao_hachura::hachuras_do_autocad_cad12` | portado (bate com o EXPLODE do AutoCAD) |
| `HachuraDensaDemaisTemTeto` | `exibicao_hachura::hachura_densa_demais_tem_teto` | portado |
| `IlhaQueEncostaNaBorda` | `exibicao_hachura::ilha_que_encosta_na_borda` | portado |
| `IlhaDeNivelDoisQueEncosta` | `exibicao_hachura::ilha_de_nivel_dois_que_encosta` | portado |
| `MuitasIlhasCirculares` | `exibicao_hachura::muitas_ilhas_circulares` | portado (benchmark, números abaixo) |
| `FolhaMostraModeloNaEscalaDaJanela` | `exibicao_folhas::folha_mostra_modelo_na_escala_da_janela` | portado |
| `CamadaCongeladaSoNaJanelaCad17` | `exibicao_folhas::camada_congelada_so_na_janela_cad17` | portado |
| `RecortePorContornoCad17` | `exibicao_folhas::recorte_por_contorno_cad17` | portado |
| `VistaGiradaCad17` | `exibicao_folhas::vista_girada_cad17` | portado |
| `ContornoApagadoVoltaAoRetangulo` | `exibicao_folhas::contorno_apagado_volta_ao_retangulo` | **portado por inteiro na 3C**: apagar pela edição, a janela volta ao retângulo, o DXF grava sem o contorno, o desfazer devolve o círculo e o recorte e o DXF é igual byte a byte |
| `ContornoEditadoAcompanhaAJanela` | `exibicao_folhas::contorno_editado_acompanha_a_janela` | **portado por inteiro na 3C**: a alça do centro do círculo, o retângulo e a vista seguem (`ajustar_janelas_do_contorno` dentro da edição), a janela entra nos `ids_afetados`, um desfazer devolve tudo |
| `ContornoAchatadoNaoMudaAJanela` | `exibicao_folhas::contorno_achatado_nao_muda_a_janela` | **portado por inteiro na 3C**: as alças dos vértices, cada arrasto um passo, o desfazer do que achata devolve só o vértice, desfazer todos volta ao arquivo |
| `ContornoComExtrusaoNaoRecorta` | `exibicao_folhas::contorno_com_extrusao_nao_recorta` | portado |

Totais: 42 do original, **42 portados por inteiro** (39 na 2B e os 3 que dependiam de `TEdicao`
completados na 3C, sem `#[ignore]`). Arquivos: `exibicao_cotas.rs` (9),
`exibicao_texto.rs` (8), `exibicao_entidades.rs` (25), `exibicao_hachura.rs` (14),
`exibicao_folhas.rs` (10), `exibicao_robustez.rs` (5, proptest), mais os de `cotas_programa.rs` da 2A.

### Testes novos da 2B (sem equivalente no Pascal)

| Rust | O que confere |
|---|---|
| `exibicao_entidades::caso_c6_objeto_da_camada_0_herda_a_parede` | caso C6: objeto da camada `0` num bloco inserido na camada PAREDE herda camada, cor e tipo de linha da inserção |
| `exibicao_entidades::*tipo_de_linha*`, `escala_*`, `tracejado_*`, `ponto_do_tipo_*`, `tipo_inexistente_*` | tipos de linha: tracejado, LTSCALE x escala da entidade (a escala da inserção não conta), por camada e por bloco, contínuo pelo caminho da polilinha e do arco, ponto como segmento de comprimento zero, tipo com traços demais ou inexistente vira contínuo (com aviso quando é o caso) |
| `exibicao_entidades::estilo_com_fonte_shx_usa_a_padrao_e_avisa` | caso A11 na exibição: aviso por estilo, uma vez |
| `exibicao_entidades::chamada_vira_retas_e_seta_cheia` | LEADER desenhada (retas e seta cheia; caminho curvo em retas com aviso) |
| `exibicao_entidades::numero_nao_finito_nao_vira_primitiva`, `teto_de_primitivas_corta_com_aviso`, `blocos_em_cadeia_que_explodem_tem_teto_de_trabalho`, `nivel_maximo_de_blocos`, `escala_diferente_em_x_e_y_vira_retas` | tetos, nível máximo (16) e filtro de números não finitos |
| `casos_especificacao::caso_a5_*` | LEADER lida, gravada, ligação 340 e JSON (caso A5) |
| `exibicao_hachura::aneis_concentricos_tem_tempo_razoavel` | benchmark de anéis concêntricos (números abaixo); estilo 0 desenha todos |
| `exibicao_hachura::padrao_do_usuario_horizontal_num_quadrado`, `ilha_do_padrao_parte_a_linha`, `padrao_cruzado_e_inclinado`, `contorno_circular_recorta_o_padrao`, `contorno_de_arco_com_bojo_e_borda_de_linha`, `padrao_com_tracos_e_pontos`, `espacamento_zero_e_so_espaco_nao_desenham_e_avisam`, `hachura_degenerada_nao_trava` | padrão do usuário e do AutoCAD, ilha que parte a linha, contorno de círculo e de arco com bojo, traços e pontos, espaçamento zero com aviso, hachura degenerada |
| `exibicao_robustez::*` (proptest) | entidades com NaN, infinito e 1e300; blocos que se inserem (a si mesmos e uns aos outros); aninhamento mais fundo que o limite; hachura degenerada e MTEXT com códigos quebrados; o aninhamento de 200 níveis numa thread de 512 KiB. Afirma: sem pânico, primitivas finitas, `Desenho::montar` também finito |
| `modelo/tests/formato_v3.rs` (alterado) | o teste de variantes do formato v3 filtra a variante `Chamada` (que o exemplo v3 não tem) e ganhou teste próprio; ver "Decisões" |

### Benchmark de ilhas de hachura

`MuitasIlhasCirculares` do Pascal (círculos de raio 5, hachura de padrão, estilo 1) e os
anéis concêntricos (círculos de raio 10 a 5000, até 1750 lados cada, estilos 1 e 2). Tempo só da
montagem da hachura, em milissegundos, na máquina deste ambiente (sem `fpc` no
ambiente, então o Pascal **não foi rodado de novo**: os números dele são os que o teste
original registrava).

| Caso | Pascal (medido no original) | Limite do teste Pascal | Rust, debug | Rust, release | Limite nos testes Rust |
|---|---|---|---|---|---|
| 100 ilhas circulares | 0 a 15 ms | 8000 ms | 0,67 ms | 0,25 ms | 8000 ms |
| 500 ilhas circulares | 16 a 32 ms | 2000 ms | ~5 ms | 1,46 ms | 2000 ms |
| 1000 ilhas circulares | 62 ms | 8000 ms | ~15 ms | 3,36 ms | 8000 ms |
| 100 anéis concêntricos (estilo 1 / 2) | sem medida | sem limite | 9,1 / 5,3 ms | 2,8 / 1,6 ms | 8000 ms |
| 300 anéis concêntricos (estilo 1 / 2) | sem medida | sem limite | 49 / 27 ms | 13,4 / 8,1 ms | 8000 ms |
| 500 anéis concêntricos (estilo 1 / 2) | sem medida | sem limite | 97 / 59 ms | 26,9 / 17,4 ms | 8000 ms |

Conclusão: nas ilhas circulares o Rust é igual ou mais rápido que o Pascal (em release, de 10 a
20 vezes mais rápido com 500 e 1000 ilhas), muito abaixo do limite folgado (2 s e 8 s, os do original). Os limites ficaram assim
de propósito: o teste só deve falhar se o algoritmo piorar muito, não por barulho da máquina
(os testes rodam em debug, sem otimização). Os anéis concêntricos (500 círculos de até 1750 lados
cada) não existem no Pascal; ficam com o limite folgado de 8 s e levam menos de 100 ms em debug.

### Diferenças intencionais da etapa 2B

1. **Arco por tolerância em mm, não por graus.** O Pascal dividia o arco em passos de 5° e o
   círculo em 72 lados (bojo e círculo de janela também). O Rust usa `OpcoesExibicao::tolerancia_mm`
   (padrão 0,01 mm): o passo é `2·acos(1 − tol/r)`, limitado entre 0,1° e 45° (no máximo 3600 lados
   por volta). A tolerância é convertida pela unidade do desenho (`$INSUNITS`). Um círculo
   pequeno continua tendo poucos lados; um grande não fica poligonal. O contorno circular de janela
   tem sempre um número de lados múltiplo de 4, para os quadrantes caírem em vértices.
2. **Tipos de linha desenhados.** O Pascal só mostrava linha contínua. A escala é `$LTSCALE` x a
   escala da entidade (grupo 48); a escala da inserção **não** entra; o padrão continua pelo
   caminho da polilinha e do arco (não recomeça a cada trecho). Por camada e por bloco funcionam.
3. **Hachura por ilhas contadas geometricamente.** A linha que passa pela borda de uma ilha não é
   desenhada onde está sobre a borda (só se subtrai esse pedaço, o resto da linha fica).
4. **Tetos de trabalho** (o Pascal só tinha o das linhas de hachura): `teto_de_primitivas`
   (500 000 depois da revisão do PR 32; eram 5 000 000), `teto_de_tracos` (20 000),
   `teto_de_linhas_de_hachura` (50 000), os tetos de pontos, de trabalho da hachura e de texto
   (tabela em `exibicao/mod.rs` e na seção "Correções da revisão do PR 32") e um teto de
   visitas de bloco (4 x o de primitivas). Ao chegar a um teto a montagem **para com aviso**, não
   dá pânico nem fica sem fim. Nível de aninhamento máximo 16 (`NIVEL_MAXIMO`).
5. **Número não finito**: entidade com NaN ou infinito é descartada, a montagem continua. Se um
   número finito estoura na conta (1e300 x escala), `Desenho::montar` descarta o segmento ou
   triângulo que ficou infinito.
6. **Aviso de fonte por estilo** (caso A11): `.shx` ou fonte que o programa não tem usa a Liberation
   Sans e avisa, uma vez por estilo.
7. **Cotas só pelo bloco `*D`**: a exibição não redesenha a cota; desenha o bloco que o arquivo
   (ou `atualizar_cotas`) deixou. A troca de `%%c` por `Ø` é feita na hora de desenhar.
8. **Chamada (LEADER)** desenhada como retas e seta cheia na primeira ponta (comprimento DIMASZ
   x DIMSCALE, largura 1/3; DIMASZ ausente vale 0,18 e DIMLDRBLK simples, cheia ou `_None`, é
   respeitado: ver M2 na seção da revisão). Caminho curvo (spline) vira retas, com aviso; a cor
   DIMCLRD da chamada não é aplicada (usa a da entidade).
9. **`#![allow(clippy::neg_cmp_op_on_partial_ord)]`** em `exibicao/mod.rs`: o `!(x > 0.0)` é o
   jeito de rejeitar NaN junto com o zero e o negativo; trocar por `x <= 0.0` deixaria o NaN passar.

### Pendências da etapa 2B

- **Posição vertical do texto empilhado** (`\S`): travada no teste do `cad18` por uma **tabela de
  desvios** (cada linha traz o desvio, em mm, entre o y que o programa calcula e o y do MTEXT
  explodido pelo AutoCAD). As constantes do empilhado foram medidas só com a altura 10.
  **[CONFERIR] no AutoCAD** com outras alturas, antes de apertar a tolerância.
- **Fonte única**: o texto é desenhado com a Liberation Sans Regular (calibrada contra a Arial, ver
  "Liberation Sans x Arial"). Estilo com fonte diferente de Arial usa a mesma, e letra fora da
  tabela calibrada cai no contorno da fonte. A tabela calibrada **não foi mexida**.
- **TEXT**: inclinação (oblíqua) e "geração" (espelho e de cabeça para baixo) do estilo não são
  aplicadas ao contorno da letra.
- **Recorte de janela**: o recorte é um polígono por tolerância (item 1 acima), não a curva exata
  do AutoCAD. Janela dentro de janela é ignorada (não aparece).
- **[CONFERIR] no AutoCAD**: o ajuste do retângulo da janela quando o contorno de recorte é movido
  (`ajustar_janelas_do_contorno`; o centro da vista compensa e o conteúdo fica parado).
- **Etapa 3** (edição, `Cad.Edicao`): alças e desfazer do contorno de janela, apagar pela seleção,
  e os casos C4, C5 e C7. S, P e E (as três mudanças de edição) são só anotadas aqui e **não** foram
  feitas.
- **Chamada**: spline em retas e a cor DIMCLRD, ver o item 8.

### Decisões e dúvidas da etapa 2B

- **Formato do `.axarq` não mudou.** A variante `Forma2D::Chamada` só aparece no JSON de documento
  que tenha uma chamada; documento sem chamada serializa igual (campos novos têm valor padrão e
  não são escritos quando vazios). O `exemplo-v3.axarq` **não foi regravado** e mantém o SHA, e as
  fixtures v1, v2 e v3 também. **A versão do formato não subiu.** Dúvida para o responsável: um
  leitor v3 antigo recusaria um arquivo com chamada (variante desconhecida); se isso for um
  problema, é preciso decidir se a chamada pede o formato v4. Por isso o `formato_v3.rs` foi
  alterado só para filtrar a variante nova (com teste próprio), sem enfraquecer o resto.
- **Tolerância configurável**, e não fixa, porque a tela quer 0,01 mm e a impressão quer menos.
- **O proptest achou dois defeitos reais**, já corrigidos: o índice da reta da hachura estourava
  (`i64`, subtração) com escala enorme, e `Desenho::montar` devolvia segmentos e triângulos com
  infinito quando uma altura de 1e300 estourava nos contornos das letras.
- **Pilha de 512 KiB nos testes.** Como no CI, a variável vai pelo `runner` do cargo
  (`CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="env RUST_MIN_STACK=524288" cargo test -p cad2d
  --lib --bins --tests`), não pelo ambiente do comando: com `RUST_MIN_STACK` no ambiente o próprio
  `rustc` (e o rustdoc, dos doctests) estoura a pilha e pode contaminar o `target/`. Foi o que
  aconteceu uma vez nesta etapa (o `rustc` deu SIGSEGV até o `target/.rustc_info.json` ser
  refeito); não é problema do código.

## Correções da revisão do PR 32

A revisão Opus do PR 32 (`revisao-pr32.md`, com 25 sondas) achou um bloqueador (B1), cinco
importantes (I1 a I5) e seis menores (M1 a M6). Tudo abaixo foi corrigido em commits locais
temáticos, na ordem do relatório, cada achado com teste que **falhava antes** e passa depois (as
sondas viraram testes permanentes nos arquivos de teste que já existiam). Nada foi enviado ao
GitHub.

Commits: `5a401e9` (B1 e I4), `f3f617c` (I1), `6ad620d` (I2, I3 e M1), `5310ba8` (M2 e M3),
`cfb02b7` (I5); esta seção e a linha de M6 em `docs/fonte-liberation-sans.md` vão no commit de
documentação.

| Achado | O que mudou | Teste que cobre |
|---|---|---|
| **B1** memória e tempo da exibição com entrada hostil (40 mil vértices com bojo abortavam o processo com 2,6 GB; 4 mil geravam 230 MB) | tetos globais de pontos por montagem e por entidade, orçamento de lados repartido entre os arcos com mínimo de qualidade por volta (`OrcamentoDeLados`), tetos de caracteres e de pontos de texto, de segmentos e triângulos do `Desenho`; ao estourar, simplifica (arco com menos lados, nunca menos que o mínimo) ou omite **com aviso**; nunca aborta. Garantia escrita em `exibicao/mod.rs` com os valores reais | `exibicao_memoria::entradas_hostis_ficam_nos_tetos_de_memoria` (pico `VmHWM`, arquivo de um só teste); em `exibicao_robustez`: `tetos_padrao_sao_os_documentados`, `hachura_solida_com_bojos_enormes_tem_teto_de_pontos`, `polilinha_larga_com_bojos_enormes_tem_teto_de_pontos`, `polilinha_fina_com_bojos_sob_escala_nao_uniforme_tem_teto`, `contorno_de_janela_com_bojos_enormes_tem_teto_de_pontos`, `arco_perde_lados_mas_guarda_o_minimo_de_qualidade`, `teto_de_pontos_da_montagem_vale_para_o_desenho_todo`, `texto_enorme_tem_teto_de_segmentos_e_triangulos`, `texto_de_muitas_letras_tem_teto_de_pontos_por_trecho`, `texto_normal_nao_multiplica_triangulos_pelo_numero_de_letras`, `texto_grande_inserido_muitas_vezes_tem_teto_de_caracteres`; unidade `geometria::orcamento_reparte_e_respeita_o_minimo` e `desenho::triangulos_alem_do_maximo_dao_falha_de_teto` |
| **I1** LEADER com 0 ou 1 vértice gravada como entidade que o ezdxf apaga | a leitura avisa ("lida, mas não será gravada") e **guarda** a LEADER no documento e no `.axarq` (nada do usuário se perde); a gravação não escreve a entidade e avisa, também dentro de bloco; a conferência remove a LEADER inválida só da cópia que vai para o DXF | `casos_especificacao::caso_a5_chamada_com_menos_de_2_vertices_e_lida_com_aviso_e_nao_e_gravada` (ida e volta com bytes estáveis; a auditoria do ezdxf sobre o DXF gravado foi rodada à parte e não acusa `Deleted entity`) e a fixture `tests/dxf/casos/a5-leader-com-0-1-e-2-vertices.dxf` |
| **I2** `redesenhar_bloco_cota_no_modo` sobrescrevia bloco que não era `*D` da cota | só redesenha bloco exclusivo da cota (nome `*D` e sem outra cota ou inserção que o use); caso contrário cria bloco novo | `cotas_programa::redesenho_nao_sobrescreve_bloco_de_usuario`, `redesenho_nao_mexe_em_bloco_usado_por_insercao`, `redesenho_de_cota_que_divide_o_bloco_nao_muda_a_outra` (os casos s08 e s09) |
| **I3** `nova_cota_*` com NaN ou infinito | devolve `ErroCota::NumeroInvalido`; o proptest de `cotas_robustez` passou a exigir que a cota aceita seja gravada e relida | `cotas_robustez::cota_nova_com_numero_nao_finito_e_recusada`, `redesenho_de_cota_com_numero_nao_finito_e_recusado` e o proptest estrito |
| **I4** padrão de hachura: trabalho = linhas x pedaços do contorno (50 mil lados com espaçamento 0,01 levavam 14,5 s) | varredura por família de retas (cada reta olha só os pedaços que cruza, lista ativa) e teto de trabalho de 20 000 000 visitas, com aviso | `exibicao_hachura::padrao_denso_em_contorno_de_muitos_lados_nao_e_linhas_vezes_pedacos`, `padrao_com_trabalho_demais_corta_com_aviso`, `padrao_com_espacamento_negativo_da_as_mesmas_retas`; as saídas das hachuras antigas seguem iguais (`exibicao_hachura` inteiro) |
| **I5** chamada fora dos fixtures do formato | decisão assumida **manter v3**: ouro novo `crates/modelo/tests/dados/entidades-com-chamada-v3.json`, nenhum fixture existente regravado, SHA-256 do `exemplo-v3.axarq` intacto (`74e5689b573ec89fea397d99212a582042ac9fece2caddd980f0a8f2f15cab91`) | `modelo/tests/formato_v3.rs::ouro_da_chamada_abre_e_e_igual_ao_esperado` e `ouro_da_chamada_faz_ida_e_volta` |
| **M1** DIMRND minúsculo dava "inf" | o arredondamento ignora passo não utilizável | `cotas_robustez::dimrnd_minusculo_nao_vira_inf` |
| **M2** seta da chamada sem DIMASZ | usa o padrão 0,18; DIMLDRBLK vazio (cheia) e `_None` (sem seta) são respeitados; outro tipo vira seta cheia com aviso | `exibicao_entidades::seta_da_chamada_usa_o_dimasz_padrao_e_o_dimldrblk` |
| **M3** chamada ligada a anotação fora de `soltar_ligacoes` e da auditoria; aviso enganoso na chamada ligada a si mesma | `soltar_ligacoes` solta a anotação da chamada; a auditoria acha e conserta (`Acao::SoltarAnotacao`); a chamada ligada a si mesma tem aviso próprio | `casos_especificacao::caso_a5_soltar_ligacoes_solta_a_anotacao_da_chamada`, `caso_a5_auditoria_acha_e_conserta_a_anotacao_da_chamada`, `caso_a5_chamada_ligada_a_si_mesma_tem_aviso_proprio` |
| **M4** o `leitor_dwg` não lê LEADER (DXF e DWG dão documentos diferentes) | **Resolvido na etapa 3C**: o conversor lê a LEADER como `Forma2D::Chamada` e liga a anotação (ver "Etapa 3C: M4") | `leitor_dwg/tests/conversao_chamada.rs` (4 testes, entre eles o oráculo DWG x DXF) |
| **M5** `atualizar_cotas` é quadrático (8 000 cotas: 0,47 s em release) | só registrado; correção futura: índice `Id -> (lista, posição)` montado uma vez, antes de a etapa 3 marcar todas as cotas numa troca de estilo. A correção de I2 acrescenta uma busca linear por cota (para saber se o bloco é usado por outra cota ou inserção), que entra na mesma conta e some com o índice. **Resolvido na etapa 3A** (índice e redesenho em lote: 8 000 cotas, de 6,2 s para 0,12 s em release; ver "Etapa 3A") | `indice_tempo::oito_mil_cotas_desatualizadas_nao_sao_quadraticas` |
| **M6** origem da tabela `CALIBRACAO_AUTOCAD` | uma seção em `docs/fonte-liberation-sans.md` (são medidas, sem código nem fonte copiados) | |

### Os tetos da exibição, com números reais

Valores padrão (a tabela completa, com a memória no teto, está em `exibicao/mod.rs`, e o teste
`tetos_padrao_sao_os_documentados` os fixa): primitivas 500 000 (eram 5 000 000); pontos de
polígono por montagem 2 000 000; pontos por entidade 500 000; no máximo 4096 lados por arco e no
mínimo 16 por volta; 200 000 pedaços de contorno por hachura; trabalho do padrão de hachura
20 000 000 visitas (mais o teto da montagem inteira, ver a seção seguinte); texto: 10 000 letras e 200 000 pontos de contorno por trecho, 4 000 000
caracteres por montagem; `Desenho` com no máximo 1 000 000 segmentos e triângulos. No pior caso a
`Exibicao` passa pouco de 120 MB e o `Desenho` de 144 MB.

Medidos neste ambiente (Linux, `cargo test --release`):

| Caso | Antes | Depois |
|---|---|---|
| hachura sólida, 40 000 vértices com bojo 1e6 | aborto (2,6 GB pedidos) | pico do processo 90 MB |
| polilinha larga, 40 000 vértices com bojo | centenas de MB | pico 90 MB |
| 100 hachuras de 4 000 vértices com bojo | 230 MB cada | pico 90 MB (teto de pontos da montagem toda) |
| `Desenho` no teto de 1 milhão de segmentos | sem teto | pico 157 MB (limite do teste: 300 MB) |
| padrão 0,01 em 10 000 / 50 000 lados | 1 s / 14,5 s | 8,2 ms / 12,7 ms |
| 100 / 500 / 1000 ilhas circulares (estilo 1) | 0,25 / 1,46 / 3,36 ms | 0,19 / 0,82 / 2,30 ms |
| 100 / 300 / 500 anéis concêntricos (estilo 1) | 2,8 / 13,4 / 26,9 ms | 2,7 / 13,3 / 19,6 ms |

O benchmark de ilhas não piorou (a tabela "Benchmark de ilhas de hachura" acima segue valendo).
O custo do texto é de uns 1 µs por caractere; com o teto de 4 milhões de caracteres por montagem,
um MTEXT único de 2 MB ainda é desenhado, mas vários grandes inseridos muitas vezes são cortados
com aviso.

### Pendências e observações desta rodada

- **M4**: o `leitor_dwg` não lia a LEADER; DXF e DWG do mesmo desenho davam documentos diferentes. **Resolvido na etapa 3C.**
- **M5**: `atualizar_cotas` quadrático; índice `Id -> (lista, posição)` fica para antes da etapa 3. **Resolvido na etapa 3A.**
- **DIMLDRBLK**: só a seta cheia e a `_None` são tratadas; as outras formas de seta da chamada
  (`_Open`, `_Dot` etc.) saem como seta cheia, com aviso.
- **Auditoria**: confere a anotação da chamada, mas **não** confere o estilo (`estilo`) dela.
- **Tetos**: com 120 MB da `Exibicao` mais 144 MB do `Desenho` no pior caso, um desenho que
  precise de mais que isso é cortado com aviso. Os tetos da `Exibicao` são campos de
  `OpcoesExibicao` e podem subir (o custo em memória está na tabela de `exibicao/mod.rs`); o teto
  do `Desenho` (`TETO_DE_SAIDA`, 1 milhão) **não** é campo de `OpcoesExibicao`: é o parâmetro de
  `Desenho::montar_com_teto` (a revisão da segunda passada, N9, apontou o texto antigo, que dizia
  o contrário).
- **I5**: se o Felipe escolher o formato **v4** em vez de manter v3, o ouro da chamada é
  regravado junto com os demais exemplos.

## Correções da segunda revisão do PR 32

A segunda revisão Opus do PR 32 (`revisao-pr32-segunda.md`, 18 sondas `t01` a `t18` e um teste
diferencial da varredura) aprovou as correções da primeira com dois importantes (N1, N2), cinco
menores com correção (N4, N6, N7, N9 e, se fácil, N5) e três só para registro (N3, N5, N8). Tudo
abaixo foi corrigido em commits locais temáticos, cada achado com teste permanente que **falha antes**
e passa depois (medido na árvore anterior: 8 dos 9 testes de `exibicao_tempo.rs` falham antes, o
nono é a garantia de que o cache não muda o resultado; os 3 testes novos de `cotas_robustez.rs`
falham antes (o quarto, alterado, só ganhou a asserção que o comentário prometia); o de N2 falha com os seis DXF cortados). Nada foi enviado ao GitHub.

Commits: `6bdadda` (N2), `c79f301` (N1, N4 e N5), `062a9a8` (N6 e N7); N9 e esta seção vão no
commit de documentação.

| Achado | O que mudou | Teste que cobre |
|---|---|---|
| **N1** tempo da montagem sem teto: a mesma hachura de padrão (ou janela) em muitas cópias de bloco refazia o contorno, as famílias e as ilhas a cada cópia | (a) a montagem guarda o `HachuraCalculada` por (hachura, tolerância local, limite de pontos), no máximo 1 milhão de pontos (16 MB), e a conferência de números finitos das hachuras e das polilinhas grandes também fica guardada (era O(tamanho) por visita); (b) contador de trabalho da montagem inteira, `TETO_DE_TRABALHO_DA_MONTAGEM` = 10 milhões de unidades (opção `teto_de_trabalho_da_montagem`; 1 unidade custa de 25 a 30 ns em release): preparo dos contornos (2 por pedaço, 1 por 4 pontos), aninhamento das ilhas (1/4 por par de contornos e 1/8 por lado a cada ponto conferido dentro da caixa), preparo de cada família de linhas (1 por pedaço mais `log2(pedaços)/16` por pedaço, mais 1 por 16 pontos) e visitas da varredura; ao estourar, a hachura sem ilhas calculadas não é desenhada (o padrão, só em parte) e as seguintes não são, sempre com aviso "trabalho demais"; (c) janela dentro de bloco ou de janela não monta o polígono do contorno (só confere se ele vale como borda). O teto por hachura (`TETO_DE_TRABALHO_DE_HACHURA`, 20 milhões de visitas do padrão) segue como era | `exibicao_tempo::novecentas_copias_de_uma_hachura_grande_nao_recalculam_o_contorno`, `leque_de_tres_niveis_de_hachura_grande_termina_em_poucos_segundos`, `hachura_em_cache_sai_igual_a_calculada_a_cada_copia`, `mil_familias_de_linhas_cortam_com_aviso_dentro_do_teto`, `vinte_mil_aneis_concentricos_cortam_com_aviso_dentro_do_teto`, `teto_de_trabalho_da_montagem_soma_as_hachuras_e_avisa`, `janela_dentro_de_bloco_inserido_muitas_vezes_nao_monta_o_contorno` (sondas t01, t03, t10, t18) |
| **N2** o teto de 1 milhão do `Desenho` cortava cad7, cad8 e cad10 com tolerância 0,01 (cerca de 600 triângulos por letra) | cada curva de letra é ligada em tantas retas quantas a flecha pede (limite `M/(4n²)` da curva de segundo grau e `3M/(4n²)` da de terceiro, `Contorno::poligonos_com_flecha`; 1 reta nas curvas quase retas, no máximo 32), em vez de 16 em todas. A flecha é respeitada (testada contra a curva fina). O `TETO_DE_SAIDA` ficou em 1 milhão | `exibicao_desenho_referencias::desenho_de_todos_os_dxf_de_referencia_sai_inteiro` (monta o `Desenho` do modelo e de cada folha dos 53 DXF de `tests/dxf`, com os de `casos`, na tolerância 0,01; exige nenhum aviso de corte ou teto e o maior desenho a 60% do teto); `fonte::letra_ligada_pela_flecha_respeita_a_flecha_e_usa_poucos_pontos` e `flecha_que_nao_e_positiva_usa_retas_fixas` |
| **N3** a repartição igual do orçamento reduz lados e avisa sem precisar | **pendência conhecida**: `OrcamentoDeLados::pedir` reparte `restante / arcos`; o círculo de 30 m com 200 furos (12 487 pontos, muito abaixo do teto) perde lados e avisa. Correção futura: duas passadas (se a soma dos ideais cabe, todos ficam com o ideal; senão reparte proporcionalmente, respeitando o mínimo). O comentário de `geometria.rs` que promete "só perde lados quando o total não cabe" está inexato até lá | |
| **N4** com o teto de pontos de polígonos gasto, sumiam também a hachura de padrão e a polilinha fina com bojo sob escala não uniforme, com aviso de "polígono" | o limite que sobra do teto global só vale para o que vira polígono (hachura sólida, polilinha com largura); a hachura de padrão e a polilinha fina usam só o teto por entidade. O aviso só fala do que sumiu | `exibicao_tempo::teto_de_pontos_de_poligonos_gasto_nao_derruba_o_que_nao_e_poligono` (sonda t09) |
| **N5** bojo de ruído (1e-6): a varredura visitava todos os pedaços e o teto de trabalho cortava a hachura | resolvido (era fácil e seguro): o intervalo de uma cônica na normal é o do arco (as pontas e, só se o ângulo do extremo cai dentro do arco, `c ± r`). Diferencial contra a árvore de `ae57787` (400 hachuras aleatórias, círculos, bojos, estilos 0/1/2, espaçamento negativo, vértices na grade, mais as hachuras dos DXF de teste): saída idêntica byte a byte (23 015 linhas); a exibição inteira (modelo e folhas dos 53 DXF, 59 057 linhas) idêntica também, fora o caso A5, que a árvore antiga não lê | `exibicao_tempo::bojo_de_ruido_nao_faz_a_varredura_visitar_todos_os_pedacos` (sonda t04) |
| **N6** o aviso do I2 ("ganhou o bloco próprio") se perdia no gancho | `Ganchos` ganhou `redesenhar_cota_avisando` e `gerar_bloco_cota_avisando` (padrão: o método antigo, sem avisos, então compatível); `GanchosCotas` devolve os avisos do `BlocoGerado`; `atualizar_cotas`, a gravação (`gravar_dxf_com_cotas`) e `Exibicao::montar_com_cotas` os repassam | `cotas_robustez::aviso_do_bloco_dividido_chega_por_atualizar_gravar_e_exibir` (sonda t13) |
| **N7** `mudar_ponto` aceitava NaN; comentário de teste afirmava o que ele não conferia; `Defpoints` sobrando | `mudar_ponto` recusa ponto com NaN ou infinito (`false`, nada muda, não marca); o desenho recusado por número não finito desfaz a camada `Defpoints` e os blocos de seta que criou; o comentário em `cotas_robustez` agora diz a verdade (a cota guardada com NaN pela API de dados faz o documento **não gravar**, política anterior ao PR: qualquer entidade com NaN impede a gravação) e o teste confere | `cotas_robustez::mudar_ponto_recusa_numero_nao_finito`, `desenho_recusado_nao_deixa_camada_nem_bloco_para_tras`, `redesenho_de_cota_com_numero_nao_finito_e_recusado` (sondas t11 e t12) |
| **N8** hachura sólida cortada no meio do contorno desenha uma forma errada | **pendência conhecida**: quando nem o mínimo de 16 lados por volta cabe, o contorno é truncado e o anel parcial se fecha numa corda (`hachura.rs`, `l.truncate(mantidos)`); tem aviso e só acontece com entrada hostil (40 mil bojos de quase uma volta). Correção futura: descartar a hachura inteira ou cair para 2 pontos por arco | |
| **N9** frases do rastreio | a LEADER é lida e guardada, só não é gravada com menos de 2 vértices (linha do I1); o teto do `Desenho` não é campo de `OpcoesExibicao` (observação em "Pendências e observações desta rodada") | |

### Números antes e depois (release, esta máquina, 4 núcleos)

| Caso | Antes | Depois |
|---|---|---|
| 900 cópias (30 x 30 aninhadas) de uma hachura de padrão com contorno de 100 mil lados (`t01`) | 6,7 s, sem aviso | 0,02 s |
| leque de 3 níveis, 27 mil cópias da mesma hachura | 195 s (debug; estimativa linear de cerca de 1 hora para as 500 mil cópias do teto) | 0,17 s com 100 x 100 x 100 (teto de 500 mil primitivas, com aviso) |
| 1000 famílias de linhas num contorno de 100 mil lados (`t03`) | 2,6 s, sem aviso | 0,13 s (47 famílias desenhadas, aviso "trabalho demais") |
| 20 mil anéis concêntricos com ilhas, estilo 1 (`t18`) | 4,0 s, sem aviso | 0,28 s (aviso "trabalho demais", hachura não desenhada); 5 mil anéis seguem sendo desenhados (0,21 s) |
| janela com contorno de 4 000 bojos em bloco inserido 100 vezes (`t10`) | 0,68 s | 0,001 s |
| bojo de ruído 1e-6, 20 mil vértices, espaçamento 1 (`t04`) | 1,2 s, 997 de 1999 traços, aviso | 0,006 s, 1999 traços, sem aviso |
| 4 hachuras sólidas de 500 mil pontos e depois padrão e polilinha fina (`t09`) | 4 primitivas (o resto some com aviso de polígono) | 1609 primitivas |
| `Desenho` do cad7 (r2018), tolerância 0,01 | 2 367 300 triângulos (cortado em 1 milhão) | 491 950 |
| `Desenho` do cad8 (r2018) | 2 707 118 (cortado) | 497 436 |
| `Desenho` do cad10 (r2018) | 1 437 726 (cortado) | 276 396 |

O benchmark de ilhas de hachura não piorou (100 / 500 / 1000 ilhas circulares e 100 / 300 / 500
anéis concêntricos, `--test-threads=1`, três rodadas de cada árvore: dentro do ruído da máquina,
por exemplo 1000 ilhas 2,3 a 4,1 ms antes e 2,9 a 3,5 ms depois).

Compatibilidade: `OpcoesExibicao` ganhou o campo `teto_de_trabalho_da_montagem`,
`LimitesHachura` o `trabalho_total`, `HachuraCalculada` os campos `trabalho` e `sem_trabalho`, e
`Ganchos` dois métodos com implementação padrão; ninguém fora do `cad2d` usa isto ainda.

### Decisões técnicas desta rodada

- **Unidade de trabalho** (aproximação deliberada): 1 unidade equivale a cerca de 25 a 30 ns
  medidos em release; os pesos de cada parte (preparo, ilhas, famílias, visitas) foram calibrados
  para **sobrestimar** um pouco (a ordenação de 100 mil pedaços de um polígono regular custa menos
  que a conta, e uma família de 100 mil pedaços custa 2,1 ms contra 10 ms cobrados). O teto serve
  para segurar entrada hostil, e não para medir tempo; o maior trabalho entre as 56 hachuras dos
  DXF de teste é de 8 302 unidades (0,08% do teto).
- **Cache por endereço**: a chave usa o endereço da hachura no documento (`usize`, sem `unsafe`),
  válido durante a montagem porque o documento é emprestado só para leitura; o cache vive no
  `Montador`, e cada chamada de `Exibicao::acrescentar` cria um novo.
- **Letras**: a escolha de retas por curva por flecha (e não "tolerância relativa à altura") mantém
  o contrato de que a tolerância é a flecha máxima, também com zoom, e ainda reduz a 20% os
  triângulos de um texto de 2,5 mm. Não houve necessidade de reaproveitar a triangulação por glifo.
- **Janela em bloco**: como o contorno vale como borda sem o polígono ser montado, uma janela dentro
  de bloco com contorno cuja montagem *seria* cortada pelo teto de pontos deixa de desenhar o
  retângulo (antes desenhava, junto com um aviso que ninguém via porque o modelo não é desenhado ali).

## Etapa 3A: índice `Id` -> posição e seleção

A **parte A** da etapa 3 tem duas peças: o índice das entidades (pendência M5 da etapa 2) e a
seleção (`cad.selecao.pas`, a parte de seleção de `cad.edicao.pas` e os casos S1 a S5 da
especificação). As alças, o apagar, o mudar texto e o desfazer são da **parte B**. A base do
Pascal é a mesma (`4bdf0eb`), só como especificação de comportamento; o OpenCADStudio (GPL) não foi
aberto, só a especificação de sala limpa (seções 5 e 12).

Commits: `825d506` (índice e redesenho em lote) e `a431696` (seleção); esta seção vai no commit de
documentação.

### Módulos: Pascal e Rust

| Pascal | Rust | Observação |
|---|---|---|
| (nada; era a varredura linear de `cota_por_id`) | `cad2d::indice`: `IndiceEntidades`, `ListaRef`, `Posicao`, `Duplicada`, `UsoDeBlocos` | `Id` -> `Posicao { lista: Modelo \| Folha(n) \| Bloco(n), indice }`; busca, iteração (ordem de `listas()`), `reconstruir`, `Id` repetido guarda o primeiro e expõe a repetição |
| `Cad.Selecao` (`RetanguloDe`, `PrimitivaDentro`, `PrimitivaCruza`, `CaixaDaPrimitiva`, `EhCruzada`, `CantosDoTexto`) | `cad2d::selecao` (`RetanguloSelecao`, `primitiva_dentro`, `primitiva_cruza`, `caixa_da_primitiva`, `e_cruzada`; os cantos do texto são `TextoDesenhado::cantos`) | geometria sobre as primitivas da exibição |
| `Cad.Selecao.EntidadesNaJanela`, `CandidatasNaMira` | `Cenario::entidades_na_janela`, `entidades_no_arrasto`, `candidatas_na_mira` | |
| `Cad.Edicao`: `AcharEntidade`, `DistanciaDaPrimitiva` | `Cenario::achar_entidade`, `selecao::distancia_da_primitiva` | |
| `Cad.Edicao`: `Selecionar`, `Somar`, `Tirar`, `SomarVarias`, `TirarVarias`, `LimparSelecao`, `Selecao`, `Selecionadas`, `EstaSelecionada`, `ClicarNaMira`, `ZerarCiclo`, `FiltrarSelecao`, `LimiteEntidadesComAlcas` | `Selecao` (`selecionar`, `somar`, `tirar`, `somar_varias`, `tirar_varias`, `limpar`, `definir`, `unica`, `ids`, `esta_selecionada`, `clicar_na_mira`, `zerar_ciclo`, `filtrar`, `filtrar_com_indice`) e `LIMITE_ENTIDADES_COM_ALCAS = 100` | só `Id`s, sem referência ao documento |
| (não existia: o Pascal não olhava camada na seleção) | `Cenario::novo` (camadas do documento), `selecionar_tudo`, `achar_para_captura`, `travada` | casos S3 e S4 |

### Tabela de `TTesteSelecao` (20 testes)

Os testes estão em `crates/cad2d/tests/selecao.rs`. **10 portados por
inteiro, 4 em parte (a parte de seleção; o resto é da parte B) e 6 são da parte B** (usam apagar,
mover alça ou mudar o texto, que não existem nesta parte); nenhum com `#[ignore]`.
**Situação final (3B e 3C): os 20 estão portados por inteiro**; a coluna "Situação" abaixo é a
da 3A, e a última coluna diz onde cada um fechou.

| Pascal (`TTesteSelecao.`) | Rust (`selecao::`) | Situação na 3A |
|---|---|---|
| `JanelaECruzadaComoAutoCadCad20` | `janela_e_cruzada_como_autocad_cad20` | portado: 47 casos do AutoCAD; as mesmas 2 diferenças conhecidas do original (`linha_w_quase`, `texto_w_caixa`) |
| `CruzadaNoTextoComoAutoCadCad21` | `cruzada_no_texto_como_autocad_cad21` | portado: 28 casos; as mesmas 12 diferenças conhecidas do original (lista exata: o teste falha se aparecer diferença nova ou se uma conhecida passar a bater) |
| `CotasQueDividemOBloco` | | **parte B** (apagar, mudar texto e mover alça). **Fechado na 3C**: `edicao_texto_e_apagar::cotas_que_dividem_o_bloco` |
| `CotasLigadasAMesmaPonta` | | **parte B** (mover a ponta da linha refaz as cotas ligadas). **Fechado na 3C**: `cota_ligada_mover::cotas_ligadas_a_mesma_ponta` |
| `TextoSemRedesenhoEmBlocoDivididoERecusado` | | **parte B** (mudar texto). Fechado na 3B: `edicao_texto_e_apagar::texto_sem_redesenho_em_bloco_dividido_e_recusado` |
| `SentidoDoArrastoDecideOModo` | `sentido_do_arrasto_decide_o_modo` | portado |
| `CantosEmQualquerOrdem` | `cantos_em_qualquer_ordem` | portado |
| `ArcoQuePassaDoZero` | `arco_que_passa_do_zero` | portado |
| `PoligonoComFuro` | `poligono_com_furo` | portado |
| `SemOrigemNaoSeleciona` | `sem_origem_nao_seleciona` | portado (cad17, folha; mais: sem exibição nada se escolhe) |
| `SomarETirar` | `somar_e_tirar` | portado; o `Ed.Modificado` da edição virou "o DXF gravado antes e depois é igual" |
| `CliqueNaMiraSomaETira` | `clique_na_mira_soma_e_tira` | portado |
| `CliqueRepetidoTrocaPelaDeBaixo` | `clique_repetido_troca_pela_de_baixo` | portado |
| `ApagarVariasEDesfazer` | | **parte B**. Fechado na 3B (`edicao_texto_e_apagar::apagar_varias_...`, `edicao_desfazer::desfazer_apagar_devolve_...`); na 3C também com cota ligada (`cota_ligada_apagar::apagar_solta_a_cota_e_desfazer_devolve`) |
| `ApagarContornoDaJanelaComOutras` | | **parte B**. Fechado na 3B e completo na 3C: desfazer e DXF byte a byte (`edicao_texto_e_apagar::apagar_contorno_da_janela_com_outras`) |
| `JanelasDaFolhaNaoSeApagam` | | **parte B**. Fechado na 3B (`edicao_texto_e_apagar::janelas_da_folha_nao_se_apagam`) |
| `DesfazerTiraDaSelecaoOQueSaiu` | `filtrar_tira_da_selecao_o_que_saiu_do_documento` | **em parte**: o `FiltrarSelecao` (e a versão com índice); o desfazer e a alça são da parte B. Fechado na 3B (`edicao_desfazer::desfazer_tira_da_selecao_o_que_saiu`) |
| `AlcasDeVariasELimite` | `limite_de_alcas_e_unica_selecionada` | **em parte**: o limite de 100 (`cabem_alcas`) e a ordem; as alças são da parte B. Fechado na 3B (`edicao_texto_e_apagar::alcas_de_varias_e_limite`) |
| `TextoSoMudaComUmaCota` | `limite_de_alcas_e_unica_selecionada` | **em parte**: `unica()` (nenhuma ou mais de uma = `None`); o mudar texto é da parte B. Fechado na 3B (`edicao_texto_e_apagar::texto_so_muda_com_uma_cota`) |
| `MuitasEntidadesEmTempoLinear` | `muitas_entidades_em_tempo_linear` | **em parte**: 20 mil linhas (janela, cruzamento, somar e tirar em lote, selecionar tudo, mira) abaixo de 3 s (o original: 3 s); apagar e desfazer são da parte B. **Fechado na 3C**: o mesmo teste agora apaga as 20 mil (um passo) e desfaz, tudo abaixo de 3 s (0,4 s em debug) |

### Parte de seleção de `TTesteEdicao`

| Pascal (`TTesteEdicao.`) | Rust (`selecao::`) | Situação |
|---|---|---|
| `ExibicaoSabeAEntidadeDeOrigem` | `exibicao_sabe_a_entidade_de_origem` | portado (cad15-antes) |
| `AcharEntidadePeloPonto` | `achar_entidade_pelo_ponto` | portado (inclui `Selecionar` guarda e `limpar`) |
| `DistanciaDasPrimitivas` | `distancia_das_primitivas` | portado |
| `SelecionarEntidadeDeFolhaDoCad14` | `selecionar_entidade_de_folha_do_cad14` | portado na parte da seleção (o da folha seleciona, o conteúdo de janela não); as alças que o original conferia ali são da parte B |
| `SelecionarNaoMudaOArquivo` | `selecionar_nao_muda_o_arquivo` | portado na parte da seleção: 51 pontos do cad8, com clique, mira, Shift e arrasto nos dois sentidos, e o DXF gravado igual byte a byte; as alças são da parte B |

### Casos da especificação de comportamento (S1 a S5)

| Caso | Teste | Resultado |
|---|---|---|
| **S1** linha (0,0)-(100,0), janela esquerda -> direita de (-10,-10) a (50,10) | `selecao::caso_s1_janela_da_esquerda_para_a_direita_nao_pega_a_linha_que_cruza` | nada selecionado; a janela maior, que contém a linha inteira, a pega |
| **S2** a mesma, direita -> esquerda | `selecao::caso_s2_janela_da_direita_para_a_esquerda_e_cruzamento` | a linha é selecionada (o sentido é o do eixo X) |
| **S3** Ctrl+A com 1 desligada, 1 congelada e 3 normais | `selecao::caso_s3_selecionar_tudo_ignora_camada_desligada_e_congelada` e `caso_s3_insercao_em_camada_desligada_fica_fora_do_selecionar_tudo` | 3; a inserção em camada desligada (que a exibição desenha) também fica de fora |
| **S4** camada travada | `selecao::caso_s4_camada_travada_nao_seleciona_mas_continua_visivel_e_capturavel` | não seleciona por clique, mira, janela, cruzamento nem "tudo"; continua na exibição; `achar_para_captura` a enxerga (gancho para a etapa 5, sem captura implementada) |
| **S5** selecionar A e Shift+clique em A | `selecao::caso_s5_shift_clique_na_selecionada_deixa_a_selecao_vazia` | seleção vazia |

### Testes novos da 3A (sem equivalente no Pascal)

- `tests/indice.rs` (14): posições de modelo, bloco e folha, ordem da iteração, documento vazio,
  `Id` repetido (guarda o primeiro, expõe as três repetições, sem pânico), índice velho (`None` até
  `reconstruir`), `entidade_mut` e `cota_mut`, índice de três DXF de referência, `UsoDeBlocos`, e
  o redesenho em lote **igual** a refazer uma cota de cada vez (mesmo DXF gravado, mesmos avisos,
  mesmos nomes de bloco) em cinco documentos: cotas independentes, bloco dividido entre três
  cotas, inserção que usa o `*D`, bloco de usuário e cota sem bloco, cotas em folha e em bloco, e
  `Id` de cota repetido.
- `tests/indice_tempo.rs` (2): o teste de tempo do M5 e o das cotas que dividem o bloco.
- `selecao.rs`: ponto, tolerância e canto não finitos não escolhem nada (achou um defeito:
  `f64::min` ignora o NaN, e o retângulo de um canto NaN virava um retângulo "bom"; corrigido em
  `RetanguloSelecao::de`); polígono com `inicio_aneis` fora do limite não dá pânico; todos os DXF de
  referência selecionam (janela e cruzamento gigantes, mira, clique) sem pânico e sem mudar o
  arquivo.

### M5: `atualizar_cotas` não é mais quadrático

**O que era.** Para cada cota desatualizada, `atualizar_cotas` achava a cota pelo `Id` varrendo
todas as listas (três vezes: tirar a marca, ler e gravar de volta no gancho); `redesenhar_bloco_cota`
procurava o bloco pelo nome na lista de blocos; e (correção de I2) `bloco_exclusivo_da_cota`
varria **todas as entidades do documento** para saber se mais alguém usava o `*D`; e, para a cota
que divide o bloco, `nome_livre` varria os blocos e montava um conjunto de números a cada cota.

**O que é.** `IndiceEntidades` é montado uma vez em `atualizar_cotas` (tirar a marca de todas) e
o gancho novo `Ganchos::redesenhar_cotas_avisando` refaz o lote todo (o padrão do trait é uma cota
por vez, igual a antes). `GanchosCotas` o implementa com um `LoteDeCotas` privado: o índice, a
posição de cada bloco pelo nome, a contagem de usos de cada `*D` (`UsoDeBlocos`) e o próximo número
livre de `*Dn`. Cada passo mantém as contagens em dia nos pontos em que o redesenho muda o
documento (troca do conteúdo do bloco, bloco novo, troca de `nome_bloco`). Resultado idêntico ao
de refazer uma cota de cada vez (teste de igualdade acima).

**O que o índice precisa invalidar** (a pergunta da tarefa): o redesenho **muda o conteúdo de
blocos `*D`** (as entidades de lá ganham `Id` novo) e acrescenta blocos no fim; não mexe nas
listas do modelo e das folhas. Então as cotas do modelo e das folhas continuam achadas pelo índice
montado antes. Uma cota que estivesse **dentro** de um bloco `*D` trocado (caso hostil) fica com a
posição velha: as buscas do índice conferem o `Id` na posição e devolvem `None`; o lote
reconstrói o índice uma vez e tenta de novo. A tabela de blocos por nome também é conferida a
cada uso (nome e posição) e refeita se está velha (o redesenho recusado corta os blocos que criou).

**Medido** (release, esta máquina; `tests/indice_tempo.rs`; tempo de `atualizar_cotas` com todas as
cotas marcadas pela API, cada uma com o `*D` dela; "antes" é o código do commit `3bd0471`, com o
teste de tempo acima rodado nele):

| Caso | Antes | Depois |
|---|---|---|
| 2 000 cotas desatualizadas | 243 ms | 31 ms |
| **8 000 cotas desatualizadas** | **6 188 ms** | **116 a 141 ms** |
| 1 000 cotas, em pares que dividem o `*D` | 94 ms | 19 a 25 ms |
| 4 000 cotas, em pares que dividem o `*D` | 1 662 ms | 66 a 80 ms |
| 8 000 cotas, em debug (`cargo test`) | mais de 60 s (estimado) | 0,5 s |

O M5 original media **0,47 s** (8 000 cotas); a correção de I2, feita depois, acrescentou a varredura
de todas as entidades por cota e o número real no `3bd0471` já era 6 s (o crescimento: 29, 238,
1 398 e 6 104 ms para 1 000, 2 000, 4 000 e 8 000 cotas; depois: 16, 30, 54 e 110 ms). O teste novo
tem tetos folgados para não ser instável (8 000 cotas abaixo de 4 s, e o tempo de 8 000 abaixo de
10 vezes o de 2 000: o linear dá 4, o quadrático 16) e **falha no código antigo** (os dois: no `3bd0471`
a razão de 8 000 para 2 000 cotas deu 25, e a das cotas que dividem o bloco, 18). O teste monta as
cotas copiando uma cota de verdade com bloco e `Id` próprios, porque criar milhares por
`nova_cota_linear` é quadrático (`nome_livre`) e levaria minutos em debug antes de medir.

**O que continua linear por cota** (fora do M5): gerar o bloco de uma cota que **não tem** bloco
(`gerar_bloco_cota` fora do lote) ainda calcula `nome_livre` varrendo os blocos; é o caso de
`nova_cota_*` e da gravação de cota sem bloco, e é quadrático só se milhares de cotas são criadas
no mesmo documento sem passar pelo lote.

### Diferenças intencionais da etapa 3A

- **Só `Id`s.** `Selecao` guarda `Id<Entidade2D>`, e não a entidade; uma entidade apagada continua
  "selecionada" até `filtrar` (como no Pascal, que filtrava depois de desfazer). `filtrar` olha o
  modelo e as folhas (como o `FiltrarSelecao` do original); um `Id` que só existe dentro de bloco
  não vale.
- **Camadas.** O Pascal não olhava camada na seleção; a especificação (S3, S4) pede. A regra é da
  camada da **própria entidade de topo** (a inserção, a cota, a linha), como no AutoCAD: a inserção
  em camada livre cujo bloco tem linha numa camada travada continua selecionável, e a inserção em
  camada travada não seleciona mesmo que o conteúdo dela esteja em camadas livres (o conteúdo da
  camada `0` do bloco herda a camada da inserção só para a exibição). A camada congelada nunca
  aparece na exibição; a desligada some (menos inserção, cota e janela, que a exibição desenha);
  por isso o que não se vê não se escolhe por clique, e "selecionar tudo" ainda tira a que está
  em camada desligada ou congelada, mesmo a que a exibição desenha (S3).
- **Travada em todos os modos.** Clique, mira, janela, cruzamento e "tudo" ignoram a camada
  travada. A captura de pontos (etapa 5) a enxerga por `Cenario::achar_para_captura`
  e `Cenario::entidades_travadas`; os pontos em si não foram implementados.
- **`Cenario`.** Os testes do Pascal passavam a exibição (que tinha as entidades vivas); aqui a
  exibição só tem `Id`s, então as perguntas que dependem do documento (camada) ficam num
  `Cenario` montado uma vez por exibição (`Cenario::novo(&doc, &exibicao)`, ou `com_indice`), que
  copia o que precisa e não segura o documento. `Cenario::sem_camadas` é só geometria.
- **Número não finito.** Ponto, tolerância ou canto de janela com NaN ou infinito não escolhe
  nada (o Pascal não tratava).
- **`Selecao::somar_arrasto`, `selecionar_tudo`, `definir`, `cabem_alcas`.** Conveniências para a
  tela da etapa 5; não existiam com esses nomes no Pascal (a tela do Pascal fazia isso fora da
  unidade).
- **Texto.** A caixa do texto vem da Liberation Sans (a exibição da etapa 2B); com ela as 2 + 12
  diferenças conhecidas coincidem exatamente com as do Pascal, que usava a métrica dele.

### Não portado nesta parte, com o motivo

- O que é laço, cerca (`F`), janela e cruzamento poligonais (`WP`, `CP`), seleção rápida e
  "selecionar semelhantes" da especificação (seção 5): não existem no Pascal nem estão nos casos
  S1 a S5; ficam para a etapa 5 se o Felipe quiser.
- Os 6 testes de `TTesteSelecao` da parte B, listados acima, e as partes de alça dos 4 em parte (fechados na 3B e na 3C).

### Pendências

- **Parte B**: alças (`LIMITE_ENTIDADES_COM_ALCAS` já está pública), apagar, mudar texto e o
  desfazer da edição de cota e entidade; os 6 testes acima.
- **Etapa 5**: a tela (mouse, mira em unidades do desenho), a captura de pontos (P1 a P6) e os
  comandos de edição (E1 a E16).
- `nome_livre` em lote fora do redesenho (acima).

## Etapa 3B: edição (alças, mover, apagar, texto, camadas e desfazer)

A **parte B** da etapa 3 é o módulo `cad2d::edicao`: o núcleo da edição **sem a cota ligada** (que é
a parte C). A base do Pascal é a mesma (`4bdf0eb`: `cad.edicao.pas`, `teste.edicao.pas`,
`teste.selecao.pas`), lida como especificação de comportamento, não traduzida linha a linha; o
OpenCADStudio (GPL) não foi aberto, só a especificação de sala limpa (seções 4 e 12, casos C4, C5
e C7). A parte A (índice e seleção) foi reaproveitada (`Selecao`, `Cenario`, `IndiceEntidades`,
`LIMITE_ENTIDADES_COM_ALCAS`).

Commits: `9316d96` (modelo: `camada_atual`), `5cb390c` (alças), `d0649ce` (mover alça),
`023084e` (apagar e texto), `ef48642` (camadas, C4, C5 e C7), `761e904` (desfazer); esta seção vai
no commit de documentação.

### Módulos: Pascal e Rust

| Pascal (`Cad.Edicao`) | Rust (`cad2d::edicao::`) | Observação |
|---|---|---|
| `Alcas`, `AlcaDe`, `AcharAlca` | `alcas`: `alcas_da_entidade`, `alcas_da_selecao` (até 100 entidades), `achar_alca`; `TipoAlca`, `Alca`, `AlcaDeEntidade` | linha, polilinha, círculo, arco, texto, MTEXT, inserção, ponto e a cota linear e alinhada; sem alça: hachura, sólido, janela, chamada, spline, elipse, outras cotas e entidades fora do plano XY |
| alça da cota (`MoverAlcaDaCota`, `DIMTEDIT`) | `cota`: `mover_alca_da_cota`, `esboco_da_cota`, `pontos_depois_da_alca`, `mudar_texto_cota`, `texto_no_lugar_padrao` | a semântica é a do AutoCAD 2020 medida no cad15 e no cad16 |
| `MoverAlca`, esboço do arrasto | `mover`: `mover_alca`, `mover_alca_de`, `esboco_da_alca` | recusa tipada; documento idêntico se recusar |
| geometria das alças das entidades comuns | `entidades`: `aplicar_alca`, `PontoMovido`; `geometria` | o arco por três pontos continua "[CONFERIR]" (nenhum arquivo do AutoCAD o mede) |
| `ApagarSelecao` | `apagar`: `apagar_entidades` (na 3C conta e avisa as cotas que perderam a ligação; `cotas_ligadas_a` passou a ser real, em `ligacao`) | |
| (não existia) | `camadas`: `apagar_camada`, `renomear_camada`, `congelar_camada`, `definir_camada_atual`, `definir_escala_tipos_linha` | casos C4, C5 e C7 |
| `TEdicao.Desfazer`, `Refazer`, `TPassoDesfazer` | `projeto`: `editar_desenho` + `modelo::Historico` | **não há pilha própria** (ver as diferenças) |
| redesenho das cotas marcadas | `redesenho` (privado): `Salvaguarda` | volta tudo se uma cota não for redesenhada |

### Tabela de `TTesteEdicao` (43 testes)

Os 5 de seleção (3 só da 3A e 2 que também têm a parte das alças aqui) já estavam portados em
`selecao.rs`. Dos outros 38: **14 portados, 5 em parte, 3 não portados (gravação em arquivo ou
exemplo para o AutoCAD) e 16 da parte C**. Nenhum com `#[ignore]`. **Situação final (3C): 35
portados por inteiro (os 14, os 5 em parte e os 16 da parte C) e 3 não portados, com o motivo na
própria tabela** (a coluna "Rust" diz onde cada "parte C" e cada "em parte" fechou).

| Pascal (`TTesteEdicao.`) | Rust | Situação |
|---|---|---|
| `ExibicaoSabeAEntidadeDeOrigem`, `AcharEntidadePeloPonto`, `DistanciaDasPrimitivas` | `selecao::...` | 3A |
| `AlcasDaCotaLinear` | `edicao_alcas::alcas_da_cota_linear` | portado |
| `AlcasComoAutoCadCad15` | `alcas_como_autocad_cad15`, `cad15_editado_tem_as_setas_do_autocad` | portado: as 15 cotas editadas pelas alças saem iguais ao "depois" do AutoCAD (pontos 10, 11, 13, 14, medida, bit 128, MTEXT, linhas e setas) |
| `AlcaQueNaoMudaNadaNaoEmpilha` | `edicao_alcas::alca_que_nao_muda_nada_nao_muda_o_documento`, `edicao_desfazer::alca_que_nao_muda_nada_nao_empilha` | portado (o `Ed.Modificado` virou "o projeto é `==` ao de antes") |
| `AlcaNoProprioPontoNaoMudaNada` | `alca_no_proprio_ponto_nao_muda_nada` | portado: 75 alças das 15 cotas do cad15 |
| `MaisDeCemPassosContinuaModificado` | `edicao_desfazer::mais_passos_que_o_limite_continua_modificado`, `limite_padrao_de_duzentos_passos_com_o_cad15` | **em parte, assim fica**: traduzido para o limite do `Historico` (10 e o padrão 200); `Modificado` e `MarcarSalvo` são do programa (comparar com o estado gravado), não do núcleo; sem equivalente no `cad2d`, que não guarda estado de "salvo" (decisão da 3B, vai para a etapa 5) |
| `MedidaZeroAvisaENaoQuebra` | `edicao_alcas::medida_zero_avisa_e_nao_quebra` | portado |
| `GravarPorCimaDoOriginal` | | **não portado**: é a gravação atômica do arquivo, que não é da edição; coberta por `revisao_pr18::m2_gravar_arquivo_nao_deixa_temporario_e_nao_toca_arquivo_do_usuario` e as outras `m2_` |
| `SelecionarEntidadeDeFolhaDoCad14` | `entidade_de_folha_do_cad14_tem_alcas_e_no_proprio_ponto_nao_muda` | portado (a parte das alças; a da seleção é da 3A) |
| `DesfazerVoltaOBlocoAntigo` | `edicao_desfazer::desfazer_volta_o_bloco_antigo` | portado |
| `DesfazerVariosPassos` | `desfazer_varios_passos` | **em parte, assim fica**: 17 passos do cad15, desfazer e refazer um a um (estado igual ao de cada passo); o trecho "salvo no meio / Modificado" é do programa (etapa 5), pelo mesmo motivo da linha de cima |
| `MudarTextoDaCota` | `edicao_texto_e_apagar::mudar_texto_da_cota` | portado |
| `CotaDeRaioSoMudaOTexto` | `cota_de_raio_so_muda_o_texto`, `edicao_alcas::cota_de_raio_nao_tem_alcas` | portado |
| `GravarEReabrirDaAMesmaCota` | `edicao_alcas::gravar_e_reabrir_da_mesma_cota` | portado |
| `SelecionarNaoMudaOArquivo` | `alca_que_nao_sai_do_lugar_no_cad8_nao_muda_o_arquivo` | portado (a parte das alças) |
| `ExemploEditadoParaOAutoCad` | | **não portado**: só gera `cad15-editado.dxf` para auditar à mão no AutoCAD; a conferência por arquivo de referência é `cad15_editado_tem_as_setas_do_autocad` |
| `AlcasDasEntidadesComuns` | `alcas_das_entidades_comuns` | portado |
| `AlcasNovasNoProprioPontoNaoMudamNada` | `alcas_novas_no_proprio_ponto_nao_mudam_nada` | portado |
| `CirculoComCotaDeRaioAvisa` | `cota_ligada_mover::circulo_com_cota_de_raio_avisa` | **fechado na 3C**: o círculo com cota de raio presa a ele (pela posição, sem DIMASSOC) avisa que a cota não foi refeita e não a mexe; a de raio longe do círculo não avisa |
| `LinhaCotadaComoAutoCadCad16` | `edicao_alcas::linhas_como_autocad_cad16` | **fechado na 3C**: as 5 linhas ficam como no AutoCAD, as cotas c1, c2, c3 e c5 acompanham a linha e saem como o "depois" do AutoCAD, e a c4 não associativa não é tocada (mais `cota_ligada_mover::ponta_da_linha_leva_a_cota_ligada`) |
| `CotasComoAutoCadCad16` | `cotas_como_autocad_cad16` | portado: cotas 6 a 11 e as nove curtas e0 a e8 (sem diferença conhecida) |
| `DesfazerLinhaCotadaVoltaByteAByte` | `edicao_desfazer::desfazer_linha_cotada_volta_byte_a_byte` | **fechado na 3C**: mover a origem da cota (solta a ponta 0), a ponta e a linha inteira; a mensagem "1 cota ligada foi refeita.", a medida 120 e o desfazer em um passo, igual byte a byte (blocos intocados, mesmo nome e lugar do bloco) |
| `LinhaECotaEmFolha` | `cota_ligada_mover::linha_e_cota_em_folha` | **fechado na 3C**: a cota de uma folha só acompanha a linha da mesma folha |
| `ApagarComDesfazer` | `edicao_texto_e_apagar::apagar_linha_e_apagar_cota_do_cad16`, `edicao_desfazer::apagar_em_dois_passos_e_desfazer` | **fechado na 3C**: apagar a linha (a cota fica), apagar a cota (o bloco sai junto), desfazer na mesma posição, e o aviso "N cota(s) perderam a ligação" (`cota_ligada_apagar::apagar_linha_avisa_quantas_cotas_perderam_a_ligacao`) |
| `ExemploCad16EditadoParaOAutoCad` | `cota_ligada_mover::exemplo_cad16_editado_para_o_autocad` | **fechado na 3C**: grava `cad16-editado.dxf` (as cinco linhas editadas pelas alças e as cotas ligadas acompanhando) e confere com o "depois" do AutoCAD; o arquivo vai para a auditoria do ezdxf. Abrir no AutoCAD 2020 é do Felipe |
| `CotaVizinhaNaoEArrastada`, `MedidaZeroAoEditarEntidadeAvisa` | `cota_ligada_mover::cota_vizinha_nao_e_arrastada`, `medida_zero_ao_editar_entidade_avisa` | **fechado na 3C** |
| `ArcoAnguloSempreAbaixoDe360EPontasIguais` | `arco_angulo_sempre_abaixo_de_360_e_pontas_iguais` | portado |
| `GravarPreservaAtributosEAnterior` | | **não portado**: gravação em arquivo (atributo oculto, `.anterior`); fora da edição |
| `Cad22LidoComAsLigacoesDoAutoCad`, `Cad22EditadoComoAutoCad`, `Cad22IdaEVoltaMantemLigacoes`, `DimassocComHandlesCoerentes`, `DesfazerDevolveALigacao`, `ApagarSoltaACotaEDesfazerDevolve`, `SemDimassocGravaLigacaoPelaPosicao`, `CotaVizinhaSemDimassoc`, `ExemploCad22ParaOAutoCad`, `Cad22SalvoPeloAutoCadMantemLigacoes` | | **fechado na 3C**: `cota_ligada_dimassoc::cad22_lido_com_as_ligacoes_do_autocad`, `cad22_editado_como_autocad`, `cad22_ida_e_volta_mantem_ligacoes`, `dimassoc_com_handles_coerentes`, `desfazer_devolve_a_ligacao`, `exemplo_cad22_para_o_autocad`, `cad22_salvo_pelo_autocad_mantem_ligacoes`; `cota_ligada_apagar::apagar_solta_a_cota_e_desfazer_devolve`; `cota_ligada_posicao::sem_dimassoc_grava_ligacao_pela_posicao`; `cota_ligada_mover::cota_vizinha_sem_dimassoc` |
| `GravarDepoisDeDesfazerComEntidadePulada` | `edicao_desfazer::gravar_depois_de_desfazer_com_entidade_pulada` | portado (mudar o texto, desfazer; as ligações à inserção e à janela ficam no documento e a gravação as pula com aviso) |
| `CotaLinearGuardaDistanciaDaOrigemMaisProxima` | `cota_ligada_mover::cota_linear_guarda_distancia_da_origem_mais_proxima` | **fechado na 3C** (o ensaio do AutoCAD 2020: a linha de cota guarda a distância à origem mais próxima) |

### Parte B de `TTesteSelecao`

| Pascal (`TTesteSelecao.`) | Rust (`edicao_texto_e_apagar::`) | Situação |
|---|---|---|
| `CotasQueDividemOBloco` | `cotas_que_dividem_o_bloco` | **fechado na 3C**: apagar uma e as duas, texto e alça dão bloco próprio à cota mudada, e mover cada alça de cada linha do cad16 (que leva as cotas ligadas, entre elas a c1 e a c2 que dividem o bloco) nunca repete nome de bloco e desfaz igual |
| `CotasLigadasAMesmaPonta` | `cota_ligada_mover::cotas_ligadas_a_mesma_ponta` | **fechado na 3C**: 2 a N cotas ligadas à mesma ponta (na ordem direta e invertida, com e sem bloco dividido) |
| `TextoSemRedesenhoEmBlocoDivididoERecusado` | `texto_sem_redesenho_em_bloco_dividido_e_recusado` | portado |
| `ApagarVariasEDesfazer` | `apagar_varias_tira_so_as_selecionadas_e_os_blocos_das_cotas`, `edicao_desfazer::desfazer_apagar_devolve_na_mesma_posicao_com_o_mesmo_id` | portado |
| `ApagarContornoDaJanelaComOutras` | `apagar_contorno_da_janela_com_outras` (+ `apagar_so_o_contorno...`, e o desfazer em `edicao_desfazer`) | portado |
| `JanelasDaFolhaNaoSeApagam` | `janelas_da_folha_nao_se_apagam` | portado |
| `DesfazerTiraDaSelecaoOQueSaiu` | `edicao_desfazer::desfazer_tira_da_selecao_o_que_saiu` | portado (a seleção não é do histórico: quem a guarda chama `filtrar`) |
| `AlcasDeVariasELimite` | `alcas_de_varias_e_limite` | portado (100 entidades: 300 alças e a recusa com `GRIPOBJLIMIT`; 101: nenhuma) |
| `TextoSoMudaComUmaCota` | `texto_so_muda_com_uma_cota` | portado |
| `MuitasEntidadesEmTempoLinear` | `selecao::muitas_entidades_em_tempo_linear` | **fechado na 3C**: apagar as 20 mil e desfazer entraram no mesmo teste (ver "Capacidade" para o custo do registro) |

### Casos C4, C5 e C7

| Caso | Teste (`casos_especificacao::`) | Resultado |
|---|---|---|
| **C4** apagar ou renomear a camada 0 | `caso_c4_camada_zero_nao_se_apaga_nem_se_renomeia` | recusado (`Recusa::CamadaZero`), documento `==`; renomear outra camada para `0` também é recusado |
| **C5** congelar a camada atual | `caso_c5_camada_atual_nao_se_congela` | recusado (`Recusa::CamadaAtual`) em qualquer grafia; a que não é a atual congela; a congelada não vira a atual |
| **C7** escala de tipo de linha 0 ou negativa | `caso_c7_escala_de_tipo_de_linha_zero_ou_negativa_e_recusada` | recusado também NaN e infinito (`Recusa::EscalaInvalida`); a boa vale e volta no `$LTSCALE` |

Mais 9 testes em `edicao_camadas.rs`: camada com entidades (a mensagem diz quantas, contando o
modelo, os blocos, as folhas e os atributos), camada atual, `Defpoints`, renomear leva tudo o que
cita a camada, nome inválido ou repetido, congelar e a camada atual.

### Testes novos

**64**: 23 em `edicao_alcas.rs`, 14 em `edicao_texto_e_apagar.rs`, 13 em `edicao_desfazer.rs`,
9 em `edicao_camadas.rs`, 3 casos em `casos_especificacao.rs` e 2 em `modelo` (`formato_v3.rs`, o
ouro da camada atual).

### Diferenças intencionais em relação ao Pascal

- **Sem pilha de desfazer própria.** O `TPassoDesfazer` guardava o bloco `*D` antigo e a geometria
  de cada entidade. Aqui a edição é uma transação do projeto (`editar_desenho`: `Projeto::transacao`
  e `Tx::alterar` no `Desenho2D`) e o `Registro` (o documento inteiro, antes e depois) vai ao
  `Historico`. Desfazer volta o documento idêntico (`==` e DXF byte a byte), com os mesmos `Id`, e
  as entidades apagadas na mesma posição da lista. O custo está abaixo.
- **Recusa tipada.** `ResultadoEdicao { mudou, recusa: Option<Recusa>, avisos, ids_afetados,
  cotas_a_redesenhar, cotas_refeitas }` no lugar do `Boolean` mais `Mensagem`; a mensagem em
  português sai de `Recusa::Display`. Quem recusa deixa o documento `==`; quem muda o deixa válido
  para a validação do projeto (números finitos, `Id` único, ligação e contorno na mesma lista).
- **Edição que não muda nada não vira passo** (o registro vazio é ignorado pelo `Historico`, e não
  apaga o que há para refazer).
- **`camada_atual`** (`Documento2D`, `None` = a `0`, só aparece no JSON quando existe: os arquivos v3
  já gravados continuam iguais). O Pascal não tinha camada atual; o C5 pede.
- **Apagar solta as referências.** A cota que ficava ligada a uma entidade apagada perde a ligação
  e o contorno de janela apagado devolve a janela ao retângulo; sem isso a validação do projeto
  recusaria a transação. A cota **não** é apagada junto.
- **Camadas** (não existia no Pascal): a `0` e a `Defpoints` não se apagam nem se renomeiam
  (`Defpoints` é escolha nossa: as cotas a recriam); camada com entidades não se apaga; renomear
  leva entidades, blocos, folhas, atributos, a camada atual e as camadas congeladas por janela.
- **Redesenho tudo-ou-nada.** Se uma cota marcada não pode ser redesenhada, a edição inteira é
  recusada e a `Salvaguarda` devolve as cotas, os blocos `*D`, a lista de blocos e as camadas
  (o redesenho cria a `Defpoints`).
- **Grupos do histórico.** `editar_desenho` registra um passo por chamada; o arrasto (um passo por
  movimento do mouse) usa `iniciar_grupo`/`registrar_no_grupo` do `Historico`, na etapa 5.

### Capacidade: custo do registro do documento inteiro (medido na 3B)

Sonda temporária (apagada antes do commit), `--release`, linhas simples, a mesma máquina das
medidas anteriores (as de antes: transação sem tocar no desenho 19,8 ms e mover 1 linha 103 ms
com 100 mil linhas; aqui a mesma ordem, com variação entre rodadas):

| Medida | 10 mil linhas | 100 mil linhas |
|---|---|---|
| inserir o desenho (valida o projeto) | 5 a 10 ms | 142 ms |
| `mover_alca` sozinha (alças, índice e mover) | 2,6 a 3,4 ms | 38 ms |
| `editar_desenho` que não muda nada | 6,6 a 10,7 ms | 125 ms |
| `editar_desenho` que move 1 linha | 6,6 a 7,8 ms | 125 a 134 ms |
| desfazer | 24 ms | 276 a 292 ms |
| refazer | 8 ms | 209 ms |
| `Registro` em JSON compacto | 5,8 MB | 58,3 MB |
| `Registro` em JSON "pretty" | 15,4 MB | 154 MB |
| memória por passo no histórico | **13,9 MB** | **133 MB** |

`size_of::<Entidade2D>()` é 696 bytes (a `Forma2D` é um `enum` com a variante maior). Cada passo
guarda dois `Desenho2D` inteiros **na memória** (o `Registro` é tipado, não JSON). Com o limite
padrão de 200 passos, um desenho de 10 mil linhas chega a cerca de 2,8 GB de histórico, e um de 100
mil, a cerca de 26 GB; editar uma linha de um desenho de 100 mil linhas custa 130 ms, e a
transação gasta quase tudo em clonar e validar o desenho todo (a edição em si custa 38 ms).
Nada disso foi resolvido (não era o pedido).

**O que eu recomendo**: o **registro por diferença das entidades** do `Desenho2D` (um `Registro`
que guarda só as entidades inseridas, removidas e alteradas, com a posição na lista e o `Id`),
junto com a **validação incremental** (só o que a transação tocou). As outras três opções da seção
"Capacidade" (`skip_serializing_if`, JSON compacto) só diminuem o arquivo e o diário; não mexem na
memória nem no tempo por edição, que é onde a 3B pesa. Enquanto isso não vem, um limite do
histórico em bytes (e não só em passos) evita estourar a memória nos desenhos grandes.

### Decisões técnicas

- `editar_desenho` fica no `cad2d` (depende de `modelo`, que o `cad2d` já usa) e não cria
  dependência nova; compila para `wasm32`.
- A alça da cota que arrasta a origem solta a ligação daquela ponta (feito na 3C; era a
  pendência marcada em `mover_alca_da_cota`).
- A cota de raio, diâmetro, angular e ordenada não tem alça e não é redesenhada: só o texto muda,
  direto no desenho do AutoCAD (a recusa diz quando o bloco `*D` é dividido com outra entidade).
- Um `Id` novo é sorteado a cada edição que redesenha uma cota (as entidades do bloco `*D` são
  novas): duas execuções da mesma edição dão arquivos DXF iguais, mas documentos `==` só se for o
  mesmo histórico. Os testes comparam o DXF quando comparam duas execuções.
- O arco por três pontos (alça da ponta e do meio) continua "[CONFERIR]".

### Pendências (parte C) — fechadas na 3C

- A cota ligada (`cotas_ligadas_a`, mover a ponta da linha refazer a cota, soltar a ligação ao
  arrastar a origem, o aviso de quantas cotas ficaram ligadas, o DIMASSOC e a ligação pela posição,
  e o desfazer que devolve a ligação) e os testes de Pascal marcados "parte C": **feitos na 3C**
  (ver a seção seguinte).
- A tela (etapa 5), os grupos do histórico no arrasto e `Modificado` (comparar com o estado
  gravado): continuam para a etapa 5.
- O custo do registro (acima): continua, sem mudança (a 3C não mudou o registro: a edição com cotas ligadas é uma transação como as outras). **Resolvido na 4A** (registro por diferença).

## Etapa 3C: cota ligada (DIMASSOC, mover e apagar com cotas, contorno de janela, M4)

A **parte C** da etapa 3 é a cota ligada: a cota que acompanha a entidade a que está ligada. A base
do Pascal é a mesma (`4bdf0eb`: `CotasLigadas`, `ListaTemLigacao`, `PontoDaLigacao`,
`LigacaoDaPosicao`, `ToleranciaAssociacao`, `MoverAlcaEntidade`, `RefazerCotas`, `SoltarCotasDe`,
`AjustarJanelasDoContorno`, `ApagarUma`, `ApagarVarias`), lida como **especificação de
comportamento**, não traduzida linha a linha; o OpenCADStudio (GPL) não foi aberto, só a
especificação de sala limpa (casos C1 e C2). O formato `.axarq` v3 **não mudou**.

Commits (um por assunto): `09f5f0e` (ligação pela posição e ponto da ligação), `94caca1` (mover a
alça com as cotas ligadas e os casos C1 e C2), `11b0845` (apagar), `fae9e2b` (contorno de janela),
`33484ed` (M4, `leitor_dwg`); esta seção vai no commit de documentação. A revisão Opus desta etapa
(PR 34) achou erros nas frases de custo e na regra por posição; as correções estão em "Correções da
revisão do PR 34", mais abaixo, e as frases erradas daqui foram trocadas.

### Módulos: Pascal e Rust

| Pascal (`Cad.Edicao`) | Rust | Observação |
|---|---|---|
| `ListaTemLigacao`, `CotasLigadas`, `CotasLigadasModo`, `ToleranciaAssociacao` | `edicao::ligacao`: `lista_tem_ligacao`, `cotas_ligadas_a(lista, entidade, doc_associativo)`, `tolerancia_associacao` | `cotas_ligadas_a` devolve as cotas lineares e alinhadas, na ordem da lista; a versão em lote (`cotas_ligadas_a_todas(lista, alvos, associativa)`, privada) serve ao apagar e ao mover; só olha as cotas candidatas (origem em cima de um ponto de uma entidade do conjunto), com árvore de origens (ver "Correções da revisão do PR 34", I1) |
| `PontoDaLigacao` | `ponto_da_ligacao(entidade, ligacao)` | osnap 1 fim, 2 meio, 3 centro, 4 nó, 5 quadrante (ângulo em `parametro`), 7 inserção, 13 início; `None` para o que não é tratado (a edição usa então o ponto que andou) |
| `LigacaoDaPosicao` | `ligacao_da_posicao(lista, cota, ponta)`, o gancho `GanchosCotas::ligacao_por_posicao` e, em lote, `ligacoes_da_posicao_em_lote(lista)` (gancho `ligacoes_por_posicao`) | o gravador chama o gancho em lote, uma vez por lista, para escrever o `DIMASSOC` de um documento sem associação |
| `MoverAlcaEntidade`, `RefazerCotas`, `AjustarJanelasDoContorno` | `edicao::acompanhar` (`mover_entidade_e_cotas`, `completar_cota_ligada`) | a entidade, as cotas ligadas e as janelas do contorno mudam **num passo só** (uma transação do `modelo`) |
| `MoverAlcaCota` (soltar a ligação ao arrastar a origem) | `cota::mover_alca_da_cota` | solta só a ponta daquela origem |
| `ApagarUma`, `ApagarVarias`, `SoltarCotasDe` | `apagar::apagar_entidades` | conta e avisa as cotas que perderam a ligação |
| (tipo novo, para a etapa 4) | `AlvoDaLigacao`, `alvo_da_ligacao`, `ponta_ligada_a` | ver "Etapa 4" abaixo |
| `TLeader` do DWG (sem equivalente no Pascal; M4) | `leitor_dwg::conversao::chamada` | |

### As duas regras de ligação

- **Com associação** (o documento veio de um DXF com `DIMASSOC`, `Documento2D::tem_associacao`, ou
  alguma cota da **lista** tem ligação): a cota segue só as entidades a que as pontas 0 e 1 (origens
  13 e 14) estão ligadas.
- **Sem associação**: regra por posição (etapa 11 do original). Segue a entidade que tem um ponto em
  cima da origem (tolerância `tolerancia_associacao`: **1e-9 relativa**, mínimo 1e-9) **e** a regra
  de pertença deixa: uma cota cujas duas origens estão na **mesma** entidade pertence a ela, e só
  ela a leva (a vizinha que encosta numa ponta não a arrasta); se as origens estão em entidades
  diferentes, vale a coincidência simples. Ponto em cima de duas entidades: fica a mais próxima, e
  no empate a primeira (**só na ligação que se grava**, `ligacao_da_posicao`; o Pascal fica com a
  primeira da lista; ver M6 na seção das correções do PR 34; quem decide se a cota *segue* uma
  entidade é a regra de pertença acima, que não escolhe: a cota segue **toda** entidade com um ponto
  na origem que a regra deixa).
- **Sutileza herdada do Pascal** (`ListaTemLigacao` é calculada a cada edição): quando a última
  ligação de uma lista é solta (apagar a entidade ligada, arrastar a origem), a lista deixa de ser
  associativa **e as outras cotas passam à regra por posição**. `Documento2D::tem_associacao` nunca é
  mudado pela edição: um documento que veio com `DIMASSOC` continua associativo para o gravador. Até
  o PR 34 isso só valia na memória: ao gravar, o DXF de um documento associativo **sem nenhuma
  ligação** voltava sem `DIMASSOC`, sem como saber que era associativo, e a releitura o tratava como
  de outro programa (I4, abaixo; a marca `AXIORDOS_DIMASSOC` resolve).
- Cota de **folha** só acompanha entidade da **mesma folha** (a ligação e o contorno de janela já
  eram da mesma lista pela validação).
- Só as cotas **linear e alinhada** são refeitas. As de raio, diâmetro, angular e ordenada presas à
  entidade (ponto 15 ou 10 em cima do círculo, ou ligação em qualquer ponta) não são redesenhadas:
  a edição avisa quantas ficaram para trás.

### Como a cota segue (medido no AutoCAD 2020: cad16, cad22 e o ensaio V/W da etapa 16 do original)

- A origem em cima de um ponto que andou vai com ele. Com associação, vai para o **ponto novo da
  ligação** (`ponto_da_ligacao` sobre a entidade depois da mudança); se o osnap não é tratado, vale o
  ponto movido que estava em cima da origem.
- **Linear**: ao longo da medida, o ponto 10 anda o mesmo que a origem 2 (14); na perpendicular, a
  linha de cota guarda a distância à origem **mais próxima** dela, qualquer que seja a origem que
  andou (`CotaLinearGuardaDistanciaDaOrigemMaisProxima`).
- **Alinhada**: o ponto 10 fica à mesma distância (com sinal) da reta 13-14 nova.
- Texto movido (bit 128): anda o mesmo que o 10 `[CONFERIR]`.
- **Tudo ou nada**: se uma cota ligada não pode ser redesenhada, a edição inteira é recusada
  (`Recusa::CotaLigadaNaoRedesenhada`, "Uma cota ligada não pôde ser redesenhada; nada mudou.") e o
  documento fica `==` ao de antes (`Salvaguarda`). Sem a rotina de redesenho (`Ganchos` padrão), mover
  uma entidade com cota ligada também é recusado, em vez de deixar a cota com o desenho antigo.
- Mensagens (as do Pascal): `1 cota ligada foi refeita.` / `N cotas ligadas foram refeitas.` /
  `Aviso: N cota(s) de raio, diâmetro, angular ou ordenada presa(s) a esta entidade não foi(ram)
  refeita(s): o programa ainda não redesenha esse tipo.` / `Aviso: a medida de N cota(s) ligada(s)
  ficou 0 (...)`. Cota que divide o bloco `*D` com outra ganha bloco próprio, com o aviso de sempre.

### Apagar

- A cota **não** é apagada; perde a ligação (as quatro pontas que apontavam para o apagado) e o
  desfazer devolve a ligação junto com a entidade (o passo é um só, e o DXF volta byte a byte).
- O aviso: `N cota(s) perderam a ligação; ficam no desenho (não se apagam junto).` Conta, sem repetir
  a cota: as com ligação guardada (qualquer ponta e qualquer tipo) e, numa lista sem nenhuma ligação
  de documento sem `DIMASSOC`, as lineares e alinhadas que seguiam pela posição. A cota que é apagada
  junto não conta. É mais uma mensagem só que as duas do Pascal (`ApagarUma`: "Apagada. N cota(s)
  ligada(s) a ela ficaram no desenho..." e `ApagarVarias`: um texto fixo), e continua com o `N cota`
  que o `ApagarComDesfazer` procurava.
- Custo: o lote (`cotas_ligadas_a_todas`) é uma passada pela lista (com associação) ou uma árvore
  das origens nos dois eixos (sem) e só calcula "de quem é" cada origem para as cotas candidatas.
  **A primeira versão desta frase estava errada**: a ordenação só por X e a busca binária ficavam
  quadráticas com as origens no mesmo X (uma coluna de cotas), e o laço do apagar percorria também
  os blocos (I1 e I2 da revisão do PR 34, abaixo, com os números). O teste antigo
  `cota_ligada_apagar::apagar_muitas_entidades_com_muitas_cotas_nao_e_quadratico` (1 500 linhas, sem
  bloco `*D`, teto de 5 s) não pegava nada disso e fica só como teste de correção; a garantia de
  tempo é a de `revisao_pr34_tempo.rs` (razão N → 16N, limite 112x).

### Contorno de janela

Mover a alça de uma polilinha ou círculo que é contorno de recorte de janela da folha chama
`ajustar_janelas_do_contorno` dentro da mesma edição (depois do redesenho das cotas, que é o único
passo que pode recusar): o retângulo e a vista das janelas seguem, e as janelas entram em
`ids_afetados`. O desfazer é o do passo (o `modelo` guarda o documento de antes). Contorno achatado
ou janela sem escala: a janela fica como estava. Tolerância do polígono: `OpcoesExibicao::default()`
(0,01 mm convertido para a unidade do desenho).

### Casos C1 e C2 da especificação de comportamento

| Caso | Teste (`casos_especificacao::`) | Resultado |
|---|---|---|
| **C1** cota alinhada entre pontas de linha de 100 (associatividade 2); mover a ponta para 120 | `caso_c1_cota_associada_mostra_120_depois_de_mover_a_ponta` | pela alça de verdade (`Ponta` 1 para 120;0): "1 cota ligada foi refeita.", a cota mostra **120** no texto, no desenho (bloco `*D`) e no DXF relido, continua ligada, e um desfazer devolve a linha e a cota (100) |
| **C2** a mesma cota com associatividade 1 (cota **não ligada**) | `caso_c2_cota_nao_associada_continua_100` | num documento associativo (a cota solta, `tem_associacao`): a linha vai para 120, a cota não é marcada nem redesenhada e continua **100**, igual ao que era |
| **C2, o outro lado** | `caso_c2_sem_nenhuma_associacao_vale_a_posicao` | **diferença registrada**: num documento sem nenhuma associação, a cota que tem as duas origens nas pontas da linha acompanha por posição (regra do original, etapa 11) e passa a mostrar 120; só fica parada se a origem não está em ponto da linha (testado com a origem 1 mm fora) |

Em palavras: no nosso modelo "associatividade 1 do OpenCADStudio" (cota não ligada) corresponde a
**cota sem ligação num documento que tem associação**. Sem nenhuma associação no documento a regra
por posição do original vale, e o resultado do C2 é 120, não 100. Se o Felipe quiser a regra
estrita do OpenCADStudio (nunca seguir pela posição), é trocar `associativa` por `true` em
`mover_entidade_e_cotas`; não fiz porque o original (que o programa deve seguir) tem a regra por
posição e o gravador já grava o `DIMASSOC` por ela.

### Os 16 de `TTesteEdicao`, os "em parte" e os de `TTesteSelecao`

Os fechamentos estão nas tabelas da 3A e da 3B (coluna "Rust"); aqui o resumo por arquivo:

| Arquivo (`crates/cad2d/tests/`) | Testes | Pascal |
|---|---|---|
| `cota_ligada_posicao.rs` | 12 | `SemDimassocGravaLigacaoPelaPosicao`; regra de pertença, tolerância relativa, `ponto_da_ligacao` do cad22 (15 cotas), `cotas_ligadas_a` nos dois modos, empate de duas entidades |
| `cota_ligada_mover.rs` | 12 | `CirculoComCotaDeRaioAvisa`, `LinhaECotaEmFolha`, `CotaVizinhaNaoEArrastada`, `MedidaZeroAoEditarEntidadeAvisa`, `CotaVizinhaSemDimassoc`, `CotaLinearGuardaDistanciaDaOrigemMaisProxima`, `ExemploCad16EditadoParaOAutoCad`, `CotasLigadasAMesmaPonta`, e os de recusa (sem rotina de redesenho, destino que estoura) |
| `cota_ligada_dimassoc.rs` | 8 | `Cad22LidoComAsLigacoesDoAutoCad`, `Cad22EditadoComoAutoCad`, `Cad22IdaEVoltaMantemLigacoes`, `DimassocComHandlesCoerentes`, `DesfazerDevolveALigacao`, `ExemploCad22ParaOAutoCad`, `Cad22SalvoPeloAutoCadMantemLigacoes` |
| `cota_ligada_apagar.rs` | 7 | `ApagarComDesfazer` (o aviso), `ApagarSoltaACotaEDesfazerDevolve` (e `ApagarVariasEDesfazer` com cota ligada), cota de raio, regra por posição, tempo |
| `casos_especificacao.rs` | +1 | C1 e C2 completos, mais o outro lado do C2 |
| `edicao_alcas.rs`, `edicao_desfazer.rs`, `edicao_texto_e_apagar.rs`, `selecao.rs`, `exibicao_folhas.rs` | 0 novos | `LinhaCotadaComoAutoCadCad16`, `DesfazerLinhaCotadaVoltaByteAByte`, `CotasQueDividemOBloco`, `ApagarContornoDaJanelaComOutras`, `MuitasEntidadesEmTempoLinear` e os três de contorno da 2B completados |
| `leitor_dwg/tests/conversao_chamada.rs` | 4 | M4 |

**Novos na 3C: 44 testes** (40 no `cad2d`: 12 + 12 + 8 + 7 + 1; 4 no `leitor_dwg`).

DXF que os testes deixam em `target/tmp/cad2d-edicao` para a auditoria do ezdxf: `cad16-editado.dxf`,
`cad22-editado.dxf`, `cad22-ida-volta.dxf`, `cad22-posicao-cad16.dxf`, `apagar-cad22-antes.dxf`,
`apagar-cad22-depois.dxf` (e os da 3B).

### Observações medidas

- **cad16 tem DIMASSOC.** O briefing dizia que o cad16 não tinha; tem (`tem_associacao` verdadeiro
  ao ler `autocad-2020-cad16-antes-r2018.dxf`). Os testes que precisam do cad16 "como de outro
  programa" usam `cad16_sem_ligacoes()` (sem a associação e com as cotas soltas), que é o que o
  original chamava `Cad16SemLigacoes`.
- **Texto com alinhamento**: a inserção (osnap 7) é o ponto de alinhamento (a mesma escolha da alça
  do original); o AutoCAD não foi medido para esse caso `[CONFERIR]`.
- **Custo de `ligacao_da_posicao`** (gravar um documento sem associação, release, esta máquina): é
  O(cotas x entidades) por chamada, sem estado entre chamadas. 500 cotas + 500 linhas: 22 ms (de 115
  ms para gravar); 2 000 + 2 000: 0,46 s (de 1,65 s); 8 000 + 8 000: 5,9 s (de 15,1 s). Quadrático e
  sem teto. **Corrigido na revisão do PR 34 (I3)**: o gravador usa a versão em lote
  (`ligacoes_da_posicao_em_lote`). A frase "só em documento sem `DIMASSOC`" também estava errada:
  como a gravação é um ponto fixo (grava, relê, grava), um documento associativo sem ligação nenhuma
  voltava sem `tem_associacao` na segunda passada e pagava o mesmo custo (I4 resolveu a causa).
- Habilitar a regra por posição em `gravar_dxf_com_cotas` não quebrou nenhum teste existente.
- **Verificação de fechamento** (a 3C, no fim): `cargo fmt --all -- --check` e `cargo clippy --workspace --all-targets --locked -- -D warnings` saíram com 0; `cargo test --workspace --locked`, 0 (2 962 testes passaram, 0 falharam, 11 ignorados, os mesmos `#[ignore]` de antes); `cargo check -p cad2d --target wasm32-unknown-unknown`, 0 (o alvo foi instalado com `rustup target add`, que funcionou pelo proxy); ezdxf 1.4.5: 0 reprovados.

### M4: LEADER no `leitor_dwg`

Era pequeno, então foi feito: o conversor passa a ler a LEADER como `Forma2D::Chamada` com os mesmos
campos do leitor de DXF (estilo, seta, caminho, tipo de anotação, direção e linha de gancho, altura e
largura da anotação, vértices, cor, os três vetores 211 a 213 e a normal como extrusão). A
anotação (handle do texto, tolerância ou bloco) vira a entidade da **mesma lista**, resolvida
quando a lista inteira já foi convertida; sem ligação possível, a conversão avisa
("N chamada(s) (LEADER) ficaram sem a anotação ligada...") como o leitor de DXF, e a LEADER com menos
de 2 vértices tem o mesmo aviso do DXF. Testes: `conversao_chamada.rs` (campos e ligação ao texto,
anotação que não existe, menos de 2 vértices e o **oráculo DWG x DXF** do mesmo desenho do R2000 ao
R2018: iguais). Duas diferenças que são da `acadrust`, não da conversão: no DWG de 2000 em diante a
**linha de gancho (75) é derivada da geometria** (último trecho a mais de 15 graus do horizontal) e
não lida; e o DWG 2010 ou mais novo não grava a altura e a largura da caixa de texto (já em
`leitor-dwg-achados.md`). MULTILEADER continua não lida (o leitor de DXF também não lê).

### Etapa 4: como estender a ligação a um objeto do modelo (implementado na 4B, ver abaixo)

> Esta seção é o plano que a 3C deixou. A 4B o implementou com **uma diferença**: a validação do projeto
> **não** recusa `entidade` e `objeto` juntos nem confere que o objeto existe (a entidade tem
> precedência, e o objeto que some é ligação solta com aviso). Ver "Etapa 4B", decisão D13.

O plano aprovado diz que a cota ligada vira ligação geral: a uma entidade 2D **ou a um objeto do
modelo**. Hoje só existe a entidade 2D (a que o DXF e o `DIMASSOC` conhecem). Preparado, sem
implementar nada e sem mudar o formato:

1. **O tipo**: `edicao::AlvoDaLigacao` (`#[non_exhaustive]`) tem a variante `Entidade(Id<Entidade2D>)`.
   Todo o código da edição passa por `alvo_da_ligacao(&LigacaoCota)`, `ponta_ligada_a` e
   `alguma_ponta_ligada_a`, e **não** por `LigacaoCota::entidade`. A etapa 4 acrescenta
   `Objeto(Id<...>)` (o `Id` do objeto do projeto) e o compilador aponta os `match` a completar:
   `cotas_ligadas_a_todas` (quem segue o quê), `apagar_entidades` (soltar), `mover_entidade_e_cotas`
   (o ponto novo da ligação: o objeto não é `Entidade2D`, então precisa de um gancho
   `Ganchos::ponto_do_objeto(id, ligacao) -> Option<Ponto2D>`, como `ligacao_por_posicao`) e
   `ponto_da_ligacao`. Por ser `non_exhaustive`, quem está fora do `cad2d` já escreve o braço `_`.
2. **O formato**: acrescentar a `LigacaoCota` um campo `objeto: Option<Id<Objeto>>` com
   `#[serde(default, skip_serializing_if = "Option::is_none")]`. Documento sem ligação a objeto sai
   **byte a byte igual** (os ouros do v3 e o SHA-256 do `exemplo-v3.axarq` não mudam), e só
   documento que usa a novidade ganha um ouro novo (como a chamada na I5). `entidade` e `objeto` são
   exclusivos: `alvo_da_ligacao` devolve o que estiver preenchido, e a validação do projeto recusa os
   dois juntos. `modelo` ignora campo desconhecido ao abrir (`lib.rs`: não há `deny_unknown_fields`),
   então um programa antigo abre o arquivo novo **perdendo a ligação ao objeto sem avisar**: se isso
   não for aceitável, a etapa 4 sobe o formato para v4 (decisão do Felipe).
3. **O DXF**: o `DIMASSOC` não tem o que escrever para um objeto do modelo. O gravador trata a
   ponta como não ligada (e a cota guarda só o ponto, como a ligação pela posição que não achou
   entidade), com um aviso. A leitura de DXF nunca produz `Objeto`.
4. **A validação**: o `Id` do objeto existir no projeto é verificação do projeto, não do
   `Documento2D` (`cad2d` não vê o resto do projeto); entra onde a validação já confere
   `Cota.ligacoes` e `Janela.contorno`.

### Quadro geral da etapa 3 (testes do Pascal)

| Unidade | Total | Por inteiro | Em parte ou não portado |
|---|---|---|---|
| `TTesteDxf` | 75 | 75 | 0 |
| `TTesteExibicao` | 42 | 42 (os 3 de contorno completados na 3C) | 0 |
| `TTesteSelecao` | 20 | 20 | 0 |
| `TTesteEdicao` | 43 | 40 (5 de seleção e alças na 3A e na 3B; 35 na 3B e 3C) | 3 **não portados, com o motivo**: `GravarPorCimaDoOriginal` e `GravarPreservaAtributosEAnterior` (gravação atômica e `.anterior`: não são da edição, cobertos por `revisao_pr18::m2_*`) e `ExemploEditadoParaOAutoCad` (só gera arquivo para abrir à mão; a conferência é `cad15_editado_tem_as_setas_do_autocad`) |

Dois dos "em parte" da 3B ficam **assim por decisão**, e não por falta de trabalho: `Modificado` e
`MarcarSalvo` (`MaisDeCemPassosContinuaModificado`, `DesfazerVariosPassos`) são o estado de "salvo"
do programa, da etapa 5.

### O que ficou para depois (etapa 3 inteira)

Com o Felipe:
- **A posição vertical do texto empilhado** (`\S`) no AutoCAD: medida da etapa 2B, ainda `[CONFERIR]`.
- **O `AUDIT` do AutoCAD 2020** nos DXF gravados (`cad16-editado.dxf`, `cad22-editado.dxf`,
  `cad22-ida-volta.dxf` e os dos exemplos): o ezdxf 1.4.5 passou (0 erros e 0 correções nos 6 arquivos desta etapa, nos 53 de `gravar_referencias` e nos 4 de `gravar_cotas_do_programa`), mas o AutoCAD não foi usado nesta rodada. O CI audita só as duas pastas dos exemplos; a pasta `target/tmp/cad2d-edicao` dos testes de edição se audita à mão (`python3 -I crates/cad2d/tests/auditar_ezdxf.py target/tmp/cad2d-edicao`), e incluí-la no passo do CI é uma linha a mais no `ci.yml`.
- A regra estrita do C2 (acima), se ele a quiser.
- Se o formato sobe para v4 na etapa 4 (acima).

Do código:
- **Etapa 5**: a tela (mouse, mira), a captura de pontos, os comandos de edição, os grupos do
  histórico no arrasto e `Modificado`.
- **Custo do registro** do histórico (documento inteiro por passo): recomendação na 3B (registro
  por diferença e validação incremental); nada mudou.
- ~~`ligacao_por_posicao` em lote~~ no gravador: feito na revisão do PR 34 (I3).
- Arco por três pontos (`[CONFERIR]`), texto com alinhamento no osnap 7 (`[CONFERIR]`) e a altura da
  linha de gancho da LEADER no DWG (da `acadrust`).

## Correções da revisão do PR 34

A revisão Opus do PR 34 (`revisao-pr34.md`, com sondas em `sondas-pr34/`) achou cinco importantes
(I1 a I5), sete menores (M1 a M7) e cinco observações. Tudo abaixo foi corrigido em commits locais
temáticos, um por achado, cada um com teste **permanente que falha antes e passa depois** (os de
tempo medem N e 4N, exigem razão abaixo de 10x e um teto absoluto folgado, como `indice_tempo.rs`) (desde a issue 470: N e 16N, 112x).
Nada foi enviado ao GitHub. Os testes novos são 38 (`crates/cad2d/tests/revisao_pr34_*.rs`, 33, e
`crates/modelo/tests/camada_atual_validacao.rs`, 5).

Commits: `92cfa51` (I1), `5cbe12a` (I2 e M7), `566e93e` (I3), `a7e4277` (I4), `62bb0da` (I5),
`07d5583` (M1), `0dae41f` (M2), `6ebd336` (M3), `3b9769a` (M4), `9a32d7d` (M5), `ea2040c`
(observações 1 e 2); M6 e as observações 3 a 5 só estão registradas aqui; esta seção vai no commit
de documentação.

| Achado | O que mudou | Teste que cobre |
|---|---|---|
| **I1** a regra por posição é quadrática quando as origens das cotas dividem o X (mover UMA alça com 20 000 cotas: 2,6 s) | o `MapaDeOrigens` agora é uma árvore k-d implícita (eixos X e Y alternados, `select_nth_unstable`, sem dependência nova): `em_cima_de` desce pela caixa da tolerância nos dois eixos. `cotas_ligadas_a_todas(lista, alvos, associativa)` recebe o **conjunto** de alvos, acha as cotas **candidatas** (origem em cima de ponto de alvo) e só para elas monta o mapa e calcula "de quem é" cada origem (`donas`); antes o `donas` rodava para todas as entidades da lista | `revisao_pr34_tempo::i1_mover_uma_alca_com_coluna_de_cotas_nao_e_quadratico`, `i1_apagar_linhas_com_coluna_de_cotas_nao_e_quadratico` (os dois falhavam antes: 2 500 -> 10 000 linhas, 124 -> 1 389 ms e 204 -> 2 742 ms); `revisao_pr34_posicao::cotas_ligadas_pela_arvore_das_origens_igual_a_definicao_direta` (conjuntos aleatórios, a árvore contra a definição direta O(n m)) |
| **I2** `apagar_entidades` é quadrático em blocos x selecionadas (20 000 cotas com `*D`: 10,4 s) | o apagar só olha o modelo e as folhas (as listas em que as ligações são soltas, as mesmas do laço que solta); os blocos não entram no cálculo; os `*D` das cotas apagadas saem de uma vez (mapa nome -> primeiro bloco, um conjunto de saída e um só `retain`); o conjunto de alvos é montado uma vez | `revisao_pr34_tempo::i2_apagar_cotas_com_blocos_d_nao_e_quadratico` (antes, na árvore `8a6f7ba`: 2 500 -> 10 000 cotas, 1,47 s -> 25,4 s), `i2_apagar_linhas_com_blocos_d_e_mesmo_x_nao_e_quadratico` (1,60 s -> 27,5 s antes). **Observação honesta**: depois de I1 (a assinatura que recebe o conjunto) o teste de I2 já passaria sozinho; o que o I2 acrescentou é o laço só do modelo e das folhas e a retirada dos `*D` de uma vez |
| **I3** gravar ficou 4,8x mais lento e quadrático (8 000 cotas: 2,35 s em `main` e 10,7 s no PR) | (a) o gancho em lote `Ganchos::ligacoes_por_posicao(lista) -> Vec<[Option<LigacaoCota>; 2]>` (o padrão chama o gancho por ponta; `GanchosCotas` usa `ligacoes_da_posicao_em_lote`, uma passada pela lista com a árvore e as donas) e o gravador o chama **uma vez por lista**; (b) o `eh_cota` do gravador é um mapa `Id -> bool` por lista, e não uma varredura por ponta ligada. O resultado é igual ao de chamar `ligacao_da_posicao` ponta a ponta (mais próxima, empate para a primeira) | `revisao_pr34_tempo::i3_gravar_sem_dimassoc_nao_e_quadratico` e `i3_gravar_com_x_espalhado_nao_e_quadratico` (N = 1 000 -> 4 000 com um único `*D` vazio compartilhado; antes 15x, depois 3,6x); `revisao_pr34_posicao::ligacoes_da_posicao_em_lote_igual_a_ligacao_da_posicao_por_ponta` e `gancho_em_lote_padrao_usa_o_gancho_por_ponta` |
| **I4** documento associativo sem nenhuma ligação ganha ligações pela posição ao gravar e a cota passa a seguir a linha (a regra C5 só se mantinha por acaso) | a gravação escreve uma marca: `XRECORD` `AXIORDOS_DIMASSOC` (grupo 1) no dicionário raiz (`NAMED OBJECT DICTIONARY`), **só** quando o documento é associativo e nenhuma cota ligou; a leitura vê a marca e põe `tem_associacao`. A escolha foi a solução mais simples e segura: não mexe nos objetos do AutoCAD (`DIMASSOC` real continua sendo o que o AutoCAD grava e lê) e ignorar uma entrada a mais no dicionário raiz é o que qualquer leitor faz. **Nenhum dos 47 DXF de referência muda de bytes**: a marca não aparece em nenhum (conferido), porque todos ou têm `DIMASSOC` ou não são associativos | `revisao_pr34_gravacao::documento_associativo_sem_ligacao_grava_abre_e_edita_do_mesmo_jeito` (grava -> abre -> mesma edição -> mesma medida; C2 depois de gravar continua 100), `documento_associativo_sem_ligacao_regrava_os_mesmos_bytes`, `documento_sem_associacao_continua_ganhando_dimassoc_pela_posicao` |
| **I5** arco por três pontos que inverte o sentido troca início por fim e as cotas ligadas acompanham a ponta errada | quando a edição inverte o sentido do arco (`arco_inverteu`), as ligações das cotas trocam entre o osnap 13 (início) e o 1 (fim), (só os osnaps 1 e 13 trocam; o `parametro` de quadrante e centro não muda); as origens das cotas são calculadas com a troca e as ligações novas valem **no mesmo passo** e no mesmo desfazer (`ids_afetados` cresce) | `revisao_pr34_arco` (5): cota ligada à ponta que não andou fica nela, à ponta arrastada acompanha, alça do meio que inverte troca as ligações e não move as cotas, arco que não inverte mantém, desfazer devolve tudo. **[CONFERIR] AutoCAD**: se o `DIMASSOC` do AutoCAD fica com o ponto que "andou" ou com a ponta do arco depois de um arco por três pontos que inverte não foi medido; a escolha é que a cota fica na **mesma ponta física** |
| **M1** camada travada: a edição mexia na entidade | `mover_alca_de` e a edição de texto/alça da cota recusam entidade de camada travada (`Recusa::CamadaTravada { nome }`); o apagar de uma seleção mista apaga só as livres e avisa "N entidade(s) de camada travada não se apagam."; se **todas** são travadas, recusa; `Selecao::filtrar_travadas(documento)` e `filtrar_com_cenario` tiram as travadas da seleção. As cotas que acompanham a entidade movida ou apagada **seguem** (e perdem a ligação, no apagar) mesmo numa camada travada: não são o que o usuário editou, e a ligação é do arquivo | `revisao_pr34_camada_travada` (6): mover, apagar só travada, apagar misto, cota travada (texto e alça), `filtrar_travadas`, `filtrar_com_cenario` |
| **M2** congelar a camada 0 se perdia ao gravar | **opção escolhida: gravar e ler o `$CLAYER`** (a camada atual), em vez de recusar o congelamento da 0. A razão: o gravador escrevia sempre `$CLAYER = 0` e por isso nunca podia gravar a 0 congelada (a camada atual não se congela no DXF); gravando a camada atual de verdade, qualquer camada que **não** é a atual, a 0 inclusive, sai congelada se foi congelada, e a camada atual do documento também sobrevive ao arquivo (o que a revisão já listava como pendência). Recusar o congelamento da 0 era a alternativa mais curta, mas deixaria o desenho menos capaz sem necessidade. O gravador não grava congelada a camada atual; a leitura põe `camada_atual` só se o nome existe, não é `0` e a camada não está congelada. **9 dos 47 DXF de referência têm `$CLAYER` diferente de `0`** (EIXOS 2, FOLHA 2, HACH 3, JANELA 2): agora a leitura leva isso para `camada_atual`, e a regravação escreve o mesmo `$CLAYER` que veio; nenhum teste nem DXF dourado mudou | `revisao_pr34_camadas::camada_zero_congelada_e_camada_atual_sobrevivem_ao_dxf`, `sem_camada_atual_o_clayer_continua_zero_e_a_atual_nao_sai_congelada`, `camada_atual_invalida_vira_zero_no_arquivo`, `leitura_do_clayer` |
| **M3** a validação do `modelo` não conferia a `camada_atual` | `validacao::documento_2d` recusa `camada_atual` que não existe, congelada, ou `Some("0")` explícita (`Erro::CamadaAtualInvalida { desenho, nome, motivo }`, motivo `Inexistente`, `Congelada` ou `ZeroExplicita`); a leitura do JSON normaliza `"0"` para `None` (`deserialize_with`); `projeto-v3` e o ouro seguem passando | `modelo/tests/camada_atual_validacao.rs` (5) |
| **M4** `Defpoints` aceito como nome de camada nova | `renomear_camada` recusa o nome (`Recusa::CamadaReservada`, a mensagem agora diz que o nome é do programa para as cotas); a criação já recusava | `revisao_pr34_camadas::nao_se_renomeia_para_defpoints` |
| **M5** `CotaLigadaNaoRedesenhada` não dizia qual cota nem por quê | a variante agora é `CotaLigadaNaoRedesenhada { cota: Id<Entidade2D> }` (**muda a forma da variante**: quem fazia `match` sem campo ajusta; só os testes do repositório usavam) e a recusa leva os avisos: a medida e as origens da cota e "Motivo: ..." (os avisos do redesenho, ou "sem a rotina de redesenho") | `revisao_pr34_recusa::recusa_da_cota_ligada_diz_qual_cota_e_o_motivo`, `sem_a_rotina_de_redesenho_o_motivo_diz_isso` |
| **M6** diferenças da regra por posição em relação ao Pascal (só registro) | **sem mudar o comportamento.** (a) `ligacao_da_posicao` (a ligação que se **grava**) fica com a entidade mais próxima da origem, e o empate com a primeira da lista; o Pascal fica com a primeira da lista que tem um ponto ali. Só difere com duas entidades em cima da origem a menos da tolerância (e não coincidentes), caso raro. (b) Ao **mover**, a cota segue qualquer entidade com um ponto na origem (a regra de pertença deixa), e não só a "dona"; com duas entidades encostadas na origem, as duas levam a cota. O C2 e os ensaios do AutoCAD (cad16, cad22) não pegam essas diferenças | |
| **M7** o teste de apagar não media o que o comentário prometia | o teste antigo é só de correção, com o comentário apontando para `revisao_pr34_tempo`; o comentário de `cotas_ligadas_a_todas` e o rastreio (acima) foram corrigidos | os de I1 e I2 |
| **Obs. 1** `Id` repetido (modelo e folha com a mesma `Id`) | **só documentado** (o comportamento não mudou): a seleção e o apagar trabalham por `Id`, então apagar uma apaga as duas; só acontece fora de um projeto, porque a validação do `modelo` recusa `Id` repetido. O doc do módulo `apagar` diz isso | |
| **Obs. 2** `mover_alca_de` aceita alça velha | a alça tem de vir de `alcas_da_selecao` do documento **atual**; como era barato, `mover_alca_de` confere a alça contra `alcas_da_entidade` e recusa a velha (`Recusa::AlcaDesatualizada`, nada muda); o doc da função diz isso | `revisao_pr34_alca::alca_velha_e_recusada_e_a_atual_vale`, `alca_montada_a_mao_e_recusada` |
| **Obs. 3** | a mesma conferência cobre a alça montada à mão (acima) | |
| **Obs. 4** `resolver_chamadas` do leitor DXF faz busca linear por chamada | **só registrado** (leitor, fora do escopo); quadrático em DXF com muitas chamadas, ainda sem medida | |
| **Obs. 5** capacidade do histórico | **só registrado**: o registro do documento inteiro por passo (3B) não mudou | |

### Números antes e depois (release, esta máquina, 4 núcleos, sondas da revisão)

| Caso | Antes (PR 34 como estava) | Depois |
|---|---|---|
| mover UMA ponta, 20 000 cotas no mesmo X (`s3h`) | 2,65 s | 36 ms (X espalhado: 34 ms) |
| apagar 20 000 linhas, cotas no mesmo X, sem `*D` (`s3g`) | 5,71 s | 0,20 s |
| apagar 40 000 linhas, cotas no mesmo X (`s3g`) | 25,76 s | 0,57 s |
| apagar 20 000 cotas com `*D` (`s3b`) | 10,44 s | 0,13 s |
| apagar 8 000 cotas com `*D` (`s3b`) | 1,75 s | 39 ms |
| apagar 20 000 linhas com X espalhado e `*D` (`s3d`) | 7,29 s | 79 ms |
| `gravar_dxf_com_cotas`, 4 000 + 4 000 (`s3a`) | 2,38 s (`main`: 0,68 s) | 0,63 s |
| `gravar_dxf_com_cotas`, 8 000 + 8 000 (`s3a`) | 10,68 s (`main`: 2,32 s) | 2,01 s (com `tem_associacao`: 1,79 s; antes 11,5 s) |

As medidas de `main` (3bd0471) foram refeitas nesta máquina com `base_main_3bd0471_t.rs`. A
gravação ficou no nível de `main`, e **não** abaixo: ela ainda cresce mais que o linear (cerca de
3x ao dobrar o N, em `main` também), por causa da conferência da leitura (as buscas de bloco por
nome do leitor e do gravador, que já eram assim antes do PR 34); fica como observação, fora do
escopo desta correção.

### Decisões e dúvidas desta rodada

- **I4, a marca no dicionário raiz.** A escolha foi a mais simples e segura que não muda o DXF dos
  documentos que já têm ligação. O `XRECORD` é o objeto padrão do DXF para dado de aplicação; a
  **aceitação pelo AutoCAD (AUDIT e abrir) não foi medida** `[CONFERIR]` (o ezdxf audita sem erro,
  ver a verificação de fechamento abaixo). Se o AutoCAD recusar, a alternativa é guardar o fato fora
  do DXF (o `.axarq` já guarda `tem_associacao`) e aceitar que o DXF de um documento associativo sem
  ligação volte como de outro programa.
- **M2.** A primeira ideia, recusar congelar a camada 0, mudaria o comportamento que a 3B já
  documentou (congelar a 0 é permitido quando ela não é a atual). Gravar o `$CLAYER` faz o DXF
  dizer a mesma coisa que o documento e **não muda nenhum DXF dourado**.
- **M1, as cotas.** A cota de camada travada que é ligada a uma entidade livre **segue** a entidade
  (senão a ligação ficaria mentirosa). Só a edição **direta** da cota (texto, alça) é recusada.
- **Leitor de DWG.** `leitor_dwg` não preenche `camada_atual` com o CLAYER do DWG; um mesmo desenho
  lido do DWG e do DXF pode ter `camada_atual` diferente quando o CLAYER não é `0`. Os testes de
  oráculo continuam passando; fica como pendência pequena.
- **Verificação de fechamento** (esta rodada): `cargo fmt --all -- --check`, 0;
  `cargo clippy --workspace --all-targets --locked -- -D warnings`, 0; `cargo test --workspace --locked`,
  0 (3 000 testes passaram, 0 falharam, 11 ignorados: os 2 962 de antes mais os 38 novos);
  `cargo check -p cad2d --target wasm32-unknown-unknown --locked`, 0; ezdxf 1.4.5 (`auditar_ezdxf.py`):
  0 reprovados nos 6 de `target/tmp/cad2d-edicao`, nos 53 de `gravar_referencias`, nos 4 de
  `gravar_cotas_do_programa` e em 2 DXF gerados à parte (um com a marca `AXIORDOS_DIMASSOC`, outro
  com `$CLAYER` PAREDE e a camada 0 congelada).
- **Pendências**: AutoCAD para I5 e para a marca do I4; a gravação ainda é superlinear (acima); o
  leitor de DWG e o `CLAYER`; as observações 4 e 5.

## Etapa 4A: Historico por diferença

Decisão do Felipe (card): fazer o **registro por diferença com validação incremental já na etapa 4**,
em vez de limitar o histórico em bytes ou só encolher o JSON. Esta parte (4A) é só o `modelo`: o
`Historico`, o `Registro`, a `Tx` e a validação. A tela e os grupos do arrasto na interface são a
parte B. Nenhuma dependência nova; o formato do `.axarq` continua o v3.

### Decisão técnica

**O que o registro guarda.** Um desenho que continua existindo agora vai no `Registro` como
`Alteracao::DiferencaDesenho(AlteracaoDesenho)` (JSON `"tabela": "diferenca_desenho"`), no lugar do
`Desenho2D` inteiro antes e depois. A `AlteracaoDesenho` tem o `Id`, a troca de `dono`/`nome`, se
mudaram, e a `DiferencaDocumento`: cada campo solto do `Documento2D` (`unidade`, `camada_atual`...)
como `Troca{antes, depois}` **só se mudou**, e cada lista como uma `DiferencaLista`:

- `removidos` (valor inteiro e posição em `antes`), `inseridos` (valor inteiro e posição em
  `depois`) e `alterados` (posição nas duas listas e a mudança), todos em ordem de posição;
- `modelo` e as demais listas de entidades: por `Id` da entidade. As tabelas pequenas (camadas,
  tipos de linha, estilos): pelo nome, com o valor inteiro da linha alterada;
- `blocos` e `folhas` são elementos de lista que **têm listas de entidades dentro**: a mudança de um
  bloco ou de uma folha carrega a diferença das entidades dele (mover 1 entidade de uma folha de 500
  não copia a folha).

Inserir e remover um desenho inteiro continuam sendo a `Entrada` com o desenho completo de um lado
só (é o que a operação é). O desenho inserido numa transação também é validado por inteiro.

**Algoritmo da diferença** (`modelo/src/diferenca/lista.rs`). `DiferencaLista::calcular` anda as duas
listas juntas; onde as chaves coincidem compara o valor (`==`) e, se mudou, anota um alterado; onde
não coincidem, olha até 32 posições à frente de cada lado para decidir remoção ou inserção (sem
tabela hash), e só em mudança grande ou espalhada monta as tabelas `chave -> posição`. É **total**: para
quaisquer duas listas, até com chave repetida, dá uma diferença que aplicada a `antes` resulta em
`depois`; só o tamanho depende do caso (uma entidade que mudou de lugar vira um removido e um
inserido). `conferir` verifica tudo o que a aplicação supõe (tamanhos, posições em ordem, o valor de
cada removido, o estado de cada alterado nas posições e a tradução das posições), então aplicar nunca
falha nem corrompe; `aplicar` mexe só nas posições tocadas (alterar é no lugar; remover e inserir
movem o resto da lista uma vez só).

**`fundir` e os grupos.** `DiferencaLista::compor` junta `A -> B` com `B -> C` em `A -> C` por
junção das posições em `B`, em tempo linear nas mudanças, e **recusa** (`RegistrosDesconexos`) o que não
se segue: tamanho de lista que não encaixa, removido com outro valor, alterado que não parte do estado a
que o anterior chegou. `Registro::fundir` agora calcula todas as fusões antes de gravar (o registro
fica como estava no erro). A regra "cada registro continua o anterior" vale para diferenças; o
`Historico` não mudou.

**Transação.** `tx.alterar(desenho, ...)` continua sendo o caminho do `editar_desenho` (a API não
mudou): o fecho edita o documento como sempre; no fim a `Tx` compara com a cópia do "antes" e guarda a
diferença, e a cópia some (antes eram duas cópias do desenho no registro). Aplicar um registro
(desfazer, refazer, recuperação) com diferença **não copia o desenho**: confere e aplica nas
posições (`Tx::aplicar_diferenca_desenho`).

**Validação incremental** (`validacao::validar_incremental`). A transação valida as tabelas por
inteiro (como antes), o `dono` de todos os desenhos, e do documento dos desenhos tocados só o que
mudou: números finitos nas entidades inseridas e alteradas, nas tabelas e nos campos que mudaram;
a camada atual; `Id` único só das entidades inseridas (uma passada pelo desenho, só quando há
inserção); ligação de cota e contorno de janela das entidades inseridas ou alteradas e de quem
apontava para uma entidade removida da lista. Parte da invariante de que o desenho era válido antes.
A completa continua em `Projeto::validar` e ao abrir arquivo. Mover uma linha que não é cota nem janela
custa o número da própria linha e a camada atual.

**Teste diferencial** (`modelo/src/diferenca/testes.rs`): a incremental **nunca aceita o que a
completa recusa** e nunca recusa o que a completa aceita (e dá o mesmo erro quando há uma só
violação). 12 mil rodadas de um documento válido (modelo, cotas ligadas, blocos, folhas com janela e
contorno) com mutações sorteadas, muitas hostis: `Id` repetido na lista, entre listas e por
cópia, `Id` trocado pelo de outra entidade, camada atual inexistente, `0` escrita, congelada, camada
atual congelada ou apagada depois, cota ligada a entidade removida, a entidade de outra lista ou
inexistente, contorno de janela que falta, NaN e infinito em entidade, bloco, tipo de linha, estilo
e escala, bloco e folha criados, apagados, renomeados e trocados de lugar, entidade levada de uma
lista para outra. Mais 29 casos nomeados e um teste pela transação (4 mil rodadas) que confere que
`Projeto::transacao` aceita exatamente o que a validação completa aceita, que o aceito deixa o
projeto válido e que desfazer e refazer pelo registro voltam o projeto `==`.

**Compatibilidade.** O registro antigo (`{"tabela": "desenhos", "antes": {...}, "depois": {...}}`)
continua sendo lido, aplicado (vira diferença no registro devolvido), invertido e fundido com o novo
nos dois sentidos. `registro-v3.json`, os `projeto-v*.json` e os fixtures do pacote `arquivo` não
foram tocados (`registro_completo()` dos testes do `modelo` converte a diferença de volta para a forma
antiga, que é a do arquivo). Exemplo novo, da forma por diferença:
`modelo/tests/dados/registro-v3-desenho-por-diferenca.json`.
`Alteracao` ganhou uma variante: quem faz `match` sem `_` precisa tratá-la (só o
`chapas::verificacao::afetados` fazia; já tratado).

### Medidas, antes e depois

`--release`, 4 núcleos, a mesma máquina das seções anteriores (o "antes" é o `main` desta etapa, medido
com a mesma sonda). Linhas simples, mover 1 linha do meio. Sonda:
`cargo test -p cad2d --release --test historico_capacidade -- --ignored --nocapture --test-threads=1`
(com um alocador que conta os bytes vivos).

| Medida (100 mil linhas) | Antes | Depois |
|---|---|---|
| registro de mover 1 linha na memória | **132,9 MB** | **3,0 KB** (3 061 bytes) |
| memória por passo no `Historico` (média de 20) | 132,9 MB | 3,1 KB |
| registro em JSON (o que vai ao diário) compacto | 58,3 MB | 805 bytes |
| registro em JSON "pretty" | 154,3 MB | 2,2 KB |
| transação que não toca no desenho | 10,4 ms | 0,0 ms |
| transação que toca no desenho e não muda nada | 106,1 ms | 49 a 58 ms |
| transação que move 1 linha (à mão) | 95,9 ms | 52 ms |
| `editar_desenho` que move 1 linha pelas alças | 152,6 ms | 102 a 103 ms |
| desfazer 1 passo | 267 ms | 0,7 ms |
| refazer 1 passo | 157 ms | 0,0 ms |
| desfazer 20 passos | 4 979 ms | 0,7 ms |
| apagar 1 linha do meio: registro, desfazer, refazer | (um desenho inteiro) | 495 bytes, 4,2 ms, 3,1 ms |
| arrasto de 30 movimentos: passos / fusão mais lenta | 30 passos | 1 passo / 0,8 ms |
| pico de memória durante a transação | 133 MB | 66,5 MB |

Com 10 mil linhas: registro 13,3 MB -> 3,0 KB, JSON 5,8 MB -> 797 bytes, transação à mão 3,0 -> 2 a
2,8 ms, `editar_desenho` 6,9 -> 4,4 a 6,1 ms, desfazer 11,3 -> 0,0 ms. O tamanho do registro **não
depende do tamanho do desenho** (teste de CI `registro_de_mover_uma_linha_e_pequeno`: 2 mil e 20 mil
linhas dão o mesmo registro, menos de 8 KB).

A transação que sobra (50 ms com 100 mil linhas) é, quase toda, **a cópia do desenho "antes"**
(40 a 48 ms) mais a comparação com ele (11 ms). Nesta máquina a cópia é limitada pela memória:
tocar 70 MB de páginas novas leva 30 ms só em Python puro (medido), e a cópia tem 66 MB. Os 100
ms do `editar_desenho` pelas alças são esses 50 ms mais os ~50 ms da própria edição (o
`IndiceEntidades::novo` do `cad2d`, que faz um mapa de 100 mil `Id` a cada alça), que não mudaram.

### Limites e pendências

- **A cópia do "antes" e a comparação seguem O(tamanho do desenho)** por transação (50 ms com 100 mil
  linhas, 2 ms com 10 mil; não é o "≪ 103 ms" inteiro: é metade). Para ir a O(mudanças) o fecho
  precisa avisar o que mexe: ou **rastreio de mutação** (uma `Edicao` que dá `&mut Entidade2D` por
  posição e anota o "antes" só da entidade tocada; exige mudar as funções do `cad2d/edicao` de
  `&mut Documento2D` para essa interface) ou um **espelho** do desenho mantido pela `Tx` (dobra a memória
  do desenho aberto). Não feito: muda a interface das edições, que esta etapa não pedia. Fica como
  pendência da etapa 4B, junto do `IndiceEntidades` guardado entre alças (o outro O(n) por edição).
- **Sinal do zero.** A diferença é por `==`: uma entidade que só trocou `-0.0` por `0.0` não conta
  como alterada. Já era assim no `Alteracao::e_nula` (registro inteiro igual não entrava); a
  diferença só deixa de gravar esse zero **se a entidade não mudou em mais nada**.
- **Reordenar** (trazer à frente, enviar para trás, levar entidade para outra lista), **renomear
  bloco ou folha** (a chave é o nome) e **trocar o `Id`** viram removido + inserido, com o valor
  inteiro dos dois lados: 1 entidade são poucos KB, mas reordenar 50 mil de uma vez guarda 100 mil
  entidades. Não há teto; um limite do `Historico` em bytes continua sendo um bom freio para esse
  caso e para inserir/remover um desenho grande inteiro (o registro continua o desenho inteiro).
- **Remover e inserir movem o resto da lista** uma vez por chamada (apagar uma linha do meio em
  100 mil: desfazer 4,2 ms, refazer 3,1 ms).
- **A validação das demais tabelas continua completa** a cada transação (0,0 ms nos testes; com
  dezenas de milhares de chapas ainda não foi medida). Só a do desenho 2D é incremental.
- **Conferência do `antes` na aplicação é local**: aplicar uma diferença confere as posições e os
  valores que ela toca, não o desenho todo (o registro antigo conferia o objeto inteiro). Um diário
  que não é deste projeto, mas bate nas posições tocadas, passaria pela conferência; a validação
  incremental depois dela ainda confere o que mudou. O diário só é aplicado se o cabeçalho (projeto e
  gravação) bate, o que já protegia contra isso.
- **Diário `versao: 2` com linhas novas.** A versão do arquivo de recuperação não mudou (a linha nova é
  só uma variante a mais do registro). Um programa **anterior** a esta etapa que lesse esse diário
  pararia na primeira linha de desenho por diferença ("linha estragada no meio para ali") e
  recuperaria só os passos de antes dela. Programa novo lê os diários antigos normalmente
  (`edicao_de_desenho_grande_grava_so_a_diferenca_no_diario` e o `registro-completo.json` do pacote
  `arquivo` conferem os dois).
- `cargo check -p cad2d --target wasm32-unknown-unknown` não foi rodado na 4A (o alvo não estava instalado);
  rodado na 4B: passa. O código é Rust puro, sem `std::time`, arquivos nem threads.
- O arrasto da interface (`iniciar_grupo`/`registrar_no_grupo` a cada movimento do mouse) agora custa
  a transação (50 ms com 100 mil linhas, a cópia do "antes") mais 1 ms da fusão: a tela (parte B) deve
  atualizar a prévia por `esboco_da_alca` (que não grava) e só gravar ao soltar, ou usar o rastreio
  acima.

## Etapa 4B: planta e vistas do modelo

Primeira parte da etapa 4 que **usa** o modelo (`Projeto`): gera planta, elevação, corte e detalhe
de móvel como `Documento2D`, cota tudo ligado aos objetos do projeto e exporta para DXF. `cad2d`
continua dependendo só de `modelo`, sem interface, e compila para `wasm32` (`cargo check -p cad2d
--target wasm32-unknown-unknown` rodado nesta etapa, depois de `rustup target add`: passa). Não há
equivalente no Pascal: o CAD 2D original não gera vistas de um modelo 3D (as plantas dele eram
desenhadas à mão no editor). O que vale aqui é o plano aprovado e, **em termos gerais**, as normas de
representação (NBR 6492 para o projeto de arquitetura, NBR 10067 para o desenho técnico e a
cotagem), sem citar item: tudo o que depende de um valor exato da norma está em [CONFERIR] abaixo.

### O que foi feito (commits B1 a B3 na branch `claude/project-thread-nvnoc5`)

| Item | Onde | Testes |
|---|---|---|
| B1 vistas | `crates/cad2d/src/vistas/` (`planta`, `parede`, `movel`, `vertical`, `geo`, `ids`, `construtor`, `svg`) | `tests/vistas_planta.rs` (15), `tests/vistas_verticais.rs` (10), unitários de `geo` e `ids` (10) |
| B2 cotas ligadas | `vistas/cotagem.rs`, `vistas/avaliador.rs`, `vistas/religar.rs`; `modelo::{LigacaoObjeto, ReferenciaObjeto}`; `edicao::AlvoDaLigacao::Objeto` | `tests/vistas_cotas.rs` (20, uma é `proptest`), `modelo/tests/ligacao_objeto.rs` (4, um deles `#[ignore]` que regrava o ouro), ouro `cota-ligada-a-objeto-v3.json` |
| B3 DXF | `vistas/dxf.rs` (`para_dxf`) | `tests/vistas_dxf.rs` (4), auditoria do ezdxf |
| capacidade | `tests/vistas_capacidade.rs` | 500 paredes e 5 000 móveis |
| exemplo | `examples/gerar_vistas_exemplo.rs` | grava SVG e DXF de planta, elevação, corte e detalhe |

API: `gerar_planta(&Projeto, Escopo, &ParametrosVista)`, `gerar_elevacao(&Projeto, Id<Parede>, Olhar,
&ParametrosVista)`, `gerar_corte(&Projeto, Escopo, de, ate, Olhar, &ParametrosVista)`,
`gerar_detalhe_do_movel(&Projeto, Id<Movel>, &ParametrosVista)`, todas devolvendo `Vista { documento,
avisos, paredes, aberturas, moveis, cotas }`; `religar_cotas(&Projeto, &mut Documento2D, &ProjecaoDaVista,
&ParametrosVista)`; `para_dxf(&Vista)`; `para_svg(&mut Documento2D, escala)`.

### Decisões técnicas (cada convenção de desenho é uma decisão)

- **D1. Vista gerada, nunca gravada.** Mudar o modelo e gerar de novo dá a vista nova; nada entra no
  `.axarq` (continua v3). Parede, abertura e móvel são **o mesmo modelo** que o 3D mostra (mesma
  tabela do `Projeto`): não há conversão de ida e volta.
- **D2. Unidades e escala.** Tudo em mm do modelo, documento com `$INSUNITS` 4. Texto, setas, hachura e
  afastamento das cotas valem em **mm de papel** e são multiplicados pela escala (`ParametrosVista::escala`,
  50 = 1:50; valor ruim vale 50); `$LTSCALE` e `DIMSCALE` recebem a escala. Texto de 2,5 mm de papel.
- **D3. Camadas** (nome, cor ACI, tipo de linha, espessura em centésimos de mm de papel):
  `AX-PAREDE` (7, contínua, 0,50), `AX-PAREDE-DEMOLIR` (2, tracejada), `AX-PAREDE-CONSTRUIR` (1),
  `AX-HACHURA` (8, 0,13), `AX-ABERTURA` (4, 0,25), `AX-ABERTURA-GIRO` (4, tracejada), `AX-MOVEL` (5),
  `AX-MOVEL-ACIMA` (5, tracejada: móvel acima do corte), `AX-CHAPA` (8), `AX-COTA` (3), `AX-TEXTO` (7),
  `AX-EIXO` (1, traço-ponto), `AX-PISO` (7, 0,70), `AX-LAJE` (8, tracejada). Os seis nomes pedidos são
  `AX-PAREDE`, `AX-ABERTURA`, `AX-MOVEL`, `AX-COTA`, `AX-TEXTO` e `AX-EIXO`; as outras são auxiliares
  (fase da parede, hachura, chapa, piso e laje).
- **D4. Altura do corte da planta: 1 500 mm** acima do piso (`altura_de_corte`), em termos gerais a
  altura de corte do projeto de arquitetura. Móvel que **começa** acima dela sai tracejado
  (`AX-MOVEL-ACIMA`); o resto, contínuo.
- **D5. Parede na planta.** Eixo `u`, normal `n = (-u.y, u.x)`, faces `f[0] < f[1]` (`centro` -e/2..e/2,
  `esquerdo` -e..0, `direito` 0..e): a mesma convenção do `quantitativos` e do IFC. Contorno **da
  união** das paredes (sem linha entre paredes que se juntam), cada parede com a hachura dela:
  diagonal a 45 graus (`existente`), 135 graus (`demolir`), sólida (`construir`); espaçamento de 2 mm
  de papel. Hachura por parede, contorno pela união: assim a fase de cada uma continua visível.
- **D6. Junções (só no mesmo nível).** Duas pontas a até **1 mm** formam um canto em **esquadria** (cada
  face encontra a face do mesmo lado da outra parede, aos pares `esquerda de uma` com `direita da
  outra`); uma ponta no meio do eixo de outra parede forma um **T** (a ponta termina na face da outra
  que está do seu lado). Esquadria que passa de **20 espessuras** (ângulo agudo demais) ou que consome
  a parede curta fica sem ajuste, com aviso `JuncaoAguda`. Mais de uma candidata na mesma ponta: vale
  a primeira por `Id`.
- **D7. Abertura.** O **vão** (`TipoAbertura::Vao`) é **só o corte** na parede (sem desenho). A
  **janela** são três linhas (as duas faces e o meio). A **porta** é a folha aberta a 90 graus (um
  retângulo fino de 40 mm) e o **arco** de giro; a dobradiça fica na ponta do vão que o `sentido` indica:
  quem olha do lado de referência vê o fim do eixo à esquerda quando esse lado é `+n` (`esquerdo` e
  `centro` valem `+n`, `direito`, `-n`); `abre_para_referencia` diz para que lado a folha gira. Sem
  `sentido`: dobradiça à esquerda, abre para o lado de referência.
- **D8. Móvel na planta.** Retângulo da caixa das chapas levado pela `posicao` do móvel (exato quando
  gira só em torno de Z; inclinado vira a **caixa envolvente** alinhada aos eixos, com aviso
  `MovelInclinado`). A **frente** (Y mínimo do móvel, a porta) é marcada por uma linha paralela a ela,
  um pouco para dentro (8 % da profundidade, entre 10 e 60 mm). Nome do móvel dentro do contorno,
  girado para ler (nunca de cabeça para baixo); `nomes_dos_moveis` liga e desliga.
- **D9. Elevação.** `Olhar` diz de que lado o observador está: `ParaEsquerda` olha para o lado `+n` do
  eixo e vê `h` = distância ao longo do eixo; `ParaDireita` espelha (`h = comprimento - distância`). A
  parede aparece de frente em contorno fino (não é cortada: sem hachura), com piso e laje, as aberturas
  (janela com moldura, porta com o triângulo de giro que converge na dobradiça) e os móveis com
  `encostado_em` nela; as frentes (porta, frente de gaveta, frente fixa) só aparecem se a frente do
  móvel aponta contra a direção do olhar.
  **Bordas pela face vista (29/12/2026).** A origem de `h` continua no início do eixo (e `h = comprimento
  - s` em `ParaDireita`); porta, janela, ponto, tubulação e móvel ficam no mesmo `h`. Só as **bordas** da
  parede andam: a face vista é `0` em `ParaEsquerda` e `1` em `ParaDireita`, e o contorno, o piso, a laje
  e o centro do título vão de `x0` a `x1` (as junções da face). As cotas de comprimento e de altura saem
  dessas bordas. Motivo: a medida do eixo (4000 entre eixos) não é a que se mede na obra; de dentro, a
  parede de 4000 entre eixos com paredes de 150 nos cantos tem 3850; de fora, 4150. Sem vizinha (ou com a
  face engolida), a borda volta a `0` e `comprimento`.
  O **piso** e a **laje** vão das bordas mais a folga (6 x escala): de dentro, de 75 - 300 a 3925 + 300
  (escala 50); de fora, de -75 - 300 a 4075 + 300. Os **vãos** continuam medidos no eixo (`h` do
  vão não muda com a face). A **cota e o desenho à mão antigos** ligados à ponta da parede ficam onde
  estavam: a mudança não os move sozinha.
- **D10. Corte simples** por um plano vertical que passa por dois pontos da planta. Só aparece o que o
  plano **corta**: paredes (contorno grosso e hachura; onde o plano passa por uma abertura sobram a
  **soleira** e a **verga**), móveis (contorno), piso e laje. O que está além do plano não é desenhado.
  O `h` do corte é arredondado a 1e-6 mm (tira o ruído de ponto flutuante; dá números exatos).
- **D11. Detalhe de móvel**: frontal, superior (abaixo) e lateral esquerda (à direita) no **1º diedro**
  (NBR 10067), no sistema do próprio móvel, com o contorno de cada chapa; folga entre vistas de 12 mm
  de papel.
- **D12. `Id` estáveis e determinismo.** O `Id` de cada entidade deriva de (tipo de vista, `Id` do
  objeto, papel, índice) por FNV-1a duplo + splitmix64, UUID versão 8; regerar dá os mesmos `Id` e o mesmo
  JSON (a seleção e as ligações não se perdem). Nenhum sorteio, nenhum relógio (não existe no
  navegador), nenhuma ordem de tabela hash na saída. Os desenhos **dentro** dos blocos `*D` das cotas
  também ganham `Id` derivados (o redesenho das cotas sorteia). Exceção esperada: abrir um vão novo na
  parede divide o contorno e os pedaços ganham `Id` novos.
- **D13. Cota ligada a objeto do projeto.** `LigacaoCota` ganha `objeto: Option<LigacaoObjeto>` com
  `#[serde(default, skip_serializing_if = "Option::is_none")]`: o **formato continua v3**, os exemplos
  v1/v2/v3 e o SHA do `exemplo-v3.axarq` não mudam (teste), e um ouro novo
  (`cota-ligada-a-objeto-v3.json`) fixa o JSON novo. `LigacaoObjeto { objeto: IdQualquer, referencia,
  vista }`; `ReferenciaObjeto`: `Parede { fim, face, topo }` (face 0 e 1 = faces já com a junção, 2 = o
  eixo), `ParedeNoMeio { face }` (para a espessura), `Abertura { fim, face, topo }` (borda do vão),
  `Movel { x_max, y_max, z_max }` (canto da caixa, em eixos do móvel). `vista` distingue as três vistas
  do detalhe. **Desvios do plano da 3C**: (a) a entidade tem **precedência** sobre o objeto, em vez de a
  validação recusar os dois juntos (a validação do projeto não vê o que a vista quer); (b) a validação
  **não** confere que o objeto existe: ele pode sumir do projeto sem a vista saber, e quem religar solta a
  ligação com aviso. `Cota::ligada()` continua só para **entidade** (o `DIMASSOC`); uma cota ligada só a
  objeto é, para o DXF, uma cota sem associação (regra por posição, como sempre).
- **D14. O mesmo avaliador gera e religa.** `Avaliador` calcula onde o ponto do objeto está **agora** e
  `ProjecaoDaVista` (planta, elevação de uma parede, corte, detalhe) diz onde ele cai no desenho. A geração
  das cotas e `religar_cotas` usam as duas, então cota nova e cota religada ficam nos mesmos pontos (teste:
  religar o desenho antigo dá o mesmo que gerar do modelo novo, cota por cota). Religar leva as pontas
  e a linha de cota (regra de `completar_cota_ligada`, a mesma da cota ligada a entidade), redesenha o
  bloco e **solta** (`objeto = None`, aviso `LigacaoSolta`) a ponta cujo objeto não existe, não tem corpo ou
  tem tabela e referência que não combinam. Nunca há pânico.
- **D15. Quais cotas e onde** (afastamento: 7 mm de papel da referência, mais 7 mm por camada).
  Planta, **do lado de fora** da fachada (o lado com menos paredes ao lado; no empate, o que se afasta do
  centro das paredes): camada **detalhe** = cadeia de vãos (trecho, largura do vão, trecho...);
  **intermediária** = comprimento interno (de canto a canto das faces de dentro) e, numa fachada de
  várias paredes alinhadas, o comprimento externo de cada uma; **total** = comprimento externo (da
  parede, ou da fachada toda). A **espessura** é uma cota atravessando a parede no meio (não sai se o
  meio cai num vão). Móvel: largura (do lado da frente) e profundidade (do lado direito). Elevação:
  em cima os vãos e o comprimento (**comprimento da face vista**, de borda a borda da face; uma borda que
  cai estritamente dentro de um vão não entra na cadeia dos vãos), à esquerda soleira/altura/verga e a altura da parede, embaixo a
  largura e à direita a altura de cada móvel. Detalhe: largura e altura da frontal, profundidade da
  superior, profundidade e altura da lateral. Corte: em cima, a largura de cada parede **inteira** (sem os
  vãos: a parede cortada por uma janela, porta ou vão conta de borda a borda), o **vão livre** entre duas
  paredes e, com duas paredes ou mais, o **total** de fora a fora; a linha de corte não entra (ela só
  sobra: `cota.plano` deixou de existir, A2). Cadeia **por andar** (A2b): as paredes de cada andar (a
  `cota_base` delas) formam uma cadeia própria, da cota maior para a menor, cada uma numa fileira (a
  cadeia `n` sobe `n` passos de papel); andares com as mesmas faixas saem uma vez; o total é só um, de
  todas as cadeias, na fileira depois da última. O total sai com duas paredes ou mais, ou quando as pontas
  diferem entre andares. A primeira fileira fica acima do topo da parede mais alta (cota do piso + altura
  dela; no prédio, também a cota + pé-direito de cada nível). Vão entre andares diferentes não existe
  (paredes de andares diferentes não formam um vão que cômodo nenhum mede). **Limitação:** o desnível no
  mesmo pavimento (níveis de cotas diferentes) sai em cadeias separadas. Pé-direito (**sem ligação**: os pontos são interseções do
  plano com o objeto, não pontos do objeto).
- **Cota à mão no desenho livre da planta (A5).** O desenho livre da planta usa o estilo `AX-COTA-LIVRE` a 1:50, criado se faltar (com DIMSCALE 50 e DIMDEC 0), sem tocar em `AX-COTA`. A cota antiga fica no `Standard`. Estilo nomeado de propósito é respeitado. A vista 2D do corte usa o `AX-COTA` na escala dela; o estilo livre só vale com a unidade em mm. Ver `preparar_cota_livre` e o teste `cota_livre.rs`.

- **D16. Sem sobreposição.** As cotas da mesma linha de referência são empilhadas por classe e, dentro
  da classe, em subcamadas: dois trechos que se sobrepõem nunca ficam na mesma linha; os que só se
  encostam (a cadeia) dividem a linha. Teste: nenhuma dupla de cotas colineares se sobrepõe (planta,
  elevação, detalhe, corte e propriedade aleatória).
- **D17. Cotas em lote e blocos `*D` criados junto.** As cotas entram como `desatualizada` e um único
  `atualizar_cotas` desenha todas. Sem bloco a cota fazia o redesenho em lote **refazer a tabela de
  blocos a cada cota** (custo quadrático: 11 500 cotas em 11 s). Cada cota agora nasce com o bloco
  `*Dn` vazio já na lista; o redesenho só troca o conteúdo (11 500 cotas em 0,7 s, release).
- **D18. DXF.** `para_dxf` usa `gravar_dxf_com_cotas` (R2000, ANSI_1252): camadas nomeadas com cor e
  tipo de linha por camada, mm. A ligação a objeto **não existe no DXF**; a leitura nunca devolve
  `objeto`. Ida e volta pelo leitor do programa: mesmas camadas, entidades e cotas (teste).
- **D19. SVG para conferir.** `para_svg` passa pelas primitivas da exibição (o caminho da tela); serve
  para olhar e para relatório, não é formato de impressão. Exemplos em `/mnt/project-files/cad2d-etapa4/`.

### Medidas (esta máquina; release salvo onde dito)

| O quê | Resultado |
|---|---|
| Planta de 500 paredes e 5 000 móveis, sem cotas | 232 ms (16 501 entidades); debug 3,5 s |
| A mesma com cotas (11 500 cotas: 500 x 3 + 5 000 x 2) | 712 ms (28 001 entidades, 11 500 blocos); debug 7,9 s |
| Antes de criar o bloco junto da cota (D17) | 11,2 s (quadrático: 920 cotas 44 ms, 1 840 148 ms, 3 680 632 ms, 7 360 3,7 s) |
| Pico de memória (`VmHWM`) do teste | de 31 MiB (projeto montado) a 197 MiB com três documentos de 16 a 28 mil entidades vivos |
| ezdxf 1.4.5 (venv fora do repositório, `pip install ezdxf==1.4.5`) | 4 arquivos (planta, elevação, corte, detalhe): versão AC1015, **0 erros, 0 correções** |
| `cargo check -p cad2d --target wasm32-unknown-unknown` | passa |

### [CONFERIR] com o Felipe no AutoCAD

- **Cor, espessura e tipo de linha de cada camada** (D3) contra o padrão do escritório; as cores são ACI.
- **Altura de corte de 1 500 mm** (D4) e se móvel acima dela deve ser tracejado ou omitido.
- **Hachura** das paredes (45 graus, 2 mm de papel; 135 graus na demolição; sólida na construção) e se a
  hachura deve ficar **numa camada própria** (hoje `AX-HACHURA`).
- **Dobradiça e giro da porta** (D7): confirmar com portas reais, nos quatro casos (dobradiça esquerda ou
  direita, abre para a referência ou contra ela), nas três posições do lado de referência.
- **Convenção do `Olhar`** (D9): qual lado o usuário espera como "de dentro" e como "de fora" na
  elevação.
- **Cotas**: afastamento de 7 mm de papel, passo de 7 mm, texto de 2,5 mm, setas cheias (o programa ainda
  não desenha o tique de arquitetura, `DIMTSZ`), número inteiro em mm; ordem das camadas
  detalhe/intermediária/total; cota **interna** do lado de fora com as chamadas atravessando a parede.
- **Cota da espessura** atravessando a parede no meio e o texto dela (150 numa parede de 150 mm não cabe
  entre as chamadas: o texto sai ao lado).
- **Junção** em esquadria e em T contra paredes de espessuras e lados de referência diferentes, e o
  limite de 20 espessuras.
- **Abrir o DXF** no AutoCAD (só o ezdxf auditou): camadas, `DIMENSION` com o bloco `*D`, hachuras.

### Limites e pendências

- **Só o que o plano da planta corta.** Parede, janela e porta **acima** do corte (janela alta) não
  aparecem em linha tracejada; `AX-MOVEL-ACIMA` vale só para móvel.
- **Junção**: só paredes do mesmo nível; mais de duas paredes numa ponta, parede que cruza outra no meio
  (cruz) e esquadria agudíssima ficam como T/ponta livre, sem ajuste fino. Aberturas encostadas no fim da
  parede (dentro da esquadria) usam o corte reto.
- **Móvel inclinado** (rotação fora de Z) é desenhado pela caixa envolvente e **não ganha cota** na
  planta.
- **Lado de fora da fachada** é heurística (paredes ao lado + centro das paredes). Uma sala em L tem
  paredes de reentrância cujo "fora" pode cair para dentro do cômodo; o `Comodo.contorno`, quando existe,
  decidiria melhor (não usado).
- **Cotas de partição interna** (uma divisória em T) são cotadas como qualquer parede: sem cota de
  "distância entre divisórias". **Cotas entre objetos** (parede a móvel, móvel a móvel) não existem
  ainda, embora `LigacaoObjeto` já permita (cada ponta é independente).
- **Cotas do corte não são ligadas** (D15); **`religar_cotas` não cria nem apaga cota** (se um vão novo
  aparece, a cadeia nova só sai ao gerar de novo; a cota órfã fica solta).
- **Elevação**: móvel só aparece se tem `encostado_em`; sem hachura nem material.
- **Tetos** (`LimitesDaVista`): 20 000 paredes, 20 000 móveis, 300 000 entidades, 20 000 cotas e 50
  milhões de passos de trabalho (contagem, não relógio). Passando, a vista sai parcial com aviso.
- **Memória do teste** é o pico do processo todo (vários documentos vivos); uma vista sozinha usa menos.
- **Espaço em disco.** Durante a etapa o disco da máquina encheu (`target/debug/incremental` com 23 GB):
  o cache de compilação incremental foi apagado e os testes rodaram com `CARGO_INCREMENTAL=0`.
- O `.axarq` não ganha nada com a 4B; a **tela** (mostrar a vista no editor) é a parte seguinte.

## Correções da revisão do PR 36

Revisão do Opus ao PR 36 (etapa 4, 4A e 4B): aprova com correções, um bloqueador (B1). Uma correção por
commit, cada uma com teste que falha antes e passa depois. Relatório e sondas do revisor ficam fora do
repositório; o que serviu virou teste do repositório.

### O que foi corrigido

- **B1 (bloqueador): "alterado" que troca a chave.** O "alterado" por troca (entidade 2D, camada, tipo
  de linha, estilo de texto e de cota) só conferia o lado do registro que valia (`antes` ou `depois`).
  Uma diferença adulterada (diário, sincronização futura) que trocasse o `Id` no `depois` passava pela
  validação incremental, que olha as chaves só dos inseridos e dos removidos: `Id` repetido ou cota
  órfã aceitos, e o projeto não reabria. Agora `delta_por_troca::confere` exige
  `antes.mesma_chave(depois)` (e `compor` também); bloco e folha já eram seguros (a chave não está no
  delta). Testes: registros adulterados aplicados por `Projeto::aplicar` (modelo, bloco, folha,
  camada, cota órfã; a recusa não muda o projeto) e um diferencial novo
  (`validacao_incremental_com_diferenca_adulterada_nunca_aceita_o_que_a_completa_recusa`, 12 000
  rodadas) que adultera a chave de alterados sorteados e confere que a conferência recusa sempre, e
  que, no que ela aceita, a incremental e a completa dão o mesmo veredito.
- **I1: ouro do JSON das listas de diferença.** Arquivo novo
  `crates/modelo/tests/dados/registro-v3-diferenca-listas.json` (nenhum existente foi regravado) com
  um registro que insere, remove, altera e reordena entidades do modelo, de um bloco e de uma folha,
  muda camada, estilo e `camada_atual`, e cria e remove bloco e folha. O teste `diferenca_ouro`
  compara o registro de hoje com o arquivo (ida e volta), aplica, desfaz e confere que dá o mesmo da
  forma antiga. O gravador é `#[ignore]` e se recusa a regravar.
- **I2: custo quadrático no `Avaliador`.** Cada ponta ligada a abertura varria todas as aberturas do
  projeto (`vaos_por_parede`) e achava a parede por `find` linear. Agora há, por nível, o índice das
  paredes por `Id` e os vãos de todas as paredes, calculados uma vez. Teste novo
  `vistas_capacidade_aberturas` (400, 800 e 1 600 paredes, 3 aberturas por parede): a razão ao dobrar
  fica em ~2 (teto do teste 3,5).

  | 1 600 paredes, 4 800 aberturas | antes | depois |
  |---|---|---|
  | gerar, `opt-level 0` (perfil de teste) | 9,8 s | 1,5 s |
  | religar, `opt-level 0` | 16,5 s | 0,04 s |
  | gerar, `opt-level 1` (o do revisor: 1,1 s) | | 0,29 s |
  | religar, `opt-level 1` (o do revisor: 1,7 s) | | 0,010 s |

  Razões ao dobrar (`opt-level 0`): gerar x1,9 e x2,1; religar x1,8 e x2,1. Antes: x3,4 e x4,1 só
  de 400 para 800.
- **M1: soma que estoura.** `origem + por.len() != destino + tirar.len()` em `DiferencaLista::conferir`
  entrava em pânico (depuração) com tamanhos hostis; agora é `checked_add` e a diferença é recusada.
  Testes: unidade (tamanhos no máximo, direto e inverso) e registro JSON hostil pela transação (recusa
  sem pânico, projeto intacto, o inverso também).
- **M4: `religar_cotas` e a projeção.** O avaliador agora distingue `ObjetoSumiu` (solta a ligação,
  aviso `LigacaoSolta`, como antes) de `ProjecaoInvalida` (parede da elevação inexistente, corte sem
  comprimento, desenho de outro tipo de vista): nesse caso a ligação **fica**, a cota não mexe e sai o
  aviso novo `CodigoDeAviso::LigacaoNaoAvaliavel`. Uma falha passageira (parede apagada e depois
  desfeita) não destrói mais as ligações do desenho guardado.
- **M5: móvel do outro lado da parede.** A elevação não desenha (contorno, nome e cotas) o móvel
  encostado cujo centro está além do eixo no sentido em que o observador olha. Dois testes antigos
  usavam o olhar errado para um balcão de dentro (`ParaEsquerda`, que olha para o lado +n) e foram
  trocados para `ParaDireita`; o teste "frentes só do lado da frente" agora confere que de fora o
  móvel não aparece, e um teste novo cobre o móvel de costas para o observador (contorno sem frentes).
- **O4: nome duplicado.** `cad2d::vistas::Projecao` virou `ProjecaoDaVista` (colidia com
  `modelo::Projecao`); só o `cad2d` o usava.
- **M3: documentado como invariante** (comentário em `DiferencaLista::conferir`): a conferência do
  `antes` é local; toda mudança do desenho passa pelo `Historico`, que aplica os passos em ordem.

### Verificação

`cargo fmt --all -- --check`, 0; `cargo clippy --workspace --all-targets --locked -- -D warnings`, 0;
`cargo test --workspace --locked`, 0 (3 287 passaram, 0 falharam, 21 ignorados); o mesmo com pilha
reduzida (`RUST_MIN_STACK=524288` só pelo `runner` do cargo, sem `leitor_dwg`), 0;
`cargo check -p cad2d --target wasm32-unknown-unknown --locked`, 0; ezdxf 1.4.5 nos DXF da planta,
da elevação, do corte e do detalhe: 0 erros, 0 correções.

### O que ficou pendente

- **M2**: `compor` não cancela "removido + inserido do mesmo valor na mesma posição"; um arrasto que
  leva uma entidade para o fim e a traz de volta vira um passo vazio no histórico (Ctrl+Z não faz
  nada). Exige cancelar pares pelo tradutor de posições ou ensinar `e_nula`; não é barato nem
  trivialmente seguro, fica para uma rodada própria.
- **M3 (impressão do "antes")**: a alternativa a documentar é guardar na diferença uma impressão barata
  do "antes" (por exemplo, o `Id` dos vizinhos de cada inserção). Muda o formato em disco; não feito.
- **M6** (resolvido na etapa 5A, ver abaixo): o `Historico` não tem limite em **bytes** (`LIMITE_PADRAO = 200` passos). Reordenar muitas
  entidades, renomear bloco ou folha grande, importar ou substituir o documento e inserir ou remover
  desenho inteiro guardam o dobro do desenho por passo. Fazer antes da tela expor "selecionar tudo +
  enviar para trás".
- **O1**: sinal do zero (`0.0` → `-0.0`) depois de desfazer muda os bytes do `.axarq` (o DXF não
  muda). Aceito e documentado.
- **O2**: `VERSAO_RECUPERACAO` não subiu (programa antigo com diário novo para na primeira linha de
  diferença e guarda o original de lado). Falha segura; registrar na nota de versão.
- **O3**: variante nova de `ReferenciaObjeto` (ou tabela nova em `IdQualquer`) num arquivo v3 faz o
  projeto inteiro não abrir. Considerar uma variante "Desconhecida" que vira ligação solta.
- **O5** (gravador DXF, pré-existente): caractere fora do plano básico sai `\U+XXXXX` (5 dígitos) e
  volta errado, sem aviso; trocar por `?` com aviso.
- **O6**: parede solta (sem junção) ganha duas cotas iguais (externa e interna); não gerar a interna
  quando coincide. Mexe nas contagens de cota de vários testes.
- **O7**: transação O(tamanho do desenho); lado de fora da fachada heurístico (sala em L); tetos das
  vistas lentos com 5 000 paredes idênticas ou em estrela (4 a 12 s em `opt-level 1`); medir em
  release antes da tela.

## Etapa 5A: limite em bytes do Historico (M6), captura de pontos e coordenadas digitadas

Branch `claude/project-thread-3qyx7u`, sobre a `main` 60cc408. Três commits locais (sem push):
`a420995` (M6), `6943ac0` (coordenadas) e `cd96513` (captura). Escopo: seções 6 e 7 e casos P1 a P6
da seção 12 da especificação de comportamento (só a especificação; nenhum código de outro CAD foi lido).

### M6: `Historico` com limite em bytes (`modelo`)

- `LIMITE_BYTES_PADRAO = 256 MiB`, ao lado de `LIMITE_PADRAO = 200` passos; vale o que estourar
  primeiro. `Historico::com_limites`, `limite_bytes`, `definir_limite_bytes`, `bytes_desfazer`,
  `bytes_refazer` e `passos_descartados_por_memoria` (a tela pode avisar "o desfazer mais antigo foi
  perdido").
- **Estimativa sem dependência nova**: `modelo::tamanho::bytes_estimados` é um `serde::Serializer`
  que só soma bytes (cabeçalho de 24 por sequência/texto, 8 por indireção); a entidade conta o
  tamanho da **maior forma** (`FOLGA_DA_ENTIDADE`), porque `Entidade2D` ocupa 760 bytes na memória
  e a serialização enxuta subestimava ~3x. O custo é o de um passo de serialização, feito uma vez
  ao registrar o passo.
- **Política**: descarta os passos mais antigos primeiro; o passo mais novo **nunca** é descartado
  (um passo maior que o limite é aceito e leva os anteriores embora: desfazer o último gesto sempre
  funciona); grupo aberto só conta ao fechar; a pilha de refazer não é descartada (é limitada pelo
  que o desfazer tinha).
- **Medido** (release, `cargo test -p cad2d --release --test historico_capacidade
  limite_em_bytes -- --ignored --nocapture`): inverter a ordem de 10 000 entidades: estimado 18,6 MB,
  alocador 24,0 MB (razão 0,77); de 100 000: estimado 185,8 MB, alocador 192,2 MB (razão 0,97).
  Com 256 MiB e passos de 185,8 MB, o 2.º passo já descarta o 1.º (1 passo guardado, 1 descartado, e
  assim por diante). Um passo pequeno (mover 1 linha): estimado 2176 bytes, alocador 3189 bytes.
  A estimativa **subestima** um pouco (0,77 a 0,97); o limite é um teto de ordem de grandeza, não
  contabilidade exata.
- Testes: `crates/modelo/tests/historico_bytes.rs` (14, entre eles um proptest de 300 casos contra
  um modelo independente) e 3 em `tamanho.rs`.

### Coordenadas digitadas (`cad2d::coordenadas`, seção 7)

`interpretar(texto, contexto) -> Result<EntradaDeCoordenada, ErroDeCoordenada>`: `100,50` (absoluta),
`@20,0` (relativa ao último ponto), `@50<30` (polar relativa, graus anti-horário), `#100,50`
(absoluta forçada), distância direta (`50`, na direção do cursor) e `mm`. Erros tipados, com
mensagem em português. **Regra da vírgula decimal (decisão a registrar)**: o ponto é sempre
decimal; sem `;`, uma única vírgula separa X de Y (`100,50` é o ponto (100; 50)); com `;`, as vírgulas
são decimais (`1,5;2,5`); em polar as vírgulas são decimais (`@1,5<30`); sem separador de milhar,
sem expoente, sem `NaN`/`inf`. 13 testes no módulo.

### Captura de pontos (`cad2d::captura`, seção 6)

- **Tipos**: os 15 (`TipoCaptura::TODOS`), com sigla, nome em português, discreto/contínuo e ordem
  clássica. `TiposLigados` é um conjunto pequeno (padrão de fábrica e `todos`); liga e desliga é dado.
- **Raio**: 25 px por padrão, faixa 4 a 40 (`raio_valido`); a `Consulta` leva `escala` (unidades por
  pixel), então a captura é a mesma em qualquer zoom.
- **Regra de escolha**: grupo discreto vence o contínuo; dentro do grupo, o mais próximo; diferença
  menor que 2 px (`TOLERANCIA_DE_EMPATE_PX`) desempata pela ordem clássica; Centro e Quadrante da
  mesma entidade: o mais próximo vence (P2).
- **Camadas**: travada **captura** (mas a seleção não pega: o teste S4 usa o `Cenario` para mostrar
  as duas coisas); desligada e congelada **não** capturam (as regras da Exibição: congelada esconde
  tudo, desligada esconde menos Insercao/Cota; camada "0" dentro de bloco herda a do inserto;
  invisível; extrusão diferente de (0,0,1); POINT em Defpoints). Teste confere que o capturado está
  contido no desenhado.
- **Blocos**: expandidos pela matriz do inserto (aninhados, com teto de profundidade).
- **Resultado**: `Captura { tipo, ponto, entidade: Id }` (e `None` se nada).
- **Geometria do documento, não primitivas da Exibição** (decisão): linha tracejada vira vários
  traços nas primitivas e geraria pontas falsas em cada traço; a captura lê a geometria do documento.
- **Passe digitado** (`EntradaDePontos`, `Passe`): `mid`, `end`, `per` etc. valem **só para o
  próximo clique**; `NON` desliga a captura **por um clique**. Passe desconhecido é `ErroDePasse`.
- **Modos como dado** (`ModosDeEntrada`): ortogonal e polar são exclusivos (ligar um desliga o outro,
  P6), grade, passo de snap e F3 (liga/desliga geral da captura). O salto de grade/ortogonal/polar
  mora em `restringir`, depois da captura.
- **Rastreio F11** (`captura::rastreio`): só a estrutura pura, sem relógio nem tela: adquire um ponto
  pairando 250 ms parado (raio 8 px), guarda até 7, alinha nos eixos e em ângulos polares (5 graus de
  tolerância). Quem põe o relógio é a tela.
- **Índice espacial**: R-tree empacotada (STR) sem dependência; consulta limitada a 256 peças
  próximas e 20 000 no raio; teto de 1 000 000 peças (`FonteDeCaptura::com_teto`, com aviso em
  `avisos()` ao estourar).
- **Testes** (`crates/cad2d/tests/captura.rs`, 44): `caso_p1_*` a `caso_p6_*` com os nomes dos casos
  da especificação; um teste por tipo; regras de escolha; camadas e blocos; hostis (coordenadas NaN
  e infinitas, raio absurdo, documento vazio, entidades degeneradas, 100 mil peças sobrepostas);
  proptest contra força bruta; 2 de rastreio. Há ainda 75 testes unitários no `cad2d` (lib).

### Medidas com 100 mil entidades (release, esta máquina; `captura_tempo.rs`, `--ignored`)

Desenho de linha, círculo e polilinha com bojo em rodízio, grade de 1000 colunas; 1000 consultas
por linha da tabela, raio 25 px.

| entidades | peças | nós | montar a fonte | (montar a exibição) | consulta, tipos de fábrica (média / pior) | consulta, 15 tipos com ponto base (média / pior) |
|---|---|---|---|---|---|---|
| 10 000 | 29 998 | 2 002 | 5,4 ms | 3,4 ms | 0,083 / 0,209 ms | 0,87 / 2,62 ms |
| 100 000 | 299 998 | 20 002 | 66,3 ms | 43,2 ms | 0,082 / 0,342 ms | 0,99 / 3,22 ms |
| 300 000 | 900 000 | 60 001 | 242,7 ms | 131,8 ms | 0,102 / 0,157 ms | 1,30 / 1,47 ms |

Pior caso construído: 100 mil linhas **idênticas** com o cursor em cima: 11,0 ms (fábrica) e 10,2 ms
(15 tipos), por causa dos tetos de peças. A consulta não cresce com o tamanho do desenho (10 mil e
100 mil respondem na mesma ordem); o teste `consulta_com_100_mil_entidades_nao_e_proporcional_ao_desenho`
roda no CI. Memória das peças: não medida (não afirmo número).

### Decisões técnicas desta etapa

1. Estimativa de bytes por serializador contador, sem dependência nova (acima).
2. Passo mais novo nunca descartado; limite padrão 256 MiB.
3. Regra da vírgula decimal nas coordenadas (acima).
4. Captura sobre a geometria do documento, não sobre as primitivas da Exibição (acima).
5. Camada travada captura; desligada e congelada não.
6. `TOLERANCIA_DE_EMPATE_PX = 2` (empate decidido pela ordem clássica) e `ALCANCE_DE_PROLONGAMENTO_PX
   = 150` (prolongamento/aparente): valores meus, a conferir com o Felipe no AutoCAD.
7. `#![allow(clippy::neg_cmp_op_on_partial_ord)]` no módulo `captura`: as comparações negadas são
   intencionais (NaN não passa em nenhum filtro).

### Pendências (5A)

- Não rodado aqui: `cargo check -p cad2d --target wasm32-unknown-unknown` (o alvo não está instalado
  neste ambiente; o código é Rust puro, sem sistema de arquivos nem relógio).
- Rastreio F11 sem relógio e sem tela; ligar na etapa da tela.
- Memória do índice de captura com 100 mil entidades: medir antes da tela.
- Hachura, janela do papel, definição de atributo e entidade guardada sem interpretar (elipse,
  spline etc., que o modelo ainda não tem) não têm ponto de captura; entram quando o modelo as
  interpretar.
- Arco ou círculo dentro de inserção com escala diferente nos dois eixos (viraria elipse) não vira
  peça (com aviso).

## Etapa 5B: comandos do CAD 2D (`cad2d::comandos`)

Branch `claude/project-thread-3qyx7u`, sobre a 5A (`1dce943`). Commits locais (sem push):
`43a360d` (infraestrutura, desenho e movimento), `25b68d0` (aparar e estender), `75b4ec5`
(deslocar), `699f717` (concordância, chanfro e esticar), `5326d3c` (quebrar, alongar e unir),
`2d2b93f` (explodir, ordem de desenho e propriedades), `7d3a963` (propriedades de desfazer, números
hostis, geometria). Escopo: só a especificação de comportamento (seções 8, 10 e 12) e conhecimento
geral de AutoCAD; nenhum código de outro CAD foi lido. Sem UI, sem GPU, compila para `wasm32`.

### Módulos

Cada comando é uma **função pura** sobre o `Documento2D` mais parâmetros já resolvidos (pontos,
distâncias, `Id`). Devolve `ResultadoEdicao` (recusa tipada em `Recusa::Comando(MotivoDeComando)`,
avisos, documento **idêntico** na recusa). Todo comando monta um `Plano` (o que muda, calculado
antes de tocar no documento) e o `efetivar` aplica de uma vez, refazendo as cotas ligadas e
revertendo tudo se o redesenho falhar. `executar` roda o comando dentro de `editar_desenho`: **um
passo de desfazer por comando** (E13).

| módulo | conteúdo |
|---|---|
| `comando` | enum `Comando` (34 nomes de comando), `NomeDoComando` (nome, apelido do AutoCAD, `pedidos`), `Pedido`, `MemoriaDosComandos` (serde), `aplicar`, `executar` |
| `base` | `Contexto`, regras de camada (`Regras`, `resolver_alvos`), `Plano`, `efetivar`, cotas seguem (`seguir_cotas`) |
| `geo` | `Trecho`/`Caminho` (linha, arco, círculo e polilinha como trechos com bojo), interseções, `extrair`, `para_forma`, tolerâncias |
| `transformacao` | `Similaridade` (refletir, escalar, girar, transladar) sobre todas as formas |
| `desenho` | linha, polilinha com bojo, círculo (centro e raio, 2P, 3P), arco (3 pontos, centro-início-fim), retângulo (canto concordado), texto, MTEXT, ponto, cota linear e alinhada ligadas à captura, hachura (sólido, usuário, ANSI31, ANSI37) |
| `movimento` | mover, copiar (múltiplo), girar e escalar (cópia e referência), espelhar (E14), arranjo retangular e polar |
| `apagar`, `cortar`, `deslocar`, `concordar`, `esticar`, `quebrar`, `unir`, `explodir`, `ordem`, `propriedades` | o que o nome diz; `quebrar` também tem o alongar; `propriedades` tem igualar, camada, cor e tipo de linha |

Apelidos (para a 5C): L, PL, C, A, REC, DT, MT, PO, DLI, DAL, H, M, CO, RO, SC, MI, E, TR, EX,
O, F, CHA, S, BR, LEN, J, X, DR, MA; sem apelido curto no AutoCAD: `ARRAYRECT`, `ARRAYPOLAR`,
`CAMADA`, `COR`, `TIPOLINHA` (nomes meus). Pedidos no formato da seção 10: "Distância de
deslocamento ou [Passando/Apagar/Camada] <18>:" (opções entre `[ ]`, o atalho é a única letra
maiúscula do rótulo, valor atual entre `< >`); teste confere que nenhum comando repete atalho.

### Decisões técnicas

1. **Plano e transação**: nada toca o documento antes de o plano estar completo; uma transação,
   um passo de desfazer; recusa nunca registra passo (proptest).
2. **Camadas**: camada **travada** nunca é alterada (E16), mas pode ser **copiada**, ser **origem
   do deslocamento sem apagar**, **origem do igualar**, **aresta de corte ou limite** (como no
   AutoCAD, a aresta não muda) e entrar na concordância sem aparar. **Desligada, congelada e
   entidade invisível**: nada (não se altera, não se copia, não corta). Mistura: o que pode, faz; o
   resto vira aviso.
3. **Criar** em camada atual congelada ou inexistente recusa; desligada ou travada cria com aviso.
4. **Cotas ligadas** seguem em mover, girar, escalar, espelhar, esticar, aparar, estender,
   alongar, concordar, chanfrar, quebrar e unir (o "antes" vai em `Plano.pares`; mesmo `Id`; se a
   contagem de pontos muda, como na polilinha que perde vértices, a ligação não segue). A
   **cópia** de uma cota é cota nova, sem ligação, com o desenho próprio refeito. Quando o aparar
   divide uma linha em duas, só a primeira parte guarda o `Id`, e a cota segue essa.
5. **Tolerâncias** (mm): `1e-9` relativa à coordenada (mínimo `1e-9`) para pontos; `1e-9` no
   parâmetro do caminho; `1e-9` rad nos ângulos; `BOJO_MAXIMO = 1e6`; unir junta extremos a
   `1e-9` relativo (tabela com célula de `1e-6`); cópias limitadas a 1 000 000 por comando.
   Degenerado, NaN, infinito, comprimento zero, arco de 360° (vira círculo no `Caminho`), bojo
   extremo e raio gigante: recusa tipada, sem pânico nem laço (laços têm teto).
6. **Texto no espelho**: legível (MIRRTEXT 0, o padrão) mantém rotação e bandeiras e só leva o
   ponto de inserção; com `texto_legivel = false` a rotação vira `2θ − rot − 180` e o bit 2 de
   `espelho` troca. MTEXT é sempre legível.
7. **Arranjos** são cópias comuns (**não associativos**), até 1 000 000 de entidades.
8. **Deslocar**: linha, arco, círculo e polilinha. Polilinha: cada trecho é deslocado e os vizinhos
   se ligam pela **interseção das curvas prolongadas** (`OFFSETGAPTYPE` 0, canto em ponta, limitado
   a 10 000 vezes a distância; além disso vira um trecho reto). Trecho que o deslocamento inverte
   ou apaga sai; a polilinha fechada que inverte a área some (`DeslocamentoSome`). **Não portado**:
   cortar os laços que o deslocamento deixa nos cantos côncavos de polilinhas complexas. O **modo
   múltiplo** desloca em cadeia (cada clique desloca o resultado anterior). Camada nova: da
   origem (padrão) ou a atual.
9. **Concordância e chanfro só entre linhas** (E1, E2). Raio 0 (e chanfro 0 e 0) aparam ou
   prolongam até o canto **mesmo com "não aparar"**; sem aparar e com raio, as linhas ficam. A
   linha que fica é a do lado do clique. **Não portado**: arco, círculo e polilinha como objetos
   da concordância, a concordância de todos os vértices da polilinha, o chanfro por ângulo, o
   modo múltiplo. O arco (ou a linha do chanfro) nasce na **camada e com as propriedades da
   primeira linha**.
10. **Esticar**: linha, polilinha (bojo e largura dos vértices ficam), círculo (centro dentro),
    texto, MTEXT, ponto e inserção (ponto de inserção dentro). Arco com só uma parte dentro **não
    estica** (aviso; o AutoCAD recalcula o centro). Cota não é esticada direto (segue as ligações).
11. **Unir**: linhas colineares (com folga ou não) viram **uma linha** (E4, E5); o resto encadeia
    pelos extremos que se tocam (E6, E7); só junta num ponto onde chegam **exatamente dois**
    extremos (ramificação não junta); o objeto mais antigo na seleção guarda o `Id`. **Não
    portado**: arcos do mesmo círculo **com folga**, círculos, elipses e splines. Larguras dos
    vértices se perdem.
12. **Aparar e estender**: alvos são linha, arco, círculo e polilinha; arestas são as mesmas
    quatro formas. **Hachura não é alvo** (aparar preenchimento) e **bloco não corta**. O objeto
    não corta a si mesmo. Várias seleções usam as arestas **de antes** de todas. Aresta estendida
    (`Aresta`): reta infinita e arco como círculo inteiro. Círculo precisa de duas interseções e vira
    arco com o mesmo `Id`. Larguras de polilinha não se preservam (aparar, quebrar, unir, deslocar,
    explodir).
13. **Explodir**: polilinha → linhas e arcos (os horários viram arcos anti-horários; a soma dos
    comprimentos se mantém, E15); inserção → entidades do bloco transformadas, **um nível**, só com
    escala uniforme e sem espelho (camada 0 e cor "por bloco" herdam da inserção; atributos não vão);
    cota → entidades do `*D` dela (o bloco fica órfão no documento). **Hachura não explode** (sem
    caminho limpo do padrão para linhas), nem linha, arco, círculo e texto.
14. **Ordem de desenho** é a posição na lista: **partição estável** em `O(n)`. Texto e cotas para a
    frente e hachuras para trás valem para o espaço todo. Camada travada nunca reordena.
15. **API**: `MemoriaDosComandos` (serde) guarda raio de concordância, distância de deslocamento,
    apagar origem, camada, modo de aparar, distâncias do chanfro, MIRRTEXT, altura do texto,
    raio do círculo, itens e linhas do arranjo. `crates/cad2d/Cargo.toml` ganhou
    `serde.workspace = true` (já existia no workspace; só para a memória): **sinalizar ao Felipe**.

### Testes (todos passam; `cargo test -p cad2d -p modelo`: 1038 passaram, 11 ignorados, 0 falharam)

- Casos da especificação, com o nome do caso: `caso_e1_*` a `caso_e16_*` (E14 em
  `comandos_movimento.rs`; os outros em `comandos_concordar`, `comandos_deslocar`, `comandos_unir`,
  `comandos_quebrar`, `comandos_cortar` e `comandos_explodir`).
- 122 testes de integração (`comandos_*.rs`) e 8 unitários em `geo.rs`. Cada comando tem um teste
  de **desfazer e refazer em um passo** (documento inteiro igual, `==` e DXF byte a byte), de
  **camada travada** e de **cota ligada** onde se aplica.
- Propriedades pedidas: espelhar duas vezes = identidade; girar 360° = identidade; mover e voltar;
  escalar e desescalar; **deslocar ida e volta** (círculo e retângulo); **aparar + desfazer =
  documento igual** (proptest 300 casos, rodado também com 20 000 por teste em release);
  `comandos_propriedades.rs` aplica aparar, estender, deslocar, quebrar, alongar, unir, explodir,
  ordem, cor, concordar, chanfrar e esticar a desenhos aleatórios: ou recusa e o documento fica
  idêntico, ou muda em **um** passo e desfazer/refazer devolvem o documento. Teste de números hostis
  (0, -0, 1e-300, 1e300, NaN, infinito, `f64::MAX`) em 11 comandos de edição: 30 000 casos (release)
  sem pânico nem laço infinito.
- O proptest achou um defeito real: `quebrar` com os dois pontos além da mesma ponta devolvia
  "mudou" sem mudar nada (passo vazio). Corrigido e coberto por teste direto.

### Medidas (release, esta máquina, `--test-threads=1`, `comandos_tempo.rs --ignored`)

Grade de linhas de 8 mm (mais uma linha de corte por linha, nas medidas de aparar). "Pura" =
função sobre o documento; "projeto" = pelo `editar_desenho` (transação, validação, registro).

| operação | 10 000 linhas | 100 000 linhas |
|---|---|---|
| clonar o desenho (referência) | 6,6 ms | 44,3 ms |
| mover 1 linha, pura / projeto | 5,2 / 5,6 ms | 29,1 / 98,6 ms |
| mover todas, pura / projeto | 35,0 / 53,2 ms | 315,7 / 580,1 ms |
| desfazer (mover todas) | 26,7 ms | 320,2 ms |
| girar / escalar / espelhar (apagando) / copiar todas | 28,1 / 28,6 / 25,5 / 30,5 ms | 293,7 / 304,3 / 434,6 / 345,3 ms |
| aparar 1 / 100 / 1000 alvos (modo rápido) | 6,1 / 6,6 / 7,4 ms | 73,0 / 76,0 / 79,5 ms |
| estender 1 / 100 / 1000 alvos | 14,5 / 10,9 / 16,3 ms | 128,3 / 131,3 / 117,0 ms |
| deslocar 1 linha | 4,5 ms | 57,8 ms |
| esticar todas | 13,7 ms | 212,0 ms |

Aparar não é `O(n²)`: o custo é dominado pela passada pelas caixas (`O(n)`) e pelo índice; 1 ou 1000
alvos custam quase o mesmo (grade de caixas). Teste no CI `aparar_e_deslocar_nao_sao_quadraticos`
(razão do tempo menor que 12 para 4 vezes mais linhas; quadrático daria 16). O **estender** custa
o dobro porque as arestas não se filtram por região (uma semirreta não tem caixa): `O(alvos x
arestas)`, medido com até 1000 alvos sem problema, mas é o ponto a olhar se a tela estender
dezenas de milhares de objetos de uma vez.

**M6 com ordem de desenho** (`medida_de_enviar_para_tras_*`, ignorado). "Selecionar tudo + enviar
para trás" é um **no-op** (a ordem já é essa): 90,0 ms para decidir com 100 mil linhas, nenhum passo
registrado. Para mexer de verdade, três casos, todos em um passo pelo `editar_desenho`:

| caso (100 mil linhas) | tempo do comando | passo no `Historico` (bytes estimados) | desfazer / refazer |
|---|---|---|---|
| todas menos a primeira para trás (a diferença da 4A vê só **um** elemento fora de lugar) | 210,4 ms | 2 194 | 9,3 / 8,9 ms |
| as de índice par para trás (**intercalada**, metade das entidades muda de lugar relativo) | 320,8 ms | 97 402 440 (cerca de 97 MB) | 205,4 / 167,6 ms |

Com 10 mil linhas: 16,0 ms e 2 194 bytes; intercalada 12,2 ms e 9 742 440 bytes (desfazer 12,2 ms,
refazer 4,8 ms). Limite padrão 268 435 456 bytes: **dois** passos intercalados de 100 mil cabem
(cerca de 195 MB); o terceiro descartaria o mais antigo (regra da M6: o passo mais novo nunca é
descartado). Conclusão: o custo do registro depende de **quantas entidades mudam de lugar
relativo**, não do tamanho do desenho; o caso comum (trazer poucos objetos para a frente) custa
alguns KB e o pior caso (cerca de 1 KB por entidade deslocada) cabe no limite e é descartável pela
regra dos bytes. Pendência: nenhuma para a ordem de desenho; a M6 está resolvida.

### O que NÃO foi portado (e por quê)

- Elipse (pedido: não). Arranjo associativo (as cópias são comuns). Modo dinâmico do alongar,
  cerca/cruzamento/projeção do aparar (são seleção e interface, da 5C).
- Concordância e chanfro com arco, círculo ou polilinha; chanfro por ângulo; `Multiple`.
- Aparar ou estender hachura; hachura e bloco como aresta; explodir hachura; explodir MTEXT.
- Cortar os laços do deslocamento nos cantos côncavos de polilinhas complexas.
- Unir arcos com folga; unir círculos, elipses e splines.
- Esticar arco só com uma ponta dentro; esticar cota direto.
- Preservar larguras dos vértices da polilinha (aparar, quebrar, unir, deslocar, explodir).

### [CONFERIR] com o Felipe no AutoCAD

1. Texto espelhado com MIRRTEXT 0: posição, rotação e justificação do texto e do MTEXT.
2. Camada do arco da concordância e da linha do chanfro (adotada: a da primeira linha).
3. Criar objeto com a camada atual **travada ou desligada** (adotado: cria com aviso).
4. Deslocar a partir de objeto em camada **travada** sem apagar (adotado: permite).
5. Deslocamento **múltiplo**: cada clique desloca o objeto novo anterior (adotado) ou sempre a
   origem.
6. ANSI31 e ANSI37 com o espaçamento 3,175 e a escala; "ponto base" do arranjo polar.
7. Unir linha e arco: a polilinha leva as propriedades do primeiro selecionado (adotado).
8. Ordem de desenho: camada travada não reordena (adotado).
9. Regra herdada da 3C: criar cota **ligada** faz a lista passar a seguir só por ligação.
10. `serde` no `cad2d` (dependência já do workspace; só `MemoriaDosComandos`).

### Pendências (5B)

- Ligar tudo à linha de comando (5C): máquina de estados dos pedidos, atalhos, repetição com Enter.
- Os itens "não portado" acima, na ordem em que a tela pedir.
- Verificação: `cargo check -p cad2d --target wasm32-unknown-unknown` passa (o alvo está instalado
  nesta máquina; na 5A não estava).

## Correções da revisão do PR 38

Revisão do Opus ao PR 38 (etapa 5: comandos de edição, captura e `Historico` em bytes): mesclar após
correções, dois bloqueios (B1, B2). Um commit por achado, cada um com teste que falha antes e passa
depois (provado rodando o teste contra o código anterior). O relatório e as sondas do revisor ficam
fora do repositório; o que serviu virou teste do repositório, e **todas as sondas dele passam** com
estas correções, salvo o que está marcado [CONFERIR] (M12, que não foi mexido).

### O que mudou

| Achado | O que foi feito | Teste |
|---|---|---|
| **B1** unir colineares dependia da escala | Uma só tolerância para o lote (`1e-9` relativo à maior coordenada do lote, no mínimo `1e-9` mm), células iguais para todas as linhas e vizinhas consultadas; o ângulo vai para `[0, π)` e a grade dá a volta em `π` (a distância com sinal à origem troca de sinal do outro lado do corte, a busca espelha a vizinha); a confirmação é sempre `colinear` com a tolerância real | `comandos_unir`: E4 e E5 em y = 3, -3, 1200, 1e5 e x0 = 1e5, retas inclinadas longe da origem, vertical e horizontal com ruído de ±1e-13, paralelas a 0,01 mm que não unem, 40 retas de uma vez |
| **B2** estender/aparar com Shift e 5 ou mais alvos | A grade é de **arestas** e era consultada com a caixa do alvo. Agora, no estender, a busca usa o **prolongamento** da ponta (semirreta até a borda da grade, em trechos que crescem de 4 em 4 e param no primeiro limite que cabe no trecho visto) ou o círculo inteiro do arco | `comandos_cortar_varios`: os casos das sondas, **diferencial 1 alvo × N alvos** (40 cenários aleatórios × aparar, aparar com Shift, estender e estender com Shift, com 0 ou 6 000 linhas de fundo para afinar a grade) |
| **I3** Z e elevação perdidos | `geo::Elevacao` leva o Z da entidade de origem até `para_forma`: centro (arco, círculo), elevação (polilinha), Z de cada extremo e **interpolado** no ponto novo (linha inclinada em Z). Vale para aparar, estender, quebrar, alongar, unir, deslocar, concordar, chanfrar, explodir e **esticar** (que também zerava o Z do extremo que anda; achado fora do relatório) | `comandos_elevacao` (7 testes, um por comando) |
| **I4** cota ligada pula para o ponto de corte | Regra em `base::religar`: **a ligação segue a ponta que a cota mede, não o `Id`**. Entidade dividida em partes: a ponta passa para a parte que ainda tem o ponto (início, fim, centro; mesmo tipo de ponto); se o ponto foi cortado fora, a ligação é **solta com aviso**. Entidade que continua inteira (uma parte só) acompanha a ponta que andou, como antes (aparar/estender, E-casos). A regra por posição (sem associação) não arrasta mais a cota até o corte | `comandos_ligacoes` (3) |
| **I5** ligações órfãs | `efetivar` trata as entidades que o plano **tira** (unir, explodir, deslocar apagando a origem): ponta de cota religada à entidade do plano que tem o mesmo ponto, senão solta; contorno de janela e anotação de chamada soltos, como o apagar faz. Aviso ao usuário, mesmo passo de desfazer. A auditoria não aponta nada depois. Antes, com o desfazer, a validação do projeto recusava a transação | `comandos_orfas` (5, com auditoria limpa) |
| **I6** unir arcos depende da ordem | `como_arco_unico` aceita o caminho todo horário (é o mesmo arco anti-horário de trás para frente); sinais misturados continuam não sendo um arco | `comandos_unir`: dois e três arcos em todas as ordens, semicírculos viram círculo |
| **I7** rosca na captura | `fechada = p.fechada && n >= 2`, como o montador | `captura`: os dois quadrantes e as pontas da rosca |
| **I8** texto alinhado/ajustado espelhado | No caminho legível os dois pontos ficam centrados onde o espelho os levou, com o vetor de antes: a direção de leitura é a de antes para qualquer eixo (o "trocar os dois pontos" do relatório erraria no espelho horizontal) | `comandos_movimento`: alinhado e ajustado, rotação 0 e 35 graus, 3 eixos; espelho "de verdade" não muda |
| **I9** testes que não conferiam | `comandos_tempo` agora afirma o resultado de cada alvo (aparar e estender, 10 mil e 100 mil linhas); E4/E5/E7 em várias alturas, ordens e sentidos, com controles negativos (não colineares, paralelas, círculos diferentes, volta maior que 360) | `comandos_tempo` (ignorado, rodado em release), `comandos_unir` |
| **M10** | Concordar com raio 0 (ou chanfro 0, 0) em canto já feito só troca a linha que muda; se nenhuma muda, recusa com "nada mudou", sem passo vazio | `comandos_concordar` |
| **M11** | Espaço entre pedaços de número é `ErroDeCoordenada::EspacoNoNumero` (`100 50` não é mais 10050); só o espaço de enfeite nas bordas e junto de `, ; < @ #` sai | `coordenadas` (unidade) |
| **M13** | Decisão: o empate de 2 px é **entre os pontos capturados** ("no mesmo lugar"), não entre as distâncias ao cursor. Pontos em lugares diferentes não empatam: ganha o mais perto. Documentado em `captura/mod.rs`; a propriedade contra a força bruta segue a regra nova | `captura` (m13 e a propriedade) |
| **M14** | O teste hostil confere raio e distância ao pivô a cada giro, que há giros que mudam, e o raio do arco depois de escalar por 1e-300 | `comandos_robustez` |
| **M15** | `mudar_camada` grava o nome canônico da camada (caixa da que existe, sem espaços nas pontas); explodir a cota: partes com cor PorBloco herdam a da cota; estender sem grade descarta as arestas que o prolongamento não toca (teste das placas, exato) | `comandos_ordem`, `comandos_explodir`, `comandos_cortar_varios` (conta direta do raio contra os segmentos, 400 casos) |
| **M16** | Canto externo entre arcos cujos deslocados não se cruzam: junta redonda (arco de raio `|d|` centrado no vértice, OFFSETGAPTYPE 1) em vez da reta a `d cos(θ/2)`. Só quando há arco, o canto é externo e as pontas estão a `|d|` do vértice; o resto ficou como era | `comandos_deslocar` (a junta fica a `d` exatos; antes 0,65 para d = 1,66) |

### Decisões e [CONFERIR]

- **M12 ([CONFERIR] no AutoCAD, comportamento NÃO mudado).** Perpendicular e tangente usam, na escolha, a
  distância do cursor **à peça**, e não ao ponto capturado: com a linha (0,0)-(1000,0) e o cursor em (5,3),
  a perpendicular (500,0) vence a ponta (0,0), que está a 5,8 px. O AutoCAD calcula os pontos "derivados"
  (perpendicular, tangente) a partir da peça sob a abertura e, entre vários candidatos, prefere os
  pontos "diretos"; não sei se a abertura os mede até o ponto ou à peça, e nenhum arquivo do AutoCAD que
  temos mede isso. Para conferir: linha longa, ponto base fora dela, ponta e perpendicular ligadas, cursor
  perto da ponta; ver se o AutoCAD mostra a ponta ou a perpendicular. Opções se for a ponta: medir esses
  tipos pela distância ao ponto capturado, ou dar a eles prioridade menor.
- **M16 ([CONFERIR] no AutoCAD).** O que `OFFSETGAPTYPE 0` faz quando os arcos deslocados não se encontram
  (estender até o encontro não existe). A junta redonda é a do `OFFSETGAPTYPE 1`; a reta anterior estava
  claramente errada (menos que `d` do vértice), por isso foi corrigida. Pode ser que o AutoCAD use um
  chanfro com bico; conferir com dois arcos de giro grande.
- **I8 ([CONFERIR] no AutoCAD).** A regra "a direção de leitura do texto alinhado/ajustado não muda
  com MIRRTEXT 0" é a do texto simples ("fica como era"); item 1 da lista da 5B continua aberto.
- **I3**: o 2D continua sendo plano por contrato (`no_plano` pela extrusão), mas o **Z não se perde**
  mais ao editar. Unir fica com a elevação do primeiro da seleção e avisa se os membros diferem.
- **I4/I5**: a regra é uma só (`base::religar`): a ligação segue o **ponto** que a cota mede; se o ponto
  deixa de existir num objeto novo, solta com aviso. Nunca fica `Id` que não existe.
- **B1**: a tolerância de colinearidade de Unir é por lote, não por linha: `1e-9 x a maior coordenada do
  lote` em mm (no mínimo `1e-9` mm), por exemplo 1e-7 mm com coordenadas perto de 100 mm e 1e-4 mm com
  coordenadas de 1e5 mm.

### Números (release, esta máquina, `comandos_tempo.rs --ignored`, agora com o resultado conferido)

| Linhas (mais as de corte) | aparar 1 / 100 / 1000 alvos | estender 1 / 100 / 1000 alvos |
|---|---|---|
| 10 mil | 5,7 / 5,2 / 10,9 ms | 11,6 / 10,5 / 23,8 ms |
| 100 mil | 67 / 75 / 82 ms | 151 / 129 / 131 ms |

Antes da correção do B2 o estender de 1 000 alvos "passava" com 957 de 1 000 linhas estendidas (a
medida não conferia); com o resultado certo e a busca pela grade inteira custava 380 ms com 10 mil
linhas, e o prolongamento em trechos crescentes baixou para 24 ms.

### Verificação

`cargo fmt --all -- --check`, 0; `cargo clippy -p cad2d -p modelo --all-targets -- -D warnings`, 0;
`cargo test -p cad2d -p modelo`, 0 (1 078 passaram, 0 falharam, 11 ignorados; eram 1 038 e 11);
`cargo check -p cad2d --target wasm32-unknown-unknown`, 0. As sondas do revisor (s01 a s14) rodadas
contra o código novo: todas passam (M12 só imprime, é o [CONFERIR]).

### O que ficou pendente

- **M12** (acima): depende do AutoCAD.
- **Unir e ligação ao extremo que deixa de ser extremo**: a cota ligada ao fim da linha `a` que, unida a `b`,
  passa a ter o ponto no meio da linha nova segue o novo fim (regra do "mesmo `Id` que anda": aparar,
  estender e unir se comportam igual). Se o AutoCAD solta a ligação nesse caso, trocar pela regra de
  solta com aviso.
- **Chamada (anotação)**: o tratamento das órfãs cobre a chamada pelo mesmo código da janela, mas só a
  janela tem teste próprio (a chamada só aponta para texto, que nenhum comando de edição remove).
- **Estender de arco** com grade usa o círculo inteiro como caixa de busca (correto, mas não afina para
  arcos longos); não medido.
- **Tolerância de Unir** em desenhos de coordenadas muito diferentes no mesmo lote (1e-9 da maior): o lote
  com uma linha em 1e9 mm afrouxa a tolerância das outras; documentado, não observado.

## Etapa 5C: a lógica da tela Planta (`editor::planta`)

Tudo o que a tela "Planta" decide, **sem janela e sem GPU**, no módulo novo `editor::planta`
(`crates/editor/src/planta/`). O `editor` passou a depender do `cad2d` (`cad2d.workspace = true`, sem
crate novo de fora; **avisar o Felipe** por ser dependência nova entre crates do projeto). A tela
desenha o que `Planta::quadro` devolve e repassa o mouse (`mover_mouse`, `botao_baixo`, `botao_cima`,
`roda`), o teclado (`TeclaDeComando`), o texto da linha de comando (`linha_enter`) e os botões
(`acionar`). `Sessao::planta_com` empresta o projeto e o histórico à planta e entrega os registros
aplicados à fila do arquivo (`tomar_registros`).

### Peças

| Módulo | O quê |
|---|---|
| `visao` | centro, zoom (unidades do desenho por pixel, 1e-6 a 1e7), enquadrar tudo (margem de 24 px), zoom no cursor (o ponto sob o mouse fica parado), deslocar, tela <-> desenho com Y para cima, `ZOOM Anterior` (16 vistas) |
| `vista` | o seletor: desenho livre, planta, elevação (pela bússola), corte, detalhe de móvel; cache por `Mundo::versao` e pelas mudanças da própria planta |
| `quadro` | `Quadro`, por valor: `Arc<Exibicao>` do fundo (vista gerada) e do desenho livre, seleção, destaque, lista sob a mira, marcador da captura (com tipo), elástico, prévia, caixa de seleção (janela ou cruzamento), alças, campos da entrada dinâmica, grade, prompt, avisos |
| `verbos` | tabela de apelidos (AutoCAD, português, inglês; 149 textos normalizados, sem acento e sem caixa) e `analisar` |
| `linha` | mensagens (lista de até 500 linhas), histórico (100), números digitados, escolha de opção (sinônimo em inglês, rótulo, letra maiúscula, prefixo único de 2 letras) |
| `maquina` | máquina de estados **pura** por comando: consome `Evento` (ponto, objeto, seleção, número, texto, opção, Enter, Esc) e devolve o próximo pedido ou `Acao`s |
| `modos` | ortogonal F8, polar F10, captura F3, grade F7, salto F9, rastreamento F11, entrada dinâmica F12 (estado e campos), mira 0 a 50, `TeclaDeComando` |
| `ferramentas` | `Ferramenta2D`: 39 botões com rótulo pt-BR, nome lógico do ícone, atalho e "precisa de seleção" |
| `mundo` | `Mundo` (projeto, histórico, somente leitura, versão, registros aplicados) e `executar_lote` |

### Decisões técnicas

1. **A vista gerada é somente leitura; o desenho livre é editado por cima dela.** A vista vem de
   `cad2d::vistas`, nunca é gravada, é refeita quando o modelo muda e fica atrás do desenho livre.
   Não se seleciona, não se apaga e não tem alça. O que se desenha cai no desenho livre e **captura**
   pontos nela (quina de parede, meio de abertura...). Editar o objeto gerado é editar o modelo, o
   que se faz por `PAREDE`, `ABERTURA` e pelo painel.
2. **Uma operação, um passo de desfazer.** `executar_lote` roda os comandos do `cad2d` numa
   transação do projeto. Lote de vários comandos (os segmentos de um `LINE`) roda sobre uma cópia e
   só vale se todos funcionaram (atômico). Sem desenho livre ainda, o primeiro comando roda sobre
   um documento vazio e só então o insere, na mesma transação (desfazer remove o desenho também).
3. **Quando grava.** Comandos de acúmulo (`LINE`, `PLINE`, cópia múltipla, `PAREDE`) só gravam no
   Enter, no `Fechar` ou no último ponto: **Esc descarta o que ainda não foi gravado**. Comandos de
   passos independentes (`TRIM`, `EXTEND`, `OFFSET`, `FILLET`, `CHAMFER`, `LENGTHEN`, `BREAK`
   repetido) gravam cada operação na hora, **um passo por operação** (a especificação, seção 8, diz
   que cada aparo é um passo); a opção `Desfazer` do comando desfaz o último passo dele.
4. **Alça arrastada aplica uma vez, ao soltar.** A prévia do arrasto é o `esboco_da_alca` do `cad2d`,
   que não toca no documento. Um arrasto, um registro: não foi preciso o grupo do histórico
   (`iniciar_grupo`). Só há arrasto de alça; clicar numa alça sem arrastar não faz nada.
5. **Seleção como o AutoCAD com `PICKADD = 2`.** Clicar soma, Shift tira, clicar no vazio limpa,
   Esc limpa; arrastar para a direita é janela, para a esquerda é cruzamento (`e_cruzada`). Sem
   comando, os objetos selecionados são a seleção prévia: o comando que vem a usa (menos o `STRETCH`,
   que precisa da janela de cruzamento, e o `SELECT`). Depois de um comando que usou a seleção, ela
   é limpa e guardada para a palavra `P`. No "Selecione objetos": `W`, `C`, `ALL`, `L`, `P`, `R`,
   `A`, `U`; `F`, `WP` e `CP` avisam que ainda não existem. O clique repetido no mesmo ponto troca
   o objeto pelo de baixo (regra do `cad2d`); Ctrl+W liga a lista dos objetos sob a mira no quadro.
6. **Botão e linha de comando passam pelo mesmo caminho.** `acionar` escreve o apelido na linha de
   comando como se digitado. Botão com comando ativo cancela o anterior.
7. **Esquema de mouse.** O `EsquemaMouse` da configuração vale na planta: botão do meio desloca
   (a órbita do esquema vira deslocar, a planta é 2D); a roda dá zoom sempre no cursor; duplo clique
   no meio enquadra tudo (esquema AutoCAD). Botão direito com comando ativo é Enter.
8. **Unidade.** 1 unidade do desenho = 1 mm. Coordenadas digitadas valem em mm e convertem pela
   unidade do documento (`mm_por_unidade`).
9. **Digitar.** Primeiro as opções do pedido (sinônimo em inglês, rótulo, letra maiúscula, prefixo
   único de 2 letras), depois, conforme o pedido, passe de captura (`END`, `MID`, `NON`; vale para o
   próximo clique só), `@` (último ponto; no `BREAK`, quebrar no ponto), coordenada (`cad2d::coordenadas`,
   com a distância direta respeitando ortogonal e polar), número (vírgula decimal, até 1e9) ou
   texto. Linha de mais de 512 caracteres é cortada; caractere de controle é descartado.
10. **PAREDE e ABERTURA.** Cada comando é uma transação. A parede entra no ambiente escolhido
    (`definir_ambiente_de_construcao`), senão no do escopo da planta gerada, senão no primeiro por
    ordem; **sem ambiente, a primeira parede cria um** ("Ambiente N", com o nome sugerido, no nível da
    planta na tela e com o pé-direito dele), na mesma transação da parede: um desfazer tira os dois
    (Felipe, card de 25/12/2026). A abertura acha a parede mais
    perto do clique (até meia espessura mais a mira), fica centrada na projeção do clique no eixo
    (empurrada para dentro se passaria da ponta), e é recusada se for maior que a parede ou cair
    sobre outra abertura. Só a porta leva `SentidoAbertura` (o segundo clique diz o lado; sem ele, o
    lado de referência); janela e vão ficam com `sentido: None`. A recusa encerra o comando (Enter o
    repete, com os valores lembrados).
11. **Elevação pela bússola.** `QueMostrar::Elevacao { parede, olhando_para }`: "olhando para o
    Norte" é o observador olhando para o norte. `olhar_da_elevacao` escolhe `ParaEsquerda` se a
    normal à esquerda do eixo (+n) aponta para o lado pedido, `ParaDireita` se aponta para o oposto;
    parede paralela à direção não tem elevação por esse lado (erro em português, sem pânico).

### O que foi feito e está testado

Comandos: `L`, `PL` (arco, fechar, desfazer), `C` (centro-raio, diâmetro, 2P, 3P), `A` (3 pontos,
centro), `REC` (cantos, dimensões, concordância), `T`, `MT`, `DLI`, `DAL`, `H` (SOLID, ANSI31,
ANSI37, USER; ângulo e escala), `M`, `CO` (múltipla), `RO` e `SC` (cópia e referência), `MI`, `S`,
`O` (passando, apagar, camada, múltiplo), `TR` e `EX` (rápido, arestas, aresta estendida, apagar),
`F`, `CHA`, `J`, `BR` (dois pontos e `@`), `LEN` (delta, porcentagem, total), `X`, `E`, `AR`
(retangular e polar), `DR`, `TOFRONT`, `TOBACK`, `MA`, `LA`, `COR`, `LT`, `Z` (E, A, W, P, O, fator),
`P`, `U`, `REDO`, `SELECT`, `SELECT ALL`, `ORTHO`, `POLAR`, `OSNAP`, `GRID`, `SNAP`, `OTRACK`, `DYN`,
`PAR`, `ABR`. Teclas: Enter, Espaço, Esc, Tab, Delete, setas (histórico), F3, F7, F8, F9, F10, F11,
F12, Ctrl+A, Ctrl+Z, Ctrl+Y, Ctrl+W.

Casos da especificação dirigidos pela linha de comando e pelo mouse: E2 (concordar, raio zero e
com arco), E3 (deslocar 18, um passo por deslocamento, distância lembrada), E4 (unir), E11 (aparar
rápido), E14 (espelhar texto, com e sem apagar a origem), E15 (explodir), E16 (camada travada não
entra na seleção, nada muda).

### Testes e medidas (reais, desta máquina)

- `cargo test -p editor -p cad2d -p modelo`: **1 403 passaram, 0 falharam, 12 ignorados** (os 11
  de antes e o de desempenho desta etapa). Da planta: 23 de unidade (apelidos, visão, linha, modos)
  e 67 de sessão (`planta_grupo1` a `4`, `planta_extras`, `planta_sessao`, `planta_desempenho`).
- `cargo fmt --all -- --check`: 0. `cargo clippy -p editor -p cad2d -p modelo --all-targets -- -D
  warnings`: 0. `cargo check -p editor --target wasm32-unknown-unknown`: passa (o `editor` já
  compilava para wasm).
- **100 mil entidades** (`planta_desempenho`, release, 400 x 250 linhas): montar o quadro (exibição,
  fonte de captura e índice) **75 ms**; quadro seguinte (cache) 0,0 ms; mover o mouse (captura e
  destaque) 5,6 ms; **um clique de seleção 10,7 ms**; `L` com dois pontos (transação, um passo)
  118 ms; quadro depois da mudança (cache refeito) 74 ms. Rodar:
  `cargo test -p editor --release --test planta_desempenho -- --ignored --nocapture`.

### O que ficou de fora (registrado, não esquecido)

- Seleção por cerca (`F`) e por polígono (`WP`, `CP`): a palavra avisa que não existe. `PEDIT` (`PE`) é
  reconhecido e avisa que não existe.
- Opções de `TRIM`/`EXTEND` `Cerca`, `cRuzamento` e `Projeção`; de `FILLET`/`CHAMFER` `Polilinha`,
  `Múltiplo`, `Ângulo` e `mEtodo`: avisam "ainda não disponível".
- `ZOOM` Centro, Dinâmico e Escala `nXP`; `ZOOM Tudo` vale como Extensão.
- Alça: clicar nela sem arrastar (modo "alça quente" do AutoCAD) e os modos de alça (mover, girar,
  escalar, espelhar); só o arrasto de estiramento.
- Cotas: só `DLI` e `DAL`; a cota do desenho livre usa o estilo `Standard` (texto de 2,5 mm), que
  fica pequeno numa planta em mm; o estilo `AX-COTA` (escala 1:50) só existe na vista gerada.
- Rastreamento de captura (F11): a tecla liga e desliga o estado do `cad2d`, mas a planta ainda não
  desenha o rastro (o `cad2d` só tem a estrutura).
- Entrada dinâmica: só o estado e os campos (comprimento e ângulo); a tela desenha as caixinhas.
- Lado de referência e fase da parede, e o lado da dobradiça da porta: estão em
  `Planta::construcao_mut`, sem opção na linha de comando.

### [CONFERIR] com o Felipe

1. **Sem ambiente, `PAREDE` cria um** ("Ambiente N") em vez de recusar: decidido pelo Felipe (card de
   25/12/2026).
2. **Esc no `LINE` e no `PLINE` descarta todos os segmentos ainda não gravados** (um comando, um
   passo); o AutoCAD mantém os segmentos já desenhados.
3. **Estilo da cota no desenho livre** (`Standard`, 2,5 mm) contra `AX-COTA` (1:50).
4. **Convenção da elevação** ("olhando para o Norte") e o lado de referência da parede para o
   sentido da porta (`Esquerdo` e `Centro` valem como +n, `Direito` como -n).
5. **Sinônimos `D` (distância) e `T` (aparar) no `CHAMFER`**, que o AutoCAD usa, mas que não são a
   letra maiúscula dos rótulos do `cad2d` (`disTância`, `apaRar`).
6. **Clicar no vazio limpa a seleção** (o AutoCAD faz o mesmo com a seleção prévia).

## Etapa 5D-1: a planta desenhada de verdade (renderizador 2D e aba Planta)

A aba **Planta** deixou de ser o texto "Planta 2D em breve": o `Quadro` do `editor::planta` (5C) vira
primitivas, o renderizador 2D do `vista3d` as pinta numa textura wgpu e o Slint a mostra, com pan,
zoom, escala e coordenadas. **Sem dependência nova** (o `pollster` já era do workspace; o teste do
`app` usa um executor de 10 linhas). Cinco commits locais, sem push e sem PR:

| Commit | O quê |
|---|---|
| `91377e7` | `vista3d::desenho2d` (+ `desenho2d.wgsl`): `Segmento2D`, `Triangulo2D`, `Camada2D`, `Cena2D`, `Janela2D`, `Renderizador2D` |
| `dba8334` | `editor::planta::desenho2d` (`ConversorDeQuadro`) e `exemplo::projeto_de_exemplo_com_obra` |
| `d632d23` | `editor::planta::seletor` (`OpcaoDeVista`, `Planta::escolher_vista`) |
| `0f62002` | `app`: `planta_ui`, `principal.slint` e `estilo.slint` (aba, seletor, barra de baixo) |
| `704cc3f`, `6d04c81` | medida de 100 mil linhas até a textura; testes da aba sem janela |

### Decisões técnicas

1. **O `vista3d` não conhece o CAD.** Recebe primitivas prontas em coordenadas do desenho (`f64`, Y para
   cima): segmento (dois pontos, cor RGBA, **espessura em pixels**), triângulo (hachura sólida, texto,
   marcadores). Tipos de linha (tracejado, eixo) chegam como segmentos curtos; curvas, ligadas em retas.
2. **Linha com distância ao segmento, não geometria de linha do wgpu.** Cada segmento é um retângulo
   esticado em volta dele e o fragmento calcula a distância: borda com cobertura fracionária, pontas
   redondas, espessura exata em pixels com **mínimo de 1 px** (`LARGURA_MINIMA_PX`; linha fina nunca
   some) e máximo de 64. Segmento de comprimento zero é um ponto redondo (grade, marcadores).
   Alvo multiamostrado 4x (bordas dos triângulos). Textura `Rgba8Unorm`, a mesma do 3D.
3. **Estática por geração, dinâmica por quadro.** A vista gerada e o desenho livre viram buffers da GPU
   **uma vez por `Cena2D::geracao`**; pan, zoom e redimensionar só trocam o uniforme. Grade, seleção,
   marcador, elástico, prévia, caixa e alças (dezenas de itens) são reescritas a cada quadro nos mesmos
   buffers (que só crescem). 24 bytes por segmento, 36 por triângulo.
4. **Precisão.** Vértices em `f32` **relativos a uma origem** (centro da caixa da estática; centro da
   janela nas dinâmicas): obra grande não treme. Limite conhecido: mais de uns 10 milhões de pixels
   entre as pontas de um segmento perde precisão (o CAD em mm não chega perto).
5. **Cores no papel** (`#fffdf8`): ACI 7 vira a tinta `#1d2a2d` e as cores muito claras são escurecidas
   mantendo o matiz. Camadas esmaecidas (e a vista gerada com `esmaecer_fundo`) saem a 35% de opacidade.
6. **Espessura em pixels a 96 dpi** (3,78 px/mm) vezes a escala da tela, mínimo de 1 px lógico, sem mudar
   com o zoom (como o AutoCAD com espessuras ligadas): 0,25 mm dá cerca de 1 px; a parede de 0,5 mm, 1,9 px.
7. **Tolerância das curvas = meio pixel de flecha, quantizada em potências de dois** das unidades por
   pixel: zoom dentro do mesmo nível não refaz a estática; mudar de nível refaz (e muda a geração).
8. **Seletor de vista** (`OpcaoDeVista`): desenho livre, planta, elevação N/S/L/O, corte, detalhe do
   móvel. Padrões: planta do primeiro ambiente por ordem; elevação = parede do escopo mais atravessada
   à direção e **mais longe do observador** ("Elevação Sul" é a parede do fundo de quem olha para o sul);
   corte A-A horizontal pelo meio da caixa das paredes, olhando para o norte, 300 mm de sobra;
   detalhe = móvel selecionado no 3D, senão o primeiro por nome. Opção que não vale (sem parede,
   sem móvel) **não troca a vista** e mostra o motivo no aviso da tela.
9. **Entrada.** O Slint manda botão (0/1/2), tipo (0 apertou, 1 soltou, 2 moveu, outro cancelado) e
   posição em pixels físicos; `EstadoDaPlanta::ponteiro` repassa a `Sessao::planta_com`
   (`botao_baixo`, `botao_cima`, `mover_mouse`). Roda: 60 px do Slint = 1 passo, limitado a +-5, zoom no
   cursor. Duplo clique do botão do meio (menos de 400 ms) enquadra tudo. Valem o esquema de mouse da
   configuração e as regras da 5C (nenhum esquema desloca só com o botão direito). **Cada evento
   suja a planta e a janela pede um quadro; sem mudança, nenhum quadro é montado**
   (`precisa_de_quadro`: suja, tamanho novo, versão do projeto nova ou projeto novo).
10. **Tamanho = a área.** A textura é desenhada em pixels físicos do tamanho de `planta-quadro` (a área
    menos a barra de baixo de 28 px). Aba escondida ou dividida com largura 0 não desenha
    (`planta_ui::tamanho_da_area`). Dividida, a planta fica à esquerda com metade da largura, o 3D à
    direita; redimensionar muda o alvo e **não** o zoom nem o centro, e a estática não é reenviada.
11. **Vista inicial por projeto.** A primeira vez em cada projeto (contador `trocas_de_projeto`) escolhe a
    **planta** enquadrada; a escolha da pessoa vale até trocar de projeto.
12. **`Sessao::versao_do_projeto`** (público): a tela compara o contador de mudanças sem montar a cena 3D.
13. **O programa abre com `projeto_de_exemplo_com_obra`**: quatro paredes (3600 x 3000 mm, 150 de
    espessura), porta e duas janelas, mais os dois móveis; cotas e hachura saem da vista gerada.
14. **Ganchos de captura só em compilação de debug**: `AXIORDOS_TESTE_ABA=planta|dividida|3d` e
    `AXIORDOS_TESTE_PLANTA_VISTA=<índice do seletor>` (capturas sob Xvfb sem clicar).

### Testes (reais, desta máquina; GPU de software lavapipe via `VK_ICD_FILENAMES=/opt/lavapipe/lvp_icd.json`)

Teste de GPU sem adaptador avisa e passa; **`AXIORDOS_EXIGIR_GPU=1` transforma a falta em falha**
(foi assim que rodaram os números abaixo, então os testes de GPU rodaram de fato).

- `vista3d/tests/desenho2d_gpu.rs` (12 + 1 de medida): linha onde deve (X para a direita, Y para cima),
  fundo de papel e cor de fundo da janela, linha diagonal suavizada, espessura mínima, triângulo e
  segmento por cima, borda multiamostrada, **camada esmaecida** misturada ao papel, **pan e zoom sem
  reenvio** e geração nova com reenvio, dinâmica sem tocar na estática, coordenadas enormes sem tremer
  e entrada hostil sem quebrar.
- `editor/tests/planta_desenho2d.rs` (9 + 1 de medida; as de conversão rodam sem GPU): a planta do
  exemplo com parede, **hachura** (ACI 8 dentro da parede), papel no resto e no canto; marcador,
  caixa e seleção sobre a planta; elevação, corte e detalhe; desenho livre por cima da vista;
  estática refeita só quando deve; pan e zoom sem reenvio. Capturas com `AXIORDOS_CAPTURAS=<pasta>`.
- `app/src/planta_ui.rs` (21, **sem janela**): botões e roda do Slint, rótulos (escala 1:N e N:1, HiDPI,
  coordenadas no jeito brasileiro), primeira vista, seletor (todas as opções e o aviso), pan com botão
  do meio, zoom no cursor, duplo clique, esquerdo apertado/movido/solto (a caixa aparece e some),
  botão direito e evento cancelado, entradas inválidas, **dividida** (as duas abas visíveis, metade
  da largura, união), **redimensionar** várias vezes sem perder a âncora do zoom, projeto novo,
  e um teste **com GPU** que desenha a textura do tamanho da área e confere papel no canto, tinta no
  meio e a estática enviada uma vez só depois de um pan.
- `cargo fmt --all -- --check`: 0. `cargo clippy -p vista3d -p editor -p app -p cad2d --all-targets --
  -D warnings`: 0 avisos. `cargo test -p vista3d -p editor -p app`: **891 passaram, 0 falharam, 11
  ignorados** (os de medida e os de antes), em 3 min 48 s. `cargo check -p cad2d -p editor --target
  wasm32-unknown-unknown`: passa.

### Medidas (release, 100 mil segmentos, lavapipe de 4 núcleos: **CPU, não GPU**)

| O quê | Tempo |
|---|---|
| `vista3d`, 1000 x 700: primeiro quadro (envio + desenho + leitura) | 96 a 102 ms |
| `vista3d`: quadro sem mudança nenhuma (desenho + leitura) | 74 ms |
| `vista3d`: quadro de pan (só desenho + leitura) | 66 a 71 ms |
| `vista3d`: reenvio de uma geração nova | 3,4 ms |
| `editor`, 1280 x 800: montar o quadro (exibição, captura e índice) | 53 a 55 ms |
| `editor`: converter o quadro em 100 mil segmentos | 11 ms |
| `editor`: primeiro desenho (envio + desenho + leitura) | 97 a 111 ms |
| `editor`: quadro de pan (converter + desenhar + ler), média de 10 | 70 a 72 ms |

O quadro seguinte custa quase o mesmo que o sem mudança porque o rasterizador de software refaz tudo:
o tempo é do **lavapipe** (rasterização em CPU com MSAA 4x e leitura de volta, que o app não faz). O
que a medida prova é que a estática **sobe uma vez** (`envios_da_estatica == 1`) e que montar e
converter 100 mil linhas não é o gargalo (11 ms de conversão; 53 ms do `Quadro`, que só se paga quando
o modelo muda). **Não foi medido em GPU de verdade** (não há nesta máquina). Rodar:
`cargo test -p vista3d --release --test desenho2d_gpu -- --ignored --nocapture` e
`cargo test -p editor --release --test planta_desenho2d -- --ignored --nocapture`.

### Capturas (`/mnt/project-files/cad2d-etapa5/telas/`)

Do renderizador sem janela: `planta.png`, `planta-retorno-visual.png`, `planta-com-desenho-livre.png`,
`elevacao-sul.png`, `corte.png`, `detalhe-do-movel.png`. **Do programa de verdade (Xvfb)**:
`app-planta.png`, `app-planta-dividida.png`, `app-elevacao-sul.png`, `app-corte.png`,
`app-detalhe.png`, `app-interacao-seletor-aberto.png`, `app-interacao-zoom-na-roda.png`,
`app-interacao-montagem.png`.

### O que ficou de fora (vai para a 5D-2)

- **Clique de desenho e linha de comando na tela**: o ponteiro esquerdo e os quatro eventos (movido,
  apertado, solto, roda) já passam pela sessão (a seleção por caixa funciona), mas a aba ainda não
  mostra a linha de comando, não repassa o teclado e não liga os botões de ferramenta à planta.
- **Retorno visual na tela do app**: marcador da captura, elástico e prévia são desenhados e testados
  no renderizador (`planta-retorno-visual.png`), mas sem clique de desenho no app só aparecem nas
  capturas do renderizador sem janela.
- **Rastro do F11** e **caixinhas da entrada dinâmica** (só o estado existe no `cad2d`/`planta`).
- **Medida em GPU de verdade** e em tela de alta resolução (só houve lavapipe).

### [CONFERIR] com o Felipe

1. **Abrir o programa já com o exemplo com obra** (quatro paredes, porta e janelas) em vez da
   cozinha só com móveis: facilita ver a planta, mas muda o que se vê ao abrir.
2. **Mínimo de 1 px para toda linha** (a de 0,05 mm do desenho sai com 1 px) e **espessura que não muda
   com o zoom**: confere com o jeito de trabalhar dele?
3. **Escala "1:49"** é a de impressão a 96 dpi para o zoom de agora; se ele preferir só zoom em %,
   troca-se o rótulo.

## Etapa 5D-2: a aba Planta usável com teclado e mouse

A aba **Planta** agora se **usa**: linha de comando na tela, teclado roteado, clique ligado ao comando
ativo, botões e menus pelo mesmo caminho da linha, barra de modos e uma planta simples feita de ponta a
ponta (e testada sem janela). **Sem dependência nova.** Quatro commits locais, sem push e sem PR:

| Commit | O quê |
|---|---|
| `cf906fd` | `editor::planta`: `OpcaoDoPedido`, `opcoes_do_pedido`, `pedindo_texto`, `tem_ponto_base`, `sincronizar` |
| `2ca9306` | `app`: linha de comando, `teclado.rs`, clique ligado ao comando, `planta_botoes.rs`, barra de modos, testes (`planta_interacao`, `planta_simples`) |
| `0da1f6a` | `app`: teste com GPU da planta simples e do comando em andamento (capturas `5d2-`) |
| (este) | docs: esta seção, `docs/cad2d-comandos.md`, cabeçalhos do `main.rs` e do `planta_ui.rs` |

### Decisões técnicas

1. **Quem recebe a tecla é uma função pura** (`app/src/teclado.rs::rotear`, com 8 testes): o Slint só
   entrega texto e modificadores, e a decisão sai de (foco, texto, Ctrl/Shift/Alt, estado do campo).
   Destinos: `Arquivo`, `Planta` (a sessão), `EnviarLinha`, `CampoDeTexto`, `Vista3d`.
2. **Regras de foco.** Clicar na planta ou trocar para a aba Planta leva o foco à linha de comando;
   clicar na vista 3D ou trocar para a aba 3D leva o foco à vista 3D; na área dividida vale o último
   clique. Com o foco na planta, **letras, números e edição do texto** (Backspace, setas laterais, Home,
   End, colar) vão para a linha; **F3, F7, F8, F9, F10, F11, F12, Ctrl+Z, Ctrl+Y (e Ctrl+Shift+Z),
   Ctrl+A, Ctrl+W, Delete, Esc, Tab, setas para cima e para baixo, Enter e Espaço** vão para a
   sessão. Os atalhos do arquivo (Ctrl+N, O, S, Shift+S) valem nas duas vistas. Com o foco na vista 3D
   **nada mudou** (O, H, Z, E..., Esc, Ctrl+Z e Ctrl+Y de antes), verificado no programa de verdade.
3. **Enter e Espaço** mandam a linha; com a linha vazia **repetem o último comando**; o Espaço é parte
   do texto quando o pedido é um texto livre (`pedindo_texto`). **Botão direito = Enter.**
4. **Um caminho só para comandar.** Botão, menu, apelido digitado e clique chegam à mesma
   `EstadoDaPlanta::acionar` (e `Sessao::planta_com`); por isso "um comando = um passo de desfazer" e as
   mensagens da linha são as mesmas por qualquer caminho. Os 39 `Ferramenta2D`: 14 têm botão desenhado na
   paleta (`IDS_DESENHADOS`), 21 estão na faixa **PLANTA 2D** (`extras()`) e os demais nos menus.
   Habilitar e desabilitar vem da seleção (`estado_dos_desenhados`, `estado_dos_extras`).
5. **Modos** (ORTO, POLAR, CAPTURA, GRADE, SALTO, DIN) na barra de baixo e nas teclas F3 a F12; o
   estado é o do `Planta`, a tela só espelha (`espelhar` escreve na janela só o que mudou).
6. **Retorno visual** (marcador da captura, elástico, prévia, alças) vem do `Quadro` e é desenhado pelo
   renderizador 2D da 5D-1; o cursor da planta é a mira. Campos da entrada dinâmica (F12) aparecem
   perto do cursor.
7. **Desfazer e refazer da barra de cima** valem para a planta quando ela é a aba ativa; o histórico é
   o da sessão. O que muda o projeto vai ao arquivo por `depois_da_planta` (o mesmo caminho do 3D:
   registros e autosave).
8. **A planta simples é um teste sem janela** (`planta_simples.rs`, com a `Mesa` de `planta_teste.rs`
   que conduz a `Sessao` pelos mesmos eventos da janela): projeto vazio com um ambiente, quatro paredes
   digitadas com PAR (`@3000,0`...), porta e janela com ABR, uma cota, desfazer e refazer, salvar e
   reabrir o `.axarq`, e a vista gerada com as camadas `AX-PAREDE`, `AX-HACHURA`, `AX-ABERTURA`,
   `AX-COTA`. Os esquemas **AutoCAD** e **SketchUp** de mouse (roda e botão do meio) têm teste próprio.

### Testes e números

- `cargo fmt --all -- --check`: limpo.
- `cargo clippy -p vista3d -p editor -p app -p cad2d --all-targets -- -D warnings`: limpo.
- `cargo test -p vista3d -p editor -p app -p cad2d -p modelo` (com `VK_ICD_FILENAMES=/opt/lavapipe/lvp_icd.json
  AXIORDOS_EXIGIR_GPU=1`): **2008 passaram, 0 falharam, 22 ignorados** (os ignorados são as medidas de
  tempo e de capacidade, de propósito). O `app` tem 193 testes; os da 5D-2 são 8 (`teclado`), 4
  (`planta_botoes`), 21 (`planta_interacao`) e 6 (`planta_simples`, um com GPU de software).
- `cargo check -p cad2d -p editor --target wasm32-unknown-unknown`: passa.

### Capturas (`/mnt/project-files/cad2d-etapa5/telas/`, prefixo `5d2-`)

Do teste com GPU (lavapipe, sem janela): `5d2-planta-simples.png` (a planta feita: quatro paredes,
porta, janela e cota) e `5d2-comando-em-andamento.png` (um comando em andamento, com o pedido na
linha de comando, o elástico e o marcador da captura). **Do programa de verdade (Xvfb + lavapipe + xdotool, teclas e
cliques reais)**: `5d2-app-comando-em-andamento.png`, `5d2-app-planta-feita-no-app.png`,
`5d2-app-selecao-e-faixa-de-botoes.png` (seleção e botões habilitados) e
`5d2-app-modos-e-desfazer.png` (modos ligados e desfazer). A fonte do Xvfb é a do sistema e a GPU é
de software: a aparência é a do programa, não a medida de velocidade.

### O que ficou de fora

- **Digitar nos campos da entrada dinâmica** (F12): eles aparecem perto do cursor, mas só mostram.
  A medida e o ângulo continuam sendo digitados na linha de comando.
- **Menu do botão direito sem comando** (o botão direito só faz Enter).
- **Comando `DIST`** (medir distância); `PEDIT` continua "não feito".
- **Criar um ambiente pela tela**: feito: a primeira parede cria o ambiente, e o bloco
  Ambientes do painel cria e renomeia (Felipe, card de 25/12/2026).
- **Tab** não faz nada (no AutoCAD alterna campos da entrada dinâmica).
- **Rastro do F11** (OTRACK) só liga o modo; o desenho do rastro não foi feito.
- A cota desenhada à mão usa o estilo **Standard**, não o `AX-COTA` das vistas geradas.
- As **dicas** (tooltips) da paleta da esquerda ainda mostram as letras antigas do 3D.
- Medida em GPU de verdade e em tela de alta resolução (só houve lavapipe).

### [CONFERIR] com o Felipe

1. **Ctrl+W**: na planta passa pelo ciclo de seleção (como no AutoCAD) e na vista 3D fecha o projeto.
   Ele prefere que feche o projeto nas duas, ou que o atalho do projeto mude?
2. **Entrada dinâmica**: quer digitar nas caixinhas perto do cursor (como no AutoCAD) ou a linha de
   comando embaixo basta?
3. **Estilo da cota** desenhada à mão: Standard (como está) ou o `AX-COTA` das vistas?
4. **Ambiente**: decidido pelo Felipe (card de 25/12/2026): botões simples na lista de ambientes para
   criar e renomear; a primeira parede cria o ambiente sozinha.
5. **Menu do botão direito** (Enter, repetir, últimos comandos) e **DIST**: entram na próxima fatia?
6. Esquema de mouse: o escolhido na primeira abertura vale para a Planta e para o 3D. Confere com o
   jeito de trabalhar dele?

## Correções da revisão do PR 41

Revisão independente (Opus, 2026-12-07, `/mnt/project-files/cad2d-etapa5/revisao-pr41.md`, sondas em
`sondas-pr41/`): veredito "mesclar após correções". Os testes novos estão em
`crates/editor/tests/planta_correcoes_pr41.rs` (cada um nasceu de uma sonda que falhava antes),
`crates/modelo/tests/historico.rs`, `crates/cad2d/tests/comandos_movimento.rs` e
`crates/app/src/planta_ui.rs` (GPU). Um commit por achado (4 e 6 juntos).

### O que mudou

1. **[I] Desfazer de fora no meio do comando.** O contador `gravadas` virou a lista das
   **identidades** dos passos que o comando gravou (`Historico::id_do_topo`, nova, em `modelo`: id
   único por passo, estável em desfazer/refazer). `U` e Ctrl+Z do comando só agem se o topo do
   histórico ainda é um deles; senão avisam e não tocam em nada. Passos que um desfazer de fora tirou
   do topo são esquecidos; um refazer de fora que os traz de volta os reabilita.
2. **[I] PAR/ABR com elevação, corte ou detalhe na tela.** Recusa em pt-BR («... é somente leitura
   ...»), também para o comando que já estava em andamento quando a vista mudou; botões
   desabilitados (`Planta::habilitada`).
3. **[I] Um só "Desenho livre" para todas as vistas.** **Decisão: regra mais simples e segura, sem
   mudar o `.axarq` (sem v4):** desenhar, editar e construir só valem com o **desenho livre** ou a
   **planta** na tela (`QueMostrar::permite_edicao`). Elevação, corte e detalhe são **somente
   leitura**: todo comando que modifica é recusado com mensagem, e o desenho livre (que está em
   coordenadas da planta) **não aparece, não captura, não entra no ZOOM E nem na seleção** nelas.
   `U`, `REDO`, zoom e pan seguem valendo. Consequência assumida: **não se cota nem se anota mais
   sobre a elevação** (a decisão 1 da 5C valia para a planta; para as outras vistas fica no
   [CONFERIR]).
4. **[I] ABERTURA entre todos os níveis.** A disputa da parede mais perto só considera as paredes do
   escopo da planta na tela (`paredes_do_escopo`: o nível ou o ambiente); com o desenho livre valem
   todas.
5. **[M] Medidas sem sentido físico.** Limites em mm, inclusivos, em `maquina::limites` (código e
   mensagens em pt-BR): espessura 10 a 2000; altura da parede 100 a 20 000; comprimento de cada
   segmento 10 a 100 000; abertura: largura 50 a 10 000, altura 50 a 10 000, peitoril 0 a 10 000;
   **peitoril + altura não pode passar da altura da parede**. A digitação das opções recusa na hora e
   a criação confere de novo. Ponto repetido (clique duplo) segue só ignorado. (Os números são
   escolhas minhas, ver [CONFERIR]; `Projeto::validar` continua só pedindo finito e não negativo: pôr
   isso lá é fora deste PR.)
6. **[M] Parede no ambiente de outro nível.** Com a planta de um nível na tela, a parede vai para o
   primeiro ambiente (ordem, código) **desse nível**; nível sem ambiente: a parede cria o ambiente
   nesse nível, com o pé-direito dele (Felipe, card de 25/12/2026).
7. **[M] Cache refeito duas vezes.** `Sessao` guarda a versão que a planta já viu
   (`planta_em_dia`, `sincronizar_planta`): a mudança da própria planta não conta como «de fora». A
   tela só sincroniza depois de desfazer/refazer pela barra ou pelo 3D. **Medida** (release, 100 mil
   linhas, sonda s06b, esta máquina): quadro depois de um L com sincronizar **75 ms -> 0 ms**; mover
   o mouse (único rebuild) 71 -> 56 ms. `Planta::reconstrucoes_do_cache` conta as refeitas.
8. **Notas menores.**
   - `Renderizador2D::liberar` agora é chamado: aba escondida (área de largura ou altura zero) solta
     a textura 2D, a multiamostrada e a estática, larga a imagem do Slint e pede quadro novo na
     volta (`EstadoDaPlanta::area_escondida`, teste com GPU). Sem temporizador: solta na hora.
   - `SC` repetido: `cad2d::comandos::movimento::escalar` recusa a escala que levaria a caixa de um
     alvo além de 1e9 mm (`LIMITE_DE_VALOR_MM`, o teto dos números digitados), com mensagem e sem
     mexer no documento; encolher segue livre.
   - Espaço/Enter vazio repetindo `APAGAR` com seleção prévia apaga na hora: **não mudei** (é o que o
     AutoCAD faz, e o desfazer volta); fica como [CONFERIR] 1.

### [CONFERIR] com o Felipe

1. **Repetir APAGAR** com Enter/Espaço vazio e seleção prévia apaga sem perguntar (como o AutoCAD).
   Fica assim?
2. **Cotar/anotar sobre a elevação, o corte e o detalhe** não é mais possível (somente leitura).
   Quer isso de volta? Exigiria um desenho livre **por vista** (chave no `Desenho2D`, gravada no
   `.axarq`: formato v4).
3. Os **limites de medida** de PAR/ABR (espessura 10 a 2000 mm, parede 10 mm a 100 m e 100 mm a 20 m
   de altura, abertura 50 mm a 10 m) servem para a marcenaria/obra dele? Muro de arrimo grosso ou
   vão de galpão passam de algum?
4. Aba escondida solta a GPU na hora (e a volta custa um quadro). Prefere um atraso de alguns
   segundos?

### Pendências

- Os menus do `principal.slint` (Parede, Porta ou janela) só se habilitam por `modo-planta`; fora da
  planta eles chamam o comando e recebem a recusa em pt-BR (os botões da faixa já ficam apagados).
- `Projeto::validar` não tem regra física (porta mais alta que a parede etc.); só o editor confere.
- Não foi possível dirigir a janela de verdade (Xvfb) nesta sessão: aba escondida e troca de vista
  foram verificadas por teste sem janela e com GPU de software.

## Etapa 6A: vistas nomeadas, pranchas e formato v4 (parte 1: `modelo` e `arquivo`)

Plano aprovado: `/mnt/project-files/cad2d-etapa6/plano-etapa6-texto.md`, seção "PR 6A". Esta é a
**parte 1** (dados, validação, desfazer e arquivo). A parte 2 (exibição da prancha gerando as vistas
com cache, desenho do carimbo, cota no estilo da vista, aceite 1:50 + 1:25) não está aqui. A tela
(`editor`, `app`) não foi tocada; `cad2d` só teve um comentário. Código: `crates/modelo/src/vista.rs`,
`crates/modelo/src/prancha.rs`, `Tx::*_em_cascata` em `transacao.rs`, validação em `validacao.rs`,
conversão em `crates/arquivo/src/conversao.rs` (`de_3_para_4`). Testes: `modelo/tests/prancha_vista.rs`,
`formato_v4.rs` (nos dois pacotes) e `arquivo/tests/conversao.rs`.

### Decisões (numeradas, novas)

1. **Vistas e pranchas são objetos do projeto**: duas tabelas novas, `vistas` (`DefinicaoDeVista`) e
   `pranchas` (`Prancha`), com `Id`, passando por `Tx`, `Registro`, `Historico` e a validação como as
   demais. Nada de caminho paralelo de desfazer.
2. **A vista gravada é só a definição** (nome, escala, tipo e os parâmetros do seletor). As linhas
   geradas nunca entram no arquivo. O que o usuário desenha por cima é um `Desenho2D` de dono novo
   `DonoDesenho::Vista { vista }` (no máximo um por vista, criado quando se desenha:
   `Tx::garantir_desenho_da_vista`), em coordenadas da própria vista. Reaproveita a diferença de
   desenho da etapa 4A (mexer numa nota não copia o desenho). Isto derruba, **no dado**, a regra
   "elevação, corte e detalhe somente leitura" da 5; a tela só muda na parte 2.
3. **O conteúdo do papel é um `Desenho2D` de dono `DonoDesenho::Prancha { prancha }`** (no máximo um por
   prancha), com uma `Folha` (a aberta) que leva as janelas, textos e linhas de papel. A `Prancha`
   guarda só nome, número, formato, margens, carimbo e penas, **nunca linhas copiadas das vistas**.
   Vantagem: janelas usam a diferença de desenho (arrastar uma janela custa o que ela pesa), o
   DXF da prancha (6D) sai do mesmo documento. `Tx::criar_prancha` insere prancha e desenho inicial
   no mesmo passo.
4. **Referência de vista a objeto do modelo é solta.** A vista cita ambiente, nível, parede ou móvel,
   mas a validação **não exige que existam**. Apagar uma parede (inclusive em cascata, ao apagar o
   ambiente) não apaga nem recusa a elevação: ela sai vazia com o aviso `ObjetoInexistente` de
   `cad2d::vistas`, e desfazer a remoção da parede traz a vista inteira sem mais nada. A alternativa
   (cascata) apagaria sem querer as anotações do usuário. Mesma ideia da ligação de cota solta (D13
   da 4B).
5. **Apagar vista ou prancha** (decisão pedida pelo plano): `Tx::remover_vista_em_cascata` e
   `remover_prancha_em_cascata` levam junto o desenho de dono delas. `Tx::remover` sozinho num objeto
   que ainda tem desenho é **recusado** (o desenho ficaria sem dono: `dono.vista`/`dono.prancha` é
   referência validada), sem rastro. As janelas de prancha que apontavam para a vista apagada **ficam
   como estão**, com a referência solta; não há outro estado inválido possível. Tudo num passo só de
   desfazer.
6. **Janela apontando para vista inexistente é permitido no dado** (`Janela::vista` solta). A exibição
   (parte 2) mostra só a borda com aviso. Janela sem vista (`None`) continua mostrando o modelo do
   próprio desenho, como antes.
7. **Escala própria**: `EscalaDaVista`, um número inteiro (denominador) que só existe se for 1, 2, 5, 10,
   20, 25, 50, 75, 100, 200 ou 500 (`ESCALAS_NORMALIZADAS`); no JSON é o próprio número (`50`).
   Qualquer outro valor (0, 3, 4 bilhões, texto, decimal) **não abre** o arquivo e não se constrói.
   Sem escalas de ampliação (2:1): o plano não as lista.
8. **Tipos que espelham o seletor** (o `modelo` não importa `cad2d`): `EscopoDaVista`
   (ambiente ou nível), `DirecaoCardeal` e `LadoDoOlhar`. A **elevação grava a direção cardeal** (o lado
   da parede sai dela na hora de gerar, como `olhar_da_elevacao` do seletor faz) e o **corte grava o
   lado do olhar**. As opções do `ParametrosVista` (altura de corte, hachura, eixos, nomes, cotas) **não
   são gravadas ainda**: a vista usa o padrão. Acrescentar um campo opcional depois é compatível.
9. **Folha e margens.** Formato `Normalizado { serie A0..A4, orientacao }` ou `Personalizado { largura,
   altura }` com **cada lado entre 50 e 5 000 mm** (`PAPEL_LADO_MINIMO`, `PAPEL_LADO_MAXIMO`; 5 m passa
   de qualquer plotter comum; é o limite que a validação e a abertura do arquivo aplicam: folha
   gigante é recusada). Margens NBR 10068 por padrão (`MargensDaPrancha::nbr_10068`): **25 mm à
   esquerda** e **10 mm** nos outros lados em A0 e A1, **7 mm** em A2, A3 e A4; personalizada 25/10.
   As margens são gravadas (o usuário pode mudá-las): finitas, não negativas e deixando pelo menos
   10 mm de área útil em cada eixo. Origem do papel no canto inferior esquerdo, Y para cima.
10. **Número da prancha**: inteiro maior que zero e **único** no projeto; ordena as pranchas. "Folha n de
    N" é a posição por número entre as pranchas (números 1, 2 e 5 dão "1 de 3", "2 de 3", "3 de 3").
    Trocar números entre pranchas na mesma transação vale: só o fim é validado.
11. **Carimbo**: dados no modelo, **valores automáticos nunca gravados**. `Carimbo` guarda o modelo
    (`AxiordosPadrao` ou `Bloco { nome }`, para a empresa trocar pelo dela), a revisão (`R00`), a data de
    emissão opcional e os campos que o usuário preenche, por etiqueta. Os campos automáticos
    (`CampoAutomatico`): projeto, cliente, endereço, responsável, data, escala das vistas, folha n de N,
    revisão e **título (acrescentei: é o nome da prancha)**, calculados por `valores_automaticos` só a
    partir do projeto. Escala: `1:50` se todas as vistas mostradas têm a mesma, `Indicadas` se há mais
    de uma, vazio se nenhuma (janela sem vista ou com vista solta não conta). Data: a do carimbo ou
    a de hoje, **informada por quem chama** (o modelo não tem relógio). Etiqueta de campo automático não
    entra nos campos livres. `CAMPOS_DO_CARIMBO_PADRAO` lista os 12 atributos do carimbo padrão
    Axiordos (9 automáticos mais desenhista, fase e observações). **O desenho do bloco (geometria) é da
    parte 2.**
12. **`Meta::endereco` e `Meta::responsavel`** (novos, opcionais, ausentes no JSON quando vazios): o
    endereço e o responsável do carimbo não existiam no projeto.
13. **`Janela::vista` e `Janela::travada`**: ausentes no JSON quando vazios, então nenhum arquivo antigo
    muda ao ser regravado. A trava é **só dado nesta parte**: os comandos do `cad2d` (mover, apagar,
    girar) ainda não a respeitam, e o DXF não grava o bit de trava; ficam para a parte 2 e o 6D.
14. **Penas**: `Prancha::tabela_de_penas` é `Option<String>` (nome da tabela), só o campo, ausente quando
    vazio. O 6B decide o que é a tabela.
15. **Tetos** (arquivo hostil): nome de vista, prancha e etiqueta até 200 caracteres, sem caractere de
    controle e sem ficar só em espaços; 5 000 vistas; 2 000 pranchas; revisão até 16 caracteres; 64 campos
    livres de até 2 000 caracteres (quebra de linha só no valor); data `AAAA-MM-DD` de calendário
    real (1900 a 2999). Vale na transação e na abertura.
16. **.axarq v4**: `VERSAO_FORMATO = 4`. Conversão 3 → 4 (`de_3_para_4`, em cadeia, igual às anteriores):
    só acrescenta as tabelas `vistas` e `pranchas` vazias e sobe a versão do `meta`; tudo o mais da
    versão é opcional e ausente quando vazio, então os desenhos passam intactos (provado em teste
    byte a byte). Falha sem mexer em nada se versão ou tabelas não batem.
17. **Arquivo v4 em programa que só conhece até a 3**: já era recusado antes de olhar o resto, com a
    versão do arquivo e a do programa e "atualize o programa para abrir"
    (`ErroPacote::VersaoMaisNova`); nada é escrito. Provado com o `exemplo-v4.axarq` real, a lista
    de conversões e o destino da versão anterior.
18. **Diário de recuperação**: depende da versão (`versao_formato` no cabeçalho). Diário da versão 3 é
    **guardado ao lado, intacto, e nunca aplicado** (como os da 1 e 2). Não converti: os registros de
    alteração dos dados gerais (`Alteracao::Meta`) levam a versão do formato dentro, então um registro
    v3 não confere com o projeto convertido. Teste novo em `recuperacao.rs`. **Substituída pela correção
    I1 da revisão** (ver "Correções da revisão do PR 6A"): o diário v3 agora é convertido.
19. **Arquivos de ouro**: nenhum `.axarq` de ouro nem pasta `vN/` existente foi regravado
    (`exemplo-v3.axarq` continua com o mesmo SHA-256, conferido por teste). Os testes que gravavam
    "o exemplo atual por cima" (`gravar_exemplo` do v3 no `arquivo`, `gravar_exemplo_v3` no `modelo`)
    agora **recusam** (senão gravariam v4 por cima do v3). Os JSON do `modelo` (`projeto-v3.json`,
    `registro-v3*.json`) ficam como estão e os testes os leem por `projeto_de_json_v3`, que faz em
    memória a mesma conversão. Em `arquivo/tests/dados`, `projeto-completo.json` e
    `registro-completo.json` (que são "a versão atual" dos testes, não ouro por versão) **passaram para
    v4 (só a versão e as duas tabelas vazias)** e as cópias da versão 3 ficam em
    `projeto-completo-v3.json` e `registro-completo-v3.json`. Exemplos novos: `exemplo-v4.axarq` e
    `v4/` (gerados pelo código desta branch pelo teste `GRAVAR_EXEMPLO=1 ... --ignored`, que recusa se o
    destino existe) e `projeto-v4.json`, `registro-v4.json`, `registro-v4-edicao.json` no `modelo`.
    Não foi preciso gerar exemplo v3 novo: o `exemplo-v3.axarq` da main já cobre a conversão.
20. **Chave repetida no JSON de uma tabela**: o `serde_json` fica com a **última** e não avisa (vale
    para toda tabela do projeto, é anterior a esta etapa). Fixado em teste; não mudei porque exigiria
    um leitor próprio de mapas. Ver Pendências.

### Testes (os de aceite da parte 1)

- Ida e volta do v4 sem perda: JSON (`formato_v4`, `modelo`) e `.axarq` real e pastas (`formato_v4`,
  `arquivo`); toda variante dos tipos novos vai e volta.
- v3 abre como v4: `exemplo-v3.axarq` e `v3/` (iguais ao esperado; só mudam a versão e as tabelas novas),
  abrir, acrescentar prancha, salvar e reabrir.
- Desfazer e refazer de cada operação (criar, renomear, mudar escala e tipo de vista; desenhar na
  vista; criar prancha, formato, carimbo; criar, mover, travar e trocar a vista de uma janela; apagar
  vista e prancha), de um arrasto de janela em grupo (um passo) e de sequências aleatórias
  (proptest), sempre voltando ao estado exato e ao mesmo JSON.
- Hostis: escala absurda, folha gigante ou minúscula (e NaN), nome vazio ou com controle, números e
  ids repetidos, dois desenhos para o mesmo dono, dono inexistente, tetos, e 40 mutações de JSON
  (sem pânico, todas recusadas).

### Pendências e o que fica para a parte 2

- **Feito na parte 2** (seção seguinte, decisões 21 a 30): exibição da prancha com cache por vista e versão, janela
  sem vista, vista solta e fora da área, carimbo e moldura, cota na escala da vista, `Janela::travada`
  nos comandos, teste de aceite 1:50 + 1:25 e medida de tempo da prancha A0. Fica para o 6C a tela tratar
  a vista como editável (anotação por vista).
- Chave repetida no JSON (decisão 20) e o `Projeto::validar` com vistas/pranchas em projeto enorme
  (a validação completa percorre as duas tabelas e os donos de todos os desenhos; não medi).

### [CONFERIR] com o Felipe

1. As **margens da NBR 10068** (25 mm à esquerda; 10 mm em A0 e A1; 7 mm em A2, A3 e A4) foram postas
   **de memória**, sem a norma à mão: conferir com a norma ou com a prancha que ele usa.
2. O limite de **5 m** para a folha personalizada e os tetos de 5 000 vistas e 2 000 pranchas servem?
3. Elevação grava **direção cardeal** (Norte, Sul...), e não "olhar para a esquerda/direita da
   parede": se ele inverte a parede, a elevação "Sul" continua mostrando a face voltada para o sul.

## Etapa 6A, parte 2: a prancha montada no `cad2d` (exibição, cache, carimbo, cota na escala da vista)

Código: `crates/cad2d/src/prancha/` (`mod.rs`, `vista.rs`, `cache.rs`, `carimbo.rs`),
`exibicao::ConteudoDaVista` e `Exibicao::montar_folha_com_vistas`, `vistas/estilo.rs`,
`Contexto::na_escala_da_vista`, `Recusa::JanelaTravada`. Testes: `cad2d/tests/prancha_aceite.rs`
(aceite), `prancha_hostil.rs`, `prancha_carimbo.rs`, `prancha_cache.rs`, `prancha_cota_da_vista.rs`,
`prancha_janela_travada.rs`, `prancha_tempo.rs`. Sem tela: a aba Prancha é do 6C.

### Decisões (continuação da numeração da parte 1)

21. **`montar_prancha(projeto, prancha, versao, cache, opcoes)`** devolve uma `Exibicao` (as mesmas
    primitivas da aba Planta e do futuro PDF) e uma lista de `AvisoDaPrancha` tipados; **nada é
    gravado** (nem as linhas das vistas, nem a moldura, nem o carimbo). O único erro é a prancha não
    existir; tudo o mais (vista apagada, alvo sumido, desenho da prancha ausente, número ruim) vira aviso.
    A montagem reaproveita o percurso de `Exibicao::montar_folha` (recorte pelo retângulo ou pelo
    contorno, giro, camadas congeladas só na janela, janela desligada, janela 1): só o **conteúdo** da
    janela de vista muda, e vem do mapa `VistasDasJanelas` que `montar_prancha` monta.
22. **A escala da janela de vista é a da vista, não a da janela.** Papel/modelo = `1/denominador`
    (mm de papel por mm do modelo; o desenho da prancha é lido em mm); a `altura_vista` gravada na
    janela (grupo 45 do VIEWPORT) é **ignorada** e não é exigida (janela criada sem ela funciona). Janela
    que veio de um DXF com outra escala gravada continua valendo e mostra a vista na escala da vista,
    com o aviso `EscalaDaJanelaDiferente` ("a escala gravada nela (1:100) não é a da vista (1:50)";
    tolerância de 1 parte em mil). `centro_vista`, `alvo` e `giro` valem como no AutoCAD (o giro é em
    torno do alvo; `centro_vista` é o ponto, já girado, que fica no meio da janela). Medido: a parede de
    5000 mm mede 100,00 mm na janela 1:50 e 200,00 mm na 1:25 (altura 2700 mm: 108,00 mm).
23. **Cache por vista e por versão**, chave = `(Id<DefinicaoDeVista>, versao, definição, limites,
    opções da exibição)`. **Não existe contador de versão no `Projeto` nem no `Historico`**: o
    `Historico::id_do_topo` identifica o passo do topo, mas é `None` com grupo aberto e não cobre
    mudança por fora do histórico (abrir arquivo, recuperação). A chave mais barata e correta é a
    **versão do modelo que quem chama informa** (um `u64` que sobe a cada aplicar, desfazer, refazer e
    abrir): a sessão do editor já tem `Sessao::versao_do_projeto`, que a planta usa para os mesmos
    caches. Conferir também a definição da vista e as opções é barato e pega quem esquece de subir a
    versão ao mudar a vista. O cache guarda no máximo 16 vistas (`MAX_VISTAS_NO_CACHE`, a menos usada
    sai), os documentos gerados e **as primitivas** (em mm do modelo, com a tolerância das curvas em mm
    de papel levada ao modelo pela escala): a janela só as posiciona (escala, giro, deslocamento, recorte,
    camadas congeladas), pelos mesmos tetos de `Montador::por`. A mesma vista em várias janelas, e a
    prancha remontada sem mudança, não geram nada.
24. **Janela fora da área visível não é gerada**: `OpcoesDaPrancha::area_visivel` (retângulo do papel
    em mm); a janela que não o cruza mostra só a borda, **sem aviso** (`SituacaoDaJanela::ForaDaArea`), e a
    vista nem entra no cache. Janela desligada e janela 1 também não pedem vista.
25. **Hostis.** Janela sem vista: o modelo do próprio desenho da prancha, igual a antes da 6A (teste
    compara com `Exibicao::montar_folha`). Vista apagada: borda e `VistaInexistente` ("Janela 3: A vista
    não existe (foi apagada)."). Alvo sumido (parede da elevação, móvel do detalhe, ambiente ou nível da
    planta e do corte) e elevação por um lado paralelo à parede (`CodigoDeAviso::VistaInvalida`, novo):
    borda e `VistaIndisponivel`; **o desenho livre da vista também não aparece** (ficaria solto no ar),
    e volta com o desfazer. Janela com vista numa montagem sem mapa (`Exibicao::montar_folha` pura): só a
    borda, com aviso. Número absurdo (extremos finitos, NaN e infinito direto na exibição): nenhuma
    primitiva com número não finito, sem travar. Escala absurda não existe no dado (decisão 7).
    No máximo 20 avisos por vista entram nos da prancha (o resto vira "e mais N avisos").
26. **O desenho livre da vista é lido na convenção da vista**: mm, `$LTSCALE` = denominador e estilo de
    cota `AX-COTA` com `DIMSCALE` = denominador (`vistas::preparar_desenho_da_vista`, idempotente); se a vista
    mudou de escala depois de a cota ser desenhada, a exibição a refaz na escala nova (o texto continua
    com 2,5 mm de papel). As cotas dele **ligadas a objetos** (`AlvoDaLigacao::Objeto`) são religadas
    (`religar_cotas`, com a projeção da vista) **na exibição**: a medida gravada no projeto não muda; quem
    edita a vista (6C) grava a religação num passo de desfazer. Gerada e livre ficam em camadas e tabelas
    próprias (a exibição de cada uma é independente: não há fusão de tabelas).
27. **Cota à mão na vista**: `Contexto::na_escala_da_vista(n)`. A cota nova num desenho livre de vista usa
    o estilo `AX-COTA` da vista (criado ou ajustado no próprio documento: altura de texto, setas e
    afastamento em mm de papel multiplicados por n, como as cotas automáticas da etapa 4). O pedido
    `Standard` ou vazio vira o estilo da vista; um estilo nomeado de propósito é respeitado. Recusa não deixa
    rastro nem do preparo. Só a cota muda: a altura do texto comum vem de quem chama
    (`vistas::papel_para_modelo(n, mm)`).
28. **Carimbo padrão Axiordos**: quadro de 175 mm de largura e 52 mm de altura no canto inferior direito
    da área útil, em quatro linhas de células com os 12 campos de `CAMPOS_DO_CARIMBO_PADRAO` (legenda de
    1,8 mm no alto da célula e valor embaixo, 5 mm no projeto e no título e 3,5 mm nos outros). Valor
    maior que a célula diminui até 55% da altura e depois é cortado com `...`; quebra de linha vira espaço.
    Área útil menor que 100 x 70 mm: o carimbo não é desenhado (`CarimboNaoCabe`); a moldura sai sempre.
    Moldura da área útil (0,5 mm) e contorno do papel (0,13 mm). Camadas `AX-PAPEL`, `AX-MOLDURA`,
    `AX-CARIMBO`, `AX-CARIMBO-TEXTO`. Os valores são os de `valores_automaticos` (a data de hoje vem de
    `OpcoesDaPrancha::hoje`; vazia, o campo fica vazio). **Carimbo `Bloco { nome }`**: usa o bloco de mesmo
    nome (sem diferença de maiúsculas) da tabela de blocos do desenho da prancha, com a base encostada no
    canto inferior direito da área útil; cada ATTDEF recebe o valor do campo de mesma etiqueta
    (automático ou livre), o resto fica com o padrão do bloco. Sem o bloco: aviso `CarimboSemBloco` e nada
    desenhado; bloco sem atributos: desenhado como está, com aviso. Desenho da prancha que não está em mm
    (unidade diferente de 0 e 4): a moldura e o carimbo não são desenhados (`UnidadeDoPapel`).
29. **`Janela::travada`**. Os comandos do `cad2d` **já não tocam em janelas**: `resolver_alvos` tira a janela
    de todo comando (mover, girar, escalar, apagar...), e `apagar_entidades` recusa apagar janela
    (`JanelasNaoSeApagam`). A única edição que mexe numa janela é a do **contorno de recorte** (a janela
    acompanha a caixa dele). Janela travada: o `ajustar_janelas_do_contorno` a pula, e o **contorno dela é
    tratado como entidade travada** nos comandos (`Situacao::JanelaTravada`), na alça e no apagar:
    `Recusa::JanelaTravada` ("Destrave a janela antes"), com aviso quando só parte da seleção fica. Mudar o
    nome ou apagar uma camada continua atualizando o nome em `camadas_congeladas` da janela travada (é
    manutenção de referência, não mudança de enquadramento). O DXF ainda não grava o bit de trava (6D).
30. **O que ficou fora, de propósito**: a tela (`editor`, `app`) não foi tocada; a planta continua tratando
    elevação, corte e detalhe como somente leitura até o 6C; a espessura de linha das primitivas é em mm de
    papel e não é escalada; sem corte (cull) das primitivas fora da janela (o recorte é metadado, como na
    janela do AutoCAD).

### Tempo (medido em release, `prancha_tempo.rs`)

Prancha A0 paisagem (1189 x 841 mm) com a planta de 500 paredes e 5 000 móveis a 1:200, duas janelas da
mesma vista (a geral e um detalhe), 227 496 primitivas, sem avisos:

| | tempo |
|---|---|
| montagem **fria** (gera a vista, monta as primitivas dela, posiciona nas duas janelas, moldura e carimbo) | 1,2 a 1,5 s (cinco execuções: 1,18, 1,50, 1,28, 1,33 e 1,24 s) |
| só gerar a vista e montar as primitivas dela (`gerar_vista`, parte da fria) | 1,21 e 1,32 s |
| montagem **com cache** (mesma versão) | 21 a 26 ms (21,3, 21,6, 21,3, 25,9 e 25,5 ms) |

Antes de guardar as primitivas no cache, a montagem "com cache" custava 1,3 s (só a geração, 0,46 s, era
poupada): a janela repassava os documentos pelo montador. A fria é dominada pela geração da vista (as
11 500 cotas e os blocos `*D`) e pelas primitivas dela; mexer num móvel regera a vista inteira (o cache é
por vista, não por objeto). Em debug o teste pequeno (10 salas) roda em 0,2 s.

### Para o 6B, 6C e 6D

- **6C (tela Prancha)**: a janela de vista na tela, mover e redimensionar a janela (respeitando
  `travada`), o seletor de vista editável (o desenho livre da vista como alvo das edições em elevação,
  corte e detalhe: hoje `Planta::desenho_livre` devolve `None` fora da planta; o `executar_lote` já aceita
  qualquer `Id<Desenho2D>`, falta passar `Contexto::na_escala_da_vista` e as coordenadas da vista),
  captura de pontos sobre a vista gerada (a `VistaDaPrancha` guarda os documentos), gravar a religação das
  cotas ligadas num passo de desfazer, chamar `montar_prancha` com `Sessao::versao_do_projeto` e a área
  visível da tela.
- **6B**: penas e `.ctb` (a espessura de linha das primitivas já é em centésimos de mm de papel), PDF.
- **6D**: bit de trava no DXF, carimbo da empresa por DXF (o bloco do desenho da prancha), DXF da prancha.

### [CONFERIR] com o Felipe (parte 2)

1. As **medidas do carimbo padrão** (175 x 52 mm, quatro linhas, a ordem e a largura das células) foram
   postas pelo programador: conferir com o carimbo que ele usa.
2. A **escala da janela de vista vale a da vista** e a gravada na janela é ignorada, com aviso: é o que o
   plano pede ("a escala pertence à vista"); confirmar que não quer o contrário (janela mandar e a vista
   seguir).
3. Vista cujo alvo sumiu **esconde as anotações** dela (em vez de mostrá-las soltas): confirmar.
4. O cache guarda 16 vistas; o 6C pode querer mais com projeto grande (cada vista da prancha A0 de teste
   tem cerca de 114 mil primitivas). Depois da revisão também há teto de 128 MiB estimados (ver
   "Correções da revisão do PR 6A").

## Correções da revisão do PR 6A

Revisão independente do PR 6A (`revisao-pr6a.md`): veredito "mesclar após correções", nenhum bloqueante.
Corrigidos aqui I1, I2, I3, M1, M2, M3, M4, M6, O2 e O3, cada um com teste no repositório (as sondas S01,
S03, S04 e S02 foram portadas). M5 e os demais O* só estão registrados abaixo. Nenhum arquivo de ouro ou
exemplo existente foi regravado e nenhuma dependência foi acrescentada.

### O que mudou

- **I1, diário de recuperação v3 convertido para v4** (`arquivo::conversao::CONVERSOES_DE_DIARIO`,
  `recuperacao::ler_com_conversao`). Quem atualiza o programa depois de uma queda reabre a obra na
  versão 4 e o trabalho não salvo volta. A conversão de 3 para 4 é em memória: troca `versao_formato`
  3 por 4 nas alterações de `meta` de cada registro (`de_3_para_4_registro`) e leva o projeto de partida
  do cabeçalho (projeto ainda sem arquivo) pela mesma `de_3_para_4` do `projeto.json`
  (`de_3_para_4_base`). É uma lista em cadeia como a do pacote (`cadeia_de_diario`), mas só há a 3 para 4.
  - **O original fica intacto ao lado** (`<diário>.outra-versao-<data>`, cópia sincronizada com o disco)
    antes de a recuperação ser oferecida; aplicar regrava o diário na versão 4 e descartar o move de
    lado como sempre. Se a cópia não sai, nada é oferecido e vale o comportamento antigo (guardado de
    lado, nunca aplicado, com o aviso), então o diário nunca se perde. Uma recuperação que o usuário não
    resolve gera uma cópia nova a cada abertura.
  - **Mensagens**: conversão que falha (por exemplo um `meta` que diz outra versão dentro) ou diário
    de versão sem conversão: com arquivo, `SituacaoRecuperacao::DeOutraVersaoDoFormato` como antes
    (guardado intacto); projeto sem arquivo, o erro diz "escrita na versão N do formato ... e a
    conversão para a 4 falhou (motivo); o arquivo não foi alterado" ou "este programa lê a 4 (sem
    conversão do diário dessa versão)", em vez de "cabeçalho ilegível".
  - **Diários das versões 1 e 2 continuam sem conversão** (guardados, nunca aplicados): os registros
    deles carregam desenhos com `conteudo` (em vez de `documento`) e objetos sem `fase` e `nivel`, o que
    não é barato nem pequeno; o precedente das migrações 1 para 2 e 2 para 3 era o mesmo. Fica para quem
    precisar (a lista aceita a entrada `de: 2`).
  - Testes: `crates/arquivo/tests/recuperacao_versao_anterior.rs` (com arquivo, sem arquivo, linha
    estragada, descartar, conversão que falha, mensagem da versão sem conversão) e o diário v3 de ouro
    `tests/dados/diario-v3.recuperacao` (gravado uma vez, sobre o `exemplo-v3.axarq`).
- **I3, a chave do cache identifica o projeto**: `VersaoDoModelo { projeto: IdentidadeDoProjeto, numero }`
  no lugar do `u64`; `IdentidadeDoProjeto::nova()` dá um número por instância do projeto (uma por sessão
  do editor, por abertura do arquivo) e `de_numero(n)` serve a quem numera por conta própria. Contrato
  documentado: **um cache por sessão** e `limpar()` ao trocar de projeto; compartilhar é seguro mas os
  projetos se despejam. Prova: `cache_compartilhado_nao_serve_a_vista_de_outro_projeto` (sonda S03a: B
  mostra 160 mm, não os 100 mm de A).
- **I2, memória do cache**: o cache tem teto de bytes estimados além da contagem
  (`MAX_BYTES_DO_CACHE` = 128 MiB, `CacheDeVistas::com_limites`), e `VistaDaPrancha` **deixou de
  guardar** o `Documento2D` gerado e o desenho livre (só as primitivas). Quem precisa deles (a captura
  de pontos do 6C) chama `gerar_documentos_da_vista`, que os gera sob demanda, fora do cache.
  `Exibicao::bytes_estimados` e `VistaDaPrancha::bytes_estimados` fazem a conta (primitivas, pontos dos
  polígonos, textos, avisos).
  - **O teto**: a planta da meta da etapa (500 paredes e 5 000 móveis, 1:200, 113 724 primitivas) é
    estimada em 23,2 MB por vista; o que se mediu de memória residente a mais por vista guardada caiu de
    cerca de 187 MB para 50 a 65 MB (a estimativa fica abaixo do real porque o alocador não devolve o
    heap do documento gerado, descartado após a geração). Com 128 MiB estimados cabem cinco dessas
    plantas, uns 300 a 350 MB residentes no pior caso, contra os cerca de 3 GB do teto antigo (16 vistas
    de 187 MB). Uma vista só, maior que o teto, fica guardada sozinha. O teto de **bytes** é duro depois
    da montagem; durante uma montagem o cache pode passar dele até as vistas da prancha (M4).
- **M4, prancha com mais vistas que a capacidade**: `montar_prancha` chama `comecar_montagem(n)` e
  `encerrar_montagem()`; durante a montagem nada é despejado e a capacidade em número de vistas passa
  a ser, no mínimo, `n` (as vistas da prancha). Com 17 vistas as montagens dão `(17, 0)`, `(0, 17)`,
  `(0, 17)` (antes `(17, 0)` sempre). O orçamento de bytes manda no resto: se as vistas da prancha
  somam mais que o teto, acertam as que couberem (teste com meio orçamento), em vez de nenhuma.
- **M6, `vale()` coerente com `obter()`**: recebe `versao`, `limites` e `opcoes` e usa a mesma conferência
  (`Entrada::confere`).
- **M1, corte com início = fim**: o **dado continua aceito na validação** (recusar faria um arquivo com
  esse corte deixar de abrir, e nenhuma tela o cria); em vez disso a vista fica `Indisponivel` (o aviso
  sem objeto do corte, `NumeroNaoFinito`, conta como definição que não gera), então a janela mostra a
  borda com `VistaIndisponivel` e as anotações ficam escondidas, como na decisão 25.
- **M2, campo ESCALA**: `modelo::vistas_da_prancha` conta só a folha aberta (`folha_ativa`, senão a
  primeira) e nela só as janelas ligadas que não são a janela 1, a regra da montagem.
- **M3, carimbo de bloco que não cabe**: o bloco maior que a área útil é desenhado mesmo assim
  (encostado no canto inferior direito; é o carimbo da empresa e esconder o que o usuário pôs seria
  pior) e a montagem avisa `CarimboNaoCabe`, com o nome do bloco e as medidas. O 6D, que traz o carimbo
  da empresa por DXF, herda isso.
- **O2**: `Regras::situacao` testa camada desligada ou congelada antes de janela travada (o contorno
  numa camada desligada volta a ficar fora da seleção).
- **O3**: o pedido "STANDARD" (qualquer caixa) vira o estilo da vista, como "Standard".

### Registrado, sem mudança

- **M5, `projeto-completo.json` e `registro-completo.json` agora são v4** (versão 4 e as tabelas novas),
  e as cópias do conteúdo v3 ficaram em `projeto-completo-v3.json` e `registro-completo-v3.json`, com o
  mesmo SHA-256 da `main`. Não foi revertido. As subidas de versão anteriores fizeram o mesmo; a
  aprovação do Felipe foi só para os dois `resumo.txt` dos quantitativos.
- **O1, primeira gravação de um arquivo convertido**: não há aviso na abertura de que o arquivo será
  gravado em v4 e não abrirá mais na versão anterior, e o `.bak` guarda o v3 só até a segunda gravação.
  Vale para as conversões 1 para 2, 2 para 3 e 3 para 4. Sugestão da revisão para o 6C: copiar
  `obra.v3.axarq` na primeira gravação depois de uma conversão (sem sobrescrever), ou avisar na tela.
- **O4, `area_visivel` em mm com desenho da prancha em polegadas**: `cruza()` compara coordenadas da
  janela, na unidade do desenho, com a área em mm. Só importa no 6D (prancha de DXF em polegadas).
- **O5, hachura e texto comum no desenho livre da vista**: só a cota é ajustada à escala (decisão 27);
  a escala do padrão de hachura e a altura do texto ficam com quem chama (`papel_para_modelo`, 6C).
- **O6, centro da vista com giro**: `centro_vista` é o ponto **já girado** (convenção do AutoCAD); a
  tela do 6C que centraliza a vista tem de girar o ponto antes de gravar.

### Para o 6C

- Criar uma `IdentidadeDoProjeto::nova()` junto com a `Sessao` e passar `VersaoDoModelo::nova(id, versao)`
  a `montar_prancha`; `limpar()` o cache ao trocar de projeto. Chamar `gerar_documentos_da_vista` só
  quando a captura de pontos precisar.
- Os testes `prancha_*` do `cad2d` usam `versao(n)` (identidade 1 fixa) de `comum_prancha`.

## Etapa 6B, parte 1 (penas e .ctb)

Módulo `cad2d::penas` (sem tela, sem PDF; o PDF é a parte 2). Código em `crates/cad2d/src/penas/`:
`mod.rs` (tipos, validação, `aplicar`), `prontas.rs`, `resolucao.rs`, `ctb.rs`.

### O que entrega

- `TabelaDePenas`: 255 penas (uma por cor ACI 1 a 255). `Pena` = cor de saída (`CorDaPena`: do objeto ou
  fixa `0xRRGGBB`), espessura (`EspessuraDaPena`: do objeto, do objeto na série ABNT, ou `Mm`) e intensidade
  0 a 100 (retícula, mistura com o branco). `serde` e `validar()`.
- `TabelaDePenas::aplicar(CorExibicao, espessura_em_centésimos) -> TracoDeSaida` (RGB, espessura em mm de
  papel entre 0,05 e 25, intensidade, ACI da pena usada) e `TracoDeSaida::rgb_com_intensidade()`.
- Três prontas: "Axiordos ABNT" (padrão), "Monocromática", "Cores do desenho".
- `resolver_tabela(Option<&str>, &[TabelaDePenas]) -> TabelaResolvida` (nome de `Prancha::tabela_de_penas`
  contra as prontas e as da empresa; nunca falha; nome que não existe cai na padrão com aviso em português).
- `ler_ctb(&[u8], nome) -> Result<LeituraCtb, ErroCtb>` (Rust puro, `miniz_oxide`), com
  `RelatorioDaLeitura` (o que foi ignorado). `.stb` é recusado (`ErroCtb::ArquivoStb`). O gravador de `.ctb`
  existe só nos testes (ida e volta).
- `TabelasDaEmpresa` (serializável) e `validar()` dela; nome de pronta é reservado.

### Decisões

1. **Mora no `cad2d`, não no `modelo`.** A prancha grava só o nome (`tabela_de_penas`, já no `.axarq` v4);
   a tabela é configuração da empresa. **A versão do `.axarq` não mudou.**
2. **Ponta e canto sempre redondos** (`PONTA_REDONDA`, `CANTO_REDONDO`): constantes, não campos da pena. O
   `end_style` e o `join_style` do `.ctb` são ignorados e contados no relatório.
3. **Espessura 0 sai com 0,05 mm** (`ESPESSURA_MINIMA_MM`); máximo de saída 25 mm. O padrão para espessura
   negativa (só chega se alguém montar a primitiva à mão) é 0,25 mm; espessura não finita numa pena (tabela
   que não passou na validação) também sai 0,25 mm.
4. **ByLayer, ByBlock e padrão já vêm resolvidos** pela exibição: `Primitiva::espessura` nunca é negativa
   (`montador::resolver`: por camada pega a da camada, por bloco a de quem insere, negativa vale 0,25 mm) e a
   cor vem como `CorExibicao` (índice ACI de 1 a 255, ou 0 com o RGB para cor verdadeira). O `aplicar` só
   trata o caso defensivo.
5. **A cor 7 do objeto sai preta** (no AutoCAD é "branco ou preto conforme o fundo"; a paleta da exibição a
   dá branca). Cor verdadeira branca e a ACI 255 saem brancas.
6. **Cor verdadeira usa a pena do ACI mais próximo** (distância euclidiana no RGB, empate no menor índice).
7. **"Axiordos ABNT" usa `DoObjetoNaSerieAbnt`** (espessura do objeto levada ao valor mais próximo da série
   0,13; 0,18; 0,25; 0,35; 0,50; 0,70; 1,00; 1,40; 2,00; empate vai para o mais fino) em vez de espessura por
   cor, porque as camadas `AX-*` repetem cor com espessuras diferentes (cor 7: parede 0,50, texto 0,18,
   piso 0,70; cor 8: hachura 0,13, laje 0,25). As espessuras das 14 camadas `AX-*` **já estão na série**
   (teste `camadas_ax_ja_estao_na_serie_abnt`, que lê a tabela `CAMADAS` de `vistas`, agora `pub(crate)` e
   reexportada só em teste); a tabela só arredonda o desenho livre do usuário. Mapeamento documentado em
   `prontas.rs`.
8. **Tabelas da empresa**: não existe configuração da empresa gravável no projeto, então só há o tipo
   `TabelasDaEmpresa` e `resolver_tabela`. Gravar e carregar em pasta da empresa e importar `.ctb` para ela
   ficam para o **6C**.
9. **Leitor de `.ctb`**: cabeçalho de 60 bytes (48 de texto `PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec`
   mais três `u32` little-endian: Adler-32 do corpo, tamanho do texto com o NUL final, tamanho do corpo) e
   zlib. Formato conferido na documentação do `ezdxf` (nenhum código copiado). Limites: arquivo 4 MiB, texto
   descompactado 4 MiB (a descompressão para no limite, então bomba não ocupa memória), 50 000 linhas, 8
   níveis, 5 000 blocos. Tamanhos e Adler-32 do cabeçalho que não batem viram **aviso** no relatório, não
   erro (o zlib já confere o próprio Adler-32). Erros tipados (`ErroCtb`), todos em português, nenhum pânico
   (testes: arquivo cortado em cada byte, byte mexido, corpo aleatório e texto aleatório com `proptest`,
   bomba de 16 MiB, chaves desbalanceadas, índices fora da faixa, valores NaN, negativos e absurdos,
   UTF-8 inválido; este último mudou na parte 2: texto fora do UTF-8 é lido como Windows-1252, com aviso).
10. **Dependência nova**: `miniz_oxide 0.9` (sem features padrão, `with-alloc`); já estava no `Cargo.lock`
    (0.9.1, pela `flate2`), o lock só ganha a linha de uso no `cad2d`. Compila para `wasm32-unknown-unknown`.
11. Vista da prancha, `Prancha::tabela_de_penas` e o PDF **não** foram tocados: ligar `resolver_tabela` e
    `aplicar` ao PDF é a parte 2.

### O que o leitor de `.ctb` ignora (e registra no relatório)

Números de pena física e virtual, tipo de linha da pena, padrão de linha, preenchimento,
ponta e canto, tons de cinza, `scale_factor` e `apply_factor`, unidade de exibição das espessuras, nomes da
`aci_table`; cor ACI fixa (convertida pela paleta padrão), cor por camada ou bloco (lida como "do objeto") e
retícula com a retícula desligada (`color_policy` sem o bit 0, valor 1, o *dither*: vale 100 %). O `mode_color`
**passou a ser lido** na revisão do PR 46 (seção abaixo). Penas que faltam (menos de 255)
ficam "do objeto" e são contadas.

### [CONFERIR com .ctb real do Felipe]

1. **Tudo do leitor** foi escrito pela documentação e testado com arquivos que o próprio teste grava: falta
   abrir um `.ctb` de verdade (do AutoCAD dele) e comparar penas e relatório com a tela do AutoCAD.
2. **Cabeçalho**: o texto tem sublinhado (`PIAFILEVERSION_2.0`), sem espaço; a ordem e a largura dos três
   campos de 4 bytes.
3. **Codificação do texto**: `.ctb` de AutoCAD em português pode vir em Windows-1252. **Resolvido na parte 2**:
   o texto é lido como UTF-8 e, se não for UTF-8 válido, como Windows-1252, com aviso no relatório (o erro
   `TextoNaoUtf8` deixou de existir). Falta só abrir um `.ctb` real em português.
4. **`color` e `mode_color`**: `0xC2RRGGBB` é RGB fixo, `-1` e `0xC3FFFFFF` são "cor do objeto"; `0xC3` com índice
   1 a 255 é lido como ACI (o `ezdxf` marca esse layout como incerto). Desde a revisão do PR 46 vale o
   `mode_color` (o RGB verdadeiro) quando o `color` vem como ACI, e tipo desconhecido não recusa mais o arquivo
   (ver "Correções da revisão do PR 46").
5. **`lineweight`**: índice 0 é "espessura do objeto"; outro índice aponta a tabela `custom_lineweight_table`
   (mm). Sem a tabela e com pena que a usa: erro (não há tabela padrão embutida).
6. **`screen` e `color_policy`**: a retícula só vale se o **bit 0** (valor 1, `DITHERING_ON` no `ezdxf`) do
   `color_policy` está ligado (ou se o campo não existe); o bit 1 (valor 2) é `GRAYSCALE_ON`, tons de cinza; conferir o efeito no AutoCAD dele.
7. **Cor verdadeira numa tabela por cor** usa a pena do ACI mais próximo: conferir no AutoCAD dele.
8. **Tabela "Axiordos ABNT"**: o mapeamento camada para espessura é do programador da 6A (a norma dá a série,
   não a espessura de cada elemento); hachura e chapa saem pretas a 0,13 mm (sem retícula).

### Pendências

- **6C**: tela de configuração das tabelas da empresa (gravar `TabelasDaEmpresa` em JSON na pasta da empresa,
  importar `.ctb`, mostrar o `RelatorioDaLeitura`), escolha da tabela na prancha (`Prancha::tabela_de_penas`) e
  prévia com penas.
- **Parte 2 (PDF)**: para cada traço, `resolver_tabela(prancha.tabela_de_penas.as_deref(), &da_empresa)` uma
  vez e `tabela.aplicar(primitiva.cor, primitiva.espessura)` por traço; pontas e cantos redondos; mostrar o
  `aviso` da resolução.

## Etapa 6B, parte 2 (PDF)

`cad2d::saida::pdf` gera o PDF da prancha montada: vetorial, no tamanho exato da folha, com as penas da tabela
aplicadas, as camadas do desenho como camadas do PDF e o texto buscável. Sem commit, sem PR (a revisão decide).

### O que entrega

- **API** (`crates/cad2d/src/saida/pdf/mod.rs`): `gerar_pdf(&[PaginaDoPdf], &OpcoesDoPdf) -> Result<SaidaDoPdf, ErroDoPdf>`
  (um PDF, uma página por prancha), `gerar_pdfs_separados` (um PDF por prancha). `PaginaDoPdf { prancha:
  &ExibicaoDaPrancha, tabela: &TabelaDePenas }` (a tabela é por prancha; quem chama a acha com `resolver_tabela`).
  `SaidaDoPdf { bytes, avisos: Vec<AvisoDoPdf { pagina: Option<usize>, mensagem }> }`. `OpcoesDoPdf { comprimir,
  metadados: MetadadosDoPdf { titulo, autor, assunto, data: Option<DataDoPdf> } }`. Erros tipados: `SemPaginas`,
  `FolhaInvalida { pagina, .. }`. Constantes: `PONTOS_POR_MM`, `MAXIMO_DA_FOLHA_MM` (5 080), `LIMITE_DE_COORDENADA_MM`
  (1 000 000), `ERRO_MAXIMO_DAS_CURVAS_MM` (0,01).
- **Arquivos**: `saida/pdf/{mod,pagina,curvas,glifos,texto,camadas}.rs`, `codificacao.rs` (Windows-1252, dois sentidos),
  extração do layout das letras em `exibicao/desenho.rs` (`disposicao_do_texto`, `pub(crate)`), `penas/ctb.rs` (item 12).
- **Testes**: `tests/saida_pdf_{aceite,geometria,ouro,tempo,exemplos}.rs`, extrator de teste à mão em
  `tests/comum_pdf/mod.rs`, ouro em `tests/ouro_pdf/`. `scripts/validar_pdf.sh` (ferramentas externas, opcional).

### Decisões

1. **`pdf-writer 0.15` (MIT/Apache-2.0)**, prevista no plano aprovado da etapa 6. A crate não tem features
   (o `default-features = false` do workspace não muda nada). Depende de `bitflags 2.13.2`, `itoa`, `memchr` e
   `ryu`, **todas já no `Cargo.lock`**: o lock ganha só o pacote `pdf-writer` e a linha de uso no `cad2d`.
   Compressão: `miniz_oxide` (já dependência do `cad2d`), zlib nível 6, `FlateDecode`. Nenhuma outra dependência,
   nem de teste (o extrator é escrito à mão).
2. **Tamanho e escala.** `MediaBox [0 0 L A]` em pontos (`1 mm = 72/25,4 pt`, 4 casas), origem no canto inferior
   esquerdo (como a prancha). As coordenadas das primitivas (mm de papel) viram pontos direto, **sem `cm` de
   escala**: espessura e tamanho no arquivo são em pontos, sem escala escondida. `ViewerPreferences /PrintScaling
   /None`. Folha acima de 5 080 mm (limite do Acrobat) sai com aviso; folha não finita ou fora de 1 mm a 1 000 000 mm é
   erro (revisão do PR 46, M1).
3. **Números.** Coordenadas com 0,001 pt (0,00035 mm), espessura com 0,0001 pt, matrizes com 0,00001; sempre em
   notação decimal (nunca `1e-5`: o PDF não aceita; o `ryu` só passa para expoente abaixo de 1e-5, e os
   arredondamentos garantem o mínimo de 1e-5). Nada não finito chega ao arquivo (testado: nenhum `nan`/`inf`).
4. **Curvas.** Arco e círculo viram Béziers cúbicas em pedaços de **até 90°** e, se o raio pedir, mais pedaços: o
   desvio radial de uma Bézier de 90° é cerca de 2,72e-4 do raio e cai com a sexta potência do ângulo. O projeto
   mira 0,0075 mm (folga para o arredondamento). Medido no PDF: raios de 0,05 a 4 000 mm, desvio ≤ 0,01 mm
   (`saida_pdf_geometria.rs`); no módulo, raios de 0,001 a 100 000 mm. Máximo de 4 096 pedaços por arco.
5. **Recorte de janela.** A montagem entrega o recorte como **dado** (`Primitiva::recorte`: retângulo e, às vezes,
   polígono par-ímpar), então o PDF o aplica: `q`, `re W n` e, com polígono, `m l .. h W* n`; as primitivas seguidas
   com o mesmo recorte dividem um só `q`. O `q` fica por fora e a camada por dentro (uma janela alterna muitas
   camadas e um só recorte). Recorte não finito, sem área ou com polígono de menos de 3 pontos: a primitiva é
   descartada, com aviso.
6. **Penas.** Por primitiva: `tabela.aplicar(cor, espessura)` (com cache por cor/espessura: a cor verdadeira
   procura o ACI mais próximo nos 255), cor de saída já com a intensidade (`rgb_com_intensidade`), espessura em pt,
   ponta e canto redondos (`1 J 1 j` no começo da página, vindos das constantes da parte 1). Pena invisível
   (intensidade 0) não sai: nem o traço, nem o preenchimento, nem o texto invisível, nem a camada (o OCG só nasce
   se algo da camada sai). Preenchimento usa a cor da pena.
7. **Agrupamento.** Traços seguidos com a mesma cor e espessura viram um caminho e um `S` (ponta redonda: o
   resultado é o mesmo de um `S` por traço; um segmento que começa onde o anterior termina continua o subcaminho;
   o caminho fecha a cada 2 000 operadores). `RG`, `rg` e `w` só saem quando mudam, e o gerador sabe que `Q`
   devolve o estado do `q`. A ordem de desenho é preservada (nada de agrupar por camada: mudaria quem fica por
   cima).
8. **Texto: duas camadas.** (a) O que se vê é o **contorno** da letra, igual à tela. (b) Por cima, uma linha em
   `3 Tr` (invisível) em **Helvetica** (Type1 base-14, `WinAnsiEncoding`, sem embutir fonte), na linha de base do
   texto, corpo tal que a maiúscula (0,718 do corpo) tenha a altura do texto, esticada com `Tz` até a largura da
   tinta; girada e espelhada pela matriz do texto. Larguras das letras: AFM da Helvetica (tabela no `texto.rs`);
   um erro nelas só mexe no `Tz`. Texto vazio ou só de espaços não deixa linha invisível. Caractere fora da
   WinAnsi vira `?` na linha invisível (espaço em branco de controle vira espaço) e o PDF avisa **uma vez** por
   documento, com o primeiro caractere. Verificado com o `pdftotext` e com o pdf.js: `Cozinha ção º é Ø` sai certo.
9. **Letras como formas reaproveitadas (decisão de desempenho).** A primeira versão desenhava o contorno de cada
   letra no conteúdo: a A0 de 500 paredes e 5 000 móveis (130 mil letras) tinha **118 MB de conteúdo, 35 MB
   comprimidos e 7,3 s** (6,5 s só de compressão). Agora cada caractere do documento é **um Form XObject**
   (`glifos.rs`) com o contorno exato da Liberation Sans (as curvas de segundo grau da fonte viram Béziers
   cúbicas sem perda: não há mais flecha de ligação em retas) e cada letra é `q 1 0 0 1 dx 0 cm /Gn Do Q` dentro da
   matriz do trecho (uma por trecho). A posição das letras é a **mesma conta da tela**: `disposicao_do_texto`,
   extraída de `contornos_por_letra` (que a usa agora; comportamento igual, testes da exibição passando). Teste:
   as caixas das letras no PDF coincidem com as da tela a menos de 0,02 mm, com giro e espelhamento. Resultado: 16
   MB de conteúdo, 2,5 MB comprimidos, 0,44 s. Uma letra é preenchida por vez (`f*` dentro da forma): letras que
   se tocam não furam umas às outras. A cor é a do preenchimento no `Do`.
10. **Camadas como OCG.** Uma camada, um grupo de conteúdo opcional (`/OCProperties`, `/D` com `/Order`),
    chamado no conteúdo por `/OC /OCn BDC .. EMC` (o nome interno `OCn` não depende do nome da camada). O nome
    vai como string do PDF (o `pdf-writer` escapa parênteses e barras); o nome mostrado é limpo: controle vira
    espaço, aparado, 120 caracteres, vazio vira `(sem nome)`, colisões ganham ` (2)`, ` (3)`. A mesma camada em
    várias páginas é **um** OCG (ordem da primeira aparição); `gerar_pdfs_separados` só leva as camadas de cada
    prancha. Todos começam ligados (`BaseState ON`).
11. **Bytes estáveis.** Ids fixos (catálogo 1, páginas 2, fonte 3, informação 4, OCGs, formas, depois página e
    conteúdo de cada prancha); `HashMap` só para busca, nunca para percorrer; sem data (a menos que
    `MetadadosDoPdf::data` seja dada: então `CreationDate` e `ModDate` em UTC), sem `/ID`. Tabela de referência
    cruzada comum, PDF 1.7. Escrita "bonita" do `pdf-writer` (objetos legíveis; o peso está nos fluxos).
12. **Leitor de `.ctb`**: texto que não é UTF-8 é decodificado como Windows-1252 (`0x80..=0x9F` por tabela
    própria, o resto Latin-1; os cinco bytes sem uso viram o controle de mesmo número) e registra aviso no
    relatório. A tabela mora em `codificacao.rs` e a saída em PDF a usa no outro sentido (WinAnsi).
13. Os avisos da montagem (`ExibicaoDaPrancha::avisos`) **não** são repetidos no PDF: ficam com quem montou.

### Testes

- **Aceite (prancha de verdade, `saida_pdf_aceite.rs`)**: A3 com planta 1:50 e elevação 1:25 montada por
  `montar_prancha`; lida pelo extrator, a parede de 5 000 mm mede **100,00 mm** na planta e **200,00 mm** na
  elevação (tolerância 0,05 mm; as caixas coincidem com as das primitivas a menos de 0,002 mm), a altura da parede
  108 mm, a folha é 420 x 297 mm, cada traço tem a cor e a espessura da pena (três tabelas prontas), as camadas
  são os OCGs, o texto invisível tem a base e o corpo certos, mesma entrada dá os mesmos bytes, metadados,
  várias pranchas num PDF ou um PDF por prancha.
- **Geometria e hostis (`saida_pdf_geometria.rs`, 34 testes)**: agrupamento; ponto; caminho longo; círculo e arco
  (erro e sentido); hachura com furo; intensidade; **255 penas** (espessura e cor de cada uma conferidas no
  arquivo); pena invisível; cor verdadeira; sequência aleatória de 600 primitivas com recorte, camada e pena (o
  extrator confere cada uma, `q`/`Q` e `BDC`/`EMC`); camadas estranhas (`""`, parênteses, barras, controle,
  repetidas, nome de 100 mil caracteres); texto (acentos em WinAnsi, `Tz`, girado, espelhado, vazio, fora da
  WinAnsi, número ruim, 25 000 letras); folhas **A0 a A4, retrato e paisagem**, no tamanho exato (mm e pt); A4 =
  595,2756 x 841,8898 pt; folha de 5 000 mm; acima de 5 080 mm; folha inválida e lista vazia; prancha vazia;
  NaN, infinito, 1e300 e recorte ruim; números minúsculos sem expoente; compressão; PDFs separados; data inválida.
- **Ouro**: `tests/ouro_pdf/prancha_ouro.pdf` (A4, sem compressão) e `.conteudo.txt` (o conteúdo legível, para o
  diff). **Mudar o ouro precisa de motivo registrado aqui**; regrava com `CAD2D_REGRAVAR_OURO=1`. Ouro novo,
  criado nesta parte (motivo: primeiro ouro do PDF; nenhum ouro existente foi tocado).
- **Extrator de teste** (`comum_pdf`): lê pela tabela de referência cruzada e confere cada posição, o `/Length`
  de cada fluxo e a árvore de páginas; descomprime; interpreta `q Q cm w J j RG rg G g m l c h re W W* S s f f* B
  b n BDC BMC EMC BT ET Tr Tz Tf Tm Tj Do` (recursivo nas formas); devolve caminhos em mm de papel.

### Medidas (release, 4 núcleos)

PDF de uma prancha **A0 com 500 paredes e 5 000 móveis** (planta 1:200 e um detalhe; 227 496 primitivas: 148 mil
segmentos, 46 mil polígonos de 138 mil pontos, 33 mil textos de 130 mil letras): **0,42 a 0,45 s** com compressão
(0,14 s sem), 2,5 MB (16 MB de conteúdo). A meta era 2 s. A montagem da prancha é à parte (`prancha_tempo.rs`).
`cargo test -p cad2d --release --test saida_pdf_tempo -- --ignored --nocapture`.

### Validação externa (só ferramentas locais, fora do projeto)

`qpdf` não estava instalado e o `apt` não o achou; o `pip install pikepdf` (que traz o qpdf dentro) funcionou:
`check_pdf_syntax()` sem nenhum problema no ouro e nos três exemplos, 53 fluxos decodificados, camadas e
`PrintScaling /None` lidos. `pdfinfo` e `pdftotext` (poppler): folha, metadados e acentos certos. **pdf.js 4**
(`npm install pdfjs-dist`, Node 22): abre, lê as camadas e o texto (`Cozinha ção º é Ø`, `ELEVAÇÃO`). `pdftoppm`
rende a prancha e confere o recorte, a hachura com furo, o texto girado e o arco. Nada disso entra no projeto e
nenhum teste do cargo depende disso (`scripts/validar_pdf.sh` roda o que existir).

### [CONFERIR] com o Felipe

1. **Abrir os PDFs de exemplo** no leitor que ele usa (Acrobat, navegador, o do plotter/gráfica): camadas
   ligam e desligam, imprimir "tamanho real" sai 1:1 (`PrintScaling /None`), o retângulo de seleção cai sobre as
   letras ao buscar/copiar texto. O retângulo depende das larguras da Helvetica contra a Liberation Sans do
   contorno; se ficar torto, ajustar `Tz`.
2. **Pena de intensidade 0 não sai nem como texto de busca.** Se ele quiser o texto buscável mesmo com a pena
   apagada, é uma mudança de uma linha.
3. **`PrintScaling /None`**: alguns leitores/plotters ignoram. Conferir no plotter real.
4. **PDF/A**, **fonte embutida** (para o texto copiado sair com a fonte da tela) e **imagens** não existem: só se
   a gráfica ou a prefeitura pedir.
5. **Folha acima de 5 080 mm** sai com aviso (limite do Acrobat); outros leitores podem recusar.
6. **Cor 7 do objeto sai preta e cor verdadeira usa a pena do ACI mais próximo** (da parte 1): conferir o efeito no
   PDF contra o AutoCAD dele.
7. **`.ctb` em Windows-1252**: item 12; conferir com um `.ctb` real em português.

### Pendências

- **6C**: tela de exportação (escolher pranchas, tabela, um PDF ou vários, metadados e data de hoje do relógio
  local: o `cad2d` não tem relógio), mostrar os `AvisoDoPdf`, gravar o arquivo.
- **6D**: DXF/DWG da prancha e a conferência com plotter real.
- O arquivo de exemplo da prancha do cliente (carimbo da empresa) ainda não foi gerado por este caminho.

## Correções da revisão do PR 46

Revisão independente do PR 46 (etapa 6B, penas, `.ctb` e PDF; `revisao-pr46.md`): veredito "mesclar após
correções", nenhum bloqueante. Corrigidos aqui I1, I2, M1 a M8, O1, O2 e O3, cada um com teste que falhava
antes (conferido rodando os testes novos sobre o código do `HEAD`: 8 testes de PDF e 4 de `.ctb` falham lá e
passam aqui; M8 só mudou texto, e o teste novo do bit trava o comportamento). **O ouro do PDF não mudou**
(`prancha_ouro.pdf` e `.conteudo.txt` iguais byte a byte: a prancha do ouro não tem arco com ângulo fora de 0 a
360, recorte sem área, texto com espaço nas pontas nem largura zero). Nenhuma dependência nova.

### O que mudou

| Achado | O que foi feito | Onde | Teste |
|---|---|---|---|
| **I1** arco com ângulos finitos e opostos e enormes escrevia `NaN` | os ângulos entram em 0 a 360° (`rem_euclid`) antes da subtração; varredura não finita (não deve ocorrer) descarta a primitiva e conta em "descartadas". **Guarda central**: todo número do conteúdo passa por `seguro` (`coord`, `cinco_casas`, `tres_casas`, `canal`, espessura, `Tz`): o que não é finito (ou estoura o `f32`) sai como `0` e a página avisa a contagem | `saida/pdf/pagina.rs` | `arco_com_angulos_finitos_e_enormes_nao_escreve_nan` (7 pares extremos: sem `nan`/`inf`, sem aviso, desvio radial ≤ 0,01 mm), `numeros_ruins_nunca_chegam_ao_arquivo` (arco `-1e308..1e308`, ângulo `NaN` e `inf`), `o_guarda_central_troca_numero_nao_finito_por_zero_e_conta` |
| **I2** `.ctb` ignorava `mode_color` | regra do `ezdxf`: `color` "do objeto" manda; senão vale o `mode_color` (RGB verdadeiro, `0xC2`) se for inteiro de 32 bits de tipo conhecido; senão o `color`. Quando o `mode_color` manda no lugar de um `color` diferente, ou é ilegível, o relatório avisa; `mode_color` saiu da lista de ignorados. Documentado na doc do módulo, **[CONFERIR com .ctb real do Felipe]** | `penas/ctb.rs` (`cor_da_pena`, `decodificar_cor`) | `mode_color_e_o_rgb_real_quando_o_color_vem_como_aci` (`color=0xC30000FA`, `mode_color=0xC2FF8000` dá `0xFF8000`), `mode_color_igual_ao_color_ausente_ou_ruim_nao_muda_nada` |
| **M1** folha enorme ou minúscula gerava `MediaBox` com `inf` ou 0 | `FolhaInvalida` fora de `MINIMO_DA_FOLHA_MM` (1 mm) a `LIMITE_DE_COORDENADA_MM` (1 000 000 mm); de 5 080 mm até esse teto continua só aviso. A mensagem do erro diz a faixa | `saida/pdf/mod.rs` (`validar_folhas`) | `folha_fora_da_faixa_util_e_erro_e_nunca_vira_media_box_com_inf_ou_zero` (0,5, 0,999, 1e-9, 1e300, 2e38, `f64::MAX`, 1 000 000,5 recusadas nas duas funções; 1 mm e 1 000 000 mm saem com `MediaBox` finita) |
| **M2** recorte com `min == max` aceito | `>=` na conferência, com o aviso "sem área" existente | `pagina.rs` (`recorte_serve`) | `recorte_com_min_igual_a_max_e_sem_area_e_descartado_com_aviso`, `recorte_com_min_igual_a_max_nao_serve` |
| **M3** texto invisível deslocado com espaços nas pontas | os espaços das duas pontas saem antes de medir e de escrever (a tinta, e a largura que o `Tz` leva a ela, começa na primeira letra com tinta, como em `disposicao_do_texto`) | `pagina.rs`, `texto.rs` (`sem_espacos_das_pontas`) | `texto_invisivel_sem_os_espacos_das_pontas_alinha_com_a_tinta` (mesmos bytes, `Tz` e matriz de `"  com espaço  "` e `"com espaço"`), `espacos_das_pontas_saem` |
| **M4** soma `u32` das larguras estourava | `largura_da_linha` soma em `u64`; o texto invisível para nas mesmas 10 000 letras do visível (`MAXIMO_DE_LETRAS`, agora `pub(crate)`) | `texto.rs`, `pagina.rs`, `exibicao/desenho.rs` | `texto_muito_longo_nao_estoura_a_soma_e_para_nas_10000_letras_do_visivel` (4,3 milhões de `@`), `largura_da_linha_nao_estoura_com_texto_enorme`, `so_as_primeiras_letras_entram` |
| **M5** tipo de cor desconhecido recusava o `.ctb` | pena cai em "cor do objeto" e o relatório avisa a contagem ("tipo de cor desconhecido no color e no mode_color"); com `mode_color` de tipo conhecido, ele resolve. `color` que não é número ou não cabe em 32 bits continua erro | `ctb.rs` | `tipo_de_cor_desconhecido_nao_recusa_o_arquivo`; `valores_absurdos_sao_erro_tipado` (o caso `305419896` saiu da lista de erros) |
| **M6** valor com "apêndice" recusava o `.ctb` | na análise do texto, valor que não começa com aspas e termina em `)` é cortado no primeiro espaço (como o `ezdxf`, issue 1069), com aviso de contagem; texto entre aspas não é tocado. [CONFERIR com .ctb real: em que campo o AutoCAD grava isso] | `ctb.rs` (`sem_apendice`, `analisar`) | `valor_com_apendice_e_lido_com_aviso` (tabela de espessuras, `screen`, `lineweight`; descrição com `)` intacta; lixo sem número continua erro) |
| **M7** ouro do PDF sem `-text` | `crates/cad2d/tests/ouro_pdf/** -text` no `.gitattributes`, com o comentário dos outros ouros | `.gitattributes` | conferido com `git check-attr` (`text: unset`) |
| **M8** documentação do bit do `color_policy` | o `ezdxf` diz `DITHERING_ON = 1` (bit 0) e `GRAYSCALE_ON = 2` (bit 1): o **código estava certo** (`p & 1`), o texto errado. Corrigidos a doc do módulo e este rastreio ("bit 0, valor 1, o *dither*") | `ctb.rs`, este arquivo | `so_o_bit_0_do_color_policy_liga_a_reticula` (política 0, 1, 2 e 3) |
| **O1** texto de largura 0 gerava matriz singular | texto com largura ≤ 0 é pulado (letras e texto invisível): não há tinta para ver nem para buscar, e a tela também não desenha nada | `pagina.rs` | `texto_de_largura_zero_nao_gera_matriz_singular_nem_linha_invisivel` |
| **O2** data de metadados aceitava 31/02 | confere o dia pelo mês e pelo ano bissexto (`dias_do_mes`) | `mod.rs` | `data_com_dia_que_nao_existe_no_mes_e_ignorada_com_aviso` (31/02, 31/04, 29/02/2026, 29/02/1900 recusadas; 29/02/2024 e 29/02/2000 aceitas) |
| **O3** teste do `.conteudo.txt` passava calado | falta do arquivo faz o teste falhar com mensagem (só se isenta ao regravar o ouro, enquanto o arquivo ainda não existe) | `tests/saida_pdf_ouro.rs` | `o_conteudo_do_ouro_acompanha_o_pdf` |

### Decisões

1. **A guarda central usa um contador por thread** (`thread_local`), porque os conversores de número são funções
   livres usadas em dezenas de pontos; zera ao começar cada página e vira aviso em `encerrar`. O caminho normal
   nunca a aciona (os ângulos e as coordenadas são conferidos antes); ela existe para que um `NaN` nunca mais chegue
   ao arquivo se um caso novo escapar.
2. **I1 muda a conta dos ângulos com valores enormes**: o arco de `1e300` graus deixa de ser "curva sem sentido igual
   à da tela" e passa a ser o arco do ângulo reduzido a 0 a 360°. Para ângulos comuns o
   resultado é o mesmo (o ouro não mudou).
3. **M3 tira os espaços da busca e da cópia** nas pontas do texto: quem copia `"  ab  "` do PDF recebe `ab`.
4. **M1 usa o teto de 1 000 000 mm** (o mesmo `LIMITE_DE_COORDENADA_MM`) e não os 5 080 mm do Acrobat, para não
   recusar quem já gerava folhas grandes com o aviso.

### Registrado, sem mudança (O4 a O8 e dúvidas)

- **O4** O extrator de teste acha `stream` e `endobj` por busca de bytes (`tests/comum_pdf/mod.rs`): uma camada
  chamada `stream` ou `endobj` o desmontaria. Só afeta os testes. Sugestão: procurar `stream` depois do `>>` do
  dicionário.
- **O5** `color_policy` sem *dither* anula a retícula (`ctb.rs`): segue a nota do AutoCAD, mas é [CONFERIR] com um
  `Screening 50%.ctb` de fábrica; se estiver errado, as tabelas "Screening xx%" sairiam cheias.
- **O6** A série ABNT não é monotônica perto de zero (espessura 0 do objeto sai 0,05 mm; 0,05 mm sai 0,13 mm).
  Conforme o plano.
- **O7** Pena de intensidade 0 é omitida, não pintada de branco (perde o efeito de mascarar o que está por baixo).
- **O8** A Helvetica não tem `/Widths`: válido em PDF 1.7 (base-14); PDF/A ou 2.0 vão exigir as larguras ou fonte
  embutida.
- **O1 (parte)** Texto de altura 1e-4 mm arredonda a matriz pelo valor absoluto (`cinco_casas`) e distorce a letra:
  inofensivo nos leitores testados, não tratado (só a matriz singular foi).
- **M6**: não se sabe em qual campo o AutoCAD grava o apêndice; se for só em `linepattern_size` (que o leitor já
  ignora), o impacto é nulo.

## Etapa 6C, parte 1 (núcleo da aba Prancha, sem tela)

Entrega o **núcleo sem Slint** da aba Prancha (briefing `cad2d-etapa6/6c/briefing-6c.md`, parte 1). A tela, os
diálogos `rfd` e a fiação no `main.rs` são a **parte 2**. **A versão do formato `.axarq` continua a v4**; nenhuma
dependência nova; `cad2d` continua compilando para `wasm32`.

### O que entrega

- **`editor::prancha`** (novo; mapa e API para a tela na doc do módulo `prancha/mod.rs`):
  - `janela`: geometria pura da janela no papel (retângulo, alças, mover e redimensionar presos à folha, tamanho
    inicial, conversão papel <-> vista, `centro_vista_para_ponto` do O6).
  - `operacoes`: criar/renomear/numerar/apagar prancha, formato, tabela de penas da prancha, carimbo (campos livres,
    revisão, data), vistas nomeadas (criar, do seletor, renomear, escala, apagar em cascata, religar cotas), janelas
    (criar, mover, redimensionar, travar, trocar de vista, enquadrar, ajustar, apagar), listas para os painéis.
    **Uma operação = um passo do desfazer único**; recusa = `Err(texto)` sem rastro no histórico.
  - `tabelas`: `GerenciadorDeTabelas` (criar, duplicar, renomear, descrever, apagar, editar pena, importar `.ctb` com o
    relatório do leitor, texto JSON de entrada e saída que **nunca falha**).
  - `saida`: `gerar_pdfs` (todas/marcadas, um PDF ou um por prancha, data de hoje como parâmetro, avisos antes de
    gravar), `preparar_impressao`, `nome_do_temporario`, `e_temporario_do_programa`, `comando_de_abrir` (puro).
  - `estado`: `EstadoDaPrancha` (na `Sessao`: `prancha()` e `prancha_com()`): prancha ativa, ferramenta, janela
    selecionada, mover/redimensionar com o mouse, zoom/100%/enquadrar, `montar()` em cache, `quadro()`, entrar e sair
    da vista, "mostrar espessuras", tabelas, exportar e imprimir.
- **`editor::planta::AlvoDaEdicao`** (`Livre`, `Papel`, `Vista`): os comandos da etapa 5 passam a desenhar na folha
  da prancha (mm de papel) e dentro de uma vista (coordenadas do modelo, desenho livre dela). O lote de comandos
  grava no desenho certo e **religa as cotas da vista no mesmo passo do desfazer** (pendência do 6A).
- **`cad2d`**: `estado_e_documentos_da_vista` (para a captura de pontos dentro da vista); O4 corrigido.
- **`arquivo`/`app`**: O1 (aviso de arquivo de versão anterior). **`app`**: `tabelas_disco` e `saida_disco`.

### Decisões

1. **Reaproveitar a `Planta` em vez de copiá-la.** `EstadoDaPrancha` tem **uma `Planta` própria** com um
   `AlvoDaEdicao`. A visão da `Planta` é a mestra: em mm de papel no `Papel`; em unidades da vista no `Vista`
   (`escala_vista = escala_papel * denominador`). Assim linha de comando, ortogonal, captura, seleção, alças e tudo da
   etapa 5 valem sem duplicar. `PAREDE` e `ABERTURA` são **recusadas** fora do desenho livre (não existem no papel).
2. **Entrar na vista** (duplo clique, como o MSPACE): só em janela com vista existente, ligada e **sem giro** (o
   desenho na vista usaria um eixo girado em relação à tela). Esc, na ordem: arrasto, comando, seleção, ferramenta de
   pôr vista, **sair da vista**, janela selecionada.
3. **Altura de texto e hachura na vista**: texto padrão `2,5 mm × denominador` e escala de hachura = denominador (O5),
   para o que se desenha na vista sair com o tamanho de papel de uma anotação normal.
4. **Apagar vista**: continua a regra do 6A (a janela **fica** na folha, só com a borda, e a montagem avisa);
   desfazer traz tudo de volta num passo. Entrar numa janela assim é recusado.
5. **Janela travada** não move, não redimensiona, não troca de vista, não muda o enquadramento e não é apagada;
   a recusa acontece antes de tocar no desenho. Destravar é um passo do desfazer.
6. **A escala é da vista** (`mudar_escala_da_vista`): as janelas da vista ganham a `altura_vista` coerente.
7. **Tabelas de penas são configuração da empresa, fora do desfazer.** Renomear uma tabela leva as pranchas que a
   usavam num passo (só o das pranchas). Prancha com tabela que não existe: aviso e padrão (`resolver_tabela`), e a
   exportação avisa também. As prontas não se editam; o nome delas é reservado (a importada ganha " (2)").
8. **Arquivo de tabelas** (`app::tabelas_disco`): gravação atômica (temporário ao lado, `sync_all`, `rename`); arquivo
   estragado nunca derruba nem some: as prontas valem, as tabelas boas do arquivo ficam, o aviso volta para a tela e
   uma cópia vai para `tabelas_de_penas.estragado.json` antes da próxima gravação. Se gravar falha, a marca de alterado
   volta (`remarcar_para_gravar`).
9. **Imprimir pelo PDF** (decisão do Felipe): `<temp>/axiordos-impressao-<pid>-<sequência>-<nome>.pdf` criado com
   `create_new`; antes de imprimir, apaga só os do programa com mais de 24 h (sem seguir ligação simbólica);
   `explorer.exe` no Windows (sem `cmd`, que interpreta `&`, `^`, `%`), `open` no macOS, `xdg-open` no Linux, com
   caminho absoluto. Aviso: "Imprima em tamanho real (100%), sem ajustar à página".
10. **Exportar é determinístico**: a data de hoje entra como parâmetro (`definir_hoje`), nunca lida do relógio no
    núcleo; os mesmos bytes para a mesma entrada (teste).
11. **100% = 96 dpi** (`PIXELS_POR_MM_A_100 = 96/25,4`): a folha aparece em tamanho real num monitor de 96 dpi; a tela
    pode escalar pelo fator do sistema.
12. **O4 do 6A**: `area_visivel` da prancha chegava em unidades do desenho (m) e era comparada com mm; agora
    `cruza` converte (`mm_por_unidade`). Teste que falhava antes: `area_visivel_em_mm_com_o_desenho_da_prancha_em_metros`.
13. **O1 do 6A**: `Aviso::ArquivoDeVersaoAnterior { arquivo, programa }` ao abrir arquivo cujo manifesto tem versão
    menor que a atual, sem mexer na `VERSAO_FORMATO`.
14. **O6 do 6A**: `centro_vista_para_ponto` (o `centro_vista` é o ponto já girado).

### Testes

- `editor/tests/prancha_sessao.rs` (14): A3 com planta 1:50 e elevação 1:25 (parede de 5000 mm = 100 mm e 200 mm de
  papel), PDF determinístico (um/vários, marcadas, data inválida, impressão), **cada operação = um passo** (desfaz e
  refaz todos), janela travada sem rastro, mouse (mover e redimensionar, um passo cada), clique sem arrastar não gasta
  desfazer, vista apagada com janela na folha, vista que sumiu, tabela ausente, tabelas da empresa (renomear leva as
  pranchas), entrar na vista, janela girada, desfazer pela sessão com a prancha aberta, zoom e espessuras.
- `editor/tests/prancha_edicao.rs` (4): comando na vista religa a cota e **um desfazer** desfaz comando e religação;
  comando no papel; PAREDE recusada; Esc e janela travada.
- Unitários em `editor::prancha::{janela,operacoes,tabelas,saida}` (incluindo `.ctb` mínimo, `.ctb` hostil e arquivo
  de tabelas estragado) e em `app::{tabelas_disco,saida_disco}` (12).

### Pendências (parte 2 e depois)

- **Tela Slint** da aba Prancha (lista de pranchas e vistas, painel de carimbo, painel de janela, janela de penas,
  diálogo de exportação) e a fiação no `main.rs`; chamar `tabelas_disco::carregar` ao abrir e `gravar_se_mudou` depois
  de cada edição; remover os `#[allow(dead_code)]` de `saida_disco` e `tabelas_disco` quando a tela os usar.
- **Renderização**: pintar `MontadaDaPrancha.exibicao` (com a tabela de penas e `espessura_na_tela_mm`) e o
  `QuadroDaPrancha` (alças, prévia do arrasto, janelas) no renderizador 2D.
- **[CONFERIR]** abrir o PDF impresso no Windows (`explorer.exe` abre no app padrão de PDF; não foi possível testar
  aqui) e a impressão em tamanho real numa impressora de verdade.
- **[CONFERIR com .ctb real do Felipe]** a importação pela janela de penas (os testes usam um `.ctb` mínimo sem
  compressão).
- Entrar numa janela **girada** é recusado; se o Felipe quiser desenhar em vista girada, é decisão nova.

## Etapa 6C, parte 2 (tela da aba Prancha)

### O que entrega

- **Aba Prancha** (`app/ui/prancha.slint`, global `PranchaUi`, fiação em `app/src/prancha_ui.rs` e `main.rs`): painel
  esquerdo (264 px) com a lista de pranchas, "+ Nova prancha" (nome e formato; o formato inicial é A3 paisagem), as vistas
  nomeadas (criar pelo seletor da aba Planta, renomear, escala, apagar, pôr na folha) e a vista selecionada; painel
  direito (320 px) com as abas Prancha (nome, número, formato, tabela de penas, Exportar PDF, Imprimir, Tabelas de penas,
  apagar), Janela (vista, tamanho, escala, travar, apagar, entrar na vista) e Carimbo (campos manuais editáveis; campos
  automáticos somente leitura).
- **Desenho da folha** pelo renderizador 2D (`vista3d::desenho2d`): folha, moldura, carimbo, janelas com a vista recortada,
  alças, prévia do arrasto, espessuras reais da tabela de penas com o botão "Espessuras" (desligado por padrão), 100% e
  "Ajustar à tela".
- **Teclado** pelo `teclado.rs` (`Foco::Prancha`, mesmas regras da Planta; `foco_da_aba`): a linha de comando vale no papel
  e dentro da vista (nesta, em mm do modelo, pela `TransformacaoDaVista`). Esc fecha primeiro o diálogo aberto; sem diálogo, vale
  a regra do núcleo (sai da vista, larga a ferramenta). Tudo se faz só com mouse ou só com teclado.
- **Tabelas de penas da empresa** (`tabelas_de_penas.json` em `XDG_CONFIG_HOME/AxiordosArq`): carregadas ao abrir,
  gravadas depois de cada edição (escrita atômica; arquivo inválido: tabelas prontas, aviso e cópia do arquivo). Janela
  de edição: criar, duplicar, renomear, apagar, editar pena por faixa de ACI, importar `.ctb` (rfd) com os avisos do leitor.
- **Exportar PDF**: escolher quais pranchas, um PDF só ou um por prancha, avisos conferidos antes de gravar (por exemplo, tabela
  de penas que não existe; a prancha sai com a padrão), rfd para o destino. **Imprimir**: gera o PDF temporário, abre no leitor do sistema e avisa
  "imprima em tamanho real (100%)".
- `#[allow(dead_code)]` de `saida_disco` e `tabelas_disco` removidos.
- Núcleo (`editor`): `extensao_da_vista`/`alargar_extensao` (a janela nova leva folga de 5 mm de papel em volta e 12 mm
  embaixo, onde ficam o título da vista e a linha "ESC. 1:n"), `entrar_na_vista` cancela o arrasto pendente, `rgb_do_aci`.

### Decisões

- Rodapé e paleta compartilhados com a Planta (`planta-*`), para a aba parecer do mesmo programa.
- Selecionar uma janela seleciona a vista dela na lista (e o contrário não move nada).
- Nome em branco é recusado; **nomes de vista repetidos são aceitos** (a vista é identificada pelo id, não pelo nome).
- Duplo clique = dois cliques em até 400 ms e 6 px (a Slint não entrega o contador de cliques). O primeiro clique de um
  duplo clique começa um arrasto; `entrar_na_vista` o cancela (bug achado nas capturas: a janela andava ao entrar).
- Os painéis e as mensagens espelham o estado no `BeforeRendering`; propriedade mudada ali só aparece no quadro seguinte,
  por isso `espelhar` devolve `bool` e o `main` pede outro redesenho.
- `.ctb` importado leva o nome do arquivo, a menos que se digite outro nome. Limite de 16 MiB por `.ctb`.
- Ganchos só de depuração (compilados fora do release), para os testes e as capturas: `AXIORDOS_TESTE_PDF`,
  `AXIORDOS_TESTE_PASTA_PDF`, `AXIORDOS_TESTE_CTB`, `AXIORDOS_TESTE_SEM_LEITOR`, `AXIORDOS_TESTE_ABA=prancha`,
  `AXIORDOS_TESTE_PRANCHA=montada|janela|dentro|penas|exportar|imprimir`, `AXIORDOS_TESTE_PRANCHA_PAINEL=n`,
  `AXIORDOS_TESTE_JANELA=LxA`.
- Capturas reais: Xvfb + lavapipe (`SLINT_WGPU_CPU=1`, `VK_ICD_FILENAMES=/opt/lavapipe/lvp_icd.json`), com eventos
  de mouse e teclado (xdotool, depois de `windowfocus`) e `HOME`/`XDG_CONFIG_HOME` limpos a cada rodada (sobra de
  recuperação e de tabelas muda o resultado).

### Testes

- `app::prancha_teste` (25): mesa simulada de mouse e teclado, com a A3 montada (planta 1:50 e elevação sul 1:25),
  seleção e arrasto, entrar e sair da vista, cota à mão com um desfazer, exportação (um PDF e um por prancha, sem
  sobrescrever), impressão, importação de `.ctb`, persistência das tabelas, duplo clique com a mão tremendo.
- `editor/tests/prancha_desenho2d.rs` ganhou a folga da janela nova e o arrasto cancelado ao entrar na vista.

### Pendências

- **[CONFERIR no Windows]** abrir o PDF no leitor padrão e imprimir em tamanho real numa impressora de verdade
  (a abertura do leitor não pôde ser exercitada no sandbox; os testes usam `AXIORDOS_TESTE_SEM_LEITOR`).
- **[CONFERIR com .ctb real do Felipe]** a importação (a captura e os testes usam um `.ctb` mínimo).
- Não há diálogo de impressão nativo: a impressão passa pelo leitor de PDF (decisão do briefing).
- O texto do carimbo não é cortado na célula: um título comprido ("Cozinha: planta e elevação") encosta na borda direita
  do campo Título no PDF. Vem do carimbo da etapa 6A; resolver com ajuste de altura/largura do texto.
- Entrar numa janela **girada** continua recusado (decisão da parte 1).

## Correções da revisão do PR 6C

Revisão independente: `cad2d-etapa6/6c/revisao-pr6c.md` (veredito "mesclar após correções"). Todas as correções abaixo têm
teste; o `.axarq` continua **v4** (nada novo no arquivo, nenhuma dependência nova).

| Achado | O que mudou | Teste |
|---|---|---|
| **I1** planta sem título nem escala | A montagem da prancha (`cad2d::prancha`, módulo `titulos`) escreve **embaixo de cada janela de vista** o nome que o usuário deu à vista (3,5 mm) e "ESC. 1:n" (2,5 mm), centrados, na faixa de 12 mm que a janela nova já reserva, camada `AX-TITULO-VISTA`. Vale para planta, elevação, corte e detalhe. Nome comprido diminui até 55% e termina em `...`; janela com menos de 12 mm de altura leva uma linha só; com menos de 5 mm, nada; janela indisponível, desligada ou fora da área visível não leva. O título genérico do gerador das verticais ("ELEVAÇÃO" / "ESC. 1:n") fica **desligado na prancha** (`ParametrosVista::titulo`, `true` por padrão, `false` em `gerar_vista`): não duplica, e fora da prancha o gerador escreve como antes | `cad2d/tests/prancha_titulos.rs` (8): nome e escala da planta e da elevação dentro da faixa e centrados, "ESC. 1:50" e "ESC. 1:25" uma vez cada com o carimbo em "Indicadas", sem "ELEVAÇÃO" na prancha e com ele fora dela, opção desligada, nome comprido, janela baixa, indisponível |
| **I2** "File exists" ao imprimir | `gravar_temporario` tenta `-2`, `-3`... (até 1000) quando o nome existe, sempre com `create_new`; o nome continua com o prefixo e o `.pdf` do programa, então a limpeza dos antigos também apaga os numerados | `saida_disco`: duas sessões com a mesma prancha imprimem as duas, ligação simbólica no nome não é seguida |
| **M1** trocar o formato com janela fora | `mudar_formato` traz as janelas **destravadas** para dentro da folha nova (o centro anda o mínimo, o tamanho não muda), **no mesmo passo** do desfazer, e devolve o aviso para a tela ("N janela(s) foram trazidas…"; "A(s) janela(s) travada(s) … ficaram fora"). Nenhuma janela se perde. Além disso a montagem avisa de **toda** janela que passa da borda da folha (`JanelaForaDaFolha`), cobrindo a travada | `editor/tests/prancha_revisao_6c.rs`, `cad2d/tests/prancha_titulos.rs` |
| **M2** renomear tabela e desfazer | Em projeto **somente leitura** a renomeação é recusada antes de mexer em qualquer coisa. O desfazer/refazer do passo "Renomear tabela de penas" **leva a tabela junto**: a sessão lembra as renomeações que mudaram pranchas e, quando o estado das pranchas muda (desfazer, refazer), renomeia a tabela de volta/adiante, olhando só o estado. Assim a prancha nunca aponta para uma tabela que não existe. A tela avisa que pranchas de **outros projetos** com o nome antigo passam a usar a padrão | idem (desfazer e refazer; somente leitura) |
| **M3** teste abria o leitor de PDF | `imprimir_com` recebe o executor (`&dyn Fn(&ComandoDeAbrir)`); o teste usa um executor falso que só guarda o comando, em pasta própria apagada no fim. O modo `AXIORDOS_TESTE_SEM_LEITOR` passou a usar o mesmo caminho (com limpeza) e um executor que não faz nada; os roteiros de captura mudam `TMPDIR` para uma pasta própria e a apagam | `saida_disco` |
| **M4** "100%" em tela com escala do sistema | `EstadoDaPrancha::definir_fator_da_tela` (chamado a cada quadro com o `scale_factor`); `zoom_100` e o rótulo do zoom usam 96 dpi **lógicos** x fator, em pixels físicos. A 150% a folha a "100%" tem 150% de pixels físicos | `cem_por_cento_usa_pixels_logicos_vezes_o_fator_da_tela` |
| **M5** prancha sem desenho | `Sessao::com_projeto` dá o desenho às pranchas que vieram sem, **na abertura, fora do histórico**; abrir a aba não grava passo e não marca "alterado". Em `sincronizar`, se o desenho do alvo `Papel` some (desfazer pela barra), o alvo é refeito; sem desenho, a prancha é largada com a mensagem "A prancha ficou sem desenho…" (nunca fica apontando para o que não existe). `ativar` ainda cria o desenho se faltar (rede de segurança) | idem |
| **M6** duas instâncias apagam as tabelas | **Escolhi mesclar na gravação** em vez de gravar só o alterado e sem trava de instância única: antes de gravar relê o arquivo e junta o que **esta instância mudou** desde que leu ou gravou (tabelas novas/editadas entram no lugar da de mesmo nome; as apagadas e as renomeadas saem) com o que o arquivo tem agora; as da outra instância ficam. Depois de gravar, o resultado vale também na memória. Arquivo que não se aproveita: valem as desta instância. Se a gravação falha, nada se perde (a marca de alterado volta e a mesclagem se repete). Limite: as duas mexerem na **mesma** tabela, a última a gravar vence | `GerenciadorDeTabelas::tomar_para_gravar_mesclando`; `duas_instancias_*` (editor, `tabelas_disco`, `prancha_teste`) |
| **M7** `.ctb` pela tela | `ler_arquivo_do_ctb`: só arquivo regular (pasta, FIFO e `/dev/zero` recusados antes de abrir, e conferido de novo com o arquivo aberto), leitura com `take(16 MiB + 1)` | `ctb_so_de_arquivo_regular_e_com_limite_de_leitura` |
| **M8** doc trocada | `versao_do_manifesto` foi para cima da documentação de `ler_cabeca_do_manifesto`; cada função tem a sua | só comentário (sem teste) |
| **O1** zumbi | `iniciar` guarda o `Child` numa thread pequena que faz `wait()`; `executar` usa `iniciar` | `o_processo_filho_e_recolhido_e_nao_vira_zumbi` (some do `/proc`) |
| **O2** temporário da gravação atômica | `criar_sem_sobrescrever` (`create_new`, nome `.<pid>.<sequência>.<k>.tmp`, próximo número se existe, teto de 1000); vale também para o PDF exportado | `temporario_da_gravacao_nao_segue_ligacao_simbolica_e_tem_nome_unico`, `criar_sem_sobrescrever_tem_teto_de_tentativas` |
| **O5** "Planta: digite um comando" | A linha de comando da aba Prancha diz "Prancha:" e, dentro de uma janela, "Vista «nome»:"; a aba Planta continua com "Planta:" | `a_linha_de_comando_da_prancha_diz_prancha_e_depois_vista_com_o_nome` |
| **O6** gravação de tabelas que falhou | Nova tentativa a cada tique da janela (no máximo uma vez a cada 5 s depois de uma falha) e **ao fechar** o programa (tenta já); só avisa quando consegue | `gravacao_de_tabelas_que_falhou_e_tentada_de_novo_sem_nova_edicao_e_ao_fechar` |

### O4: bordas das janelas no PDF (decisão pendente de confirmação do Felipe)

As bordas das janelas **não saem mais no PDF nem na impressão** e continuam aparecendo na tela (como a viewport numa camada
que não imprime, o `Defpoints` do AutoCAD). A montagem tem `OpcoesDaPrancha::bordas_das_janelas` (`true` na tela, `false`
em `saida.rs`, que serve o PDF e a impressão) e tira as primitivas da entidade janela e do contorno que a recorta. Foi feito
na montagem, e não por `Camada::imprime`, porque o PDF não lê esse campo da camada. **Falta o Felipe confirmar** que é
assim que ele quer (a alternativa é "imprimir a borda" como opção por janela ou por prancha, desligada por padrão); voltar
atrás é trocar uma linha em `saida.rs`.
Teste: `cad2d/tests/prancha_titulos.rs` (a borda aparece na tela e some no papel, o resto fica igual) e
`o_pdf_e_a_impressao_saem_sem_a_borda_das_janelas_e_com_o_nome_da_vista` (`editor`).

### O3: `explorer.exe` e caminhos com vírgula

**[CONFERIR no Windows]** O `explorer.exe` trata a vírgula como separador de opções (`/select,`); com a pasta temporária de um
usuário "Silva, J" o PDF pode não abrir. Nada mudou no código. Testar com uma pasta temporária com espaço, vírgula e acento;
se falhar, a alternativa sem dependência é `rundll32.exe url.dll,FileProtocolHandler <caminho>`.

### Ouros

Nenhum ouro mudou: `tests/ouro_pdf/prancha_ouro.pdf` é uma prancha montada à mão (não passa pelo gerador de vistas nem pela
montagem de janelas de vista), e os testes das vistas verticais usam o gerador com `titulo: true` (o padrão). Os testes que
medem a prancha (`prancha_aceite`, `prancha_hostil`, `saida_pdf_aceite`) continuam iguais: o título entra numa camada nova
(`AX-TITULO-VISTA`) e fora do recorte das janelas, então as caixas das camadas que eles medem não mudam. O que mudou de
conteúdo foi o PDF de exemplo e a captura 01 (regeneradas).

### Capturas e PDF regenerados

`telas/01-prancha-a3-planta-e-elevacao.png` e `pdf/prancha-a3-cozinha.pdf`, do programa de verdade (Xvfb :99, lavapipe,
`SLINT_WGPU_CPU=1`, `HOME`, `XDG_CONFIG_HOME` e `TMPDIR` limpos). Conferido por fora (`pdftotext`, `pdftoppm`): "Planta baixa /
ESC. 1:50" e "Elevação Sul / ESC. 1:25" embaixo das janelas, carimbo em "Indicadas", sem bordas de janela. As capturas 02 a 07
**não** foram refeitas: ainda mostram a linha "Planta: digite um comando…" e a faixa vazia de antes.

## Etapa 6D, parte 1 (DXF da prancha e carimbo da empresa por DXF, sem tela)

Briefing: `/mnt/project-files/cad2d-etapa6/6d/briefing-6d.md`. A parte 2 (tela) não entra aqui. Sem push, sem PR, sem
dependência nova no Cargo (o `ezdxf` é só ferramenta de teste fora do Cargo) e **sem subir a versão do `.axarq`** (continua a 6).

### O que entrega

- **`cad2d::saida::dxf`** (`mod.rs`, `fusao.rs`, `folha.rs`): `gerar_dxf_das_pranchas(projeto, pranchas, opcoes)` devolve os
  bytes, os layouts e os avisos; `montar_documento_das_pranchas` devolve o `Documento2D` composto (o gravador de DXF que já
  existe o grava). Sem `std::fs`: compila para `wasm32`. Cada prancha é um layout; cada vista distinta entra **uma vez** no
  espaço do modelo, numa vaga própria (lado a lado, na ordem das pranchas e das janelas); a janela (VIEWPORT) aponta para a vaga.
- **Bit de trava da janela** (pendência do 6A): o grupo 90 do VIEWPORT, bit 16384, é gravado e lido (`Janela::travada`); o
  arquivo que já tinha janela travada no AutoCAD volta travado, byte a byte.
- **Carimbo em bloco no DXF**: `AX-CARIMBO-PADRAO` (ATTDEF por campo, da mesma geometria do carimbo do PDF) e o INSERT com os
  ATTRIB preenchidos (data de hoje por parâmetro); o carimbo de bloco da empresa sai como INSERT do bloco dela, com as
  dependências.
- **`cad2d::prancha::importar`** (B1 a B4 e B6): `importar_carimbo_dxf(bytes, opcoes) -> Result<CarimboImportado, ErroDoCarimbo>`:
  blocos nomeados com ATTDEF, arquivo de WBLOCK (modelo = bloco, base = `$INSBASE`, nome do arquivo), unidades, dependências
  (blocos aninhados, camadas, tipos de linha, estilos de texto), casamento das etiquetas, hostis.
- **`cad2d::prancha::incorporar`**: `incorporar_carimbo(documento, pacote)` põe o bloco e as dependências na tabela de blocos do
  desenho (renomeando em conflito) e as tabelas que faltam.
- **`editor::prancha`** (B5): `aplicar_carimbo_importado` (uma prancha ou todas, **um passo do desfazer**),
  `voltar_ao_carimbo_padrao`, `gerar_dxfs` (mesmo pedido do PDF: quais, um arquivo ou um por prancha, data de hoje) e
  `EstadoDaPrancha::exportar_dxf`; `OrigemDoAviso::Dxf`.
- **DXF de exemplo** em `/mnt/project-files/cad2d-etapa6/6d/dxf/` (gerados por `saida_dxf_carimbo::gravar_amostras`, auditados com
  o `ezdxf` sem erro): `a3-planta-elevacao-carimbo-padrao.dxf`, `a3-planta-elevacao-carimbo-importado.dxf`,
  `carimbo-empresa-bloco-mm.dxf`, `carimbo-empresa-wblock-polegadas.dxf`.

### Decisões

**A. DXF da prancha**

- **Documento composto + gravador existente** (em vez de um gravador novo): o que já era lido e gravado (blocos, cotas,
  VIEWPORT, ATTDEF/ATTRIB) continua valendo, e o byte a byte é o do gravador. O `Folha.grupos` só emite os grupos que a lista
  tem; por isso o layout leva a lista completa (papel, unidades, escala de plotagem 1:1) e o gravador não cai no layout padrão 420x297.
- **Vaga**: folga entre vagas = `max(2000 mm, 20% da maior largura)`, e cresce até a janela de uma vista **não enxergar a vizinha**
  (teto de 1 000 000 mm, com aviso). Sem esse crescimento uma janela maior que a vista mostrava um pedaço da vista do lado
  (teste `a_janela_maior_que_a_vista_nao_enxerga_a_vizinha_no_modelo`). A mesma vista em duas pranchas é uma cópia no modelo.
- **Transformação da janela** (a medida no AutoCAD, cad17): `papel = centro + s·(R(giro)·(P − alvo) − centro_vista)`, com `s = 1/denominador`
  da **vista** (a `altura_vista` da janela é ignorada, como na exibição). A vaga entra como `centro_vista' = centro_vista + R(giro)·o` e
  `altura_vista' = altura da janela x denominador`. O teste do aceite mede 100 mm (1:50) e 200 mm (1:25) numa parede de 5000 mm, pelo
  nosso leitor (reexibindo) **e** pelo ezdxf (`razao` = `view_height / height` = denominador).
- **Estilo de cota por escala** (`AX-COTA-1-50`, `AX-COTA-1-25`) e **um `*D` por cota** (o bloco do desenho da cota tem coordenada
  absoluta; é copiado para cada cota e deslocado junto com ela). `Id` de entidade repetido entre vistas do mesmo tipo é trocado (o
  gravador usa o `Id` como identidade do handle) e as referências por `Id` acompanham.
- **Tracejado**: composto com `$LTSCALE` = 1 e `$PSLTSCALE` = 1 (o gravador agora escreve `$PSLTSCALE 1` em **todo** DXF; o
  padrão do AutoCAD já é 1). Cada vista tinha `LTSCALE` = denominador (os tipos de linha vêm em mm de papel): com PSLTSCALE 1 o
  traço mede os mesmos mm de papel do PDF. Para o desenho da prancha em modelo (janela sem vista) a escala de tipo de cada
  entidade leva `LTSCALE x escala da janela`.
- **Layout**: nome `número - nome` sem `<>/\":;?*|=,` e crase, único (sem diferença de caixa) e até 255; papel em mm; nome do papel e
  impressora vazios (o AutoCAD pede o dispositivo ao plotar).
- **Janelas** na camada `AX-JANELA`, que **não imprime** (como a borda no PDF). Vista apagada ou indisponível: janela **desligada**
  mais aviso. A janela 1 do layout, como o gravador já fazia.
- **Carimbo padrão**: o texto que encolhe ou é cortado com "..." no PDF sai **assim** no atributo (o valor do ATTRIB já é o
  cortado). Em área mais estreita que 175 mm o bloco entra com escala uniforme `largura/175` (o PDF também reduz).
- **Desenho da prancha que não está em mm não é exportado** (aviso): o papel do layout é em mm e converter o desenho livre é
  outra decisão. Pendência.
- **Determinismo**: mesmos bytes para a mesma entrada, duas vezes e em processos diferentes (ouro `tests/ouro_dxf/prancha_ouro.dxf`,
  A4 paisagem, uma vista 1:50 com **uma** parede: os `Id` dos objetos do projeto são sorteados a cada execução, e com mais de uma
  entidade a ordem em que a vista as gera pode mudar de uma execução para outra; o ouro não pode depender disso). Regrave com
  `CAD2D_REGRAVAR_OURO=1 cargo test -p cad2d --test saida_dxf_ouro` e registre o motivo aqui.
- **Mesmo pedido do PDF** em `gerar_dxfs` (`Quais`, `ComoSai`, `PedidoDeExportacao`): `ComoSai::UmPdf` quer dizer "um arquivo só".
  O DXF não usa tabela de penas.

**B. Carimbo da empresa por DXF**

- **Candidatos**: bloco nomeado (não anônimo, não vazio, não `*Model_Space`/`*Paper_Space`; XREF o leitor já descarta) com ATTDEF. Se o
  espaço do modelo tem ATTDEF é o arquivo de WBLOCK: um candidato com o nome do arquivo (limpo), base = `$INSBASE`. Sem ATTDEF em
  lugar nenhum o arquivo é aceito com o aviso "carimbo sem campos" (o modelo, se tem desenho, e os blocos nomeados, até 50).
- **Unidade**: lida do cabeçalho do bytes (o documento lido não diferencia "sem `$INSUNITS`" de mm): pol 25,4; pé 304,8; cm 10; m 1000;
  jarda 914,4; dm 100. Sem unidade ou unidade sem sentido para carimbo (km, mícron...): mm **com aviso**. A conversão escala a
  geometria, a base, os ATTDEF (posição e altura), as larguras de polilinha, os padrões dos tipos de linha e a altura dos estilos de
  texto; a escala da inserção não muda (o bloco que ela insere também foi escalado). Cota e janela dentro do carimbo, e as entidades
  "guardadas" (ELLIPSE, SPLINE...) quando a unidade não é mm, ficam de fora com aviso.
- **Dependências**: blocos aninhados com **teto de 8 níveis** e corte do INSERT que fecha ciclo (aviso); bloco que não existe: a
  inserção sai com aviso. Dependências vêm primeiro na lista (cada bloco depois dos que ele insere). Camadas, tipos de linha e
  estilos de texto **usados** vêm do arquivo (a camada `0` e o estilo `Standard` já existem no desenho).
- **Etiquetas**: chave = maiúsculas, sem acento, só letras e números (`NOME_PROJETO`, `Nome do Projeto` e `nome-projeto` dão a mesma).
  Casa com `CampoAutomatico::etiqueta` e com a lista curta `APELIDOS_DAS_ETIQUETAS` (OBRA, NOME_PROJETO, NOME_DA_OBRA ->
  PROJETO; PROPRIETARIO, CONTRATANTE, NOME_CLIENTE -> CLIENTE; LOCAL, LOCALIZACAO, ENDERECO_OBRA -> ENDERECO; RESP_TECNICO,
  RESPONSAVEL_TECNICO, AUTOR -> RESPONSAVEL; DT, DATA_EMISSAO, EMISSAO -> DATA; ESC, ESCALAS -> ESCALA; PRANCHA, FOLHAS -> FOLHA;
  REV -> REVISAO; CONTEUDO, ASSUNTO -> TITULO). **Ambíguas ficam à mão** de propósito (DESCRICAO, DESENHO, PROJETISTA, RT, FASE).
  Um teste garante que a lista não repete chave nem colide com a etiqueta de outro campo.
- **Sem mudar o formato**: ao aplicar, `PacoteDoCarimbo::com_destinos` **reescreve** a etiqueta do ATTDEF para a do campo automático
  escolhido; as livres ficam com a etiqueta de origem (vazia vira `CAMPO_n`; a que coincidiria com a de um automático ganha
  `_A_MAO`, senão receberia o valor do automático; cortada em 64 caracteres). Duas etiquetas para o mesmo automático: as duas
  recebem o valor. O casamento é **por definição** (posição no bloco), não por nome: etiqueta repetida pode ir para destinos diferentes.
- **Aplicar** = uma transação do `Mundo` (um passo, nome "Aplicar carimbo"): `garantir_desenho_da_prancha`, `incorporar_carimbo`,
  `carimbo.modelo = Bloco { nome }`. Para "todas as pranchas" é **um** passo; cada desenho ganha `Id` de entidade próprios. Recusa
  (prancha sumida, destinos que não conferem) não deixa rastro. **Em conflito**: bloco de mesmo nome e **mesmo conteúdo** é
  reaproveitado (aplicar duas vezes não duplica); de conteúdo diferente, o novo ganha `NOME_2` e as inserções dele apontam para os
  nomes novos; camada, tipo de linha e estilo de texto de mesmo nome: vale o do desenho, com aviso se a definição difere.
- **Voltar ao padrão** é um passo, só nas pranchas que usam bloco (sem nada a fazer: recusa, sem passo vazio no histórico). O bloco
  **fica** na tabela do desenho (ver pendências).
- **`.axarq`**: nada novo. `ModeloDoCarimbo::Bloco { nome }` e os blocos do desenho já existiam na v6 (`VERSAO_FORMATO` = 6, teste em
  `arquivo/tests/carimbo_de_bloco.rs` com um bloco montado à mão, pelas entradas do pacote e pelo arquivo).
- **Hostis (B6)**: binário, vazio, truncado, lixo: erro em português (`ErroDoCarimbo::Dxf`); arquivo acima de 32 MiB ou de 400 mil
  entidades; carimbo (com os blocos) acima de 50 mil entidades; **aninhamento que multiplica** (30 x 30 x 30 x 30 inserções) passa de
  200 mil entidades expandidas e o candidato é recusado; número que o leitor recusa (`1e999`): a entidade é pulada (modo de recuperação)
  com aviso; número que fica infinito depois da conversão ou medida acima de 10 000 m: candidato recusado; carimbo de 100 m: aceito com
  aviso "não cabe nem numa folha A0"; mais de 200 ATTDEF: recusado; texto em Windows-1252 chega certo (etiqueta `ENDEREÇO` casa
  com `ENDERECO`).

### Medida: A0 com 500 paredes e 5 000 móveis (release, esta máquina)

`cargo test -p cad2d --release --test saida_dxf_tempo -- --ignored --nocapture` (125 salas, planta 1:200, duas janelas da mesma vista):

| Etapa | Tempo |
| --- | --- |
| Gerar o DXF inteiro (montar o composto + gravar) | **8,0 a 10,7 s** (três rodadas) |
| dessas, montar o documento composto (gera a vista, funde, desloca) | 2,7 a 3,9 s |
| Ler de volta com o nosso leitor | 1,0 a 1,6 s |
| Tamanho | 39 MiB (28 001 entidades no modelo; **11 500 cotas**, cada uma com o `*D` próprio: ~20 MiB só de `BLOCKS`) |
| Para comparar: PDF da mesma prancha, montagem fria | 1,4 s |

(Depois da revisão do PR 6D o tempo caiu para 2,2 a 2,8 s: ver "Correções da revisão do PR 6D".) O custo é da gravação das 11 500 cotas (um bloco por cota, como o AutoCAD faz). Não é gargalo para uma exportação, mas a tela deve
mostrar "gerando" e não travar (parte 2). O teste pequeno (10 salas) roda sempre; o grande é `--ignored` (teto folgado de 120 s).

### Testes

Verificação final (`cargo test --workspace --no-fail-fast`, com Xvfb e lavapipe para o `app`): **4 703 testes passam, 0 falham,
48 ignorados** (os `--ignored` pesados, entre eles o A0 do DXF e `gravar_amostras`; contam com os testes de documentação). Os novos desta
parte são **64 testes** mais 2 `--ignored`:

| Arquivo | Testes | O que confere |
| --- | --- | --- |
| `cad2d/tests/dxf_janela_travada.rs` | 4 | bit 16384 gravado e lido, destravar, ida e volta byte a byte, `$PSLTSCALE` |
| `cad2d/tests/saida_dxf_aceite.rs` | 4 | A3 com planta 1:50 e elevação 1:25: nosso leitor (layout, janelas, escala; 100 mm e 200 mm), determinismo, **ezdxf** (audit sem erro, `view_height/height` = denominador, segmento de 5 000 mm = 100/200 mm no papel, atributos do carimbo) |
| `cad2d/tests/saida_dxf_casos.rs` | 14 | mesma vista em duas pranchas = uma cópia, ordem pedida, vista/alvo apagado, trava, janela sem vista, folga entre vagas, estilo de cota por escala, nomes de layout, desenho sem mm, folha gigante |
| `cad2d/tests/saida_dxf_ouro.rs` | 1 | ouro byte a byte (`tests/ouro_dxf/prancha_ouro.dxf`) |
| `cad2d/tests/saida_dxf_tempo.rs` | 1 (+1 `--ignored`) | A0 pequeno sempre; o de 500 paredes e 5 000 móveis em release |
| `cad2d/tests/carimbo_importar.rs` | 25 | blocos e WBLOCK, pol/cm/m/pé, sem unidade, dependências, ciclo, aninhamento que multiplica, casamento das etiquetas e apelidos, reescrita, hostis (binário, vazio, truncado, lixo, gigante, número infinito, unidade absurda, 100 m, Windows-1252), incorporar em conflito |
| `cad2d/tests/saida_dxf_carimbo.rs` | 3 (+1 `--ignored`) | carimbo importado (bloco em mm e WBLOCK em polegadas) aplicado e **exportado de volta**: nosso leitor e ezdxf |
| `editor/tests/prancha_carimbo_importado.rs` | 8 | aplicar, desfazer/refazer, todas as pranchas num passo, voltar ao padrão, recusa sem rastro, escolha do usuário, `gerar_dxfs` |
| `arquivo/tests/carimbo_de_bloco.rs` | 4 | `.axarq` v6 ida e volta com carimbo de bloco, sem subir a versão |

`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` e `cargo build -p cad2d --target wasm32-unknown-unknown`
passam. O ezdxf 1.4.5 roda os testes do DXF se o `python3` o tem (sem ele, os testes avisam e pulam só essa parte).

### Pendências

- **Parte 2 (tela)** (feita, ver "Etapa 6D, parte 2"): botão "Exportar DXF", janela de importar carimbo (bloco, tabela tag -> campo, escopo, "guardar como carimbo da
  empresa"), carimbo da empresa na configuração (`<config>/AxiordosArq/`, gravação atômica; o `PacoteDoCarimbo::em_documento` mais o
  gravador de DXF já dão o arquivo, e `importar_carimbo_dxf` o lê de volta com as etiquetas certas, testado), capturas.
- **Blocos soltos**: "voltar ao padrão" deixa o bloco da empresa (e as dependências) na tabela de blocos do desenho; o próximo
  "aplicar" o reaproveita. Não existe ainda limpeza de blocos sem uso.
- **Desenho da prancha que não está em mm** não sai no DXF (aviso).
- **Nossa exibição não implementa `$PSLTSCALE`** (o AutoCAD sim): lendo de volta o DXF da prancha com o nosso leitor, o tracejado das
  linhas do modelo aparece na escala da janela. A conta do tracejado foi verificada na geração; ver o [CONFERIR] 5.
- **Atributos**: o leitor lê o ATTDEF como texto de **uma linha**; o atributo de várias linhas (AutoCAD 2007 em diante) **não foi
  exercitado** (nenhum arquivo de exemplo o tem). ATTDEF dentro de bloco aninhado não vira campo do carimbo (só os do bloco escolhido).
  Os bits "invisível" e "constante" do ATTDEF são mantidos mas não tratados à parte: um ATTDEF constante com etiqueta casada
  recebe o valor automático.
- **Camada e estilo com o mesmo nome do desenho** valem o do desenho (aviso). Um carimbo que dependa de outra fonte para o estilo
  `Standard` (que não é importado) sai com a fonte do desenho.
- Ambiente: foi preciso `rustup target add wasm32-unknown-unknown` na máquina (toolchain, não é dependência do Cargo).

### [CONFERIR no AutoCAD] (para o Felipe)

1. Abrir `a3-planta-elevacao-carimbo-padrao.dxf` e `...-carimbo-importado.dxf`: sem pedido de reparo (`AUDIT` sem erro), a aba
   "1 - Planta e elevação" com o papel A3 certo, as duas janelas mostrando planta e elevação, e a parede de 5000 mm medindo **100 mm**
   (planta) e **200 mm** (elevação) com a régua no papel.
2. As **janelas não imprimem** (camada `AX-JANELA`, plot off) e o PDF plotado do layout confere com o PDF do programa (traço, cotas e texto).
3. **Tracejado**: um tipo de linha tracejado do modelo sai com o mesmo comprimento de traço, em mm de papel, nas duas escalas (`PSLTSCALE` 1).
4. **Cotas**: medem o valor certo em 1:50 e em 1:25 (estilos `AX-COTA-1-50` e `AX-COTA-1-25`), sem "desassociar" ao abrir.
5. `ATTEDIT` no carimbo: mostra as etiquetas (PROJETO, CLIENTE, DATA, FOLHA...) com os valores; o valor que o programa **encolheu ou cortou
   com "..."** aparece cortado (o texto do atributo é o cortado).
6. **Janela travada** (bit 16384): depois de `MSPACE`, `ZOOM` e `PAN` na janela travada não mudam a vista.
7. Janela de **vista apagada** sai desligada, sem erro.
8. Carimbo da empresa (`carimbo-empresa-*.dxf`): abrir direto (o bloco `CARIMBO-EMPRESA` e o `LOGO`), e o INSERT do carimbo importado no
   layout com `ATTEDIT` listando as etiquetas reescritas (`PROJETO`, `CLIENTE`, `RESPONSAVEL`, `TITULO`, `FOLHA`...) e `DESENHISTA` (à mão).
9. **Nome e papel do layout**: o AutoCAD pede o dispositivo de plotagem (nome do papel e impressora vazios no arquivo).
10. **Carimbo em área estreita** (escala uniforme `largura/175`): conferir que fica legível.
11. **Acentos** (ANSI_1252): `Elevação`, `Responsável`, `Endereço` nos nomes de layout, atributos e textos.

## Etapa 6D, parte 2 (tela: Exportar DXF, importar carimbo e carimbo da empresa)

Briefing: seção C de `/mnt/project-files/cad2d-etapa6/6d/briefing-6d.md`. Continua sem push, sem PR, sem dependência nova no Cargo
(o `app` **não** passou a depender do `cad2d`: os tipos da importação chegam pelo `editor`) e **sem subir a versão do `.axarq`**.

### O que entrega

- **Botão "Exportar DXF…"** na aba Prancha (ao lado de "Exportar PDF…"): o **mesmo diálogo** do PDF (todas ou marcadas, um arquivo
  ou um por prancha, avisos **antes** de gravar, `rfd`), com os textos do DXF ("uma folha por prancha", "layout(s)") e `Gravar…` em
  `.dxf`. A gravação reaproveita `saida_disco` (atômica; na pasta, sem sobrescrever: `nome (2).dxf`).
- **Janela "Importar carimbo (DXF)"** (painel Carimbo, botão "Importar carimbo (DXF)…"): escolha do arquivo, **bloco** (lista, se o
  arquivo tem mais de um), tabela **etiqueta no arquivo / valor padrão / "vai para"** (campo automático ou "Preenchido à mão"; cada
  linha mostra a nota "casada pelo apelido", "etiqueta vazia" ou "etiqueta repetida"), avisos do importador, **onde aplicar** (só esta
  prancha / todas) e a caixa **"Guardar como carimbo da empresa"**. Aplicar é um passo do desfazer (`aplicar_carimbo_importado`).
- **Painel do carimbo**: no topo, o carimbo que a prancha usa e o da empresa, "Importar carimbo (DXF)…", "Voltar ao carimbo padrão"
  (esta prancha / todas as pranchas; um passo) e "Esquecer o carimbo da empresa". Com carimbo de bloco, o painel mostra os campos
  automáticos **que o bloco tem** e os **campos livres do bloco** (os ATTDEF que não são automáticos, como `DESENHISTA`), vazios e
  editáveis (antes só aparecia o campo que já tinha valor).
- **Carimbo da empresa** (`editor::prancha::carimbo_empresa` + `app/src/carimbo_disco.rs`): DXF + JSON em `<config>/AxiordosArq/`
  (`carimbo_da_empresa.dxf` e `.json`), lido ao abrir o programa e ao trocar de projeto, usado por toda **prancha nova** (a prancha
  nasce com o bloco, num passo só do desfazer). O que já existe não muda.
- **Capturas reais** (Xvfb + lavapipe) em `/mnt/project-files/cad2d-etapa6/6d/telas/`, com os carimbos de exemplo do Felipe
  (`carimbo-empresa-bloco-mm.dxf` e `carimbo-empresa-wblock-polegadas.dxf`): ver a lista no fim.

### Decisões

- **Carimbo da empresa = dois arquivos** (`.dxf` + `.json`), não um: o DXF é ANSI_1252 e o JSON, UTF-8; juntar pediria base 64 sem ganho.
  O JSON leva o nome do bloco, o **casamento de cada etiqueta** (`@mao` ou a etiqueta do campo automático), o tamanho e o **SHA-256 do
  DXF**. Gravação: DXF primeiro, JSON por último (cada um atômico, `gravar_atomico`); uma gravação que parou entre os dois deixa um par
  que a leitura **recusa** (o hash não bate), nunca um carimbo pela metade. Tirar o carimbo apaga o JSON e depois o DXF.
  O casamento vai no JSON (e não só nas etiquetas reescritas do DXF) porque um campo deixado "à mão" cuja etiqueta é apelido (`OBRA`)
  voltaria a casar sozinho com PROJETO se só o DXF fosse lido (teste `campo_a_mao_com_etiqueta_de_apelido...`).
- **Estragado vira aviso e cai no padrão** (como as tabelas): JSON que não é JSON, de outra versão, grande demais, DXF que não confere,
  só um dos dois arquivos, bloco que sumiu, número de campos diferente, DXF que o leitor recusa, arquivo que é pasta ou passa de 32 MiB:
  aviso em português na faixa e **cópia** (`carimbo_da_empresa.estragado.json` e `.dxf`) ao lado antes de a próxima gravação substituir.
  As pranchas novas usam o padrão Axiordos. A leitura nunca falha nem dá pânico.
- **Duas instâncias do programa**: vale a última gravação (o carimbo é **um** por usuário; não há lista para juntar como nas tabelas).
- **Falha ao gravar**: o carimbo **é aplicado** mesmo assim, a mensagem diz que não gravou, a marca de "por gravar" fica e o tique do
  programa tenta de novo (a cada 5 s e ao fechar), como as tabelas.
- **Guardar só vale se a aplicação deu certo** (recusa não deixa carimbo da empresa nem passo no histórico). "Guardar" guarda o carimbo
  **como aplicado** (etiquetas reescritas conforme a tabela da janela), então a prancha nova nasce igual à que a pessoa conferiu.
- **Prancha nova com carimbo da empresa** (`criar_prancha_com_carimbo`): a prancha, o desenho dela e o bloco entram na **mesma
  transação** ("Nova prancha"); desfazer tira tudo. Sem carimbo da empresa, nada muda.
- **Exportar DXF numa thread**: o DXF de uma prancha grande leva segundos (parte 1: 8 a 10 s no A0 de 500 paredes e 5 mil móveis, em
  release). O botão "Conferir" do DXF copia o projeto, gera numa thread (`TrabalhoDoDxf`) e a thread acorda a janela pelo laço de
  eventos (`dxf-pronto`); a tela mostra "Gerando o DXF…" e "Conferir" fica desligado. O PDF continua síncrono (1,4 s no mesmo caso).
  **Cada mudança no diálogo** (marcar, "como sai", fechar, abrir outro) muda o número do pedido: a resposta de um pedido velho é
  **ignorada**. Pânico na thread vira erro em português (`catch_unwind`), então o diálogo nunca fica em "Gerando…" para sempre.
- **Sem prévia gráfica do carimbo** na janela de importar: a janela mostra tamanho, quantidade de campos, avisos e a tabela. Prévia
  exigiria desenhar um bloco fora de uma prancha (renderizador 2D por janela); fica como pendência.
- **"Voltar ao carimbo padrão"** age na prancha aberta ou em todas (dois botões); o bloco fica na tabela de blocos do desenho
  (parte 1). O botão da prancha aberta fica desligado se ela já usa o padrão; "todas" sem nada a fazer recusa com mensagem, sem passo.
- **Etiqueta que o painel mostra**: dos 9 campos automáticos só os que o bloco tem (um ATTDEF com a etiqueta deles); os livres vêm do
  bloco, na ordem dele, sem repetir; depois, o que já estava preenchido e o bloco não tem (sobra de outro carimbo).
- **Ganchos só de depuração** novos: `AXIORDOS_TESTE_DXF`, `AXIORDOS_TESTE_PASTA_DXF`, `AXIORDOS_TESTE_CARIMBO_DXF`, e os cenários
  `AXIORDOS_TESTE_PRANCHA=exportar-dxf|carimbo-importar|carimbo-empresa|carimbo-empresa-zoom`.
- **Ambiente** (não é dependência do Cargo): as capturas pediram o pacote do sistema `libxkbcommon-x11-0` nesta máquina (`apt-get install`).

### Testes

`cargo test --workspace --no-fail-fast` (Xvfb + lavapipe), **depois da última mudança de código**: **4 734 testes passam, 0 falham,
48 ignorados** (4 703 antes desta parte: **+31**).

| Arquivo | Testes | O que confere |
| --- | --- | --- |
| `editor/tests/prancha_carimbo_empresa.rs` | 10 | ida e volta DXF + JSON; campo à mão com etiqueta de apelido; par que não confere (JSON estragado, vazio, de outra versão, gigante; DXF com um byte a mais, trocado, truncado, vazio; destino ruim; bloco que sumiu; campos a mais); `carregar` nunca falha; prancha nova nasce com o carimbo num passo (desfazer/refazer); sem carimbo, padrão; "guardar" só se a aplicação deu certo e a marca de gravar |
| `app/src/carimbo_disco.rs` | 6 | grava e lê de volta, só grava se mudou; tirar apaga os dois arquivos; JSON estragado: aviso, cópia ao lado, padrão; DXF de outro dia, só um dos arquivos, binário, "arquivo" que é pasta; falha de gravação deixa a marca e tenta de novo; teto de leitura |
| `app/src/prancha_carimbo_teste.rs` | 15 | Exportar DXF (mesmo diálogo, layouts e janelas, um por prancha, nome livre `.dxf`, thread igual ao síncrono, resposta velha ignorada, falha ao iniciar a thread); importar (casamento sugerido e troca pelo usuário, vários blocos, hostis viram mensagem sem abrir a janela); aplicar (uma prancha, todas num passo, desfazer/refazer, painel com o campo livre, DXF exportado com o bloco e as etiquetas reescritas); guardar no disco e prancha nova; falha ao guardar; esquecer; arquivo estragado na abertura; Esc |

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` e `cargo build -p cad2d --target wasm32-unknown-unknown`
passam. Na janela real (Xvfb), o programa gravou `carimbo_da_empresa.dxf` e `.json` na pasta de configuração ao aplicar com a caixa
marcada (conferido na captura).

### Capturas (`/mnt/project-files/cad2d-etapa6/6d/telas/`)

1. `01-importar-carimbo-bloco-mapeamento-das-etiquetas.png`: `carimbo-empresa-bloco-mm.dxf`, 10 campos, casamento sugerido.
2. `02-importar-carimbo-wblock-em-polegadas.png`: `carimbo-empresa-wblock-polegadas.dxf` (WBLOCK, bloco com o nome do arquivo, aviso de conversão x 25,4).
3. `03-prancha-a3-com-carimbo-da-empresa.png`: A3 com planta e elevação e o carimbo da empresa; painel Carimbo.
4. `04-carimbo-da-empresa-ampliado.png`: o mesmo carimbo aproximado (valores do projeto e `DESENHISTA` à mão).
5. `05-exportar-dxf.png`: o diálogo Exportar DXF, conferido.

(O arquivo na montagem de rede ganha metadados de proveniência; os pixels são idênticos aos gerados.)

### Pendências

- **Prévia gráfica** do carimbo na janela de importar (ver decisões).
- **Atributo de várias linhas** (AutoCAD 2007+) e "invisível/constante" do ATTDEF seguem como na parte 1.
- **Limpeza de blocos soltos** na tabela de blocos do desenho (voltar ao padrão deixa o bloco).
- **Carimbo da empresa por obra/cliente**: hoje é um só por usuário.
- **Teclado na janela de importar**: Esc fecha; Enter não aplica (de propósito, aplicar mexe em todas as pranchas).
- **Progresso real** do DXF: a tela só diz "Gerando…" (sem barra), e não dá para cancelar a geração em andamento (fechar o diálogo
  descarta a resposta).
- **[CONFERIR no AutoCAD]** além da lista da parte 1: abrir um DXF exportado de uma prancha que usa o carimbo da empresa guardado e
  conferir o `ATTEDIT` (etiquetas `PROJETO`, `CLIENTE`, `RESPONSAVEL`..., e o campo à mão com a etiqueta de origem).
- **[CONFERIR com o carimbo real do escritório]** a janela de importar foi exercitada só com os carimbos de exemplo (`bloco-mm` e
  `wblock-polegadas`) e com os gerados pelos testes.

## Correções da revisão do PR 6D

Revisão independente: `cad2d-etapa6/6d/revisao-pr6d.md` (veredito "mesclar após correções"; sondas em `cad2d-etapa6/6d/sondas/`).
Sem push, sem PR, **sem dependência nova**, `.axarq` continua **v6** (nada em `crates/modelo`). Cada correção tem um teste que falhava
antes (conferido com o código antigo).

| Achado | O que mudou | Teste |
|---|---|---|
| **I1** cota dentro de bloco sai com o `*D` de outra cota | Na fusão, o bloco que tem cota passa a **depender** do `*D` dela e das setas (341 a 344) (`mapear_bloco`); `preparar_entidades(.., em_bloco)` troca o `nome_bloco` da cota que está **dentro de bloco** pelo nome novo (na lista do espaço o `*D` já é o novo e não se troca, senão colidiria com um nome de origem) e as setas das cotas. As setas dos estilos de cota fundidos também trocam, num passo depois da fusão dos blocos | `cad2d/tests/saida_dxf_revisao_6d.rs::cota_dentro_de_bloco_aponta_para_o_proprio_desenho` (a sonda do revisor) |
| **M1** janela de vista vazia mostra a vizinha | `estender` não sai mais quando a vaga não tem caixa: usa o ponto `(0, 0)` (onde a colocação já põe a vaga), então a extensão da janela entra na folga | `janela_de_vista_vazia_nao_enxerga_a_vizinha` (monta o composto e confere que nenhuma parede da outra vista cai na janela; não depende do ezdxf) |
| **M2** `AX-CARIMBO-PADRAO` reservado | **Importador**: bloco (e peça aninhada) com esse nome, sem diferença de caixa, entra como `AX-CARIMBO-PADRAO-EMPRESA` (peça: `..._2`), com aviso. **Saída**: `carimbo_padrao_em_bloco` usa sempre o bloco padrão do programa; se o desenho já tem outro bloco com esse nome (projeto gravado antes da correção), o padrão entra com nome único (`AX-CARIMBO-PADRAO_2`) e o do desenho fica como está | `importar_bloco_com_o_nome_reservado_renomeia_e_avisa`, `voltar_ao_padrao_com_bloco_de_nome_reservado_no_desenho_sai_com_o_padrao` |
| **M3** teto de 50 candidatos na ordem do arquivo | (a) Acima do teto, ficam primeiro os blocos que **nenhum outro candidato insere** (raízes de verdade), depois os de **mais ATTDEF** (carimbo tem muitos campos, etiqueta de sala tem um ou dois), depois a ordem do arquivo; até 50 candidatos a ordem continua a do arquivo (nada mudou para o caso comum). (b) Nova opção `OpcoesDaImportacao::so_o_bloco`: o carimbo da empresa é relido **pelo nome do JSON**, sem passar pela lista cortada (`CarimboDaEmpresa::ler`) | `cad2d/tests/carimbo_importar_revisao_6d.rs` (`o_carimbo_nao_some_atras_de_mais_de_50_celulas_que_ele_mesmo_usa`, `o_carimbo_com_mais_campos_vem_antes_de_50_etiquetas_soltas`, `bloco_pedido_pelo_nome_entra_mesmo_depois_do_teto_de_candidatos`) e `editor/tests/prancha_revisao_6d.rs::carimbo_com_muitos_blocos_aninhados_com_atributo_volta` (a sonda do revisor) |
| **O1** desempenho | Ver abaixo | ver abaixo |
| **O2** `$INSUNITS` como real | `ler_cabecalho` aceita o inteiro escrito como real (`1.0`, `1e0`), arredondado ao mais próximo, como o leitor faz em todo outro grupo | `insunits_escrito_como_real_vale_a_unidade` |
| **O3** "um por prancha" aborta tudo | `gerar_dxfs`: a prancha que não sai (fora de mm, número que o DXF recusa) vira **aviso** (`A prancha «X» não foi exportada: ...`) e as outras saem; só se nenhuma sai há recusa, com o motivo | `editor/tests/prancha_revisao_6d.rs::um_por_prancha_pula_com_aviso_a_prancha_fora_de_mm_e_exporta_as_outras` |
| **O4** carimbo da empresa no disco | (a) **Só o DXF**, sem o JSON, é ignorado **sem aviso** (como o comentário do código já dizia); o JSON sem DXF segue avisando. (b) Na troca de projeto (`substituir`) tenta-se gravar o que ficou por gravar (tabelas e carimbo) antes de ler o disco; se o carimbo **ainda** não gravou, ele **vai para a sessão nova** (`carregar_na_troca`), com a marca de alterado e um aviso, em vez de ser descartado. As tabelas só ganham a nova tentativa (se ela falha de novo, a troca ainda as descarta: pendência) | `app/src/carimbo_disco.rs`: `dxf_de_outro_dia_so_um_arquivo_e_binario_viram_aviso_sem_panico` (agora sem aviso para o DXF sozinho), `trocar_de_projeto_com_o_carimbo_por_gravar_leva_o_carimbo_junto` |
| **O5** grupo 90 fora do i32 | O leitor lê o grupo 90 da VIEWPORT em 64 bits e olha só o bit 16384; o que nem número é fica nos grupos guardados e a janela fica livre. A regravação do valor fora do i32 não dá erro (o gravador já o tratava como 0 e ajustava os bits) | `cad2d/tests/dxf_janela_travada.rs::grupo_90_fora_do_i32_nao_derruba_a_leitura` |

### O1: desempenho (A0, 500 paredes e 5 000 móveis, release, esta máquina)

O perfil do revisor (63 salas) mostrou `Documento2D::bloco` (busca linear por nome) com 49,6% das instruções, chamado a cada cota. A
correção são **índices locais por nome** (o `Documento2D::bloco` não mudou: o modelo continua com um `Vec` e quem o altera não precisa
invalidar nada):

- **Fusão** (`fusao.rs`): `Mapa::posicao_na_fonte` (nome em minúsculas -> posição, por fonte) para `alcance`, as dependências do bloco e o
  `*D` de cada cota; `Fusao::indice_dos_blocos` para `nome_usado` e para a comparação por nome do composto (`acrescentar_bloco` é o único
  jeito de pôr um bloco no composto).
- **Conferência do gravador** (`dxf/conferencia.rs`): `nomes_de_blocos` montado depois das etapas que renomeiam e atualizado quando o
  gancho gera o bloco de uma cota.
- **Leitor** (`dxf/leitura.rs`): `blocos_lidos` para a checagem de nome repetido a cada BLOCK.
- **Ponto fixo do gravador**: o centro e a altura do VPORT `*Active` vêm de uma conta sobre os limites e, relidos com 15 algarismos,
  mudavam o último algarismo: a gravação precisava de uma releitura e uma regravação a mais em **todo** DXF. Agora são arredondados a
  1e-6 mm (`ao_nanometro`) e o ponto fixo fecha em **uma** releitura (200 desenhos aleatórios de coordenadas quebradas: 185 pediam duas
  releituras antes, 0 agora).

| | Antes | Depois (3 rodadas) |
|---|---|---|
| Gerar o DXF inteiro | 8,9 e 10,4 s (o revisor mediu 12,0 s) | **2,2 a 2,8 s** |
| montar o composto | 2,9 e 4,2 s | 0,9 a 1,1 s |
| Ler de volta | 1,0 s | 0,4 a 0,5 s |
| Tamanho | 39 178 KiB | 39 178 KiB |

`cargo test -p cad2d --release --test saida_dxf_tempo -- --ignored --nocapture`. Teste da contagem de passadas:
`dxf::gravacao::testes::o_ponto_fixo_fecha_numa_releitura_em_desenho_de_coordenadas_quebradas`.

**Bytes dos DXF existentes.** O arredondamento do VPORT muda o texto de `12`, `22` e `40` do `*Active` **só quando o valor tem mais de
6 casas decimais** (os números "redondos" não mudam). Entre os testes do repositório só o **ouro do 6D** (`prancha_ouro.dxf`, do próprio
PR) tem esse caso: a **única** linha que mudou é o centro y do VPORT (`628.80712824011` -> `628.807128`), e o ouro foi regravado por isso
(`CAD2D_REGRAVAR_OURO=1`). Nenhum outro ouro nem DXF de exemplo do repositório mudou; o resto da suíte de DXF (`dxf_basico`,
`folhas_e_janelas`, `revisao_pr18_segunda_gravacao`, `cotas_autocad`, `cota_ligada_dimassoc`, `revisao_pr34_gravacao`...) passa sem
alteração. Os DXF de duas execuções **de processos diferentes** não são comparáveis byte a byte (a ordem das entidades da vista muda
entre processos, como o 6D já dizia); a comparação A0 antes/depois foi por tamanho e por tempo.

### Pendências (O6 a O10, só registradas)

- **O6** `$PSLTSCALE` sai sempre 1 (`gravacao.rs`): arquivo lido com `PSLTSCALE 0` volta com 1. Não é regressão (antes faltava; o padrão
  do AutoCAD é 1). Guardar o valor lido exige um campo novo no documento.
- **O7** Estilos de cota que não são `AX-COTA`, de mesmo nome e `DIMSCALE` diferente em vistas diferentes: vale o primeiro, com aviso. No
  AutoCAD, a cota da segunda vista é regenerada na escala errada se for editada. Sugestão: renomear o estilo em conflito, como os blocos.
- **O8** Camadas congeladas por janela: o gravador escreve o 341 (decisão anterior ao 6D) e o ezdxf só lê o 331, então o "congeladas" do
  script de conferência sai **sempre vazio**; a camada congelada que não existe no composto é descartada sem aviso. Conferir 331 x 341 no
  AutoCAD 2000.
- **O9** "Importar carimbo (DXF)" lê e monta os candidatos na thread da tela (arquivo de 32 MiB trava a janela por alguns segundos): seguir o
  molde do Exportar DXF (thread + número de pedido).
- **O10** Nome de layout fora do Windows-1252 vira `\U+XXXX` no arquivo (7 caracteres cada): 204 caracteres chineses gravam um nome de
  1 400 caracteres para quem não decodifica (o ezdxf não decodifica). Conferir no AutoCAD.
- **Tabelas de penas na troca de projeto** (de O4): se a nova tentativa de gravar falha de novo, a troca ainda descarta a alteração em
  memória (só o carimbo da empresa é levado para a sessão nova).
- **Acima do teto de candidatos** (de M3) a escolha é uma heurística (raízes, depois mais ATTDEF): um carimbo com poucos campos entre mais de
  50 etiquetas com mais campos ainda fica de fora do teto e o aviso diz "só os 50 primeiros".

### [CONFERIR no AutoCAD], além da lista da 6D

- Camadas congeladas por janela gravadas no 341 (O8).
- Papel 44/45 com rotação 0 para A3 **retrato** (`ISO_A3_(297.00_x_420.00_MM)`) e para formato personalizado, com impressora "None".
- Nome de layout com emoji ou caracteres CJK (O10).
- Depois do I1: um bloco de detalhe com cota no desenho livre da vista mede o valor certo e não se regenera fora do lugar.

## Entidades que o leitor não lê

Entram na lista de "Entidades não lidas nesta versão (tipo: quantidade)" dos avisos e não são
gravadas:

- MLEADER, MLINE, TOLERANCE, SHAPE (a LEADER passou a ser lida na etapa 2B);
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
INSERT, MTEXT, HATCH, DIMENSION, POINT, SOLID, VIEWPORT, LEADER (chamada). Lidas e guardadas como vieram:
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
6. **Divergências conhecidas do original.** Os testes `CotaPendente*` e `CotaRestante*`
   aceitam uma lista de cotas que o programa desenha diferente do AutoCAD (a 50 do cad10 e 20 do
   cad19, em que o AutoCAD decide a chamada "sem ordem"). **Feito na etapa 2A:** a lista virou
   **fechada** (uma a mais ou uma a menos falha o teste), ver "Etapa 2A, lista fechada".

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

Medidas da etapa 3B (edição pelo `Historico`, com memória por passo e a recomendação): ver "Etapa 3B:
edição", seção "Capacidade: custo do registro do documento inteiro".

**Resolvido na etapa 4A** (registro por diferença e validação incremental do desenho 2D): ver "Etapa
4A: Historico por diferença". O JSON "pretty" do desenho inteiro no `.axarq` (o limite de 64 MiB por
entrada) continua como está.

### Segunda revisão do PR 34 (menores deixados)

A segunda revisão Opus (`revisao-pr34-segunda.md`, 0 bloqueadores, 0 importantes) aprovou o PR e o
XRECORD `AXIORDOS_DIMASSOC`. Corrigidos em texto: m4 (dois comentários) e m5 (linha do I5). Deixados
como pendência, sem mudar comportamento:

- **m1**: com as cotas todas no mesmo X o custo é n·√n (não n log n como dizem alguns comentários);
  a razão medida N→4N chegou a 8,4 contra o teto de 10.
- **m2**: o `leitor_dwg` não lê o `CLAYER` (a `acadrust` expõe `current_layer_name`); DXF e DWG do
  mesmo desenho podem dar `camada_atual` diferente.
- **m3**: a mensagem da recusa do M5 pode citar um bloco novo que a edição desfez.
- **m6**: nenhum teste grava a marca nem um `$CLAYER` diferente de 0 na pasta que o ezdxf audita
  (auditado à mão: 0 erros).
- Observações O1 a O6 estão no relatório da revisão.
- Conferir no AutoCAD 2020 (Felipe): AUDIT dos DXF com a marca (`i4-associativo-sem-ligacao.dxf`,
  `cad22-sem-ligacoes.dxf` nas sondas da revisão), I5, arco por 3 pontos.

## D7, PR 9a: núcleo do caderno de arquitetura (casa-teste, escala, cortes, cotas)

Branch `claude/project-thread-p6pe8n`. Itens 8, 1, 3 e 4 do briefing da revisão (`briefing-pr9-completar-d7.md`). Os
itens 5, 6, 2 e 7 entram em commits próprios depois destes. `VERSAO_FORMATO` (21) e `VERSAO_MOTOR` não mudaram.

### Decisões

- **Escala e folha pela regra do D7** (`caderno/mod.rs`, `escolher_folha_e_escalas`): cada vista usa a maior escala da
  lista do escritório (20, 25, 50, 75, 100, 200, 500) em que a vista cabe na janela útil da folha com folga de 0,9. Planta,
  corte e fachada usam **uma** escala comum: o maior denominador entre as três. Cobertura e situação ficam na maior escala
  que cabe. A folha é a menor da lista (A3, A2, A1, A0, paisagem) em que todas as pranchas cabem. Se nem A0 com 1:500
  cabe, usa A0 com 1:500 e registra aviso. O modo manual (`automatico: false`) usa `formato` e as escalas gravadas em
  `caderno.json`. Campos novos de `OpcoesDoCaderno` têm `#[serde(default)]`: um `caderno.json` antigo continua lido.
- **Uma vista principal por prancha**, com "Quadros" separada. Elevações pequenas em fileira ainda não existem (item 2).
- **Cortes** (`planos_dos_cortes`): o corte AA é horizontal e passa pelo centro da maior janela do nível (empate: menor
  Id); o corte BB é vertical e passa pelo centro da escada. Sem escada, usa a janela; sem janela, o centro da caixa.
  **Corte do prédio inteiro não foi feito**: exigiria variante nova em `EscopoDaVista` ou `TipoDaVista`, mudança de formato
  (`VERSAO_FORMATO`), e a regra manda parar. Fica como pendência.
- **Cotas da planta** (`vistas/cotagem.rs`): afastamento fixo de 8 mm (detalhe), 16 mm (intermediário) e 24 mm (total)
  medido no papel. Cada classe reserva as faixas mesmo quando vazia, para as linhas não mudarem de lugar entre plantas.
  As outras vistas (elevação, corte, detalhe, móvel) mantêm o empilhamento compacto de antes.
- **Vão livre dos cômodos**: largura e comprimento de face a face, só quando o cômodo é retângulo e um canto é ponta de
  parede (`Parede{fim, face}`). Cozinha (comprimento) fica sem cota de propósito: o canto não é ponta de nenhuma parede.
  Referência em meio de parede (`ParedeNoMeio`) foi recusada, porque a linha de extensão atravessaria o cômodo.
- **Cotas de altura nos cortes** não entraram: a projeção de corte não liga objeto (ver `religar.rs`).
- **`cotar_planta_arquitetura`** agora só desenha o símbolo de nível e os rótulos dos cômodos. As cotas sem vínculo
  saíram dali (as cotas da planta vêm de `cotagem.rs`, com vínculo).

### Ouros e expectativas que mudaram

- `tests/ouro_dxf/prancha_ouro.dxf` **regravado** (`CAD2D_REGRAVAR_OURO=1 cargo test -p cad2d --test saida_dxf_ouro`).
  Motivo: as cotas de parede da planta mudaram de posição pelo afastamento fixo de 8/16/24 mm (primeira diferença:
  1257,614 → 1757,614 mm nas cotas da planta). Nenhuma outra linha do DXF mudou.
- `tests/vistas_cotas.rs`: a linha total passou de `-75 - 2·350` para `-75 - 3·400` (afastamento fixo da planta).
  Mesmo motivo.
- `tests/caderno_ouro_d7.rs` (ouro novo do item 8): cotas da planta 31 → 34 no térreo e 27 → 30 no superior, por causa das
  cotas de vão livre dos cômodos. Escala 1:50 nas pranchas de planta, corte, fachada e cobertura; situação 1:75.

### Testes

- `caderno_ouro_d7.rs` (item 8): invariantes da casa-teste e ouro de pranchas, escalas, cotas e pendências.
- `caderno_escala_d7.rs` (item 1): regra da escala e da folha; folha sobe quando a maior vista não cabe (parede de 200 m
  vai para A2 em 1:500); modo manual.
- `caderno_cortes_d7.rs` (item 3): AA e BB passam pela escada e pela maior janela, nos dois níveis.
- `caderno_cotas_d7.rs` (item 4): vão livre de cada cômodo; ausência da cota de comprimento da cozinha; cota total da
  fachada sul a 24 mm da face.
- `caderno_d7.rs`: o teste de 500 paredes e 5 000 móveis virou bench `#[ignore]`
  (`cargo test --release -p cad2d --test caderno_d7 -- --ignored --nocapture`).

### Pendências deste bloco

- Corte do prédio inteiro (formato).
- Cotas de altura nos cortes (religação de cota em corte).
- Cômodo com canto que não é ponta de parede (Cozinha, comprimento): sem cota.

### Etiquetas (item 5)

- **Cômodo** (`vistas/planta.rs`, `etiquetas_do_comodo`): nome do cômodo (3,5 mm de papel, no centro) e linha
  "área m² | N.A. nível | piso" (2,5 mm). Antes a planta escrevia só o nome do ambiente. Piso sem cadastro sai "A DEFINIR"
  e a linha inteira sai em vermelho. Ambiente sem cômodo mantém o nome dele (decisão: quando há cômodo, o nome é o do cômodo).
- **Abertura**: código do quantitativos (`quantitativos::codigos_das_aberturas`, a mesma numeração do quadro de
  esquadrias: a tabela de números saiu de `calcular` para uma função própria, sem mudar a saída).
- **Ponto** (`vistas/pontos.rs`) e **escada** (SOBE/RAMPA, `vistas/obra.rs`): entram na mesma fila de etiquetas. Altura
  mínima de 2,5 mm (antes 1,6 mm); "A DEFINIR" em vermelho. Na elevação, a etiqueta do ponto sai depois das cotas.
- **Anticolisão** (`vistas/rotulos.rs`, nova): textos e cotas são obstáculos (cota com folga de 3 mm de papel). Desloca
  em passos de 2 mm de papel até 10 passos; se não couber, chamada com seta num lugar livre de até 60 passos; só então
  empilha acima do desenho. A busca usa grade espacial (sem ela, 1 600 paredes levavam 4,4 s).
- **Determinismo**: as etiquetas são postas em ordem de posição, não de id (o id sai diferente a cada execução e mudava
  o resultado da escala). Sem isso, a casa saía às vezes em 1:25 e às vezes em 1:500.
- **Cota**: a caixa da vista passa a incluir as etiquetas, então a vista é centrada com elas.
- **Teste de interseção**: `verificar_sobreposicao_etiquetas(doc, escala)` (texto com texto e texto com cota).
- **Altura mínima** também em `cotar_planta_arquitetura` (2,2 → 2,5 mm de papel).

Ouro e expectativas que mudaram:

- `tests/ouro_dxf/prancha_ouro.dxf` **regravado** (`CAD2D_REGRAVAR_OURO=1`). Motivo: as etiquetas da planta agora
  desviam de cotas e a caixa da vista inclui as etiquetas; a vista fica centrada 75 mm de modelo mais adiante. Todas as
  coordenadas do desenho mudaram por esse deslocamento (nenhuma outra entidade mudou).
- `tests/vistas_cotas.rs` (propriedade "mover móvel só mexe na cota dele"): compara só as cotas, porque as etiquetas
  mudam de lugar quando uma cota anda.
- `tests/pontos_cozinha_d5.rs`: conta só a etiqueta de ponto ("sigla A DEFINIR"), porque o "A DEFINIR" de piso também
  entra na planta.

Fora deste item (pendências): os nomes dos móveis (`nomes_dos_moveis`, 2,0 mm) ainda estão abaixo de 2,5 mm e não
passam pela anticolisão; o título "ELEVAÇÃO"/"ESC." das vistas verticais também.

### Pranchas do caderno (item 2, parcial)

- **Ordem da lista do D7**: situação primeiro; plantas por nível; cobertura; cortes; fachadas; forro por nível; quadros.
  Antes a situação e a cobertura vinham no fim.
- **Forro**: uma prancha "Forro - <nível>" por nível que tem forro (`TipoDaVista::PlantaDeForro`, sem cota). Entra na
  escala comum das plantas. Nível sem forro não tem prancha.
- **Piso**: a paginação de piso (`TipoDaVista::PaginacaoDePiso`) precisa de módulo largura x altura, e o modelo não guarda
  módulo. Conforme a regra ("A DEFINIR" e lista de pendências), não sai prancha de piso; cada nível com piso entra na lista
  como pendência `modulo_piso` (CampoVazio). Enquanto ela existir, o PDF final fica bloqueado.
- **Não feitos neste bloco**: planta de layout (o modelo não tem o indicador de móveis em `TipoDaVista::Planta`, e isso
  exige mudança de formato); demolir e construir (sem fase diferente de existente na casa, a prancha não tem o que mostrar,
  mas a regra de geração não foi escrita); prancha de pontos (não existe vista só de pontos); elevações de cômodos molhados
  (faltam o arranjo em linhas com 15 mm e a escolha dos cômodos pelo nome).
- Ouro: `caderno_ouro_d7.rs` (15 pranchas, ordem nova, 8 pendências com 2 `modulo_piso`) e `caderno_d7.rs` (15 pranchas;
  PDF bloqueado com 8 pendências). Nenhum DXF ou PDF de ouro mudou neste commit.

### Revisão do PR 142 (R3 a R6)

- **R3 (fachada de 2+ paredes)**: o lado de fora sai do centro da fachada (não da contagem de paredes vizinhas, que
  punha a cota do recuo dentro da casa). Com 2+ paredes, o comprimento interno sai das faixas da fachada: a 2ª linha
  (16 mm) fica só com medidas externas e o total a 24 mm. A medida interna segue na cota de vão livre do cômodo. Parede
  sozinha fica como antes. Não foi feita a faixa interna: os rótulos eram empurrados para fora da casa e a planta térreo
  de 1:50 passava de 211x186 para 234x201 mm de papel.
- **R4 (avisos e vista que não cabe)**: `ResultadoAplicacao::avisos` leva os avisos do plano, e a tela os mostra. Vista
  que não cabe nem na maior folha, na menor escala, vira pendência `VistaNaoCabe` (marca `NAO_CABE` na prancha). Com ela,
  o PDF final é recusado.
- **R5 e R6 (etiquetas de cômodo)**: `EtiquetasDeComodo::Ambiente` é o padrão da tela e da marcenaria. Ele volta a
  escrever o nome do ambiente (e a área do cômodo dele) como antes do caderno, sem piso nem nível. As etiquetas novas
  (`Caderno`, `PisoDoCaderno`) valem só nas pranchas do caderno. Planta de ambiente sem nível aceita os cômodos do
  conjunto (R5).
- **Ouro regravado** (`tests/ouro_dxf/prancha_ouro.dxf`): o novo ouro é byte a byte igual ao de antes do item 5 (commit
  `8cad04f5^`). Motivo: a planta de ambiente volta ao que era, e a caixa da vista não inclui mais etiquetas novas.
- **R8 (aceite do item 8)**: `r8_mudar_largura_de_janela_regenera_cota_quadro_codigo_e_preserva_prancha_editada` em
  `tests/caderno_revisao_pr142.rs`. Bancada D7 (`caderno_d7::desempenho_500_paredes_e_5000_moveis_abaixo_de_5s`, gerar o
  caderno com 500 paredes e 5000 móveis): **0,311 s em release** (`cargo test --release -p cad2d --test caderno_d7 -- --ignored --nocapture`);
  em debug, 1,745 s medidos na revisão.
- **R12 (correção da descrição do ouro de 8cad04f5)**: a mensagem daquele commit diz que só mudou a translação de
  +75 mm. Na comparação entidade a entidade, além disso, o texto "Sala" saiu do meio da parede (1500, 325) e foi para
  8 mm de papel abaixo dela (1500, 0 no quadro deslocado), porque desviou da cota de espessura, e o TEXT passou para
  depois das DIMENSION. A mudança é a esperada (anticolisão), mas não estava descrita. O ouro foi regravado de novo no
  commit de R5 e R6 (volta ao de antes do item 5); essas duas mudanças valem para a versão atual.

### Segunda revisão do PR 142 (S6)

- **S6 (código de abertura e nome do ambiente)**: `etiquetas_das_aberturas` (J1, P1) só roda nas plantas do caderno.
  A planta da tela e a da marcenaria não levam código, como antes do PR. O nome (e a área) do ambiente no modo
  `Ambiente` passa pela anticolisão das etiquetas, depois das cotas: não sobrepõe o texto de cota. Se não couber a até
  30 mm, sai no lugar da âncora com o aviso `EtiquetaSemLugar`, que o teste aceita só quando o plano avisa.
- **Ouro DXF regravado de novo** (`tests/ouro_dxf/prancha_ouro.dxf`): o nome "Sala" agora desvia pela anticolisão. A
  caixa da vista inclui a etiqueta, então a vista inteira desloca +75 mm em y (83 coordenadas; o centro da viewport
  +37,5 mm), e o TEXT do nome muda de posição na ordem das entidades. Motivo: a anticolisão do S6. Efeito colateral
  registrado para decidir depois: a etiqueta entra na caixa da vista, e a caixa é o que a janela enquadra. Correção da
  3ª revisão (T9): no DXF, o VIEWPORT vai de 325 para 400 mm junto com o conteúdo, então nada se move em relação ao
  desenho; no papel, nada desloca. O que muda é só a posição do VIEWPORT no DXF, e a mudança de caixa continua a ser
  decidida (ver as sobras do PR 142).
- **R8 (planta da conferência)**: a planta do teste passa a ser a do caderno (`EtiquetasDeComodo::Caderno`), porque a
  padrão não leva mais o código da janela. O teste completo (editar a prancha de planta) é o S8.
- **Teste de capacidade (500 paredes)**: aceita só o aviso `EtiquetaSemLugar`. Na planta com 5 000 móveis, a etiqueta
  "Tudo" não acha lugar a até 30 mm; qualquer outro aviso continua reprovando.

### Sobras do PR 142 (R10, R13 e sobras das revisões)

- **R10 (etiquetas do caderno sem texto de cota)**: resolvido na 2ª revisão (commit 4f2e7a51). Teste
  `r10_s5_etiquetas_do_caderno_sem_texto_de_cota_a_1_50`.
- **R13 (corte da escada segue o lance mais longo)**: resolvido (commit cbb3f4ff, ouros regravados). Na 3ª revisão, o
  T1 cobriu reta, L e U com e sem janela (`t1_escadas_reta_l_e_u_nas_duas_orientacoes_sem_janela`), e o lado do olhar
  dos cortes passou a seguir a maior parte do nível (T7).
- **J1 e "DD A DEFINIR" a 1:50 (casa-teste)**: não cabem a até 30 mm de papel da âncora. Ficam na própria âncora, com
  aviso `EtiquetaSemLugar`. A 1:20 (escala padrão atual) nenhuma fica sem lugar. Decisão aceita até o escritório
  escolher outro tratamento (por exemplo, chamada mais longa).
- **Efeito colateral do S6 (nome do ambiente na caixa da vista)**: a caixa da vista inclui o nome do ambiente, então um
  nome deslocado muda a caixa. Não decidido: a caixa deve excluir etiquetas de ambiente? A regra de papel está acima.
- **S4, pergunta ao Felipe**: o teto das plantas, cortes e fachadas (1:50 ou outro) não foi decidido. O commit segue a
  faixa provisória de 1:50 a 1:100 para essas vistas e de 1:100 a 1:500 para a situação. A 3ª revisão mudou a folha
  (T3, escala primeiro), mas não o teto.
- **S7 (teste da janela)**: o cômodo de 400 x 400 mm é necessário porque, na casa-teste, as cotas dominam a caixa e a
  etiqueta do caderno não a muda. O teste compara a janela com a caixa que a prancha aplicada desenha.
- **S8 (tolerância do código de abertura)**: a posição da etiqueta do código é conferida com até 40 mm de papel do meio
  do vão (2000 mm a 1:50), que é o limite da busca de lugar (30 mm) somado à âncora (3 mm).

### Terceira revisão do PR 142 (T9 e S9)

- Registro do que a 3ª revisão mudou, item a item, está nos commits: T1 b3ec7533 (um corte por direção em cada nível),
  T2 a49c4e78 (etiqueta quebra em linhas antes de reduzir), T3 f7c49b4a (escala primeiro: folha pelo conjunto comum),
  T4 15f29374 (cruzamentos do raio por par e ímpar), T5 ff9b1e4c (caderno.json lido campo a campo), T6 a8620437 e 02637a88
  (vista que não cabe em prancha editada, e teste), T7 01742764 (olhar pela maior parte do nível), T8 2ef45c91 (porta e
  janela do sul fora do AA), T10 6510a656 (modo manual: escala trocada com aviso, ou NAO_CABE com PDF final recusado) e S8 7ec8aa19 (etiqueta do ambiente pelo cômodo de maior área, sem depender da ordem dos Ids).
- Correção desta nota: o efeito colateral do S6 não desloca a vista no papel (ver acima).

## D7, PR 9b: revisão do PR 144 (R1 a R15)

### Compatibilidade do caderno.json (R11)

- O programa novo grava `"vistas"` (escala e folha de cada tipo) e, desde a R11, também `"automatico"`: `true` quando
  as seis vistas estão em automático, `false` com alguma escala ou folha fixa.
- O programa de antes lê `"automatico"`: `true` é o automático; `false` é o manual, e sem o campo ele toma o caderno
  por manual (A3, 1:50, com aviso). Por isso o campo sai sempre.
- Limite: o programa de antes não lê `"vistas"`. Com uma escala fixa, `"automatico": false` faz ele usar as escalas
  dele, não as do arquivo. Se ele regravar o caderno.json, o `"vistas"` some (é campo que ele não conhece): a escala e a
  folha por tipo voltam ao que ele grava. Não há como evitar isso sem tirar o campo novo, então o programa de antes
  não deve ser usado sobre um caderno.json gravado pelo novo.
- No sentido contrário (caderno.json de antes lido pelo programa novo), a leitura segue como antes: `"automatico"`
  sem `"vistas"` vira escala fixa com as do arquivo, ou o automático, com aviso.

### Decisões da revisão (R5 a R15)

- **Marca "Reconhecido do DWG" (decisão do Felipe, 16/12):** é só de origem. Não cria pendência nem bloqueia o PDF
  final (substitui o R13). O conferir do painel A DEFINIR saiu junto (2cf47725).
- **Registro (R5):** o REGISTRO do carimbo sai do escritório só quando o responsável do projeto está vazio ou é o
  mesmo arquiteto do escritório (nome sem diferença de maiúsculas e espaços). Senão, sai em branco.
- **Área construída (R6):** a projeção das paredes por nível (mm² a m², duas casas). Nível sem paredes soma os
  cômodos e avisa. Terreno: aceita polilinha que repete o primeiro ponto e arco (bulge).
- **Logotipo (R8 e R9):** limite de 4096 px por lado e 64 MiB de memória na decodificação; o logotipo só sai nas
  pranchas do escritório da configuração; cache de uma entrada por caminho, mtime e tamanho.
- **Logotipo, carimbo (R10):** o bloco de arquitetura tem 90 mm (7 linhas) para CONTATO e ENDEREÇO caberem inteiros.
- **FASE (R12):** a tela do caderno mostra a FASE das pranchas do caderno do projeto, se houver; senão, a do
  caderno.json. Sugestão com a grafia "Projeto Executivo".
- **Prévia (R14):** a troca de escala ou folha agenda o recálculo para 500 ms depois; só a última troca recalcula.
- **Motivo do "não cabe" (R15 a):** com escala fixa, a prancha leva `NAO_CABE_FIXA` e a pendência diz a folha e a
  escala escolhidas. Pranchas sem a marca mantêm o texto de antes.
- **Dados do escritório (R15 b):** sem arquivo de configuração, o painel fica aberto com o aviso de que os dados
  valem só até fechar o programa; "gravados" só sai quando foi para o disco.

### D8, M1a: formato 26 e vista de marcenaria vazia

- **Formato 26:** `TipoDaVista::DetalheDeMarcenaria { movel, conteudo }` (com `ConteudoDaMarcenaria`: externa,
  interna por trecho, corte com posição opcional, quadros de peças e de ferragens por página, ficha de peça por
  chapa) e `ReferenciaObjeto::Chapa` (canto da caixa da chapa no sistema local dela). O `Detalhe` antigo não muda.
  Conversão só de versão (25 para 26, projeto e diário); exemplo `exemplo-v26.axarq` congelado.
- **Sem desenho ainda:** cada conteúdo gera a vista vazia com o aviso `AindaNaoDisponivel` (a prancha mostra a vista
  indisponível com o motivo). Cada conteúdo tem o seu arquivo em `cad2d/src/vistas/marcenaria/`.
- **Cota a chapa:** a ponta segue o canto da chapa no projeto (planta). Na projeção de detalhe (`Detalhe` e
  `DetalheDeMarcenaria`) a ligação é mantida com `LigacaoNaoAvaliavel`, sem mexer na cota.
- **Tetos:** `MAX_VISTAS` sobe de 5.000 para 20.000 e `MAX_PRANCHAS` de 2.000 para 5.000 (cada prancha grava uma
  entrada `desenhos/<id>.json`, e o leitor do `.axarq` aceita 10.000 entradas; sobra metade para vistas anotadas e recursos;
  o caderno da marcenaria pode ter uma ficha por peça). Fazem parte do formato 26: subir depois do lançamento faria o programa anterior recusar o arquivo.
- Plano: `/mnt/project-files/detalhamento-moveis/plano-d8.md`, seção 4 (decisões) e 5 (PRs).

### D8, M5a: núcleo comum do caderno

- **O que é:** `crates/cad2d/src/caderno/nucleo.rs`. O que o caderno de arquitetura fazia de genérico (aplicar o
  plano num passo só, reconhecer prancha editada, preservar, selo CONFERIR, exportação) passou para o núcleo,
  recebendo um `TipoDeCaderno` (`Arquitetura` ou `Marcenaria`). O núcleo não conhece ambiente, nível nem cobertura:
  as entidades de papel (os quadros, na arquitetura) vêm de quem chama, e o centro usado sem caixa também.
- **Chaves por caderno:** `TipoDeCaderno` diz a origem, a assinatura, o registro dos campos, o "não coube" e a
  escala fixa de cada um. A arquitetura grava as mesmas chaves de antes (`ORIGEM_CADERNO`, `ASSINATURA_CADERNO`,
  `CAMPOS_DO_CADERNO`, `NAO_CABE`, `NAO_CABE_FIXA`, `MODO_CADERNO`); a marcenaria usa as com `_MOVEIS` e não tem modo.
- **Isolamento:** a prancha do outro caderno é tratada como prancha feita à mão (preservada, com o número ocupado,
  sem marca de editada nem campo atualizado). O casamento por nome só olha as pranchas do próprio caderno.
  `caderno_da_prancha` diz a qual caderno a prancha pertence pela chave de origem.
- **Pendências por caderno:** `pendencias_do_caderno(projeto, tipo)`. A arquitetura usa `pendencias`; a marcenaria
  devolve lista vazia por enquanto (o M5b a preenche). `exportar_pdf_do_caderno(projeto, tipo, ...)` recusa o PDF
  final só com pendência do próprio caderno; `exportar_pdf_caderno` é igual a antes, com `Arquitetura`.
- **Selo:** cada prancha leva o CONFERIR pelas pendências do caderno dela.
- **Impressão digital:** os formatos antigos (`DaP5`, `DeAntesDaP5`), as FASEs de versão anterior e a lista
  `pranchas_de_versao_anterior` valem só para a arquitetura. A marcenaria só conhece o formato `Atual`.
- **API pública nova** (reexportada em `caderno`): `TipoDeCaderno`, `aplicar_caderno`, `pranchas_editadas_do_caderno`,
  `exportar_pdf_do_caderno`, `caderno_da_prancha`, `pendencias_do_caderno`. As funções de hoje mantêm a assinatura.
- **Sem mudança de saída:** nenhum byte gerado, gravado ou exportado da arquitetura muda; os testes de ouro do D7 e os
  `caderno_*`, `saida_pdf_*`, `prancha_*` e `ouro_*` passam sem mudança. Formato e motor não mudam (26 e 14).
- **Testes:** `crates/cad2d/tests/caderno_nucleo_m5a.rs` (isolamento nas duas ordens, regeneração com prancha editada,
  nome igual nos dois cadernos, pendência e selo, marca de editada, chaves fixas, desfazer).
- **Vista de mesmo nome (A1):** a arquitetura acha a vista pelo nome, então pula as que só a marcenaria mostra
  (`vistas_so_da_marcenaria`: as que aparecem em prancha da marcenaria e em nenhuma outra). Vista que também está em
  prancha de outro caderno, ou em nenhuma, não sai da conta. A escala do "não cabe" e a conta de cabe usam
  `vista_da_arquitetura`.
- **Entidades de papel em toda prancha (A2):** `entidades_de_papel(k, prancha)` é chamada para toda prancha do plano.
  A camada `AX-QUADRO` é criada só onde há papel ou `incluir_quadros`. Quem chama manda as entidades já nessa camada.
  A arquitetura devolve os quadros só para prancha com `incluir_quadros`, como antes.
- **Registro obrigatório (A5.1):** a prancha do plano tem de trazer a chave do registro do caderno (`CAMPOS_DO_CADERNO`
  ou `CAMPOS_DO_CADERNO_MOVEIS`) com o JSON dos campos. Sem ele, todo campo parece mudado à mão.
- **Origem só na marcenaria (A3) e selo sem conta à toa (A4):** a origem da prancha nova é forçada só para a marcenaria,
  e o selo da exportação calcula as pendências só dos cadernos presentes entre as pranchas pedidas.
- **Testes novos (`caderno_nucleo_m5a.rs`):** vista de mesmo nome (cinco casos), papel por prancha, selo com os dois
  cadernos e uma prancha à mão, vista compartilhada nos dois sentidos, nome de vista igual, prancha editada com campos
  novos, assinatura antiga (DaP5) só na arquitetura, e desfazer com vistas e desenhos.

### D8, M4a: número e nomes no `modelo`; quadros de peças e de ferragens

- **Número e nome num lugar só:** `modelo::numeracao` (funções puras) tem `letra_do_ambiente`, `numero_do_movel`
  (`A-03`), `numero_da_peca`, `peca_numerada`, `nome_da_peca_no_movel`, `nome_da_ferragem` e `medida_exata`. O
  `fabricacao` reexporta pelos mesmos caminhos; a saída dele não muda.
- **Quadro de peças** (`quadro_de_pecas.rs`): uma linha por chapa, na ordem de `pecas_do_projeto` dentro do móvel
  (mesma ordem para as peças numeradas; a peça sem número, que na lista de corte sai primeiro, aqui sai
  por último). Medida final, material, fita por borda ("C1, L1: Branca; L2: Preta"), veio. Número sem
  dado e material sem cadastro saem "A DEFINIR".
- **Quadro de ferragens** (`quadro_de_ferragens.rs`): uma linha por (item, comprimento) aplicado no móvel; a
  quantidade é o número de peças aplicadas, não o kit de compra. Móvel sem ferragem: linha "Sem ferragem aplicada.".
- **Páginas:** 28 linhas (`LINHAS_POR_PAGINA_DO_QUADRO`); `paginas_do_quadro_de_pecas` e
  `paginas_do_quadro_de_ferragens` dão o total (uma folha, mesmo sem linha). Folha além da última: vista vazia com
  `VistaInvalida`.
- **Número do móvel "A DEFINIR":** `marcenaria/mod.rs` tem uma função só (`numero_do_movel_ou_a_definir`): sem o código
  do ambiente ou sem o número do móvel, o título e as mensagens dizem "A DEFINIR", nunca "A-00".
- **Corte do texto:** `tabela.rs` corta com "…" só as colunas de texto livre, medindo como o visor desenha
  (`exibicao::mtexto::trecho_do_texto_simples`: `\` e `{}` contam); número e medidas nunca são cortados (a largura
  das colunas é a que cabe). O título corta só o nome do móvel; a folha fica inteira.
- **Aviso de dado:** `CodigoDeAviso::DadoADefinir`, um por folha, com a contagem das linhas com "A DEFINIR" naquela
  folha. Vale ainda para o móvel sem número, mesmo sem linha pendente.
- **Aviso de corte:** `CodigoDeAviso::TextoCortado`, um por folha, no quadro de peças: lista as peças cujo material ou
  fita saiu cortado com "…" (a peça sem número entra como "A DEFINIR (nome)"). Nome de peça cortado não avisa.
- **Id das células:** o `Id` vem da chapa (peça) ou do móvel + item e comprimento (ferragem), não da posição na folha:
  uma linha nova não muda o `Id` das outras.
- **Fora deste PR:** balões (M4b), cota nova nas vistas, e o quadro na prancha da tela (vem com M6).

### D8, M1b: vista externa da marcenaria

- **Externa desenhada.** `ConteudoDaMarcenaria::Externa` sai com frontal, superior e lateral esquerda, no 1º diedro,
  na mesma conta do `Detalhe` (`avaliador::posicao_no_detalhe`, que os dois usam). Contorno geral em `AX-MOVEL`; cada
  chapa em `AX-CHAPA` com `Id` por `c.id(id da chapa, "externa.{quadro}", k)`. Título do quadro e `{número} {NOME}`
  acima da cota de largura (`titulo_do_movel`, em `marcenaria/mod.rs`). O número é o do móvel com a letra do ambiente
  (`A-03 ARMÁRIO`), o mesmo de `numero_do_movel_ou_a_definir` nos quadros de peças e de ferragens. Sem o código do
  ambiente (0) ou sem o número do móvel, sai "A DEFINIR ARMÁRIO".
- **Peças** (`marcenaria/pecas.rs`). Cada chapa gravada, com as partes reais de `Chapa::partes_poligonais`. A caixa é
  a dos oito cantos da chapa inteira, como na caixa do móvel e na cena 3D: um canto chanfrado não encolhe a caixa.
  A medida sai só das chapas; a receita entra só para o trecho (`Some(t)`, ainda sem uso na externa).
- **Linhas tapadas** (`marcenaria/projecao.rs`). A silhueta de cada parte é o fecho convexo dos pontos dela nas duas
  faces. A regra de tapar é por **parte** da peça O, que está à frente. Peça alinhada, sem recorte que
  `partes_poligonais` ignora, tapa a peça de trás, S, assim: se a parte é vista de face ou retangular, quando a
  profundidade mínima dela + `TOL` fica à frente da profundidade de S; se é chanfro visto de topo, só com o pedaço dela
  que fica à frente de S (`frente_da_parte`, 5b). Motivo: o fundo encaixado no rasgo (7 mm, dentro da lateral, da base
  e do tampo) saía riscado por cima delas, porque a regra antiga exigia a caixa inteira de O à frente de S.
  `Papel::Fundo` não tem exceção. A fronteira conta como tapada, e pedaço menor que `TOL` some.
  **S também conta por parte** (`profundidade_do_pedaco`): a profundidade de cada pedaço do contorno de S é a menor
  entre as partes dela que contêm o pedaço, não a menor da peça inteira. Motivo: no canto com porta em L, a aba da
  prateleira vem 321 mm à frente, e a prateleira inteira saía riscada por cima das duas folhas. O `contorno_da_uniao`
  já corta a aresta onde outra parte começa ou acaba, então cada pedaço tem uma profundidade só.
  O orçamento é de 4.000.000 de comparações por vista (`ORCAMENTO_DE_COMPARACOES`); estourado, nada mais é escondido e
  sai `LimiteDeTrabalho`. Sem orçamento, o contorno geral sai como os 4 lados do retângulo da caixa, com `false`.
  Peça que não tapa e tem peça atrás com caixa sobreposta gera **um** `LinhaNaoOcultada` por vista, com a contagem de
  peças.
- **Cadeias** (`marcenaria/cadeia.rs`). `casas_da_cadeia` dá o menor número de casas (0 a 3) que escreve todos os
  valores sem arredondar; `cotar_cadeia` e `cotar_total` põem a cadeia numa faixa só, com as casas da cadeia inteira
  (pares e total, somados em `Medida`). A casa vai em `Cota::ajustes` como `VariavelCota { codigo: 271 }`.
  `Candidata` ganhou `casas: Option<u8>` (`None` = como hoje). As 5 cotas gerais saem com casas por valor, por
  `cotas_do_detalhe_com_projecao`; o `cotas_do_detalhe` do `Detalhe` segue igual.
  A vírgula: a cota da marcenaria com casas leva também a 278 = "44" (`cota_da_candidata`), sempre depois da 271. O
  `Detalhe` não muda. **Casas ao religar** (`marcenaria/mod.rs`, `ajustar_casas_ao_religar`, chamada por `religar_cotas`
  só na projeção de marcenaria): o 271 só sobe, nunca é criado, e a medida é a projeção do vão da cota na direção dela.
  Base de 900 religada em sequência: 915,5 → "915,5" (271 = 1); 900 → "900" (fica 1); 900,25 → "900,25" (2); 915,5 →
  "915,5" (fica 2). Limite: a cota religada pode ficar com mais casas que as vizinhas da cadeia até a vista ser regerada.
- **Limites.** O degrau de uma prateleira em L (recorte reto) e a quina de um chanfro visto de topo não ganham linha
  vertical na frontal, porque o contorno é o da união das partes (`contorno_da_uniao`). No degrau, a aresta
  comprida sai em duas linhas que se encostam, em vez de uma.
  Com peça entre a aba e o resto de um L, a aba sai sem a linha que a fecharia (vale na frontal e na lateral). E
  `sem_tapar` (`marcenaria/projecao.rs`) compara a menor profundidade da peça inteira, então peça inclinada entre a aba
  e o resto pode riscar sem contar no aviso.
- **Bancada** (`marcenaria/bancada.rs`). Cópia da regra de `vista3d/src/cena/montar.rs`; o `vista3d` não mudou. Só desenhada,
  fora da caixa do móvel e sem tapar nem ser tapada. Teste em `editor/tests/marcenaria_externa.rs`: a caixa de cada
  quadro é a da cena 3D, em móvel reto e em L.
- **Testes.** `cad2d/tests/marcenaria_externa.rs` (30): título "A-01" depois de numerar o ambiente, "A DEFINIR" sem o código
  do ambiente, e o mesmo "A-03" do título e do quadro de peças; frontal com e sem porta em conjunto exato; fundo no rasgo não
  aparece; portas de correr (a da frente tapa a de trás, nada em x = 440); porta a 45° em X e em Z (aviso); chanfro
  sozinho (5 lados na superior); peça encostada; prateleira em L; 915,5 mm com 1 casa e vírgula; casas ao religar (a
  sequência acima); cota do detalhe religada sem ajustes, e com o 271 posto à mão, que não muda (916 nas duas); cota da
  externa sem ajustes, que continua sem; detalhe antigo fixado (26 entidades, 5 cotas, 3 títulos); cota ligada à chapa
  religada nas três vistas, e mantida com `LigacaoNaoAvaliavel` (outro móvel, vista 3); bancada com avanço de 20 a 1:10
  e 1:15 (título e placa), e sem bancada a -775,5; `Id` únicos; DXF de cota gerada com 900 e religada para 915,5;
  determinismo; sem chapas; NaN; um aviso por vista.
  Unitários em `marcenaria/` (`pecas`, `projecao` e `cadeia`): trecho de um L, eixo da espessura, chapa sem corpo,
  orçamento, contorno sem orçamento, réguas no chanfro (vazio, atrás, dentro, encaixada, cruzando a linha), L de topo,
  painel na frente da base em L (no vazio, na aba e cruzando o degrau), profundidade do pedaço, casas da cadeia e
  faixas de cota. Unitários em `marcenaria/trecho.rs` (`testes`, 16): `papeis_caem_nas_classes_do_trecho`,
  `limites_e_colunas_do_exemplo_de_900_por_800`, `divisoria_divide_a_coluna_em_duas`,
  `vao_de_exatamente_50_mm_nao_e_coluna_e_50_001_e`, `peca_que_so_encosta_na_altura_nao_entra`,
  `projetar_no_trecho_acerta_o_plano_e_arredonda_ao_micrometro`, `ponta_escolhe_o_canto_mais_perto_do_alvo_e_o_mais_a_frente`
  (com lateral em -Y, prova a profundidade), `peca_horizontal_que_so_encosta_no_x_varrido_nao_entra` (os dois lados),
  `tabela_do_b1_cobre_gaveta_frente_fundo_e_fechamento` (com gaveta e fundo deitados), `ponta_em_cada_valor_da_altura_400_tem_face_la`,
  `so_chapa_projeta_no_trecho`, `tubo_sai_entre_as_chapas_com_o_eixo_da_chapa_da_direita`, `tubo_sem_furos_conta_como_nao_desenhado`,
  `titulo_do_trecho_so_leva_o_trecho_quando_o_movel_tem_mais_de_um` e `ressalvas_zeradas_nao_avisam_e_as_ligadas_avisam_na_ordem`.
  `editor/tests/marcenaria_externa.rs` (6): cotas gerais em todos os pontos de partida; bancada da
  cena em reto e em L; fundo fora do quadro lateral nos retos (ao menos 8 pontos com fundo); nos três diagonais, fundo
  só nos vãos; prateleira do canto com porta em L fora das duas folhas; `Id` únicos em todos. No `marcenaria_m1a.rs` a
  externa saiu da lista de "ainda não disponível", e a prova de prancha e de ligação mantida passou para a ficha de
  peça.
- **Pendências.** Nenhuma nesta correção.

### D8, M2 e M3: vista interna e corte do móvel

- **Coordenadas**: sistema reto do trecho, sem somar caixa nem folga (interna h = x, v = z; corte h = -y, v = z),
  arredondadas ao µm em `trecho::projetar_no_trecho`. Só `Chapa` projeta; ligação a `Movel` é mantida.
- **Cadeias**: limites em µm, lidos das chapas gravadas; pontas da caixa do trecho mais as faces das peças que cruzam
  a linha; por isso a soma fecha. Frentes e `Fechamento` fora da caixa; `Regua` dentro.
- **Texto curto**: regra do A3 (279 = 2, `texto_movido`). Religar carrega o texto e aumenta as casas da cota que
  andou, mas não refaz a escolha do lugar nem as casas das vizinhas: regerar refaz.
- **Interna**: a regra de tapar é a da externa, sem exceção para o `Fundo`. Peça com chanfro tapa só com o pedaço que
  fica à frente da outra. Uma cadeia por coluna com divisão própria; a última coluna sai à direita.
- **Corte**: posição vazia = meio do primeiro vão; se ali o plano não corta nenhuma frente e há frente à direita no
  mesmo vão, entra 5 mm nela (borda lida da chapa gravada). Sem frente à direita, fica no meio. Posição à mão é exata,
  e o campo continua vazio no arquivo. Rasgo reto e rebaixo retangular tiram o entalhe; furo é ignorado.
- **Tubo do cabideiro**: lido dos furos do suporte da chapa da direita, sem o motor.
- **Pendências**: gaveta de coluna do meio tem a linha de extensão cruzando a coluna vizinha; correr por fora não foi
  conferido.

### D8, M4b: balões (com as correções das rodadas 1 e 2)

- **O que sai**: um balão por peça visível (externa, interna e corte), com o número da chapa. Número 0 vira "?" em
  vermelho, com contorno duplo; três dígitos ou mais, cápsula. Texto de 2,5 mm de papel; círculo de 3 mm de raio.
- **Região que a peça vê**: `projecao::partes_visiveis_da_peca`, uma peça por vez (com `vistos_do_quadro` feito uma vez
  por quadro), usa `preparar` e `tapadores_de` da regra das linhas. Folgas (`Folgas`): externa, 2,5 mm contra as
  arestas de quem tapa e 1,25 mm contra a própria silhueta; interna, 1,25 nas duas; corte, 0,2 mm contra a
  silhueta (`FOLGA_NO_CORTE`: nada tapa a seção). A âncora é a de maior folga.
- **Área**: ponto que já vale numa parte anterior da mesma peça entra nos pontos, mas não soma área de novo.
- **Quadro**: na externa, o de maior área visível (1,001 para trocar). Interna e corte têm um quadro só. Peça cuja
  conta estoura não é avaliada e vai para o aviso.
- **Lugar**: dentro da parte, por distância à âncora, sem chamada. Fora, com chamada: para cada âncora (a de maior
  folga e, depois, perto de 1/4, 3/4, 1/8, 7/8, 3/8, 5/8, 1/16 e 15/16 do lado mais comprido), à distância
  `max(5; a + 2)` mm de papel (`a`: meia largura do balão) e de 2 em 2 até menos de 30, em 16 ângulos (o "?", com
  a = 3,6, começa em 5,6 mm). Quatro passadas (`PASSADAS`): (1) com caixas e segmentos; (2) com textos (inclusive os
  balões postos), chamadas e segmentos do móvel, sem a caixa inteira das cotas, que só barram o texto dela; contra
  segmento, a caixa é a do contorno do balão, sem a folga de 0,5 mm de papel; (3) com caixas, sem segmentos; (4) só
  com textos e chamadas. Entre uma passada e a seguinte, todas as peças passam pela anterior. Sem lugar: fica para o
  fim, centrado na âncora, sem chamada.
- **Texto**: cada texto ganha 1 mm de papel de folga nos obstáculos (`FOLGA_DO_TEXTO`). O balão não encosta nele.
- **Ponto**: o círculo de 0,4 mm marca a ponta da chamada; balão sem chamada não tem ponto.
- **Limite**: 400 balões por vista. A lista, já na ordem, é cortada em 400; o resto fica sem balão, com
  `LimiteDeTrabalho`. Dois saldos separados, 40 000 000 cada: avaliar (`ORCAMENTO_DA_AVALIACAO`) e colocar
  (`ORCAMENTO_DA_COLOCACAO`). Acabou o de avaliar: as já avaliadas são colocadas e as outras ficam sem balão. Acabou
  o de colocar: as que sobram ficam sem balão. Peça sem lugar sai em `EtiquetaSemLugar`, também quando é só o "?".
  O aviso de limite termina com " A conta pode incluir peças escondidas nesta vista." só quando a conta de avaliar
  deixou peça de fora; o teto de 400 e o saldo de colocar não põem essa nota.
- **Custo**: a avaliação cobra 1 por tapador guardado e por aresta testada; o teste de tapar tem atalho pela caixa.
  Saldo gasto medido na rodada 3 (de 40 000 000 cada): pior ponto de partida na colocação, Closet em L a 1:25, vista
  interna, 1 917 117 (4,8%); pior na avaliação, 8 040 867 (20,1%, externa); grade de 401 peças (`cad2d`): colocação
  1 090 080 (2,7%) e avaliação 7 967 117 (19,9%).
- **Medida da rodada 3**: balões de fora que tocam segmento do móvel a 1:20: 15 antes, 2 depois (Gaveteiro 4 -> 1,
  Closet em L 5 -> 1); a 1:10, 0 e 0. Sem lugar: 0 a 1:10 e a 1:20; a 1:25, 11 -> 9. Tabela e teste em
  `tabela-sem-lugar.txt` (`tabela_de_lugar_...` e `tabela_de_baloes_de_fora`). O teste `nenhum_balao_sobre_outro_...`
  confere todo ponto de partida e escala, sem os balões do aviso de sem lugar.
- **Perda**: a peça que só aparece em fresta fica sem balão na externa, sai na interna e no corte, e o caderno (M5b)
  lista a que ficar sem balão em todas.
- **Medida**: o desenho sai em `AX-TEXTO`. `origens` leva o texto de cada balão que foi mesmo desenhado (o teto de
  entidades pode recusá-lo), com a chapa dele. A tela da planta usa isso; a marcenaria ainda não. A prancha liga o
  campo `ParametrosVista::baloes`; o padrão é desligado, e com ele a vista sai como antes.
- **Tabela e desenhos**: `detalhamento-moveis/m4b/tabela-sem-lugar.txt`; os SVG de conferência estão na mesma pasta,
  gerados pelo teste ignorado `desenhos_para_conferir`.
- **Pendências**: NaN não chega à vista (o modelo recusa), então não há teste de NaN. Chamada pode passar por baixo
  de balão sem lugar: ele é posto por último, centrado na âncora, e o aviso diz que ficou sobre a peça.

### D8, M5b: caderno dos móveis (fechamento, correções 4)

- **Módulos**: `cad2d/src/caderno/marcenaria.rs` (plano, digital, pendências, geração); `caderno/nucleo.rs` (chaves internas do carimbo); `editor/src/sessao/saidas.rs` (prévia e sessão). `gerar_caderno_dos_moveis` monta o plano; `aplicar_caderno_dos_moveis` grava; `pendencias_do_caderno(Marcenaria)` lê o carimbo.
- **Plano**: "Índice dos móveis" primeiro, na menor folha; depois as pranchas de cada móvel, na ordem do caderno. Folha e escala automáticas: a menor folha em que as vistas cabem na faixa 1:10 a 1:25 (decisão 20); uma escala por móvel; quadros em 1:1. A folha "M-01 de N" conta só as do caderno dos móveis. Fita que não cabe em uma linha usa duas (decisão 27).
- **Nomes**: "{número} {nome}"; repetido ganha " #2", " #3"; o " (n)" é checado também contra os rótulos que já têm " #k". Todo rótulo começa por "A-01" ou "A DEFINIR", então os nomes das pranchas não entram na conta (correções 4, item 4).
- **Rótulo da prancha editada (decisão 32)**: cada prancha de móvel leva `ROTULO_DO_MOVEL` (chave interna). Ao gerar, na mesma transação, a editada preservada troca o começo do nome da prancha (`velho` ou `velho (n)`) e o dos títulos de vista desse móvel (`velho: `); `ROTULO_ANTIGO_DO_MOVEL` guarda os antigos que ainda são citados (um por linha). A citação ignora o que é `novo` ("A-01 Armário alto" não cita "A-01 Armário"). A prévia diz `retituladas`. Pendências: a não editada com rótulo gravado diferente é "mudou"; a editada que ainda cita um rótulo velho ("cita o nome antigo do móvel") pende, se o móvel não está em "mudou".
- **Registro (`MOVEIS_DO_CADERNO`, `_2`...)**: `uuid:digital` de cada móvel em todas as pranchas dele; quem não tem prancha vai às do índice (36 por prancha) ou, sem índice, às primeiras. Até 2.000 caracteres por chave, 8 chaves por prancha.
- **Digital (`digital_com_versao`)**: FNV-1a de escrita direta. Entra `VERSAO_DO_DESENHO` (1): subir a versão faz todo móvel "mudou" até gerar de novo. Entra o que o caderno desenha: móvel sem posição, encosto, etiquetas e próximo número; receita sem `motor` e `proximo_no`; chapas e ferragens sem etiquetas (a furação entra, decisão 31); materiais das fitas e das arestas de recorte; itens de ferragem com a regra do tubo de cabideiro (seção e desconto) e se a regra é suporte de cabideiro. Digitais de versões anteriores não batem.
- **"Mudou" (`MovelMudou`)**: o móvel mudou se alguma prancha NÃO editada dele tem digital diferente da de agora, ou se nenhum registro dele é igual a ela. Texto: "...gere o caderno de novo com ele marcado" (com "e o índice ligado" se não tem peças).
- **Em dia, com prancha editada atrás** (só a editada com registro diferente é conferida):
  - (a) cada janela dela: `caixa_desenhada` mais 12 mm de papel embaixo (quadro, sem acréscimo) e tolerância de 0,05 mm; não cabe: "não cabe mais na janela";
  - (b) vista vazia: "ficou vazia" (nunca "não cabe"); janela apagada não pendura nada;
  - (c) falta página: cada trecho (interna, corte) e cada página de quadro (peças, ferragens) que o móvel tem hoje tem de estar numa janela do caderno, de qualquer prancha; senão "O caderno não mostra {vista} do móvel {rótulo}; gere o caderno de novo com esse tipo de vista ligado.".
- **Apagado**: "gere de novo", uma só, se uma prancha não editada o registra (ou se um índice editado o registra e não há índice novo não editado); "apague a prancha" por prancha editada com a janela dele, quando o dono (o primeiro do registro) foi apagado; "apague a janela dele", quando o dono existe (correções 6, item 4); prancha editada sem a janela dele não pende.
- **Móvel sem prancha própria** é citado na primeira prancha de índice não editada; sem ela, "Índice dos móveis".
- **"Não cabe" gravado**: a folha fixa vai em `NAO_CABE_FOLHA_FIXA_MOVEIS`, e a prancha editada usa o texto neutro. Na editada, cada vista da prancha que não cabe de agora pende com o nome de agora (o gravado pode ter mudado de nome).
- **Falta página**: a vista do tipo que não desenha nada (sem peças no trecho) não falta; sai só "ficou vazia".
- **"Gere de novo" sem prancha não editada**: "gere o caderno dos móveis de novo com o índice ligado, ou apague a prancha \"{nome}\""; com pranchas não editadas citando o móvel, "... ou apague ..." sem o índice (plural: "as pranchas").
- **Folhas do índice**: "Índice: as folhas do móvel {rótulo} não couberam na coluna." sai na geração inteira (em `plano.avisos`). Com A4 em pé, duas pranchas editadas no meio da numeração de um móvel já bastam (uma não basta).
- **Janelas**: folga de 2 mm na janela sem título; 14 mm com título (12 de título mais 2).
- **Prévia**: `PreviaDoCadernoDosMoveis::avisos_omitidos` diz quantos avisos ficaram fora dos 200.
- **Testes**: `cad2d/tests/caderno_moveis.rs` (70 testes; `digital_muda_so_com_o_que_o_caderno_desenha` tem 23 casos), `caderno_nucleo_m5a.rs` (chaves internas) e `editor/tests/caderno_moveis.rs`. Provas de quebra em `m5b/provas-r3.txt` e `m5b/provas-r4.txt`.
- **Limite conhecido**: a prancha editada preservada de um móvel não aparece na lista "Folhas" (M-n) dele; só conta no número. A paginação do quadro de ferragens é a mesma das peças (28 linhas por página). Quadro com a página 1 editada, regerado com o móvel desmarcado, perde a página 2 sem aviso. Índice editado à mão e anotação livre dentro da prancha são texto parado: a conferência não os lê. Dois móveis de NOME igual, com prancha não editada, que trocam de número levam o campo de carimbo digitado à mão para a prancha de mesmo nome. Teto do campo: `ROTULO_DO_MOVEL` e `ROTULO_ANTIGO_DO_MOVEL` cabem em 2.000 caracteres (`modelo::MAX_CARACTERES_DO_CAMPO`); com nomes longos, umas dezenas de móveis por prancha editada, e as linhas que não cabem saem (o dono fica), então os títulos desses móveis trocam, mas o campo não os lista. Janela colada de um móvel cujas pranchas foram apagadas à mão antes de renumerar: não há rótulo desse móvel no mapa do caderno, e a troca do título dessa janela não está coberta por teste.
- **Medição** (`medicao_do_caderno_dos_moveis`, release, 4 núcleos, máquina livre): 300 móveis (921 pranchas, 1.956 vistas): gerar 10,3 s, regerar 10,3 s, pendências 69 ms; 100 móveis: gerar 2,9 s. O setup de inserir 300 móveis (159 s) fica fora do caderno.
- **Tamanho do arquivo**: 300 móveis dão 27,5 MiB de JSON antes e 31,4 MiB depois da correção, ou cerca de 0,105 MiB por móvel: cabem uns 2.400 móveis em 256 MiB (computador) e uns 600 em 64 MiB (iPad).
- **Correções 5, parte A** (`m5b/correcoes-5a.md`): o dono da prancha é o PRIMEIRO móvel de `MOVEIS_DO_CADERNO`; sem dono (móvel apagado), a prancha não retitula nem pende rótulo. `ROTULO_DO_MOVEL` e `ROTULO_ANTIGO_DO_MOVEL` têm uma linha `uuid=rótulo` por móvel, separada no primeiro `=`; a editada guarda as janelas de outro móvel, e o mapa do caderno cobre a janela posta depois da geração. `rotulos_das_pranchas` usa o mapa de desenhos de quem chama (desempenho).
- **Correções 5, parte B** (`m5b/correcoes-5b.md`): a citação também pega o NÚMERO velho como palavra inteira, quando o número mudou ("A-01: vista frontal" com o móvel virando A-05); "A DEFINIR" não tem número; a tabela de casos está no teste `cita_pega_o_numero_velho_so_como_palavra_inteira`. Nome trocado que passa de 200 caracteres (`modelo::MAX_CARACTERES_DO_NOME`) não troca, e a pendência avisa. O nome do `Desenho2D` da prancha e o da vista acompanham a troca, como `renomear_prancha` e `renomear_vista`. O texto da pendência termina em "gere o caderno de novo; se continuar, corrija o nome da prancha ou o título da vista". Provas de quebra em `m5b/provas-r5.txt`.
- **Correções 6** (`m5b/correcoes-6.md`): as funções de troca não trocam o que já tem o rótulo novo (prancha: `novo` ou `novo (n)`; vista: `novo: `), então o sufixo não cresce a cada geração; `texto_de_rotulos` corta nas linhas inteiras que passam de `modelo::MAX_CARACTERES_DO_CAMPO`, o dono primeiro; prancha de índice editada com janela de marcenaria entra na troca das vistas (o nome da prancha de índice não muda); a pendência de móvel apagado com o dono ainda existente manda "apague a janela dele". Provas em `m5b/provas-r6.txt`.

### D8, M6: caderno dos móveis pela janela (`app`, `editor`)

- **Módulos**: `app/src/caderno_moveis_ui.rs` (a tela, a fila da prévia, a função pura da chegada da resposta, o gancho de captura) e `app/ui/caderno_moveis.slint`; `editor/src/sessao/saidas.rs` (`preparar_caderno_dos_moveis`, `TrabalhoDoCadernoDosMoveis::executar`, `aplicar_caderno_dos_moveis_pronto`, `conteudos` da prévia); `prancha_ui.rs` (`abrir_exportar_com`, só as pranchas pedidas marcadas).
- **Menu**: Fabricação (modo marcenaria), primeiro item "Caderno dos móveis…", com separador. Desabilitado em somente leitura e durante importação.
- **Prévia**: 500 ms depois da última mudança (o `Adiamento` da arquitetura). Cada pedido tem número; só o número da última mudança vale. Uma thread por vez: o pedido que chega com uma rodando fica no lugar do que esperava (`Fila`). A chegada da resposta é a função pura `chegada` (tela + fila + resposta -> resultado que vale + próximo pedido). Se a janela está ocupada, a resposta tenta de novo em 50 ms, até 40 vezes. Pânico vira "Prévia não calculada: …" (`conta_com_guarda`).
- **Controles e prévia**: `espelhar_controles` (abrir, mudar, aplicar, gravar) e `espelhar_previa` (resumo, listas, mensagem, botões). A prévia não recria os controles; cada modelo só é trocado se o conteúdo mudou (`se_mudou`).
- **Linhas da prévia**: "A-01 Balcão (2) · A3 paisagem · 1:10 · interna, corte e peças"; sem escala (índice e quadros) a escala some. A lista da prévia vai até 200 pranchas; a dos móveis é um `ListView`.
- **Aplicar**: grava `caderno-moveis.json` (falha: aplica e avisa), mostra "Gravando as pranchas…", deixa a janela desenhar (30 ms) e aplica o pronto. A tela continua aberta, com "Caderno dos móveis gerado: N pranchas[, k editadas à mão preservadas]." e a prévia recalculada. Com a gravação em curso, a tela ignora mudança, exportar e fechar.
- **Exportar PDF…**: fecha a tela, conclui a edição de móvel se houver (como o Concluir), vai para a aba Prancha e abre o diálogo de exportar com só as pranchas do caderno dos móveis marcadas. Sai o que está gravado; o texto ao lado dos botões diz isso quando há mudança não aplicada.
- **Troca de projeto**: `substituir` fecha a tela e limpa o pedido guardado (`abandonar`); a conta que roda termina e a resposta é jogada fora.
- **Identidade**: o pronto guarda `identidade()` da sessão e a versão. Pronto de outra sessão na mesma versão dá o erro da versão, e nada muda (`pronto_de_outra_sessao_na_mesma_versao_da_erro_e_nada_muda`).
- **Fase**: a do `caderno-moveis.json`. Não há função em `cad2d` que leia a fase das pranchas do caderno dos móveis (só existe a da arquitetura), então a fase do arquivo é usada.
- **Testes**: em `app`, 30 do caderno (agrupar, marcar, seleção, seletores, resumo, avisos, chegada da resposta com os casos da fila, pânico, linhas, mensagem, rótulo com parte marcada, `se_mudou`, exportar só as pedidas). Em `editor/tests/caderno_moveis.rs`: previa de conteúdos, pendências por conteúdo, pranchas do caderno com editada, arquitetura e prancha à mão, somente leitura antes de preparar, mensagem igual à da geração, `retituladas == 0`.
- **Não coberto por teste**: troca de projeto fechar a tela, a gravação bloqueando clique, e a caixa de escala aberta durante a prévia (o caso de a lista fechar aos 500 ms; o clique rápido não abriu a lista nem na versão anterior).
- **Capturas** (`m6/capturas/`, Xvfb): `abrir` (prévia, linhas com conteúdo, dica), `aplicar` (mensagem depois de aplicar), `exportar` (o diálogo na aba Prancha com as pranchas do caderno marcadas, lista rolada), `aplicar-720` (1280x720, tela inteira). Também conferido: traço e "Ambiente 1 · 2 de 4" ao desmarcar dois móveis.
- **Gancho de captura**: `AXIORDOS_TESTE_CADERNO_MOVEIS` com `abrir`, `abrir-aplicar`, `abrir-aplicar-exportar` e `calculando` (abre sem começar a conta; para a captura de "Calculando a prévia…"), só em compilação de teste.
- **Fora**: sem mudança de formato, de `chapas`, de `cad2d` ou de dependência. Esc não fecha a tela (igual à arquitetura).

### D8, M7a: ficha de peça (desenho)

- **O que é:** `crates/cad2d/src/vistas/marcenaria/ficha.rs`. A vista `FichaDePeca { chapa }` desenha a peça com
  furos, rasgos, rebaixos e recortes, cotados a partir do zero (canto L1/C1). Blocos de cima para baixo: a face
  principal (sempre), a oposta (só com usinagem na face Verso, espelhada: `x de desenho = comprimento - x`), e cada
  borda C1, C2, L1, L2 que tem usinagem. Cabeçalho com número, medidas finais, material, fita e veio; legenda no fim.
- **Letras:** uma letra por tipo (espécie e medidas), a mesma na ficha inteira. Ordem: faces Principal, Verso, C1,
  C2, L1, L2; em cada uma, furo < rasgo < rebaixo < recorte, e depois as medidas.
- **Valores:** 0 sempre; furo no centro; rasgo paralelo, os limites do retângulo; rasgo inclinado, `de` e `ate`;
  rebaixo e recorte, os vértices. Fora de 0 e do tamanho da face (que já está na cota total, a não ser numa borda).
  Teto de 150 por eixo e bloco, e de 600 letras por bloco, com aviso.
- **Leque:** os textos de um eixo ficam a pelo menos 2,8 mm de papel (mínimos quadrados com o passo, em
  `leque`, depois uma passada para a frente).
- **Cota total:** comprimento em cima (de C2) e largura à direita (de L2), ligadas à chapa com
  `ReferenciaObjeto::Chapa`. `projetar` devolve o canto da chapa na face principal, então `religar_cotas` acompanha a
  mudança de medida. Só sai com cotas ligadas no desenho.
- **Avisos:** peça sem corpo (vista vazia); usinagem inválida fica de fora; usinagem que passa da borda; valores ou
  letras acima do teto; letra sem lugar; dado A DEFINIR (número, material ou fita); cabeçalho cortado.
- **Sem mudança de formato nem de motor:** `VERSAO_FORMATO` continua 26, `VERSAO_MOTOR` continua 14, e `chapas`
  não muda. `ainda_nao_disponivel` fica em `mod.rs` com `#[allow(dead_code)]`, sem uso por enquanto.
- **Testes:** `crates/cad2d/tests/marcenaria_ficha.rs` (exemplo do contrato com números, valores conferidos em todas as
  chapas a 1:5 e 1:10 sem texto sobreposto, letras e legenda, rasgo que passa da borda, recorte de canto e chanfro
  espelhados, passante só na face gravada, chapa sem corpo, teto de 150 valores, cota ligada, determinismo e ids).
  Testes de unidade do `leque` e das contas de rasgo em `ficha.rs`. Os testes de `marcenaria_m1a.rs` que esperavam
  o aviso da ficha foram trocados por provas de outro motivo real (chapa de outro móvel).
- **Correções 1 e 2 (7a1 e 7a2):** a borda C2 e a L1 são espelhadas (zero à direita, `espelhado()` explica a conta);
  o C2 da principal fica a 12,5 mm de papel do contorno e o L2 a 11 mm, cada um depois da cota dele; os nomes das
  pontas das faixas a 4,5 mm (não encostam no círculo do zero); a letra de furo segue a regra da rodada 4, abaixo; rasgo
  com menos de 2,6 mm de papel de largura leva a letra fora do eixo, do lado do centro da face; o contorno que não
  termina avisa `LimiteDeTrabalho`, e a peça de 1 µm de lado avisa `PecaNaoDesenhada`; o cabeçalho corta só o nome;
  profundidade fora da espessura avisa; com cotas desligadas, só as duas cotas totais somem.
- **Correções 4 (7a4, última rodada do desenho):** (1) a letra de furo sai por uma regra só, em `lugar_da_letra`, função pura que recebe tudo por parâmetro (`Busca` e `Zona`). Para cada passo k = 0, 1, 2, 3 e 4 mm de papel depois de raio + 1,6, as oito direções (na face larga: NE, NO, SE, SO, L, O, N, S; na faixa de borda: N, NE, NO, L, O, SE, SO, S). Fica o primeiro lugar que cumpre: (a) não toca letra posta, caixa de furo do bloco nem o círculo do zero; (b) não toca rasgo paralelo a um eixo; (c) na face larga, cabe no retângulo com 0,3 mm de papel de folga; na faixa, cabe dentro dela (0,2 de folga) ou acima do contorno (0,2 de folga, topo a no máximo 4,8 acima); (d) leitura certa: o centro da letra está mais perto do próprio furo que de qualquer furo de outro tipo do bloco, com 0,3 mm de papel de sobra; (e) a linha fina (k > 0) não cruza caixa de outro furo nem letra posta. Sem lugar, a busca larga, nesta ordem, (b); (b, e); (b, e, c). (a) e (d) não caem. Se ainda não há, sai no primeiro passo em que alguma direção cumpre (d), com a de menos toques, e conta em `sobrepostas` (o aviso). (2) Cabeçalho: se a medida final ou o material já passa da coluna, as linhas 1 e 2 cortam a linha inteira pelo fim (`tabela::cortar`), em vez de sair vazias. (3) Testes: a torre lateral (2100), a base do L (1464, Ø15 em x = 1430) e a divisória com L2 de mais três furos entram na lista das peças reais, a 1:5 e 1:10, com (i) a letra mais perto de cada furo ser a do tipo dele (uma letra por tipo, tipos diferentes com letras diferentes), (ii) nenhuma letra tocar outra caixa, o círculo do zero, um furo ou o contorno da faixa de borda, e (iii) nenhum aviso `EtiquetaSemLugar`. Cabeçalho com material de 80 caracteres; `segmento_toca` tem teste de unidade. Provas por defeito: sem (d), cai (i) na lateral a 1:10; sem (c) nas bordas, cai (ii) na divisória a 1:5. (4) Imagens: `m7/caderno-com-fichas.pdf` (37 páginas, 26 com ficha), e as `m7/pagina-1-base-e-travessa.png` (página 6), `pagina-2-torre-2100.png` (20), `pagina-3-balcao-em-l.png` (29) e `pagina-4-frente-de-gaveta.png` (13), a -r 130. Vistas a -r 130, as páginas 6, 20, 21, 22, 29 e 32: em cada uma, a letra de x = 9, de x = 895 e das bordas L1 e L2 está ao lado do furo do tipo dela.

### D8, M7b: ficha de cada peça no caderno e na tela

- **O que é:** a opção "Ficha de cada peça" do caderno dos móveis (`OpcoesDoCadernoDosMoveis::incluir_ficha_de_peca`,
  padrão desligada; `VistasDosMoveis::ficha_de_peca` para a escala e a folha). Uma ficha por chapa com usinagem, depois
  dos quadros do móvel, com `Grupo::Sozinha` e o arranjo que já existe (`pranchas_do_movel`). Nome: "{rotulo}: ficha da
  peça {numero}"; sem número, "ficha da peça sem número", "... sem número 2", e assim por diante.
- **Quem escolhe quais:** `chapas_com_ficha` (em `vistas/marcenaria/quadro_de_pecas.rs`) são as chapas do móvel com
  usinagem e as três medidas maiores que zero, na ordem do quadro. Peça sem usinagem fica inteira no quadro de peças.
- **Escala própria:** `Modo::Propria` (escala automática da ficha) passa por `escolher_automatica` só com a própria ficha,
  na faixa de 1:5 a 1:10 (`FAIXA_DA_FICHA`, que não é `opcoes.faixa`). A ficha não entra em `autos`: não muda a escala
  das vistas do móvel. Com escala fixa, `Modo::Fixa`. Se a escolha desceu além de 1:10, um aviso por ficha; a escala desce pela lista normalizada até caber, como nas outras vistas.
- **Pendência:** a conta de "falta página" (`pendencias_do_caderno_dos_moveis`) usa as opções com a ficha ligada. Uma
  prancha editada que mostra fichas acusa a peça nova com furação ("ficha da peça N"); prancha editada sem ficha não acusa nada.
- **Aviso do móvel:** a mesma mensagem para mais de 6 vistas lista 6 e "e mais N" (`lista_de_vistas`).
- **Editor:** `conteudo_da_prancha` junta as fichas num item só, no fim: "ficha da peça 3", "fichas das peças 3, 4 e 7",
  e acima de 8 as 8 primeiras e "e mais N" (`texto_das_fichas`).
- **App:** a sexta linha (índice 5) da tela, com a lista de escala própria (1:2, 1:5, 1:10, 1:20, mais a fixa gravada).
  `tem_escala(vista)` é falso só para os quadros (3 e 4); `denominadores_da_vista` separa as duas listas;
  `recriar_as_linhas` também olha a lista da ficha. Modo de captura `fichas` (`AXIORDOS_TESTE_CADERNO_MOVEIS=fichas`).
- **Sem mudança de formato nem de motor:** `VERSAO_FORMATO` continua 26, `VERSAO_MOTOR` continua 14, `VERSAO_DO_DESENHO`
  continua 1. A digital do móvel já leva as usinagens, então o móvel que ganha um furo fica "mudou".
- **Testes:** `crates/cad2d/tests/caderno_moveis.rs` (ficha desligada, uma por chapa na ordem, escala 5 e 10, escala e folha
  fixas, aviso de não cabe de 1:5 a 1:10, nomes sem número, arquivo antigo e inválido, ida e volta, ids, "mudou",
  pendência da editada), `crates/editor/tests/caderno_moveis.rs` (prévia e desfazer), `saidas.rs` e `caderno/marcenaria.rs`
  (textos de unidade), `crates/app/src/caderno_moveis_ui.rs` (listas e recriação das linhas) e
  `crates/app/src/marcenaria_quadros_teste.rs` (em todos os pontos de partida, toda coordenada das usinagens aparece nas
  cotas da ficha, pela regra do M7a: rasgo pelos limites da largura, rebaixo e recorte pelos vértices).
- **Tempo (100 móveis, `medicao_da_ficha_de_peca_com_cem_moveis`, `--release`):** sem a ficha, 307 pranchas, preparar e
  executar 4,4 s, gerar 3,7 s; com a ficha, 1.187 pranchas (896 com ficha), 5,2 s e 5,0 s. Fica em cerca de 1,2 a 1,3 vez
  o tempo sem ficha, abaixo de 4 vezes. Nada foi otimizado.
- **Provas por defeito:** com a ficha em `autos`, a escala das outras vistas cai de 1:10 para 1:20 e
  `ficha_nao_muda_a_escala_das_outras_vistas_do_movel` cai; sem o item da "falta vista", cai
  `ficha_editada_com_peca_nova_com_furo_pende_e_editada_sem_ficha_nao_pende`.
- **Capturas:** `m7/tela-abrir.png` e `m7/tela-fichas.png`.
- **Correções 2 (7a2):** o caderno usa o desenho da ficha do M7a já corrigido (posições e letras). O PDF do
  `quatro.axarq` com fichas, gerado sem pendências, está em `m7/caderno-com-fichas.pdf`.
- **Correções 3 (7a3):** (1) o centro do C2 da principal é `max(meio da peça; fim do título "FACE PRINCIPAL" + 4 mm de
  papel)`, uma regra só (`x_do_c2_na_principal`); na peça de 177,8 o C2 sai depois do título. (2) Na busca do lugar da
  letra de furo nas faces largas, as caixas dos rasgos paralelos a um eixo (o retângulo inteiro) contam como obstáculo.
  A ordem de busca desta rodada foi substituída pela regra única das correções 4 (7a4).
  A letra do próprio rasgo continua no centro dele. (3) O teste `ficha_escala_cinco_quando_cabe_em_a3` usa uma peça extra
  de 500 x 300 com um furo: a "peça 1" do balcão de teste muda de número de um processo para outro (ordem de
  `chapas_do_movel`), e a Porta de 820 de altura dá 235,97 mm de papel a 1:5, contra 221 mm úteis em A3; ela desce a 1:10,
  como deve. A prévia do editor passa a conferir "ficha da peça 5" e "fichas das peças 9 e 10".
  Testes: `marcenaria_ficha.rs` (peças estreita, travessa e de 60 x 60 no teste de sobreposição; letra de furo fora dos
  rasgos da Base e da travessa a 1:5 e 1:10; C2 da peça estreita). Na peça de 60 x 60 a 1:10 nenhum lugar cabe inteiro na
  face, e a conferência de letra dentro da face é dispensada só para ela nessa escala.

### Nome da fachada (A7)

- **Regra:** o nome da fachada é o lado que ela mostra, a direção oposta ao olhar. `olhando_para: Sul` é "Fachada Norte"; `Norte` é "Fachada Sul"; `Oeste` é "Fachada Leste"; `Leste` é "Fachada Oeste". Quem olha para o sul vê a parede norte. O campo gravado `TipoDaVista::Fachada { olhando_para }` não mudou de sentido nem de formato: só o nome escrito. A função é `vistas::nome_da_fachada` (`crates/cad2d/src/vistas/arquitetura.rs`). O título no desenho segue o nome ("FACHADA NORTE" na folha "Fachada Norte").
- **Elevação de cômodo** ("Elevação Norte") continua sendo o olhar.
- **Ordem das folhas do caderno:** Norte, Sul, Leste, Oeste pelo nome. O primeiro é `olhando_para: Sul`.
- **Nome sugerido no editor:** `nome_padrao_da_vista` usa o mesmo nome.
- **Nome antigo em folha editada:** o programa antigo gravava "Fachada X" com o olhar em X. Na regeneração, uma folha preservada (editada) que ainda usa esse nome gera o aviso `A folha «…», editada à mão, usa o nome antigo: ela mostra o lado …. Confira o nome dela.`, uma vez por folha. O nome da folha não muda. Folha feita à mão fora do caderno não recebe aviso. A tela mostra os avisos da aplicação em `crates/app/src/saidas_arquitetura_ui.rs`.
- **Testes:** `crates/cad2d/tests/fachada_nome.rs` (porta só na parede norte, título, regeneração a partir de nomes antigos, aviso uma vez) e `crates/editor/tests/fachada_nome.rs` (nome sugerido e elevação).

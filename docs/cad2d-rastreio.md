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
   projeto passou de 1 para 2, com conversão em `arquivo`.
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
   bytes pararem de mudar, e os avisos são os da primeira passada. Com isso gravar, ler e
   gravar de novo dá os mesmos bytes nos 47 arquivos de referência.
8. **Ganchos.** `Ganchos` (`redesenhar_cota`, `gerar_bloco_cota`, `garantir_bloco_de_seta`,
   `nome_da_seta`, `ligacao_por_posicao`) com o padrão da etapa 1: nada é redesenhado nem
   criado. Cota sem bloco `*D` não é gravada (aviso); cota marcada como `desatualizada` é
   gravada com o desenho antigo (aviso).
9. **Texto 1252 ambíguo.** Ver o item 1 de "Comportamento herdado".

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
| `robustez::documento_qualquer_vai_e_volta`, `texto_qualquer_volta_igual` (proptest) | documentos pequenos quaisquer e textos com acento do 1252 e de fora dele |
| `cotas::cota_sem_bloco_nao_e_gravada_e_avisa`, `documento_novo_grava_o_standard`, `arquivo_sem_standard_continua_sem` | o que o Pascal conferia com `Cad.Cotas`, na parte que não depende dele |
| `folhas_e_janelas::contorno_da_janela_e_um_id_da_mesma_folha` | o contorno da janela é um `Id` da mesma folha |
| testes de unidade em `src/` (`texto`, `documento`) | número do DXF, `\U+XXXX`, texto 1252 ambíguo, linhas do texto, DIMLFAC |

Também há, fora do `cad2d`, os testes da conversão do formato 1 para o 2 (`arquivo`) e do
`Desenho2D` (`modelo`).

## Auditoria com ezdxf

O CI (Linux) instala `ezdxf==1.4.5`, grava os 47 arquivos de referência com
`cargo run -p cad2d --example gravar_referencias` e roda
`crates/cad2d/tests/auditar_ezdxf.py`: cada arquivo tem de abrir, ser R2000 (`AC1015`) e ter
**zero erros** em `doc.audit()`. O ezdxf é só ferramenta de teste.

## Entidades que o leitor não lê

Entram na lista de "Entidades não lidas nesta versão (tipo: quantidade)" dos avisos e não são
gravadas:

- MLEADER, LEADER, MLINE, TOLERANCE, SHAPE;
- IMAGE, WIPEOUT, OLE2FRAME, PDF e outras referências externas;
- 3DSOLID e outros sólidos ACIS (REGION, BODY), MESH, LIGHT, proxies;
- POLYLINE antiga (com VERTEX e SEQEND) e qualquer outro tipo fora das listas abaixo;
- VIEWPORT fora do espaço do papel (aviso "VIEWPORT fora do papel");
- entidade marcada como espaço do papel dentro de bloco comum (aviso com a quantidade);
- bloco de referência externa ou com nome repetido (aviso "Bloco ... não lido").

Lidas e interpretadas: LINE, LWPOLYLINE, CIRCLE, ARC, TEXT, ATTDEF, ATTRIB (dentro de INSERT),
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
- DXF de referência (47 arquivos, ~24 MB) em `crates/cad2d/tests/dxf`, commit à parte.
- A suíte do `cad2d` leva poucos segundos em debug (o maior arquivo, o cad8 de 2,8 MB, vai e
  volta em menos de 2 s com as threads do teste), então não foi preciso `opt-level` nos testes.

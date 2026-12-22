# Licenças do leitor de DWG (etapa 0)

Este relatório cobre o que entra no programa por causa da biblioteca **acadrust 0.6.9**, usada pelo pacote `leitor_dwg` para abrir arquivos .dwg.

Como foi feito: comparei `cargo tree -p leitor_dwg -e normal --prefix none` com o `Cargo.lock` da `origin/main`, e li o campo `license` de cada pacote com `cargo metadata`. Só entram na conta as dependências normais (as de teste, como `proptest`, não vão no programa final).

## Conclusão curta

- **Nenhum pacote novo é GPL, LGPL ou AGPL.** Não apareceu copyleft forte. Nada a destacar como bloqueio.
- O único copyleft é a **MPL-2.0 da própria acadrust** (copyleft fraco, por arquivo). Pode ir num programa fechado.
- Há **um ponto para o parecer jurídico**: comentários no código da acadrust citam a LibreDWG (GPL) como fonte da ordem de campos de alguns formatos (detalhes mais abaixo).

## Pacotes novos na árvore (não existiam no Cargo.lock da main)

| Pacote | Versão | Licença |
|---|---|---|
| acadrust | 0.6.9 | MPL-2.0 |
| anyhow | 1.0.105 | MIT OR Apache-2.0 |
| byteorder | 1.5.1 | Unlicense OR MIT |
| encoding_rs | 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| multiversion_no_op | 1.0.0 | Apache-2.0 OR MIT |
| oem_cp | 2.1.2 | MIT |
| phf | 0.11.3 | MIT |
| phf_shared | 0.11.3 | MIT |
| ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 |
| whichever | 0.7.3 | MIT OR Apache-2.0 |
| whichever-macros | 0.7.3 | MIT OR Apache-2.0 |

"OR" quer dizer que podemos escolher uma das licenças. "AND" quer dizer que as duas valem (no `encoding_rs`, a parte BSD-3-Clause cobre as tabelas de codificação de texto).

Todas as outras dependências da acadrust (`bitflags`, `flate2`, `indexmap`, `memchr`, `nom`, `thiserror`, `syn` etc.) já estavam na main, na mesma versão, e todas são MIT, Apache-2.0, Zlib, 0BSD, Unlicense ou combinações disso (nenhuma GPL). `proc-macro2`, `quote`, `syn`, `thiserror-impl`, `multiversion_no_op` e `whichever-macros` rodam só na hora de compilar.

## Em linguagem simples

**MPL-2.0 (acadrust).** É uma licença "de arquivo". Duas obrigações, que valem **mesmo sem alterarmos nada** (MPL-2.0, seção 3.2): ao distribuir o programa (o executável), temos de **informar a quem o recebe onde obter o código-fonte** dos arquivos da acadrust que estão nele. Na prática: na tela "Sobre", dizer que o programa usa a acadrust 0.6.9, licença MPL-2.0, e dar o endereço do código-fonte (a página da versão 0.6.9 no crates.io ou o repositório dela), junto com o texto da licença ou o endereço dele. Se um dia alterarmos algum arquivo dela (fork), esse arquivo alterado continua sob MPL-2.0 e o código dele precisa ser **publicado** (disponibilizado a quem receber o programa). O resto do nosso programa, que só usa a biblioteca, continua nosso e pode ser fechado e comercial. Na etapa 0 não alteramos a acadrust (se ela tiver defeito, documentamos o achado) e ainda não distribuímos nada; o aviso na tela "Sobre" fica como tarefa para quando houver distribuição. Resolvido antes da distribuição: a tela "Sobre" cita a acadrust (MPL-2.0, com o endereço do código-fonte) e a ACadSharp (MIT), e o `LICENCAS-DE-TERCEIROS.txt` traz o texto completo.

**MIT / Apache-2.0 / BSD / Zlib / Unlicense.** Licenças liberais: pode usar em programa fechado, desde que o aviso de direitos autorais e o texto da licença acompanhem o programa. Na prática, isso vai numa tela "Sobre" / "Avisos de terceiros" do programa final.

**Código portado da ACadSharp (MIT).** O arquivo `THIRD_PARTY_NOTICES.md` da acadrust declara que o leitor e o gravador de DWG contêm código portado e adaptado da ACadSharp, licença MIT, copyright (c) 2021 Albert Domenech. Esse aviso (com o texto da licença MIT) deve aparecer na tela "Sobre", depois, junto do crédito do Slint e dos demais. Resolvido: o aviso completo está em `scripts/licencas/avisos-fixos.txt` e vai no `LICENCAS-DE-TERCEIROS.txt`; a tela "Sobre" cita a acadrust, a MPL-2.0 e a ACadSharp (MIT).

## Ponto para o parecer jurídico: citações à LibreDWG (GPL)

A LibreDWG é GPL. Não copiamos nem lemos código dela. Mas o código-fonte da acadrust (versão 0.6.9, pasta `src`) tem **19 linhas de comentário** que mencionam a LibreDWG, em 6 arquivos. Delas, **5 citam literalmente o `dwg.spec`** da LibreDWG como fonte da ordem dos campos (a busca ampla por "dwg.spec" sem diferenciar maiúsculas dá 33 linhas, mas 28 são só "DWG spec" genérico, ou seja, a especificação da ODA). São só comentários, sem trecho de código colado. Mesmo assim, fica o registro: a acadrust pode ter usado a LibreDWG como referência de layout, o que merece uma olhada de advogado antes de distribuir.

Onde e sobre o quê (caminhos dentro de `src/` da acadrust):

| Arquivo | Linhas | Assunto |
|---|---|---|
| `io/dwg/dwg_stream_readers/object_reader/entities.rs` | 9 | Sólidos 3D (ACIS/SAT): bit desconhecido, blocos de texto cifrado (cifra 159 menos o byte), estrutura dos "wires" (aramado) e bit de ponto presente |
| `io/dwg/dwg_stream_writers/object_writer/entities.rs` | 5 | Sólidos 3D (mesmos pontos, lado gravador); flags de multilinha (MLINE) e ordem dos campos de direção de anexo do MLEADER |
| `io/dwg/dwg_stream_writers/object_writer/objects.rs` | 2 | Tipos de valor de dados estendidos (XRECORD) e código de referência dos itens de dicionário |
| `io/dwg/dwg_stream_readers/header_reader.rs` | 1 | Fim do cabeçalho de variáveis do R2004 (campos opcionais) |
| `classes/mod.rs` | 1 | Numeração das classes (500 + índice); só diz que a LibreDWG e o AutoCAD leem assim |
| `io/dxf/writer/section_writer.rs` | 1 | Código 360 em chaves de dicionário (gravação de DXF) |

Resumindo: cerca de 12 das 19 linhas tratam de **sólidos 3D** (incluindo 2 em testes). Móveis em 2D e caixas simples provavelmente não passam por esses trechos, mas o código está no pacote de qualquer forma.

## memmap2

O `memmap2` (MIT OR Apache-2.0) **entra compilado** no programa porque a acadrust depende dele sempre (fora de WebAssembly) e não existe como desligar. Esse pacote já existia no Cargo.lock da main por outros caminhos, então não é novo. O nosso `leitor_dwg` **não usa mmap**: lê o arquivo inteiro para a memória (`Vec<u8>`) e entrega os bytes à acadrust.

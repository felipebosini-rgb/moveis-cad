# Licenças do leitor_rvt (prova R0)

> Atualização de 25/12/2026: a `rvt` passou da 0.29.0 para a 0.31.0, e com ela só o `cfb` mudou, de 0.16.0 para 0.17.0. Nenhum pacote entrou nem saiu, e as licenças são as mesmas. O `NOTICE` da `rvt` é igual ao da 0.29.0.

Este documento lista as dependências normais novas que a prova R0 trouxe para o `Cargo.lock`. Para cada uma, a versão vem do `Cargo.lock` e a licença vem do campo `license` do `Cargo.toml` do crate publicado no registro local do cargo. Nada foi alterado nas dependências.

## Resumo

- São 15 pacotes novos. Um deles é a própria biblioteca `rvt`, fixada em `=0.31.0`.
- Todas as licenças estão na lista de aceitas do `CLAUDE.md`: MIT, Apache-2.0 e as duplas "MIT OR Apache-2.0" e "Apache-2.0 OR MIT". Não há GPL, LGPL ou AGPL entre eles.
- O `quick-xml` 0.41.0 já estava no `Cargo.lock`. A entrada nova é a 0.42.0.
- A `rvt` é Apache-2.0. O crate publicado traz os arquivos `LICENSE` e `NOTICE`.
- `cargo deny --locked check advisories licenses`: "advisories ok, licenses ok", em 22/12/2026 e de novo em 25/12/2026, com a 0.31.0.

## Dependências normais novas

| Pacote | Versão | Licença (campo `license` do `Cargo.toml`) | Observação |
|---|---|---|---|
| anstream | 1.0.1 | MIT OR Apache-2.0 | |
| anstyle-parse | 1.0.1 | MIT OR Apache-2.0 | |
| anstyle-query | 1.1.6 | MIT OR Apache-2.0 | |
| anstyle-wincon | 3.0.12 | MIT OR Apache-2.0 | |
| cfb | 0.17.0 | MIT | |
| clap_derive | 4.6.9 | MIT OR Apache-2.0 | |
| colorchoice | 1.0.6 | MIT OR Apache-2.0 | |
| const-oid | 0.10.3 | Apache-2.0 OR MIT | |
| is_terminal_polyfill | 1.70.2 | MIT OR Apache-2.0 | |
| md-5 | 0.11.0 | MIT OR Apache-2.0 | |
| once_cell_polyfill | 1.70.2 | MIT OR Apache-2.0 | |
| quick-xml | 0.42.0 | MIT | Versão nova. A 0.41.0 já estava no `Cargo.lock`. |
| rvt | 0.31.0 | Apache-2.0 | Direta, lida pelo `leitor_rvt`. Traz `LICENSE` e `NOTICE`. |
| strsim | 0.11.1 | MIT | |
| utf8parse | 0.2.2 | Apache-2.0 OR MIT | |

A lista é a das entradas novas do `Cargo.lock`.

## No programa

O instalador de venda não leva a `rvt`. No programa compilado com a chave `rvt`, e só nele, valem as obrigações da Apache-2.0:

- O `NOTICE` do crate aparece inteiro na tela Sobre (botão "Aviso da biblioteca rvt") e vai no instalador de teste, junto com a licença.
- O crédito à `rvt` (Apache-2.0) e à `windows-sys` (MIT ou Apache-2.0) está nas mesmas duas telas.

As cópias da licença e do aviso ficam em `crates/leitor_rvt/licencas/`. Um teste confere que a versão delas é a do `Cargo.lock`.

## Pontos para o parecer jurídico

1. O autor da `rvt` diz que lê o exportador `revit-ifc` (LGPL) para entender o que o próprio Revit escreve no IFC, e que não copia código dele. A frase está no README do crate `rvt` 0.31.0, linhas 199 a 203.
2. A `rvt` usa nomes de símbolos do pacote público `RevitAPI.dll`. O mesmo README diz isso.
3. As marcas Autodesk e Revit são citadas no projeto.
4. As amostras de projeto da Autodesk (12 arquivos, de 2016 a 2024) foram usadas só em teste interno, com autorização do Felipe em 22/12/2026, 18:49 UTC ("Usar a amostra da Autodesk"). A página delas não declara licença. **Licença não confirmada.**
5. Os 11 pares de projeto do conjunto BIM4LCA, do VTT (nordicsustainableconstruction.com, dados em cris.vtt.fi), têm licença CC BY-SA 4.0 e também foram usados só em teste interno. Este documento dá o crédito que a licença pede. Os arquivos não foram redistribuídos.

Nenhuma amostra de projeto (Autodesk ou VTT) está no repositório. Os dois arquivos `.rvt` que estão no repositório, em `crates/leitor_rvt/tests/dados/`, são sintéticos. Eles vêm do rvt-rs, têm licença Apache-2.0 e estão descritos em `crates/leitor_rvt/tests/dados/ORIGEM.md`.

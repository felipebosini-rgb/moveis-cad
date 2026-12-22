# Amostras do leitor_rvt

Os dois arquivos `.rvt` desta pasta são **amostras sintéticas** do projeto rvt-rs, copiadas para os
testes do `leitor_rvt`. Não são projetos da Autodesk nem de cliente, e não são projetos de Revit de
verdade: o próprio rvt-rs diz que elas não abrem no Revit.

## Origem

- Repositório: https://github.com/DrunkOnJava/rvt-rs
- Commit: `1fc740f5f252ff0eee5069e23a30ff2ffcf74917`
- Caminhos no repositório:
  - `corpus/tier1/architectural-2024/architectural-2024.rvt` (gerada com a semente 42, ano 2024)
  - `corpus/tier1/structural-2023/structural-2023.rvt` (gerada com a semente 7, ano 2023)
- Geradas pelo `gen-fixture` do rvt-rs, não por um programa da Autodesk.

## Licença

Apache-2.0. As cópias `LICENSE` e `NOTICE` desta pasta são do rvt-rs, byte a byte.

## O que as amostras têm

Só o contêiner (OLE/CFB com os fluxos do Revit). Elas **abrem**, o ano é lido, e o IFC gerado abre no
`leitor_ifc`, mas **não têm elementos**: a exportação não acha nenhum. Os metadados do rvt-rs
(`*.fixture.json` e `*.license.json`) declaram contagens de elementos (25 e 20); a leitura não as
confirma, então este leitor não usa esses números como verdade.

Por isso os testes que dependem de elementos não usam estas amostras. Para isso, `tests/reais.rs`
(com `#[ignore]`) lê uma pasta indicada por `LEITOR_RVT_REAIS`.

## Arquivos

| Arquivo | Bytes | SHA-256 |
|---|---|---|
| `architectural-2024.rvt` | 20480 | `3f50ce849ff022eb1c28ebfd91fb450d4a36af72fd19105d93caffb861e9560b` |
| `structural-2023.rvt` | 20480 | `ce2e5038e02a4e81fd033d339827482cd3ce5f6bebf6cd1e03a8f8023d2dc7f5` |
| `LICENSE` | | `695b2081d14e924747438aa1ca7afb59a0f32a5d0948aa52240e37e0fcf4baf1` |
| `NOTICE` | | `7c57ff2142c099c08a04cc5c45542124ade3b845e50573c3bf34c55c99c64af5` |

Usadas por `tests/gerados.rs`, `tests/erros.rs` e `tests/ocupado.rs`.

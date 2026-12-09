# OpenSKP copiada (versão fixa)

- Origem: https://github.com/iamahsanmehmood/openskp, pasta `packages/rust`
- Versão: 1.8.0
- Commit: d80d57c94099056543f1e5f727a8cd3ea5ee7f31 (2026-12-09)
- Licença: MIT (arquivo `LICENSE`, copiado sem alteração), Copyright (c) 2024-2026 Ahsan Mehmood
- Copiado: só `src/` e `LICENSE`. Não copiados: `tests/` e `tests/fixtures/` (os arquivos .skp de teste ficam fora
  do repositório; a bateria do `crates/leitor_skp` os lê pela variável `OPENSKP_FIXTURES`), `examples/`, `viewer/`.
- Alterações em `src/`: nenhuma. `Cargo.toml` reescrito (sem `publish`, testes internos desligados porque dependem das
  fixtures não copiadas).
- Aviso: a OpenSKP é engenharia reversa do formato .skp feita por terceiro, sem afiliação com a Trimble. Parecer jurídico
  antes de vender com o leitor ligado (chave de recurso).

Subir de versão é uma decisão: copiar de novo, atualizar este arquivo e rodar a bateria do `crates/leitor_skp`.

`rustfmt.toml` (só `disable_all_formatting`) foi acrescentado aqui e o CI roda o clippy com `--exclude openskp`, para que
um rustfmt ou clippy mais novo não exija editar a cópia.

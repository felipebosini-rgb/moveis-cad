# Licenças da biblioteca bin-packing (plano de corte com menos chapas)

Documento do segundo cálculo do plano de corte. Diz de onde vem a dependência nova, sob qual licença, quais pacotes entraram no `Cargo.lock` por causa dela e o que ainda falta para o crédito. Não é parecer jurídico.

Como foi feito: comparei o `Cargo.lock` de antes e de depois do PR da bin-packing, li os campos `license`, `repository` e `authors` no `Cargo.toml` de cada pacote no registro local do Cargo (`~/.cargo/registry/src/*/<pacote>-<versão>/`) e conferi os arquivos `LICENSE*`. Onde o pacote não traz o dado, está escrito "não consta no pacote".

## 1. bin-packing (dependência direta)

- **O que é:** biblioteca de empacotamento de retângulos em chapas (e de outros cortes). Calcula o segundo arranjo do plano de corte, em `crates/fabricacao/src/segundo_plano.rs`. O plano só usa o resultado se gastar menos chapas que o de hoje e passar na conferência.
- **Versão:** **0.9.1**, fixada com `=0.9.1` no `Cargo.toml` do workspace. Versão nova pode mudar o arranjo e, com ele, o plano de corte: subir de versão precisa dos testes do plano rodados de novo e de aprovação do Felipe.
- **Autor e licença:** o pacote não traz campo `authors`; o `LICENSE` traz "Copyright (c) 2026 Doublesharp". Campo `license`: **MIT**. Repositório: https://github.com/0xdoublesharp/bin-packing.
- **Texto da licença:** o pacote traz `LICENSE` (MIT License).
- **Features:** `default-features = false`, com só a feature `two-d`. Ficam desligadas `one-d`, `three-d`, `irregular` e `parallel`, então `rayon`, `geo` e `rstar` não entram por causa dela.
- **Plataforma:** sem `cfg` de alvo no `Cargo.toml`: entra em todos os alvos, inclusive o wasm, porque o `fabricacao` é compilado para wasm.
- **Otimização no teste:** `[profile.dev.package.bin-packing] opt-level = 2`. Só muda o tempo de compilação e de execução em debug; o resultado não muda.
- **Como entrou:** só como dependência do Cargo, sem cópia de código no repositório.

## 2. Pacotes no Cargo.lock

Comparação antes e depois do PR da bin-packing: entrou **um** pacote novo (bin-packing 0.9.1, com as dependências `rand`, `serde` e `thiserror`). `serde` (1.0.229) e `thiserror` (2.0.21) já estavam no lock. Nenhum outro pacote entrou.

| Pacote | Versão | Licença (campo `license`) | Quem usa | Observação |
| --- | --- | --- | --- | --- |
| bin-packing | 0.9.1 | MIT | `fabricacao` (direta) | Ver seção 1. |
| rand | 0.10.4 para **0.10.5** | MIT OR Apache-2.0 | `bin-packing`, `geo` | Subiu porque o bin-packing exige `rand = "0.10.5"`. Já estava no lock. |

## 3. Quem mais usa o rand 0.10.5

Saída de `cargo tree --locked -i rand@0.10.5 -e normal --target all`:

- `bin-packing` 0.9.1, usado pelo `fabricacao`, que o `app` usa. É o uso novo.
- `geo` 0.33.1, que já estava no lock e é usado por `sketchcraft-core` e `vista_corte`. Não mudou por causa da dependência nova.

## 4. Textos das licenças

- **bin-packing:** `LICENSE` no pacote (MIT License, Copyright (c) 2026 Doublesharp).
- **rand 0.10.5:** `LICENSE-MIT` e `LICENSE-APACHE` no pacote (campo `license`: MIT OR Apache-2.0).

## 5. Pendências

- [x] Crédito na aba Créditos do instalador ("bin-packing", "Plano de corte com menos chapas", MIT): feito neste PR.
- [x] Linha na tela Sobre do programa, com autor e licença: feita neste PR.
- [x] `bin-packing` acrescentado a `NOMES_NO_PROGRAMA` do `scripts/licencas/gerar.py`.
- [x] `scripts/licencas/gerar.py` rodado com o cargo-about 0.9.3 (Linux): a biblioteca e o aviso de copyright saem no `LICENCAS-DE-TERCEIROS.txt`.
- [ ] Quando a biblioteca subir de versão: conferir o `Cargo.lock`, os campos `license`, os textos e o `rand` de novo.

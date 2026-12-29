# Axiordos Arq (moveis-cad)

Programa de projeto de móveis planejados e ambientes, em Rust: 3D, planta 2D, lista de corte e DXF para corte e CNC. O nome `moveis-cad` é provisório.

## Rodar

Precisa do Rust 1.100. No Linux, também de `libfontconfig1-dev` e `pkg-config`.

```bash
cargo run --release -p app
```

## Programar

- [CLAUDE.md](CLAUDE.md): regras do projeto, comandos de teste e armadilhas conhecidas.
- [docs/especificacoes](docs/especificacoes): especificações por tema.
- O comentário no topo do `lib.rs` (no `app`, `main.rs`) de cada pasta em `crates/` diz o que o pacote faz.

## Licença

Código proprietário, público só para consulta: todos os direitos reservados. Veja [LICENSE](LICENSE); arquivos de terceiros seguem as próprias licenças.

As telas usam o Slint, pela licença royalty-free: <a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" alt="#MadeWithSlint" width="160"></a>

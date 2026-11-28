# Como contribuir / How to contribute

## Regras que não são negociáveis

1. **Nada do jogo entra no repositório.** Nem executáveis, containers, assets,
   shaders extraídos, hashes ligados a conteúdo proprietário, logs com o título ou dumps.
2. **Nada de chaves, tokens, senhas ou e-mails pessoais** em código, testes, logs ou commits.
3. **Nenhum caminho pessoal** (caminhos com o nome do usuário local). Use marcadores em exemplos.
4. **Licença:** contribuições são GPL-3.0-or-later. Não copie código de fontes
   incompatíveis; cite a origem de qualquer trecho portado.
5. **Atribuição:** trabalho de terceiros fica com o autor e aparece em `CREDITS.md`.

## Fluxo

- Abra uma issue descrevendo o problema com a saída de `cargo test`, não com dados do jogo.
- Branches: `feature/<assunto>` a partir de `develop`; `main` é o estado publicável.
- Commits pequenos, com prefixo (`feat:`, `fix:`, `docs:`, `test:`, `chore:`).
- Antes do pull request: `cargo fmt`, `cargo test` (veja [docs/TESTING.md](docs/TESTING.md)).

## English

Never submit game files, extracted containers, keys, personal paths or logs that
show the title's content. Contributions are GPL-3.0-or-later. Open an issue with the
`cargo test` output; branch from `develop`; keep commits small with a prefix.
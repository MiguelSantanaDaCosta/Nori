# Como colaborar com o Nori

Obrigado por querer ajudar! O Nori é um desktop bspwm configurável escrito em **Rust** (o `serp`, que faz tudo) e **Bash** (instalador e scripts).
A licença é a **MIT**: o que você enviar entra sob a MIT. Não há CLA.

## O jeito mais fácil: pelo instalador

```sh
./install.sh --contribute        # o passo a passo, no terminal
./install.sh --make-patch        # gera um .patch com as SUAS edições (para mandar numa issue ou e-mail)
./install.sh                     # menu → "Minhas mudanças no código" e "Como colaborar"
```

## Com fork e Pull Request

1. **Fork** em <https://github.com/MiguelSantanaDaCosta/Nori> (botão *Fork*).
2. No seu clone (`~/.config/bspwm-serp`):
   ```sh
   git remote add meu-fork git@github.com:SEU-USUARIO/Nori.git
   git switch -c minha-melhoria
   ```
3. Edite e **teste** (veja abaixo).
4. `git commit -am "o que mudou e por quê"` · `git push meu-fork minha-melhoria` · abra o **Pull Request**.

Dica: o `./install.sh --update` preserva as suas edições (veja `docs/manual/22-instalador.md`), então você pode desenvolver direto na sua instalação.

## Rodar os testes

```sh
cd serp
cargo test --release --locked                              # ~200 testes unitários
cargo clippy --locked --all-targets -- -D clippy::correctness -D clippy::suspicious
cd ..
tests/installer.sh && tests/installer_regressoes.sh && tests/update.sh && tests/update_regressoes.sh && tests/lock_fd.sh && tests/deps_catalog.sh \
  && tests/generate_only.sh && tests/presets_matrix.sh && tests/audio_cli.sh && tests/sound_cli.sh && tests/physical_sim.sh
shellcheck -S warning install.sh scripts/*.sh tests/*.sh
```

Os testes **nunca** tocam na sua sessão: usam HOME temporário e, quando precisam de tela, um Xvnc privado. Rust mínimo: **1.90** (`rust-version` no `Cargo.toml`).

## Regras do projeto

- **Nunca tocar no que é do usuário**: instalação só acrescenta/liga com backup e é reversível (`install.sh` e `serp tmux install` são o modelo).
- Mudou um **padrão** em `config.rs`? Regenere o exemplo: `(head -3 settings.example.toml; serp defaults) > novo && mv novo settings.example.toml` (um teste confere).
- Mudou um **template** (`serp/templates/`)? Recompile (eles são embutidos) e rode `serp apply`.
- Escreva um **teste** para o que corrigir (primeiro o teste que falha, depois a correção). Prefira funções puras: dá para testar sem X11.
- Sem dependências novas sem necessidade; se precisar, explique no PR (o `Cargo.lock` é versionado).
- Mensagens e documentação em **português do Brasil**; nomes de código em inglês ou português, seguindo o arquivo.
- Commits pequenos e com mensagem que diga o **porquê**.

## Onde ajudar

- Testar em **Debian/Ubuntu e Fedora** (o instalador existe, mas nunca foi executado de verdade lá).
- Hardware: monitores (hotplug), suspensão/bloqueio, bateria — o roteiro está em `docs/manual/20-validacao-manual.md`.
- **Presets e temas**, **sons** (`docs/manual/21-sons.md`), traduções, documentação, capturas de tela.
- Itens abertos no `CHANGELOG.md` (seção *Pendente*).

## Reportar um problema

Abra uma *issue* com: o que você esperava, o que aconteceu, `serp doctor` e a distribuição. **Não cole o seu `settings.toml` sem olhar**: ele pode ter caminhos pessoais. Falhas de segurança (por exemplo na tela de bloqueio): descreva em privado antes de publicar.

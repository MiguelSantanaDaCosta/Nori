# 22 · Instalador: menu, atualização e suas mudanças

`./install.sh` sem argumentos, num terminal, abre uma **interface de texto**. Tudo o que o menu faz também existe como comando (para scripts e CI).

## O menu

![menu do instalador](../screenshots/instalador-menu.png)

| Item | O que faz | Comando equivalente |
|---|---|---|
| **Instalar** | caixas de seleção: dependências do sistema, compilar o serp, módulos (`bspwm`, `terminals`, `gtk`, `fastfetch`, `tmux`) | `./install.sh --deps bspwm terminals …` |
| **Atualizar** | relatório do que muda e do que é seu; atualiza preservando as suas edições | `./install.sh --update` (`--plan` só mostra) |
| **Reinstalar** | refaz links e configs (rápido), ou recompila, ou do zero | `./install.sh --reinstall [--no-build]` |
| **Dependências** | conferir, instalar tudo o que falta, ou só as de um componente | `--check`, `--deps`, `--component NOME` |
| **Verificar** | `--check` + `serp doctor` | |
| **Minhas mudanças** | ver o diff, gerar um patch, trazer de volta | `--diff`, `--make-patch`, `--restore-changes` |
| **Remover** | desfaz só o que o instalador criou | `--uninstall` |
| **Como colaborar** | passo a passo de fork e Pull Request | `--contribute` |

Teclas: `↑`/`↓` (ou `j`/`k`) movem, `Enter` escolhe, `Espaço` marca nas caixas, `1`–`9` saltam, `q`/`Esc` voltam. Sem dependências: só bash.

## Atualizar sem perder o que é seu

O Nori é um clone git; a atualização compara a sua cópia com o GitHub (`origin`):

```
./install.sh --plan        # só mostra, não altera nada
./install.sh --update      # mostra, pergunta, atualiza
./install.sh --update -y   # sem perguntas
```

O **relatório** (o mesmo plano vale para `--plan`, `--dry-run` e `--update`) mostra: a **revisão atual e a revisão alvo**; os commits novos; os arquivos que mudam, **agrupados por área** (código Rust, modelos das configs, scripts/bspwmrc, temas e widgets, documentação, testes/CI), marcando novos (`+`), mudados (`~`), removidos (`-`) e **renomeados** (`antigo → novo`); os **módulos e componentes novos**; onde ficará o **backup**; se **precisa recompilar**; e as **suas edições** no código, uma por uma:

- `✔ arquivo  (fica como está)` — a versão nova não mexe nele; a sua edição continua exatamente igual (índice e árvore, binários inclusive).
- `! arquivo  ← a versão nova TAMBÉM muda este arquivo` — conflito: **a sua versão vai para o backup** (cópia conferida) e o arquivo recebe a versão nova. Vale também quando a versão nova **renomeia** ou **remove** o arquivo que você editou (o relatório diz para onde).
- Arquivos seus **não rastreados ou ignorados** no caminho de um arquivo novo também vão para o backup, antes.

**Nomes difíceis** (espaço, acento, `|`, tabulação, quebra de linha) são lidos do git em registros separados por NUL e aparecem escapados (`\t`, `\n`) na tela, sem quebrar a lista.

**Consulta ao GitHub.** Se ela falhar, o plano diz que usa a última versão **já baixada (dados em cache)**. Com `-y` a atualização **recusa** seguir assim (rode `--plan` quando houver internet, ou rode sem `-y` e confirme à mão). `--dry-run` nunca consulta o GitHub.

**Antes de escrever, o instalador confere de novo** que nada mudou desde o plano (commits, edições, índice, arquivos no caminho dos novos); se mudou, aborta sem alterar nada.

**O que faz a atualização parar, sem alterar nada** (inclusive com `-y`): operação do git em andamento ou conflitos não resolvidos; HEAD solto (detached); **seus commits que conflitam com a versão nova** (a mesclagem é **simulada numa cópia isolada** do repositório antes); um **link seu** no caminho de arquivos novos (a escrita sairia do repositório). A mensagem diz o que fazer (`git merge`, `git rebase` ou adiar); **nunca há `reset --hard` automático**.

**O que nunca é tocado**: `settings.toml`, `hooks/`, `sounds/`, `presets/` seus, `generated/` e qualquer arquivo não rastreado pelo git.

**Só o que é novo**: módulos que existem na versão nova e não na sua (por exemplo um módulo `novomod`) são oferecidos um a um; os que você já tem não são refeitos. O serp só é **recompilado se o código dele mudou** (`cargo build --release --locked`); `--no-build` pula a compilação e deixa a pendência registrada.

**Código de saída e retomada.** `--update` devolve **0** só quando tudo o que foi pedido terminou: atualização, compilação, geração das configs e módulos novos. Se a compilação, o `serp apply` ou um módulo falhar, o código novo já está no disco, o **serp anterior continua em uso** (o cargo não troca o binário se falhar), o código de saída é ≠ 0 e a pendência fica em `~/.local/state/bspwm-serp/update.pending`. A execução seguinte de `--update` **retoma de onde parou** (e diz isso), em vez de responder só "já atualizado". Só diz "Pronto" quando deu certo.

### O backup e o diff

Cada atualização que sobrescreve algo seu cria uma pasta **exclusiva** (modo `700`) `~/.config/bspwm-serp-backup-update-AAAAMMDD-HHMMSS-XXXXXX/`. Tudo é **copiado e conferido** (`cmp` e modo; links pelo destino) **antes** de qualquer substituição; se a cópia falhar, a pasta parcial é apagada e **nada é alterado**. Conteúdo:

| Arquivo | Conteúdo |
|---|---|
| `arquivos/…` | as **suas versões** dos arquivos sobrescritos |
| `nao-rastreados/…` | arquivos seus (não rastreados/ignorados) que ocupavam o caminho de um arquivo novo |
| `conflitos.patch` | as suas mudanças nesses arquivos, **em formato git** (`git diff --binary --full-index`) |
| `conflitos-no-indice.patch` | a parte delas que estava no índice (staged) |
| `todas-as-minhas-mudancas.patch`, `no-indice.patch` | todas as suas edições (e a parte no índice) de antes da atualização; cada patch é **conferido** (reproduz o que está no disco) antes de seguir |
| `removidos-por-voce.txt` | arquivos que você apagou e que a versão nova também mexe |
| `meus-commits.patch` | (se você tinha commits seus) o que eles mudavam |
| `LEIA-ME.txt` | os comandos para voltar |

Se algo falhar **depois** do backup, as suas edições voltam dele automaticamente.

Se você tinha **commits próprios** e a mesclagem é compatível (comprovada na simulação), eles ficam numa branch `nori-minhas-mudancas-<sufixo>` e são mesclados à versão nova. Se **conflita**, a atualização para antes de escrever (veja acima).

### Trazer as suas mudanças de volta

```
./install.sh --restore-changes          # reaplica o conflitos.patch do backup mais recente em cima da versão nova
./install.sh --restore-changes --all    # reaplica TODAS as suas edições
./install.sh --restore-changes ~/.config/bspwm-serp-backup-update-…   # um backup específico
git -C ~/.config/bspwm-serp diff        # ver o resultado
```

A restauração é **arquivo a arquivo** e distingue o resultado de cada um:

- **texto**: `git apply --3way`; se a sua mudança e a nova tocaram a mesma região, o git deixa marcas `<<<<<<<` / `>>>>>>>` e entradas não mescladas (`git ls-files -u`); o instalador lista os arquivos e só então fala de marcas;
- **binário**: **nunca é mesclado**. Se o arquivo atual é o que o patch espera, a sua versão é aplicada; se foi mudado também na versão nova, as **duas versões ficam** (a atual no lugar, a sua em `arquivos/…` do backup, com o caminho na mensagem);
- **já aplicado**: reconhecido e pulado; **patch vazio**: "nada para trazer de volta" (código 0);
- backups de versões antigas (patch sem índice completo, só "Binary files differ"): o texto é restaurado, o binário é **apontado** (não restaurado) e a operação **não** conta como concluída.

O código de saída é **0 só se tudo foi restaurado**; com conflito, binário mantido ou falha ele é 1 e o backup continua intacto. Para **desfazer a atualização inteira sem perder edições**: `git -C ~/.config/bspwm-serp reset --keep <commit antigo>` (o `LEIA-ME.txt` traz o número; o git recusa se isso sobrescrevesse uma edição sua — não use `reset --hard`).

### Ver as diferenças como no git

```
./install.sh --diff                  # as SUAS edições (git diff, com cores e paginação)
./install.sh --show-incoming-diff    # o que o GitHub traz
```

## Colaborar

`./install.sh --make-patch` gera um `.patch` com as suas mudanças para mandar numa *issue*; para um Pull Request com fork, veja o `CONTRIBUTING.md` (ou o item "Como colaborar" do menu).

## Por dentro

`install.sh` (opções, módulos, manifesto, diário, trava), `scripts/update.sh` (análise com registros NUL, simulação da mesclagem, backup, restauração; usa git), `scripts/menu.sh` (interface de texto em bash puro). O menu mostra **qual ação falhou e com que código** (o do processo filho), continua depois do erro e nunca imprime sucesso depois de uma falha. Em `git`, o instalador usa `GIT_OPTIONAL_LOCKS=0` e `diff.autoRefreshIndex=false`: consultar não reescreve o índice.

Testes (um "GitHub" local — repositório bare — e um HOME descartável): `tests/update.sh` (relatório, conflito, preservação, backup e patch, módulo novo, `--restore-changes`, `--diff`, `--make-patch`, commits seus, instalação sem git, menu por teclas) e `tests/update_regressoes.sh` (divergência sem perder edições, código de saída e recompilação, restauração de binários, renomeações, `--plan`/`--dry-run`, cache, estado que muda, menu). Veja [05-instalacao.md §10](05-instalacao.md).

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

O **relatório** mostra: os commits novos; os arquivos que mudam, **agrupados por área** (código Rust, modelos das configs, scripts/bspwmrc, temas e widgets, documentação, testes/CI), marcando novos (`+`), mudados (`~`) e removidos (`-`); os **módulos e componentes novos**; e as **suas edições** no código, uma por uma:

- `✔ arquivo  (fica como está)` — a versão nova não mexe nele; a sua edição continua exatamente igual.
- `! arquivo  ← a versão nova TAMBÉM muda este arquivo` — conflito: **a sua versão vai para o backup** e o arquivo recebe a versão nova.

**O que nunca é tocado**: `settings.toml`, `hooks/`, `sounds/`, `presets/` seus, `generated/` e qualquer arquivo não rastreado pelo git.

**Só o que é novo**: módulos que existem na versão nova e não na sua (por exemplo um módulo `novomod`) são oferecidos um a um; os que você já tem não são refeitos. O serp só é **recompilado se o código dele mudou**.

### O backup e o diff

Cada atualização que sobrescreve algo seu cria `~/.config/bspwm-serp-backup-update-AAAAMMDD-HHMMSS/` com:

| Arquivo | Conteúdo |
|---|---|
| `arquivos/…` | as **suas versões** dos arquivos sobrescritos |
| `conflitos.patch` | as suas mudanças nesses arquivos, **em formato git** (`git apply`) |
| `todas-as-minhas-mudancas.patch` | todas as suas edições de antes da atualização |
| `meus-commits.patch` | (se você tinha commits seus) o que eles mudavam |
| `LEIA-ME.txt` | os comandos para voltar |

Se você tinha **commits próprios**, eles ficam numa branch `nori-minhas-mudancas-<data>` e são mesclados à versão nova; se a mesclagem conflitar, o instalador volta à versão nova e deixa tudo na branch e no patch.

### Trazer as suas mudanças de volta

```
./install.sh --restore-changes          # reaplica o conflitos.patch do backup mais recente em cima da versão nova
./install.sh --restore-changes --all    # reaplica TODAS as suas edições
./install.sh --restore-changes ~/.config/bspwm-serp-backup-update-…   # um backup específico
git -C ~/.config/bspwm-serp diff        # ver o resultado
```

A reaplicação usa `git apply --3way`: se a sua mudança e a nova tocaram a mesma região, o git deixa marcas `<<<<<<<` / `>>>>>>>` no arquivo e o instalador lista quais; você resolve e faz `git add`. Para **desfazer a atualização inteira**: `git reset --hard <commit antigo>` (o `LEIA-ME.txt` traz o número).

### Ver as diferenças como no git

```
./install.sh --diff                  # as SUAS edições (git diff, com cores e paginação)
./install.sh --show-incoming-diff    # o que o GitHub traz
```

## Colaborar

`./install.sh --make-patch` gera um `.patch` com as suas mudanças para mandar numa *issue*; para um Pull Request com fork, veja o `CONTRIBUTING.md` (ou o item "Como colaborar" do menu).

## Por dentro

`install.sh` (opções e módulos), `scripts/update.sh` (análise, backup, mesclagem, restauração; usa git), `scripts/menu.sh` (interface de texto em bash puro). Testes: `tests/update.sh` — um "GitHub" local (repositório bare) e um HOME descartável: relatório, conflito, preservação, backup e patch, módulo novo, `--restore-changes`, `--diff`, `--make-patch`, commits seus, instalação sem git e o menu dirigido por teclas.

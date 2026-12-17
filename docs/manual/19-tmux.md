# 19 · tmux

O Nori dá suporte ao tmux **sem apagar nem reescrever o seu `tmux.conf`**: a instalação só **acrescenta um bloco de 3 linhas no fim** do arquivo, depois de guardar um backup.

## Instalar e desfazer

```sh
nori tmux install    # backup do original + bloco no fim do tmux.conf (ou ./install.sh tmux)
nori tmux status     # mostra o que está instalado
nori tmux restore    # devolve o tmux.conf como estava
```

O bloco é este (e nada mais é tocado):

```
# >>> nori (gerenciado pelo Nori: `nori tmux restore` remove) >>>
source-file -q ~/.config/bspwm-serp/generated/tmux.conf
# <<< nori <<<
```

- O backup fica em `~/.local/state/bspwm-serp/tmux-backup/` (`tmux.conf.orig` + `manifest.json`). Reinstalar **não** sobrescreve o backup.
- `restore` devolve o arquivo **byte a byte**. Se você editou o arquivo depois de instalar, só o bloco do Nori é removido e as suas edições ficam.
- Se você não tinha `tmux.conf`, ele é criado na instalação e removido no `restore`.
- Usa `~/.tmux.conf`, ou `~/.config/tmux/tmux.conf` se for o que você tem.

## Tema gerado

`serp apply` gera `generated/tmux.conf` com as cores do wallpaper (barra de status, bordas dos painéis, seleção, mensagens) e **recarrega os tmux que já estão abertos**. Na aba **Tmux** do configurador: estilo (`pilulas`, `classico`, `minimalista`), posição da barra, mouse, teclas do vim no modo de cópia, clipboard do sistema, passagem de imagens (`allow-passthrough`), histórico e título do terminal. Opções que você não liga **não** são escritas, então o seu valor continua valendo.

## Uma sessão por terminal

Com `tmux.auto_session = true` (aba Tmux → *Uma sessão por terminal*), o kitty e o ghostty passam a executar `scripts/tmux-term.sh` no lugar do shell. Ele roda `nori tmux shell`, que cria uma sessão **nova** (`nori-<pid>`) com `destroy-unattached on`: ao fechar o terminal a sessão, as janelas e os painéis somem; o servidor tmux some quando não sobra nenhuma sessão. Se o tmux faltar, ou o terminal já estiver dentro de um tmux, abre o shell normal. Funciona com qualquer terminal: `alacritty -e nori tmux shell`.

## Visão geral — `Super+Alt+Tab`

Igual à dos workspaces (`Super+Ctrl+Tab`), mas para o tmux: cada sessão é uma linha e cada janela um cartão com a prévia do texto.

| Ação | Como |
|---|---|
| ir para a janela | clique, ou `Enter` (traz o terminal da sessão; se não houver, abre um) |
| mover janela para outra sessão | arraste o cartão até a sessão |
| nova janela / nova sessão | `+ nova janela` ou `n` / `N` |
| fechar janela / sessão | `x` / `X`, apertando **duas vezes** para confirmar |
| navegar | `h j k l` ou setas, roda do mouse, `Esc` sai |

O terminal de cada sessão é achado pelo título `[sessão] janela` (opção *Título do terminal com a sessão*).

![visão geral do tmux](../screenshots/tmux-overview.png)

## Por dentro

`serp/src/tmuxcfg.rs` (instalar/restaurar, tema, sessão, recarga), `serp/src/tmuxview.rs` (visão geral), `scripts/tmux-term.sh`. Os testes cobrem o ciclo instalar → restaurar idêntico, reinstalar, edição do usuário e o tema gerado.

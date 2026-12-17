# scripts/

Scripts de apoio chamados pelo bspwm, pelo sxhkd e pela barra. A lógica pesada vive no `serp` (Rust); aqui ficam só os pontos de contato com
o shell. Todos usam caminhos absolutos a partir de `~/.config/bspwm-serp`.

| Script | Quem chama | O que faz |
|---|---|---|
| `bar.sh` | `serp apply`, bspwmrc | (re)inicia o `eww`: espera o daemon, abre a barra e/ou o canvas conforme as configurações; **nunca deixa dois daemons** |
| `launcher.sh [modo]` | `Alt+Space` e atalhos de modo | monta os modos do rofi (apps, calc, janelas, ssh, emoji, arquivos, web) e abre o launcher; chamar de novo fecha |
| `lock.sh` | xss-lock, menu de energia | trava a tela (tela própria do serp, com i3lock como plano B) |
| `power.sh` | plano B | menu de energia simples em rofi, se `serp power` não abrir |
| `dropdown.sh` | `Super+\`` | terminal suspenso (estilo Quake), alterna mostrar/esconder |
| `settings-term.sh` | `Super+,` e engrenagem da barra | terminal flutuante com o configurador, como um toggle |
| `shot.sh`, `shot_overlay.py` | `Super+Shift+S`, `Print` | captura de tela com overlay (foto, vídeo, editor, QR, OCR); o overlay é **o único trecho em Python** do projeto |
| `toggle.sh wifi\|bt` | botão direito dos ícones da barra | liga/desliga o rádio (`nmcli`/`bluetoothctl`) |
| `notify-sound.sh` | dunst (`script =`), a cada notificação | toca o som de notificação (`serp sound notify`); só entra no `dunstrc` com os sons ligados |
| `tmux-term.sh` | kitty/ghostty com *Uma sessão por terminal* | executa `serp tmux shell` (sessão nova do tmux que some com o terminal) |
| `update.sh`, `menu.sh` | `install.sh` (não são executados direto) | atualização que preserva as suas edições; menu de texto do instalador ([22](../docs/manual/22-instalador.md)) |
| `licenses.sh` | você | gera `docs/third-party-licenses.md` (dependências Rust e licenças) |
| `wallpaper.sh restore\|pick` | legado | restaura o último wallpaper / seletor antigo em rofi (o atual é `serp picker`, `Super+W`) |

Para criar um script novo: `chmod +x`, use `#!/usr/bin/env bash`, `SERP="$HOME/.config/bspwm-serp"` e chame o `serp` por `"$SERP/bin/serp"`.
O instalador marca todos os `scripts/*.sh` como executáveis. Os testes de integração ficam em [`tests/`](../tests) (veja [04](../docs/manual/04-desenvolvimento.md)).

Manuais: [06 Sessão](../docs/manual/06-sessao-bspwm.md), [07 Barra](../docs/manual/07-barra-eww.md), [15 Notificações e launcher](../docs/manual/15-notificacoes-e-launcher.md),
[16 Capturas](../docs/manual/16-wallpaper-clipboard-capturas-fetch.md).

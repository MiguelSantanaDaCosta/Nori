# eww/ — a barra

A barra em ilhas (eww 0.5, GTK3). Os arquivos **`eww.yuck`** e **`vars.scss`** são **gerados** a partir de `serp/templates/eww.yuck.tpl` e
`serp/templates/vars.scss.tpl` pelo `serp apply`: **edite os templates, não estes arquivos**. O `eww.scss` (estilo) é manual.

| Arquivo | Papel |
|---|---|
| `eww.yuck` | janelas, widgets e variáveis (gerado) |
| `eww.scss` | estilo: pílulas, botões, bolinhas de workspace |
| `vars.scss` | cores e medidas vindas das configurações (gerado) |
| `scripts/workspaces.sh` | emite o estado dos 10 workspaces a cada evento do bspwm (`deflisten`) |
| `scripts/focus.sh` | título da janela em foco (`deflisten`) |
| `scripts/media.sh` | "Artista — Título" da faixa atual |
| `scripts/sys.sh`, `stats.sh` | rede, bluetooth, bateria, não perturbe… e CPU/RAM/temperatura (`defpoll`) |
| `scripts/ws-scroll.sh` | rolagem sobre os workspaces troca de workspace (com limite de cadência) |

Regras que aprendemos:

- Cliques que abrem painéis devem usar `setsid -f serp <painel>`: o eww encerra processos filhos de longa duração.
- Só pode existir **um** daemon eww (`pgrep -ax eww`); `scripts/bar.sh` cuida disso.
- O volume vem de `serp audio watch --json` (evento do PipeWire/PulseAudio), não de polling.

Manual: [07 Barra](../docs/manual/07-barra-eww.md).

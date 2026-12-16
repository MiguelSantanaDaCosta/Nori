# bspwm/

| Arquivo | Papel |
|---|---|
| `bspwmrc` | executado no login: carrega as cores geradas, define desktops/gaps/regras, inicia sxhkd, picom, dunst, a barra e os vigias do serp |
| `fallback.sh`, `fallback-sxhkdrc` | desktop mínimo de emergência (terminal + atalhos básicos), usado quando o `bin/serp` não existe ou o `sxhkdrc` gerado está ausente; o `settings.toml` quebrado é recuperado do último backup (`serp safe-boot`) antes disso |

`~/.config/bspwm` é um **link** para esta pasta (criado por `./install.sh`, com backup do que existia). Cores, bordas e gaps vêm de
`generated/bspwm.sh`, gerado a partir de `serp/templates/bspwm.sh.tpl`.

Manual: [06 Sessão bspwm](../docs/manual/06-sessao-bspwm.md).

# rofi/

Temas do rofi. **Todos os `.rasi` são gerados** por `serp apply` a partir de `serp/templates/*.rasi.tpl`; edite os templates.

| Arquivo | Usado por |
|---|---|
| `launcher.rasi` | launcher (`Alt+Space`), menus de dev, menu de perfis; estrutura e estilos prontos vêm de `render.rs::launcher_theme` |
| `clipboard.rasi` | plano B do histórico do clipboard |
| `power.rasi` | menu de projetor e plano B do menu de energia |
| `wallpaper.rasi` | seletor de wallpapers antigo |

Lições do rofi 2.x: strings não aceitam `\n`; widgets customizados de texto precisam do prefixo `textbox-`; o nome dos botões de modo é
sobrescrito pelo `\0prompt` que os scripts imprimem.

Manual: [15 Notificações e launcher](../docs/manual/15-notificacoes-e-launcher.md).

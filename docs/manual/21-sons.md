# 21 · Sons de eventos

O Nori toca sons em eventos do desktop: notificação, bloquear/desbloquear, senha errada, launcher, menu de energia, central de controle, captura de tela, bateria baixa, monitor conectado e início da sessão. **Tudo começa desligado.**

![aba Sons](../screenshots/sons.png)

## Ligar e escolher (configurador)

`nori` → **Sons** (ou `:tab sons`):

| Campo | O que faz |
|---|---|
| Sons de eventos | liga/desliga todos |
| Volume dos sons | 0–100 %, multiplica o volume do sistema |
| Mudo no "não perturbe" | com o dunst pausado nada toca |
| *um campo por evento* | mostra **▶ nome-do-som**. **Clique no ▶** (ou `Espaço` na linha) **toca o som atual**; `Enter` abre a lista de sons |
| Adicionar um som seu… | digite o caminho de um `.wav .ogg .oga .mp3 .flac .opus`: é copiado para `~/.config/bspwm-serp/sounds/` |

**Ouvir antes de escolher**: na lista, `↑`/`↓` tocam cada som ao passar, `Tab` ou o botão **▶ Tocar** (clique) tocam o destacado, `Enter` escolhe e `(desligado)` deixa o evento mudo. A prévia toca mesmo com os sons desligados.

Salvar (`s`) aplica. Ao ligar os sons, a configuração do dunst é regerada com `script =` apontando para `scripts/notify-sound.sh`.

## De onde vêm os sons

1. **Embutidos** (`~/.config/bspwm-serp/sounds/nori/`): `nori-notify`, `nori-alert`, `nori-lock`, `nori-unlock`, `nori-error`, `nori-pop`, `nori-chime`, `nori-shutter`. São **sintetizados pelo próprio Nori** (ondas senoidais), sem amostras de terceiros: sem direitos autorais. São gravados se ainda não existirem; se você sobrescrever um arquivo, ele não é refeito.
2. **Os seus** (`~/.config/bspwm-serp/sounds/`).
3. **Do sistema** (`/usr/share/sounds/freedesktop/stereo`, `…/ocean/stereo`).
4. **Qualquer arquivo de áudio** por caminho (`/home/…/som.ogg` ou `~/som.ogg`); arquivos que não são de áudio (por extensão) são recusados.

## Pela linha de comando

```
serp sound list                       eventos, o que está associado a cada um e os sons disponíveis
serp sound play EVENTO|ARQUIVO        toca (um EVENTO obedece ao liga/desliga e ao "não perturbe")
serp sound set EVENTO ARQUIVO|off     associa um som a um evento (off = mudo)
serp sound add ARQUIVO [NOME]         copia um som seu para a pasta de sons
serp sound remove NOME                apaga um som SEU (embutidos e do sistema nunca são apagados)
serp sound on | off                   liga/desliga tudo
```

Eventos: `notification`, `notification_critical`, `lock`, `unlock`, `wrong_password`, `launcher`, `power_menu`, `control_center`, `screenshot`, `battery_low`, `monitor`, `session_start`.

## Usar em qualquer lugar (atalhos, scripts, hooks)

`serp sound play EVENTO` (ou um arquivo) pode ser chamado por qualquer script seu: por exemplo num hook `hooks/wallpaper` (`serp sound play nori-chime`) ou num atalho do `sxhkd` próprio. Para um som **fora dos eventos prontos**, use o arquivo direto: `serp sound play ~/sons/algo.ogg`.

## Onde cada evento é disparado

| Evento | Quem toca |
|---|---|
| notification / notification_critical | o **dunst** chama `scripts/notify-sound.sh` (`script =` no `[global]`) com app, resumo, corpo, ícone e urgência; a urgência crítica usa o outro som |
| battery_low | a notificação do app "Bateria" usa este evento no lugar do som de notificação (sem tocar dois) |
| lock / unlock / wrong_password | a tela de bloqueio (`lockui`): ao assumir, ao aceitar a senha, ao recusar |
| launcher | `scripts/launcher.sh` ao abrir (não ao fechar) |
| power_menu / control_center | `serp power` e `serp center` ao abrir |
| screenshot / monitor / session_start | os ganchos do Nori (`hooks::run`) |

## Por dentro

`serp/src/sound.rs`. Player: `pw-play --volume=0.NN`, senão `paplay --volume=N`, senão `canberra-gtk-play` (`player_command`, função pura testada); sempre em segundo plano, nunca bloqueia o chamador. `should_play` decide (ligado + evento com arquivo + não em "não perturbe"). Testes: unitários (síntese, decisão, player, mapeamento de notificação, adicionar/remover) e `tests/sound_cli.sh` (liga/desliga, volume, trocar, adicionar, remover, "não perturbe", **dunst real** chamando o script, com `pw-play` falso: nada toca de verdade).

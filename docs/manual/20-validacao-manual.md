# 20 · Roteiro de validação manual (beta)

O que os testes automáticos **não** provam. Rode em Arch Linux, bspwm, PipeWire, numa **conta descartável** (a sessão de teste não deve ser a sua). Os cenários de topologia em `cargo test` e `tests/central_medicao.sh` usam **dados simulados** (texto de `xrandr --query` e ferramentas de mentira): provam o planejador e a interface, **não** o comportamento físico de um monitor, driver ou dock.

## O que já é automático (CI e local)
`cargo test` (Rust; inclui `display::topologias`, `tui::regressoes` com desenho em `TestBackend` e `tests/display_cli.rs` com `xrandr` simulado), `tests/installer.sh`, `tests/lock_fd.sh`, `tests/deps_catalog.sh`, `tests/generate_only.sh`, `tests/presets_matrix.sh`, `tests/audio_cli.sh`, ShellCheck, TOML. Simulações em Xvnc privado (`tests/physical_sim.sh`): área nova da tela fica coberta no bloqueio, central cabe em 1366×768 e 1920×1080, monitor órfão preserva as janelas. Instalador de Debian/Fedora: **apenas simulado** (`--dry-run`, `NORI_FORCE_MISSING`); nunca executado nessas distribuições.

## Verificações físicas (marque ao concluir)
1. **Instalação limpa**: `./install.sh --deps`, login no bspwm, `nori doctor` sem falhas.
2. **Remoção**: `./install.sh --uninstall`; confirme que `~/.config/bspwm`, `gtk.css`, `fastfetch` e `~/.local/bin/{serp,nori}` voltaram ao que eram (arquivos que você tinha antes reaparecem).
3. **Bloqueio**: `Super+L`, senha errada (recusa), senha certa (destrava); digite rápido durante a subida da tela.
4. **Suspensão**: `systemctl suspend` com o bloqueio ativo; ao voltar, a tela está protegida. Meça quanto a suspensão demora (deve ser imediata, sem esperar o limite de 5 s do `xss-lock`).
5. **HDMI durante o bloqueio**: plugue e desplugue com a tela bloqueada; nenhuma área do desktop pode aparecer.
6. **HDMI desconectado em uso**: janelas e workspaces do monitor removido voltam ao principal (`nori display consolidate` se algo ficar preso); a barra continua com um único daemon do `eww`.
7. **Central (Super+C)** em cada monitor, com 0–5 apps tocando e 0–4 notificações: tudo visível, rolagem com a roda/PgDn, clique correto depois de rolar. Teste `display.panel_monitor = pointer` e `focused`.
8. **Animações**: abrir/fechar/mover janela, trocar de workspace; no perfil de bateria (`perf.on_battery`) conferir o que fica desligado.
9. **Importar pacote**: um `.tgz` válido (ida e volta) e um com valor fora da faixa (rejeitado sem alterar nada).
10. **tmux**: `nori tmux install`/`restore` no seu `tmux.conf` real, com backup conferido.

## Monitores: conta de teste e topologias físicas

Crie a conta de teste (ou um usuário descartável) e rode a sessão bspwm nela, **nunca** na conta do dia a dia:

```bash
sudo useradd -m -G video,audio,input nori-teste && sudo passwd nori-teste   # senha temporária
# entre no console ou em outro login gráfico como nori-teste e rode a sessão bspwm
```

Em cada topologia, anote no relatório: soquetes/portas usados (ex.: HDMI-1, DP-2, USB-C/Dock), resoluções e taxas anunciadas por `serp display list`/`xrandr --query`, o que o `display.panel_monitor` escolheu e as linhas de `serp display apply --dry-run`. Casos:

| # | Topologia física | O que conferir |
|---|---|---|
| 1 | **Desktop sem tela interna**, 1–3 saídas (HDMI, DP, DVI) | `auto_configure` na primeira conexão deixa a primeira em `auto` (sem `right-of` dela mesma); as outras entram à direita; principal continua a ativa. |
| 2 | **Notebook + externa**, fechando a **tampa** | Com a tampa fechada a interna some: as janelas dela migram (`serp display consolidate`), o perfil confirmado continua, e reabrir a tampa não sobrepõe à externa (a interna volta ao lugar dela na configuração). |
| 3 | **Dock USB-C**: plugar, tirar e replugar o cabo, às vezes com duas telas no dock | Rajada de eventos gera **uma** reavaliação; o TOML só muda depois de o xrandr aceitar; saída que sumiu não é ligada de novo nem ressuscitada na reversão; janelas já organizadas não são movidas. |
| 4 | **TV**: taxa fracionária (59,94 vs 60), resolução 4K e escala 150 % ou 200 % | `serp display set TV rate 59.94` aplica a taxa certa; 60 não vira 59,94; `mismatches` confere posição e tamanho lógico. |
| 5 | **Projetor** com resolução diferente, espelhado à TV ou ao painel | `--scale-from` cobre a área da referência; câmera/projetor não distorce em silêncio (aspecto diferente é visível na tela e anotado). |
| 6 | **Duas telas do mesmo modelo** (por ex. dois monitores iguais, um 144 Hz outro 60 Hz) | A taxa pedida para a mais lenta é recusada com a lista das anunciadas; trocar um cabo de porta mantém o perfil do outro. |
| 7 | **Painel 4K com zoom 150 %** ao lado de **painel vertical** (rotação esquerda) | O posicionamento usa o retângulo lógico (3840/1,5 → 2560); cancelar a confirmação restaura modo, rotação e taxa reais do antes. |
| 8 | **Ultrawide** (ex. 3440×1440) e resoluções pouco usuais | Somente modos anunciados; sem modo preferido usa o atual/primeiro; nada de 1920×1080 inventado. |
| 9 | **Zero saídas** (todos os cabos fora, ou X reiniciado sem tela) | `serp display apply` recusa sem gravar; o último perfil válido fica no TOML; ao voltar uma tela, ela é ligada. |
| 10 | Mais de duas telas (ex. 4–8 saídas, se houver hub/GPU) | Grade de cartões/diagrama sem teto; `split` com mais de 10 telas cai no fallback por nome de monitor. |

## Recuperação por TTY (conferida antes de arriscar)

Se um layout deixar a tela preta/ilegível, o X continua rodando e dá para voltar pelo teclado de texto (**TTY**):

1. `Ctrl+Alt+F3` (ou F2–F6) troca para um TTY; entre com o seu usuário da **conta de teste**.
2. Descubra o DISPLAY da sessão (o login do bspwm roda em `:0` por padrão; confira com `ps -u "$USER" -o args= | grep -m1 Xorg` — o número depois de `: ` costuma ser `0`):
   `export DISPLAY=:0 XAUTHORITY="$HOME/.Xauthority"`
3. Volte ao estado seguro: `serp display internal` (desliga tudo menos a interna), ou `serp display only HDMI-1` / `serp display extend` se souber qual saída está acesa; `xrandr --auto` como último recurso; `serp display consolidate` devolve janelas órfãs.
4. `Ctrl+Alt+F1`/F2 volta ao gráfico; `serp display list` confirma o resultado.
5. Em último caso, `sudo systemctl restart display-manager` (ou o gerenciador de display da conta de teste) encerra a sessão X e o login seguinte reaplica o layout salvo.

Ensaie esse roteiro **antes** de testar os cenários de tampa/dock, com a sessão de teste já aberta. Nada disso deve ser rodado na conta real.

## Medições que dependem de sessão gráfica
CPU/RAM em repouso, latência de abertura dos painéis e consumo na bateria: registrar antes/depois no mesmo equipamento. Medição de `serp get`/`serp apply` (linha de comando): ver `docs/manual/04-desenvolvimento.md`.

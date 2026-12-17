# 20 · Roteiro de validação manual (beta)

O que os testes automáticos **não** provam. Rode em Arch Linux, bspwm, PipeWire, com dois monitores (1920×1080 e 1366×768), numa **conta descartável**.

## O que já é automático (CI e local)
`cargo test` (188 testes), `tests/installer.sh`, `tests/lock_fd.sh`, `tests/deps_catalog.sh`, `tests/generate_only.sh`, `tests/presets_matrix.sh`, `tests/audio_cli.sh`, ShellCheck, TOML. Simulações em Xvnc privado (`tests/physical_sim.sh`): área nova da tela fica coberta no bloqueio, central cabe em 1366×768 e 1920×1080, monitor órfão preserva as janelas. Instalador de Debian/Fedora: **apenas simulado** (`--dry-run`, `NORI_FORCE_MISSING`); nunca executado nessas distribuições.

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

## Medições que dependem de sessão gráfica
CPU/RAM em repouso, latência de abertura dos painéis e consumo na bateria: registrar antes/depois no mesmo equipamento. Medição de `serp get`/`serp apply` (linha de comando): ver `docs/manual/04-desenvolvimento.md`.

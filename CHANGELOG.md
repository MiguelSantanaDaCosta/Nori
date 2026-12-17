# Changelog

Formato: mudanças em ordem cronológica inversa. Versão do `serp`: 0.1.0 (alpha).

## [não lançado]

### Instalação e build
- **Rust ≥ 1.90** (`rust-version` no `Cargo.toml`; o instalador antes aceitava 1.85, que as dependências recusam) e **Chafa ≥ 1.8** verificados antes do build, com o pacote certo por distribuição. Build com `--locked`.
- Instalador **reversível**: manifesto, backup antes de qualquer substituição, links de outros programas preservados, rollback se falhar, `--uninstall` só desfaz o que é do Nori.
- `tmux` agora está no catálogo de dependências (`--component tmux --check` não aprova mais sem o tmux).

### Segurança e integridade
- `serp import` transacional (validação em área temporária, hooks importados inativos, publicação atômica com reversão). `settings.toml` e `safe-boot` gravam/recuperam sem declarar sucesso falso.
- `Settings::validate()` (faixas, escolhas, horários, curvas) compartilhado.
- Bloqueio: fundo opaco da tela inteira (monitor plugado e fade), descritor do `xss-lock` liberado quando a tela está protegida, sem core dump, senha zerada, variáveis de teste do PAM só em debug, `lock.fade`/`lock.media` desligados por padrão; `settings.example.toml` agora é gerado de `serp defaults` (teste de equivalência).
- `pgrep`/`pkill` restritos ao usuário atual.

### Interface
- Central de controle cabe em 768p: apps e notificações rolam, o restante fica fixo; monitor configurável (`display.panel_monitor`) e reserva da barra por posição.
- Monitores: saída desconectada que continuava ativa é desligada e janelas/workspaces órfãos voltam ao principal (`serp display consolidate`); o vigia reage também à troca de modo.
- Configurador com navegação estilo vim e mouse; suporte ao tmux (tema, sessão por terminal, visão geral `Super+Alt+Tab`, instalação com backup); aba Teclado (layout configurável).
- Animações: distância do deslize limitada a 8–200 px.
- **Equalizador com botão Aplicar** (painel de mídia e painel de áudio): arrastar os faders ou escolher uma predefinição só muda o rascunho na tela; **Aplicar** (ou `Enter`) manda ao PipeWire numa thread e **Desfazer** (ou `Z`) volta ao aplicado. Antes cada movimento do mouse rodava `pw-dump`/`pw-cli` na thread da janela e travava. O volume do painel de áudio também deixou de criar uma thread por movimento, e o espectro reenvia só o quadro do EQ.
- **Aba Atalhos mais simples**: a captura agora é em um passo (`1`–`4` ligam Super/Ctrl/Alt/Shift, a primeira tecla fecha o atalho), o diálogo mostra atual/padrão/resultado, o rodapé nomeia o atalho em conflito, tecla comum sem modificador é recusada e `/` busca atalhos por ação, grupo ou combinação.

### Ferramentas
- **`nori fetch` com a Nori em ASCII**: o padrão agora é a **própria Nori** (o desenho real da mascote convertido em letras e algarismos, nas cores do tema) girando como uma moeda (verso mais escuro). Também `arch`, `linux` (nuvem 3D de letras) e **qualquer imagem sua** (`--logo ~/logo.png` ou `fetch.logo`/`fetch.logo_file`), com `--style ascii|cores|letras` (`cores` = blocos coloridos de meia altura). 15 fps por padrão (~1 % de CPU, ~16 MB). O logo do fastfetch acompanha a escolha.
- **`serp audio watch`** morre junto com quem o iniciou (e o `pactl subscribe` dele): não fica órfão consumindo CPU. Os testes do áudio não deixam mais processos para trás.
- **Instalador com interface de texto** (`./install.sh` num terminal): instalar com caixas de seleção, atualizar, reinstalar, dependências, verificar, remover e colaborar. **`--update`** compara com o GitHub, mostra o que muda (por área) e os módulos novos, preserva as suas edições, e quando precisa sobrescrever um arquivo seu guarda a sua versão e um diff em formato git; `--restore-changes`, `--diff`, `--make-patch`, `--contribute`. `CONTRIBUTING.md` e modelos de issue/PR. Manual: `docs/manual/22-instalador.md`.
- **Sons de eventos** (`serp sound`, aba Sons): notificação (normal/crítica/bateria), bloquear/desbloquear/senha errada, launcher, menu de energia, central, captura, monitor e início da sessão. Tudo desligado por padrão; sons embutidos sintetizados pelo Nori; adicionar, trocar e ouvir (prévia ao navegar) os seus. Manual: `docs/manual/21-sons.md`.
- **Módulo de áudio reescrito do zero** (`serp/src/audio.rs`): resolve a pendência de licença do arquivo (ver `NOTICE.md`). Mesmos comandos e mesmo JSON da barra; backends `wpctl` e `pactl` testados com versões falsas (`tests/audio_cli.sh`). Detalhe de comportamento: os ícones por terços de 34 % (como antes).
- `tests/physical_sim.sh`: bloqueio com a tela crescendo, central em 1366×768 e 1920×1080 e monitor órfão, em Xvnc privado.
- Autoconfiguração de monitores novos (também quando a configuração salva os deixava desligados) e `serp display auto`.
- `serp apply --generate-only` (nada fora da raiz), `serp clip pause/resume/status`, licença **MIT** com `NOTICE.md` e `docs/third-party-licenses.md`, CI no GitHub Actions, testes de integração em `tests/`.
- Retratos da Nori só são refeitos quando o tema muda.

### Pendente
- Histórico do clipboard apenas em memória; indicação do estado na barra.
- Atribuição de processos e CPU em `doctor --perf`; XFixes/RandR no lugar de consultas periódicas.
- Validação física: `docs/manual/20-validacao-manual.md`.

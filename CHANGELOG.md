# Changelog

Formato: mudanças em ordem cronológica inversa. Versão do `serp`: 0.1.0 (alpha).

## [não lançado]

### Instalação e build
- **Rust ≥ 1.90** (`rust-version` no `Cargo.toml`; o instalador antes aceitava 1.85, que as dependências recusam) e **Chafa ≥ 1.8** verificados antes do build, com o pacote certo por distribuição. Build com `--locked`.
- Instalador **reversível**: manifesto, backup antes de qualquer substituição, links de outros programas preservados, rollback se falhar, `--uninstall` só desfaz o que é do Nori.
- `tmux` agora está no catálogo de dependências (`--component tmux --check` não aprova mais sem o tmux).

### Monitores e atalhos: plano derivado das saídas reais (estabilização)
- **Planejador (`display::plan`)**: modo físico e taxa validados **por saída e por modo** (59,94 ≠ 60; 165 Hz recusado onde só há 60 Hz, com as taxas disponíveis na mensagem); saída sem modos anunciados não recebe mais um 1920×1080 inventado; relações (`right-of`, `left-of`, `above`, `below`, `same-as`) resolvidas por dependência, independentes da ordem de enumeração, com autorreferência, referência ausente/desligada e ciclo virando problema; `Plan.problems` faz `apply`/presets/CLI recusarem antes de chamar o xrandr.
- **Snapshot**: guarda modo físico (não a geometria lógica), rotação e taxa atuais (a marcada com `*`), e a escala equivalente; o teste da tela girada a 90° não volta mais como `normal` em 1080×1920.
- **Aplicação verificada (`apply`, `commit`, `revert_to`)**: o xrandr é chamado, a topologia é reconsultada e comparada (`mismatches`); recusa ou resultado diferente devolve as telas ao estado anterior (e diz se a reversão também falhou) e nada é gravado. Trava `state/display.lock` impede duas operações simultâneas. `--dry-run`/`SERP_DISPLAY_DRY=1` não chamam nada.
- **TUI**: atalhos `m e x i a` da aba Monitores não gravam mais antes de aplicar; a confirmação de 15 s grava só os monitores no Enter; cancelar não toca no disco; `:w` com monitores alterados persiste os monitores somente após a confirmação. Vigia independente (`display::start_confirm`/`confirm-watch`, com token) devolve as telas no prazo mesmo se a TUI morrer e não desfaz layout de outra operação; replaneja contra as saídas conectadas na hora (não ressuscita tela que sumiu).
- **Hotplug (`watch`)**: rajadas de dock são agrupadas até a topologia assentar; aplica e confere antes de gravar; recusa vira notificação crítica; `auto_configure` deixa a primeira tela em `auto` (sem `right-of` de si mesma) e não move as já ativas; `only` inexistente e `display set` inválido são recusados sem gravar.
- **Atalhos na CLI**: `serp keys set` recusa conflito sem ação explícita, listando ação, id e combinação; `--swap` troca as duas ações numa operação validada e `--force` mantém as duas.
- **Workspaces**: `split` com mais de 10 telas deixa de gerar monitor sem workspace (fallback: nome do monitor).

### Configurador e central de controle (estabilização)
- **Salvar é recuperável** (`txn.rs`): validação → plano sem efeitos → trava → conferência de edição externa → backup conferido → publicação arquivo por arquivo (temporário na mesma pasta, permissão e link preservados) com registro → só então recarga. Falha em qualquer etapa desfaz o que foi publicado sem sobrescrever edição externa, mantém o rascunho e o wallpaper pendente e diz a etapa e o caminho. Antes o `settings.toml` era gravado **antes** da geração: um obstáculo em `generated/` deixava o TOML alterado e a geração falha. "Salvo e aplicado", "Salvo, mas a recarga falhou" (`:w` repete só a recarga) e "NÃO salvo" são mensagens distintas; salvar sem mudanças não regrava nem recarrega.
- `settings.toml` editado por fora: o salvamento não sobrescreve em silêncio (recarregar, ver diferenças ou sobrescrever com backup). `backup::snapshot_before` deixou de ignorar erros (sem backup conferido não salva; vale também para `serp import`).
- Monitores: os atalhos `m e x i a` gravam só a mudança de tela; cancelar ou expirar a confirmação de 15 s reverte só a tela (o disco volta ao último estado confirmado, as outras edições seguem no rascunho) e confere o resultado real no `xrandr`. `:wq` espera a conclusão e a confirmação de tela antes de sair e não sai se algo falhou.
- **Atalhos**: validação única (diálogo, digitação manual `Ctrl+E`, `serp keys set`, `:set keybinds.ID`, `Settings::validate`): letra solta recusada, F1–F24/XF86/Print mantidos; modificadores comparados como conjunto, `super + 5` × `super + {1-9,0}` detectado, expansão limitada a 128, sintaxe avançada sinalizada; diálogo de conflito com a ação, a combinação e o id (escolher outra tecla, **trocar as duas** numa operação, cancelar); busca sem limite de 12 (janela rolável), aceita `super+c`/`super + c`, ignora acento e caixa; teclado ABNT2 (ç, acentos, símbolos).
- **Revisar e desfazer**: `u`/`Ctrl+R` (histórico de 100 operações, uma por edição/preset/troca de atalhos), contador de alterações no rodapé, `:diff` (desfaz um item), `:check` (sem efeitos), `:history`/`:restore N` (carrega no rascunho), `:defaults` (só a seção atual, com confirmação). Valores privados aparecem como «•••».
- **Central de controle** (`ccstate.rs`, sem X11): a janela aparece antes de consultar qualquer serviço; provedores separados com prazo e limite de saída (processo que estoura é morto e recolhido), resposta tipada e geração (resposta atrasada é descartada); controle em uso mantém o valor local sem congelar o resto; comando que falha reverte a indicação e avisa; executor com concorrência limitada, valores coalescidos por alvo (100 mudanças de volume viram poucas execuções, vale o último), ações discretas em ordem, fila limitada e entrega do valor final ao fechar; cada fluxo de áudio é um controle próprio (identidade = id do fluxo, não o nome nem a posição); capa baixada em segundo plano e validada; a janela cresce/encolhe com o conteúdo.
- Central: **teclado** pelo mapa XKB com foco visível (`Tab`/`Shift+Tab`, setas, `Enter`/`Espaço`, `j`/`k`/`PageUp`/`PageDown`), cartões por **id** (não por índice), `[central] cards` (ordem e visibilidade) e `compact` na aba *Central de controle*. `tests/central_medicao.sh` mede num X privado com ferramentas simuladas.

### Instalação, atualização e remoção (estabilização)
- **Atualização sem perda de dados**: o `reset --hard` automático foi **removido**. Seus commits conflitantes agora **param a atualização antes de escrever** (a mesclagem é simulada numa cópia isolada; vale inclusive com `-y`); edições em arquivos que a versão nova não toca (binários, índice ≠ árvore, deleções, links) ficam exatamente como estavam; colisões com arquivos não rastreados/ignorados vão para backup verificado; o estado é conferido de novo antes de gravar.
- `--update` limpo agora devolve **código 0** (antes devolvia 1 por causa da última expressão de `upd_apply`), recompila só quando o Rust muda (`cargo build --release --locked`), respeita `--no-build` e, se compilação, `serp apply` ou módulo falhar, devolve ≠ 0, mantém o serp anterior e **retoma** na execução seguinte (`update.pending`).
- Renomeações e nomes difíceis (espaço, acento, `|`, tabulação, quebra de linha): lista de arquivos lida do git em registros NUL (`-z -M`), com o status do produtor conferido; o plano marca corretamente o arquivo editado que a versão nova renomeia.
- `--restore-changes` por arquivo: texto em 3 vias; **binário nunca é mesclado** (as duas versões ficam e o caminho da sua é informado); distingue conflito real, falha, nada a fazer e sucesso; só devolve 0 quando tudo foi restaurado. Patches com `git diff --binary --full-index`, conferidos antes de seguir.
- `--plan` mostra revisão atual e alvo, backup, recompilação e conflitos; consulta ao GitHub que falha usa dados em cache (avisado) e **`--update -y` recusa** seguir assim. `git` usa `GIT_OPTIONAL_LOCKS=0` e `diff.autoRefreshIndex=false`: planejar não reescreve o índice.
- **Instalador**: o backup de `kitty.conf`/`ghostty` é copiado, **conferido** e só então o arquivo é alterado numa cópia com troca atômica (antes `cp -n … || true` seguia em frente e terminava com 0); link simbólico e link quebrado tratados; falha em qualquer passo desfaz só o que a execução fez. Pasta de backup **exclusiva** (modo 700), trava de execução, diário em disco que recupera execução morta no meio.
- **Remoção fiel**: link que já existia antes da instalação **não** é removido; `~/.config/bspwm-serp` criado para clone fora do padrão entra no diário e no manifesto (formato 2, com leitura do 1); kitty/ghostty voltam **byte a byte** (com/sem LF final, CRLF, edições posteriores; ambíguo é preservado com aviso).
- Menu: mostra qual ação falhou e o código do processo filho, continua depois do erro, sem "Pronto" falso nem instruções de `reset --hard`. Suítes novas no CI: `tests/installer_regressoes.sh` e `tests/update_regressoes.sh`; `c3`/`c12` de `tests/update.sh` agora conferem o código de saída.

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

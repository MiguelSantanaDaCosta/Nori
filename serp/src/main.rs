// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
#![recursion_limit = "1024"]
mod apply;
mod barfs;
mod fetch;
mod logo_mask;
mod logos;
mod clippick;
mod ccstate;
mod controlcenter;
mod clip;
mod config;
mod display;
mod edits;
mod night;
mod vidwall;
mod lock;
mod launch;
mod lockui;
mod perf;
mod mediapanel;
mod netpick;
mod overview;
mod picker;
mod powerpanel;
mod schedule;
mod switcher;
mod wallfx;
mod notif;
mod calc;
mod audio;
mod audiopanel;
mod eq;
mod battery;
mod menutag;
mod picomx;
mod themes;
mod tmuxcfg;
mod tmuxview;
mod devtools;
mod doctor;
mod importer;
mod panelmon;
mod sound;
mod hooks;
mod backup;
mod ws;
mod fonts;
mod icon_catalog;
mod icons;
mod keybinds;
mod motion;
mod lists;
mod mock;
mod palette;
mod paths;
mod presets;
mod preview;
mod render;
mod schema;
mod tui;
mod txn;
mod weather;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use config::Settings;

#[derive(Parser)]
#[command(name = "serp", version, about = "Nori — configurador do rice de bspwm (sem argumentos abre a TUI)")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Gera todos os arquivos a partir do settings.toml e recarrega o que estiver rodando
    Apply {
        /// Só gera os arquivos, não recarrega nada
        #[arg(long)]
        no_reload: bool,
        /// Só gera os arquivos DENTRO da raiz (SERP_DIR): não recarrega nada, não instala temas em Neovim/VS Code/Qt/GTK, não roda hooks e
        /// não usa ~/.cache nem ~/.local/state. (`--no-reload` ainda grava os temas nos aplicativos; este não.)
        #[arg(long)]
        generate_only: bool,
    },
    /// Lê uma configuração (ex.: bar.opacity)
    Get { path: String },
    /// Altera uma configuração (ex.: serp set bar.position top)
    Set {
        path: String,
        value: String,
        /// Não aplicar depois de salvar
        #[arg(long)]
        no_apply: bool,
    },
    /// Temas embutidos
    Theme {
        #[command(subcommand)]
        cmd: ThemeCmd,
    },
    /// Wallpaper
    Wallpaper {
        #[command(subcommand)]
        cmd: WallCmd,
    },
    /// Atalhos de teclado
    Keys {
        #[command(subcommand)]
        cmd: KeysCmd,
    },
    /// Presets de visual (conjuntos de configurações)
    Preset {
        #[command(subcommand)]
        cmd: PresetCmd,
    },
    /// (uso interno) marca os menus de contexto com a direção do rolo para o picom
    MenuTag,
    /// Diagnóstico: dependências, arquivos, processos e logs
    Doctor {
        /// Em vez do diagnóstico, mede CPU e RAM de cada processo do rice
        #[arg(long)]
        perf: bool,
        /// Segundos de medição do --perf
        #[arg(long, default_value_t = 3)]
        secs: u64,
    },
    /// Recupera o settings.toml se estiver quebrado (usado pelo bspwmrc)
    SafeBoot,
    /// Exporta settings + hooks + presets para um .tar.gz
    Export { file: String },
    /// Importa um pacote gerado por `serp export`
    Import { file: String },
    /// Ferramentas para programadores (resumo da barra e menus)
    Dev {
        #[command(subcommand)]
        cmd: DevCmd,
    },
    /// (interno) modos extras do launcher: win | ssh | emoji | files | web (protocolo de script do rofi)
    #[command(hide = true)]
    Launch { modo: String, arg: Option<String> },
    /// Alt+Tab com prévias das janelas (rode com o Alt apertado; soltar o Alt troca)
    Switcher {
        /// começa pela janela mais antiga (Alt+Shift+Tab)
        #[arg(long)]
        reverse: bool,
    },
    /// Informações do sistema com um logo girando em 3D (a iguana Nori, ou arch, linux, ou uma imagem sua), em letras e algarismos nas cores do tema
    Fetch {
        /// imprime um quadro só (para o .zshrc/.bashrc) em vez de girar
        #[arg(long)]
        once: bool,
        /// para sozinho depois de N segundos (0 = gira até apertar uma tecla)
        #[arg(long, default_value_t = 0.0)]
        seconds: f64,
        #[arg(long, default_value_t = 15)]
        fps: u32,
        /// sem os ícones da Nerd Font
        #[arg(long)]
        no_icons: bool,
        /// só o logo, sem as informações
        #[arg(long)]
        logo_only: bool,
        /// qual logo gira: nori (padrão) | arch | linux | o caminho de uma imagem (PNG com fundo transparente ou liso)
        #[arg(long)]
        logo: Option<String>,
        /// auto | ascii | cores | letras (ascii = a imagem em letras e algarismos girando como moeda; cores = blocos coloridos; letras = nuvem 3D)
        #[arg(long)]
        style: Option<String>,
    },
    /// Seletor de wallpapers (Super+W): grade, busca, comandos com ':' (veja :help), playlist e favoritos
    Picker,
    /// Tema por horário: status | watch | now (força a troca do período atual)
    Schedule {
        #[arg(default_value = "status")]
        action: String,
    },
    /// Áudio: toggle | up [N] | down [N] | status | watch (use --json para a barra)
    Audio {
        action: String,
        /// passo (up/down) ou argumentos do equalizador (eq on|off|toggle|status|preset X|set N dB)
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        rest: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Imprime TODAS as configurações com os valores padrão (formato do settings.toml): base do settings.example.toml
    Defaults,
    /// tmux: install | restore | status | reload | shell | overview (tema gerado, instalação segura no tmux.conf, sessão por terminal)
    Tmux {
        #[arg(default_value = "status")]
        action: String,
    },
    /// Sons de eventos: play | list | set EVENTO ARQUIVO | add ARQUIVO | remove NOME | on | off
    Sound {
        action: String,
        rest: Vec<String>,
    },
    /// Menu de energia: bloquear, suspender, hibernar, encerrar sessão, reiniciar, desligar (Super+Shift+E)
    Power,
    /// Visão geral dos workspaces: miniaturas das janelas, arrastar e soltar entre workspaces (Super+Ctrl+Tab)
    Overview,
    /// Painel do player: capa, progresso, controles e volume (clique no título da faixa na barra)
    Media,
    /// Seletor de rede: wifi | bt (clique no ícone da barra)
    Net {
        which: String,
    },
    /// Perfil de desempenho/estilo: auto | estiloso | rapido | bateria | apresentacao | menu | cycle | status
    Mode {
        #[arg(default_value = "menu")]
        name: String,
    },
    /// Central de controle: mídia, Wi-Fi, Bluetooth, volume, brilho, energia (Super+C)
    Center,
    /// (interno) daemon: esconde a barra quando há tela cheia no monitor dela
    #[command(hide = true)]
    Barfs,
    /// (interno) só a dissolução entre dois wallpapers, sem mexer em cores nem em configurações
    #[command(hide = true)]
    WallFade { old: String, new: String, #[arg(default_value_t = 1100)] ms: u32 },
    /// (interno) confere a senha do usuário por PAM: lê do stdin, sai 0 se aceita. Usado pela tela de bloqueio
    #[command(hide = true)]
    LockPam,
    /// (interno) mostra a tela de bloqueio só para ver/testar: não captura o teclado nem autentica
    #[command(hide = true)]
    LockDemo {
        #[arg(long, default_value_t = 8.0)]
        seconds: f64,
        /// finge N caracteres digitados
        #[arg(long, default_value_t = 0)]
        typed: usize,
        /// força o humor da iguana (sleep | angry), para capturas
        #[arg(long)]
        mood: Option<String>,
    },
    /// Bloqueia a tela (relógio, data, campo de senha e a iguana Nori); usado pelo lock.sh e pelo xss-lock
    Lock {
        /// só mostra o comando do i3lock, sem bloquear
        #[arg(long)]
        print: bool,
    },
    /// Não incomodar: on | off | toggle | status
    Dnd { action: String },
    /// Notificações (histórico em rofi)
    Notif {
        #[command(subcommand)]
        cmd: NotifCmd,
    },
    /// Caffeine (impede bloqueio, apagar a tela e suspensão): on | off | toggle | status
    Caffeine { action: String },
    /// Calculadora (usada pelo launcher)
    Calc {
        #[command(subcommand)]
        cmd: CalcCmd,
    },
    /// Aviso de bateria baixa
    Battery {
        #[command(subcommand)]
        cmd: BatteryCmd,
    },
    /// Backups automáticos das configurações (listar / restaurar)
    Backup {
        #[command(subcommand)]
        cmd: BackupCmd,
    },
    /// Ganchos: scripts seus que rodam em eventos
    Hooks {
        #[command(subcommand)]
        cmd: HooksCmd,
    },
    /// Troca de workspace (com animação de deslize, se ligada)
    Ws {
        #[command(subcommand)]
        cmd: WsCmd,
    },
    /// Animações: presets e liga/desliga rápido
    Motion {
        #[command(subcommand)]
        cmd: MotionCmd,
    },
    /// Monitores e projetores (layout, escala, espelhamento)
    Display {
        #[command(subcommand)]
        cmd: DisplayCmd,
    },
    /// Modo noturno (filtro de luz azul)
    Night {
        #[command(subcommand)]
        cmd: NightCmd,
    },
    /// Histórico do clipboard
    Clip {
        #[command(subcommand)]
        cmd: ClipCmd,
    },
    /// Fontes extras
    Fonts {
        #[command(subcommand)]
        cmd: FontsCmd,
    },
    /// Imprime o JSON do widget de clima (usado pela barra)
    Weather,
}

#[derive(Subcommand)]
enum ThemeCmd {
    List,
    /// Usa um tema embutido (desliga o matugen)
    Set { name: String },
    /// Claro/escuro em tudo: dark | light | toggle (muda paleta, GTK, Qt, nvim, VS Code…)
    Mode { mode: String },
}

#[derive(Subcommand)]
enum WallCmd {
    /// Define o wallpaper e, com o matugen ligado, regera as cores
    Set { file: String },
    /// Reaplica o último wallpaper
    Restore,
    /// Sorteia um wallpaper da pasta e aplica
    Random,
    /// Usado pelo bspwmrc: wallpaper do login + gera as configs (+ slideshow, se ligado)
    Boot,
    /// Laço do slideshow (iniciado automaticamente)
    Daemon,
}

#[derive(Subcommand)]
enum DevCmd {
    /// JSON com o estado dos módulos (usado pela barra)
    Bar,
    /// Abre o menu: git | containers | ports | vpn | disks | resources
    Menu { kind: String },
}

#[derive(Subcommand)]
enum NotifCmd {
    /// Lista o histórico do dunst (Enter mostra de novo, Alt+Del apaga)
    History,
}

#[derive(Subcommand)]
enum CalcCmd {
    /// Modo "script" do rofi (não chame à mão)
    Rofi {
        #[arg(allow_hyphen_values = true)]
        arg: Option<String>,
    },
    /// Avalia uma conta e imprime o resultado
    Eval {
        #[arg(allow_hyphen_values = true, num_args = 1..)]
        expr: Vec<String>,
    },
}

#[derive(Subcommand)]
enum BatteryCmd {
    /// Fica vigiando a bateria (usado pelo serp; roda em segundo plano)
    Watch,
}

#[derive(Subcommand)]
enum BackupCmd {
    /// Lista os backups (1 = mais recente)
    List,
    /// Restaura o backup N (o estado atual também é salvo antes)
    Restore { n: usize },
}

#[derive(Subcommand)]
enum HooksCmd {
    /// Mostra eventos, pasta e scripts encontrados
    List,
    /// Dispara um evento manualmente (teste)
    Run { event: String },
}

#[derive(Subcommand)]
enum WsCmd {
    /// Vai para o workspace N (1-10)
    Goto {
        n: u32,
        #[command(flatten)]
        o: WsOpts,
    },
    Next {
        #[command(flatten)]
        o: WsOpts,
    },
    Prev {
        #[command(flatten)]
        o: WsOpts,
    },
}

#[derive(clap::Args)]
struct WsOpts {
    /// leva a janela em foco junto (ela muda de workspace e você a acompanha)
    #[arg(long = "move")]
    move_win: bool,
    /// com a fila de deslizes cheia (roda do mouse girada rápido), descarta a troca em vez de empilhar
    #[arg(long)]
    drop_late: bool,
}

#[derive(Subcommand)]
enum MotionCmd {
    /// nenhuma | sutil | suave | fluida | elastica | rapida | hyprland
    Preset { name: String },
    /// Liga/desliga todas as animações (saída de emergência)
    Toggle,
    Status,
}

#[derive(Subcommand)]
enum DisplayCmd {
    /// Saídas detectadas e a configuração atual
    List,
    /// Aplica a configuração salva (--dry-run só mostra o comando do xrandr)
    Apply {
        #[arg(long)]
        dry_run: bool,
    },
    /// Duplica a tela do principal nos demais (projetor)
    Mirror,
    /// Estende: cada monitor à direita do anterior
    Extend,
    /// Só o monitor/projetor externo
    External,
    /// Só a tela interna
    Internal,
    /// Só a saída indicada
    Only { name: String },
    /// serp display set HDMI-A-0 scale 150   (campos: enabled primary mode rate scale rotate position)
    Set { name: String, field: String, value: String },
    /// Menu rápido (rofi)
    Menu,
    /// Vigia a conexão/desconexão de monitores (iniciado automaticamente)
    Watch,
    /// Usado pelo bspwmrc no login
    /// move workspaces e janelas de monitores que o X já desligou para o monitor principal
    Consolidate,
    /// liga agora os monitores conectados que estão desligados (o que o vigia faz ao plugar), pela política `display.on_connect`
    Auto,
    /// (interno) repoe as telas depois do prazo de confirmacao; usa o token para nao desfazer um layout novo
    ConfirmWatch { token: String },
    Boot,
}

#[derive(Subcommand)]
enum NightCmd {
    /// Período atual (dia/noite/transição) e temperatura
    Status,
    /// Liga/desliga o filtro agora
    Toggle,
    /// Volta a seguir a agenda das configurações (desfaz a troca manual)
    Auto,
    Start,
    Stop,
    /// Mostra o filtro por alguns segundos para ajustar a intensidade
    Preview {
        #[arg(default_value_t = 6)]
        secs: u64,
        /// temperatura em K (padrão: a configurada)
        #[arg(long)]
        temp: Option<u32>,
        /// brilho em % (padrão: o configurado)
        #[arg(long)]
        brightness: Option<u32>,
    },
}

#[derive(Subcommand)]
enum ClipCmd {
    /// Guarda o que for copiado (iniciado automaticamente)
    Daemon,
    /// Abre o histórico (Super+V): Enter copia, Tab expande, Ctrl+P fixa, Del apaga (rofi se a janela falhar)
    Pick,
    List,
    /// Apaga todo o histórico
    Clear,
    /// Copia o N-ésimo item (1 = o mais recente)
    Copy { n: usize },
    Stats,
    /// Pausa o histórico (modo privado): nada copiado é gravado. `serp clip pause 30` = 30 minutos; sem número = até `resume`
    Pause { minutes: Option<u64> },
    /// Volta a gravar o histórico
    Resume,
    /// Mostra se o histórico está gravando ou pausado
    Status,
}

#[derive(Subcommand)]
enum PresetCmd {
    List,
    /// Carrega um preset (visual) ou perfil completo (--full), salva e aplica
    Load {
        name: String,
        #[arg(long)]
        full: bool,
    },
    /// Salva o visual atual como preset; com --all salva TODAS as configurações como perfil completo
    Save {
        name: String,
        #[arg(long)]
        all: bool,
    },
    Delete {
        name: String,
        #[arg(long)]
        full: bool,
    },
}

#[derive(Subcommand)]
enum FontsCmd {
    /// Mostra de onde as fontes seriam instaladas e quantas há
    List,
    /// Instala as fontes extras em ~/.local/share/fonts/bspwm-serp
    Install {
        #[arg(long)]
        from: Option<String>,
    },
}

#[derive(Subcommand)]
enum KeysCmd {
    List,
    /// serp keys set terminal "super + Return"
    Set {
        id: String,
        key: String,
        /// aceita a combinação mesmo que outra ação use a mesma (as duas ficam; a última a ser carregada pelo sxhkd vence)
        #[arg(long)]
        force: bool,
        /// em caso de conflito, troca as combinações das duas ações (uma operação só)
        #[arg(long)]
        swap: bool,
    },
    Reset { id: String },
}

fn display_cmd(cmd: DisplayCmd, s: &mut Settings) -> Result<()> {
    use display as d;
    let set_and_apply = |s: &mut Settings, cfgs: Vec<config::MonitorCfg>| -> Result<()> {
        // aplica, confere a tela real e SÓ ENTÃO grava (recusa do xrandr = settings.toml intacto)
        let line = d::commit(s, cfgs)?;
        println!("{line}");
        std::thread::sleep(std::time::Duration::from_millis(800));
        d::refresh_session(s);
        Ok(())
    };
    match cmd {
        DisplayCmd::List => {
            for o in d::query()? {
                let cur = o.geo.map(|(w, h, x, y)| format!("{w}x{h}+{x}+{y}")).unwrap_or_else(|| "desligado".into());
                println!("{}{} {}{}", o.name, if o.connected { " (conectado)" } else { " (desconectado)" }, cur, if o.primary { "  [primário]" } else { "" });
                if o.connected {
                    let modes: Vec<String> = o.modes.iter().take(8).map(|m| format!("{}x{}", m.w, m.h)).collect();
                    println!("    modos: {}", modes.join(" "));
                }
                if let Some(c) = s.monitors.iter().find(|m| m.name == o.name) {
                    println!("    config: {} modo={} escala={}% rotação={} posição={}{}", if c.enabled { "ligado" } else { "desligado" }, c.mode, c.scale, c.rotate, c.position, if c.primary { " primário" } else { "" });
                }
            }
        }
        DisplayCmd::Apply { dry_run } => match d::apply(s, dry_run)? {
            Some(line) => {
                println!("{line}");
                if !dry_run {
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    d::refresh_session(s);
                }
            }
            None => println!("nada configurado em [[monitors]]: os monitores ficam como estão (use mirror/extend/set)"),
        },
        DisplayCmd::Mirror => set_and_apply(s, d::preset_mirror(&d::query()?))?,
        DisplayCmd::Extend => set_and_apply(s, d::preset_extend(&d::query()?))?,
        DisplayCmd::External => set_and_apply(s, d::preset_external(&d::query()?))?,
        DisplayCmd::Internal => set_and_apply(s, d::preset_internal(&d::query()?))?,
        DisplayCmd::Only { name } => {
            let outs = d::query()?;
            if !d::connected(&outs).iter().any(|o| o.name == name) {
                let avail: Vec<String> = d::connected(&outs).iter().map(|o| o.name.clone()).collect();
                bail!("a saída «{name}» não está conectada (disponíveis: {}); nada foi alterado", avail.join(", "));
            }
            set_and_apply(s, d::preset_only(&outs, &name))?
        }
        DisplayCmd::Set { name, field, value } => {
            // trabalha numa CÓPIA da lista: só vira configuração depois de aplicada e conferida
            let mut cand = if s.monitors.is_empty() { d::preset_extend(&d::query()?) } else { s.monitors.clone() };
            if !cand.iter().any(|m| m.name == name) {
                cand.push(config::MonitorCfg { name: name.clone(), ..Default::default() });
            }
            let m = cand.iter_mut().find(|m| m.name == name).unwrap();
            match field.as_str() {
                "enabled" => m.enabled = value.parse()?,
                "primary" => m.primary = value.parse()?,
                "mode" => m.mode = value,
                "rate" => m.rate = value.parse()?,
                "scale" => m.scale = value.parse().context("escala em % (ex.: 150)")?,
                "rotate" => m.rotate = value,
                "position" => m.position = value,
                _ => bail!("campo desconhecido: {field} (enabled primary mode rate scale rotate position)"),
            }
            if field == "primary" && m.primary {
                for o in cand.iter_mut().filter(|o| o.name != name) {
                    o.primary = false;
                }
            }
            let line = d::commit(s, cand)?;
            println!("{line}");
            std::thread::sleep(std::time::Duration::from_millis(800));
            d::refresh_session(s);
        }
        DisplayCmd::Menu => d::menu()?,
        DisplayCmd::Watch => d::watch()?,
        DisplayCmd::Consolidate => d::consolidate_orphans(),
        DisplayCmd::Auto => match d::auto_now(s)? {
            Some(line) => println!("{line}"),
            None => println!("nada a fazer: todos os monitores conectados já estão ligados"),
        },
        DisplayCmd::ConfirmWatch { token } => d::confirm_watch(&token)?,
        DisplayCmd::Boot => {
            // no login: aplica o layout salvo (o X volta ao padrão a cada sessão) e inicia o vigia
            if let Err(e) = d::apply(s, false) {
                eprintln!("display: {e:#}");
            }
            if s.display.hotplug {
                d::start_watch();
            }
        }
    }
    Ok(())
}

fn apply_and_report(s: &Settings, reload: bool) -> Result<()> {
    let rep = apply::run(s, reload)?;
    report(s, rep, reload)
}

fn report(s: &Settings, rep: apply::Report, reload: bool) -> Result<()> {
    println!("paleta: {} | {} arquivo(s) alterado(s)", rep.palette_name, rep.changed.len());
    if reload {
        let primary = std::fs::read_to_string(paths::root().join("generated/palette.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["colors"]["primary"].as_str().map(String::from)).unwrap_or_default();
        hooks::run("apply", &[("SERP_PRIMARY", primary)]);
    }
    if !rep.reloaded.is_empty() {
        println!("recarregado: {}", rep.reloaded.join(", "));
    }
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    // comandos de recuperação precisam rodar mesmo com o settings.toml quebrado
    let tolerant = matches!(cli.cmd, Some(Cmd::MenuTag | Cmd::Calc { .. } | Cmd::Doctor { .. } | Cmd::SafeBoot | Cmd::Export { .. } | Cmd::Import { .. } | Cmd::Backup { .. }));
    let mut s = if tolerant { Settings::load().unwrap_or_default() } else { Settings::load()? };
    match cli.cmd {
        Some(Cmd::MenuTag) => menutag::daemon()?,
        Some(Cmd::Lock { print }) => lock::run(&s, print)?,
        Some(Cmd::Picker) => picker::run(&s)?,
        Some(Cmd::Schedule { action }) => match action.as_str() {
            "watch" => schedule::watch()?,
            "now" => {
                schedule::tick(true)?;
            }
            _ => schedule::status()?,
        },
        Some(Cmd::Audio { action, rest, json }) => audio::run_cmd(&action, &rest, json)?,
        Some(Cmd::Defaults) => print!("{}", toml::to_string_pretty(&config::Settings::default())?),
        Some(Cmd::Tmux { action }) => tmuxcfg::run_cmd(&action)?,
        Some(Cmd::Sound { action, rest }) => sound::run_cmd(&action, &rest, &mut s)?,
        Some(Cmd::Power) => powerpanel::run()?,
        Some(Cmd::Overview) => overview::run()?,
        Some(Cmd::Media) => mediapanel::run()?,
        Some(Cmd::Net { which }) => match which.as_str() {
            "wifi" | "wi-fi" => netpick::run(netpick::Kind::Wifi)?,
            "bt" | "bluetooth" => netpick::run(netpick::Kind::Bt)?,
            o => bail!("use: serp net wifi | bt (recebi '{o}')"),
        },
        Some(Cmd::Mode { name }) => match name.as_str() {
            "menu" => perf::menu()?,
            "cycle" => perf::cycle()?,
            "status" => perf::status()?,
            "sync" => {
                perf::sync(&s, std::env::var_os("SERP_NO_RELOAD").is_none())?;
            }
            m => perf::set_mode(m)?,
        },
        Some(Cmd::Center) => controlcenter::run()?,
        Some(Cmd::Switcher { reverse }) => switcher::run(reverse)?,
        Some(Cmd::Launch { modo, arg }) => launch::run(&modo, arg.as_deref())?,
        Some(Cmd::Fetch { once, seconds, fps, no_icons, logo_only, logo, style }) => fetch::run(once, seconds, fps, !no_icons, logo_only, logo.as_deref(), style.as_deref())?,
        Some(Cmd::Barfs) => barfs::run()?,
        Some(Cmd::WallFade { old, new, ms }) => wallfx::crossfade(std::path::Path::new(&old), std::path::Path::new(&new), ms, &mut |_| {})?,
        Some(Cmd::LockPam) => {
            lock::harden();
            std::process::exit(lockui::pam::cli_check())
        }
        Some(Cmd::LockDemo { seconds, typed, mood }) => {
            let (pal, _) = palette::resolve(&s)?;
            let img = lock::background(&s, lock::screen_size());
            let mut o = lock::ui_opts(&s, &pal, img.as_deref(), None);
            o.demo = true;
            o.demo_seconds = seconds;
            o.demo_typed = typed;
            o.demo_mood = mood;
            lockui::run(&o)?
        }
        Some(Cmd::Dnd { action }) => notif::dnd(&action)?,
        Some(Cmd::Notif { cmd: NotifCmd::History }) => notif::history_menu()?,
        Some(Cmd::Caffeine { action }) => notif::caffeine(&action)?,
        Some(Cmd::Calc { cmd }) => match cmd {
            CalcCmd::Rofi { arg } => calc::rofi_mode(arg.as_deref())?,
            CalcCmd::Eval { expr } => println!("{}", calc::eval(&expr.join(" "))?),
        },
        Some(Cmd::Battery { cmd: BatteryCmd::Watch }) => battery::watch()?,
        Some(Cmd::Doctor { perf: true, secs }) => doctor::perf(secs)?,
        Some(Cmd::Doctor { .. }) => doctor::doctor()?,
        Some(Cmd::SafeBoot) => doctor::safe_boot()?,
        Some(Cmd::Export { file }) => doctor::export(&file)?,
        Some(Cmd::Import { file }) => {
            importer::import(&file)?;
            apply_and_report(&Settings::load()?, true)?;
        }
        None => tui::run()?,
        Some(Cmd::Apply { no_reload, generate_only }) => {
            if generate_only {
                // antes de qualquer outra coisa: as variáveis valem para todo o processo
                unsafe {
                    std::env::set_var("SERP_GENERATE_ONLY", "1");
                    std::env::set_var("SERP_NO_THEMES", "1");
                    std::env::set_var("SERP_NO_RELOAD", "1");
                }
            }
            apply_and_report(&s, !(no_reload || generate_only))?
        }
        Some(Cmd::Get { path }) => println!("{}", s.get(&path).with_context(|| format!("campo desconhecido: {path}"))?),
        Some(Cmd::Set { path, value, no_apply }) => {
            if let Some(f) = schema::find(&path) {
                match f.kind {
                    schema::Kind::Choice(list) if !list.contains(&value.as_str()) => bail!("valor inválido '{value}' — use: {}", list.join(", ")),
                    schema::Kind::Int { min, max, .. } => {
                        let n: u32 = value.parse().with_context(|| format!("'{value}' não é um inteiro"))?;
                        if n < min || n > max {
                            bail!("{path} deve estar entre {min} e {max}");
                        }
                    }
                    _ => {}
                }
            }
            s.set(&path, &value)?;
            s.save()?;
            println!("{path} = {}", s.get(&path).unwrap_or_default());
            if !no_apply {
                apply_and_report(&s, true)?;
            }
        }
        Some(Cmd::Theme { cmd }) => match cmd {
            ThemeCmd::List => palette::THEMES.iter().for_each(|t| println!("{t}")),
            ThemeCmd::Mode { mode } => {
                let light = match mode.as_str() {
                    "light" | "claro" => true,
                    "dark" | "escuro" => false,
                    "toggle" | "alternar" => if s.schedule.enabled { !schedule::is_light(&s) } else { s.theme.mode != "light" },
                    m => bail!("modo inválido '{m}' — use: dark, light ou toggle"),
                };
                if s.schedule.enabled {
                    // com o tema por horário ligado, a troca manual vale só até a próxima virada de período
                    schedule::set_manual(schedule::period(&s), light);
                    println!("tema: {} (até a próxima virada do horário)", if light { "claro" } else { "escuro" });
                    apply_and_report(&s, true)?;
                    let _ = std::process::Command::new("notify-send").args(["-a", "serp", if light { "Tema claro" } else { "Tema escuro" }]).spawn();
                    return Ok(());
                }
                s.theme.mode = if light { "light" } else { "dark" }.into();
                // temas embutidos: troca pelo par claro/escuro; matugen já usa theme.mode
                match palette::pair(&s.theme.static_theme, light) {
                    Some(p) => s.theme.static_theme = p.into(),
                    None if !s.theme.matugen => eprintln!("aviso: '{}' não tem variante {}; a paleta continua a mesma (use `serp theme set <tema>` ou o matugen)", s.theme.static_theme, if light { "clara" } else { "escura" }),
                    None => {}
                }
                s.save()?;
                println!("tema: {}", if light { "claro" } else { "escuro" });
                apply_and_report(&s, true)?;
                let _ = std::process::Command::new("notify-send").args(["-a", "serp", if light { "Tema claro" } else { "Tema escuro" }]).spawn();
            }
            ThemeCmd::Set { name } => {
                palette::builtin(&name)?;
                s.theme.static_theme = name;
                s.theme.matugen = false;
                s.save()?;
                apply_and_report(&s, true)?;
            }
        },
        Some(Cmd::Wallpaper { cmd }) => match cmd {
            WallCmd::Set { file } => {
                let rep = apply::change_wallpaper(&s, &file)?;
                report(&s, rep, true)?;
            }
            WallCmd::Restore => apply::restore_wallpaper(),
            WallCmd::Random => {
                let f = apply::random_wallpaper(&s)?;
                let rep = apply::change_wallpaper(&s, &f.display().to_string())?;
                report(&s, rep, true)?;
            }
            WallCmd::Boot => {
                hooks::run("session-start", &[]);
                if s.theme.wallpaper_mode == "random" {
                    if let Ok(f) = apply::random_wallpaper(&s) {
                        apply::set_wallpaper(&f.display().to_string())?;
                    }
                } else {
                    apply::restore_wallpaper();
                }
                apply::run(&s, false)?;
                if s.theme.slideshow {
                    apply::start_slideshow();
                }
            }
            WallCmd::Daemon => apply::slideshow_loop()?,
        },
        Some(Cmd::Keys { cmd }) => match cmd {
            KeysCmd::List => {
                for b in keybinds::BINDS {
                    let k = keybinds::key_of(&s, b);
                    let mark = if s.keybinds.contains_key(b.id) { "*" } else { " " };
                    println!("{mark} {:<14} {:<34} {}", b.id, k, b.desc);
                }
            }
            KeysCmd::Set { id, key, force, swap } => {
                if !keybinds::BINDS.iter().any(|b| b.id == id) {
                    bail!("atalho desconhecido: {id} (veja `serp keys list`)");
                }
                let key = keybinds::validate_combo(&key).map(|_| key.clone()).map_err(|e| anyhow::anyhow!("combinação recusada: {e}"))?;
                let before = s.clone();
                s.keybinds.insert(id.clone(), key.clone());
                let conf = keybinds::conflicts_detail(&s, &id);
                if !conf.is_empty() && !force {
                    let lista: Vec<String> = conf.iter().map(|c| format!("  - {} ({}) usa «{}»", c.desc, c.id, c.combo)).collect();
                    if swap && conf.len() == 1 {
                        let other = conf[0].id.clone();
                        let ob = keybinds::BINDS.iter().find(|b| b.id == other).unwrap();
                        if keybinds::normalize(keybinds::key_of(&before, ob)) != keybinds::normalize(&key) {
                            bail!("--swap troca as duas ações: «{key}» precisa ser a combinação que «{}» usa hoje ({}); senão use sem --swap ou --force. Nada foi alterado", ob.desc, keybinds::key_of(&before, ob));
                        }
                        let mut t = before.clone();
                        keybinds::swap(&mut t, &id, &other).map_err(|e| anyhow::anyhow!("não deu para trocar: {e}; nada foi alterado"))?;
                        let b = keybinds::BINDS.iter().find(|b| b.id == id).unwrap();
                        if keybinds::normalize(keybinds::key_of(&t, b)) != keybinds::normalize(&key) {
                            bail!("a troca não deixaria «{key}» em {}; nada foi alterado", b.desc);
                        }
                        s = t;
                    } else {
                        bail!("a combinação colide com:\n{}\nnada foi alterado. Use outra combinação, `--swap` (troca as duas ações) ou `--force` (mantém as duas).", lista.join("\n"));
                    }
                }
                for c in keybinds::conflicts_detail(&s, &id) {
                    eprintln!("aviso: {} usa a mesma combinação ({}): «{}» ({})", c.id, c.combo, c.desc, c.id);
                }
                s.save()?;
                apply_and_report(&s, true)?;
            }
            KeysCmd::Reset { id } => {
                s.keybinds.remove(&id);
                s.save()?;
                apply_and_report(&s, true)?;
            }
        },
        Some(Cmd::Preset { cmd }) => match cmd {
            PresetCmd::List => {
                for i in presets::list() {
                    let tag = if i.builtin { "  (embutido)" } else if i.full { "  (perfil completo)" } else { "" };
                    println!("{}{tag}", i.name);
                }
            }
            PresetCmd::Load { name, full } => {
                let info = presets::list().into_iter().find(|i| i.name == name && i.full == full).with_context(|| format!("'{name}' não encontrado{}", if full { " (perfil completo)" } else { " (use --full para perfis completos)" }))?;
                s = presets::applied(&s, &info)?;
                let wall = std::mem::take(&mut s.wallpaper);
                s.save()?;
                if !wall.is_empty() {
                    apply::set_wallpaper(&wall)?;
                }
                println!("'{}' carregado", info.label());
                apply_and_report(&s, true)?;
            }
            PresetCmd::Save { name, all } => {
                presets::save(&s, &name, all)?;
                println!("{} '{name}' salvo em {}", if all { "perfil completo" } else { "preset" }, presets::dir().display());
            }
            PresetCmd::Delete { name, full } => {
                let info = presets::list().into_iter().find(|i| i.name == name && i.full == full).with_context(|| format!("'{name}' não encontrado"))?;
                presets::delete(&info)?;
                println!("'{}' apagado", info.label());
            }
        },
        Some(Cmd::Fonts { cmd }) => match cmd {
            FontsCmd::List => {
                let (src, files) = fonts::available(None)?;
                println!("origem: {}  ({} arquivos)\ndestino: {}", src.display(), files.len(), fonts::target().display());
                for f in files {
                    println!("  {}", f.file_name().unwrap_or_default().to_string_lossy());
                }
            }
            FontsCmd::Install { from } => {
                let p = from.map(|f| paths::expand(&f));
                let (c, k) = fonts::install(p.as_deref())?;
                println!("{c} fonte(s) instalada(s), {k} já existiam");
            }
        },
        Some(Cmd::Dev { cmd }) => match cmd {
            DevCmd::Bar => println!("{}", devtools::bar_json(&s)),
            DevCmd::Menu { kind } => devtools::open_menu(&kind)?,
        },
        Some(Cmd::Backup { cmd }) => match cmd {
            BackupCmd::List => {
                let l = backup::list();
                if l.is_empty() {
                    println!("nenhum backup ainda (são criados a cada mudança nas configurações)");
                }
                for (i, b) in l.iter().enumerate() {
                    println!("{:>2}  há {}", i + 1, backup::age(b.ts));
                }
            }
            BackupCmd::Restore { n } => {
                let b = backup::nth(n)?;
                let old = backup::read(&b)?;
                old.save()?;
                println!("restaurado o backup {n} (há {})", backup::age(b.ts));
                apply_and_report(&old, true)?;
            }
        },
        Some(Cmd::Hooks { cmd }) => match cmd {
            HooksCmd::List => {
                println!("pasta: {}", hooks::dir().display());
                for (e, d) in hooks::EVENTS {
                    let sc = hooks::scripts(e);
                    println!("{e:<14} {d}  [{} script(s)]", sc.len());
                    for p in sc {
                        println!("    {}", p.display());
                    }
                }
            }
            HooksCmd::Run { event } => {
                hooks::run(&event, &[]);
                println!("evento '{event}' disparado");
            }
        },
        Some(Cmd::Ws { cmd }) => {
            let (t, o) = match cmd {
                WsCmd::Goto { n, o } => (ws::Target::Goto(n), o),
                WsCmd::Next { o } => (ws::Target::Next, o),
                WsCmd::Prev { o } => (ws::Target::Prev, o),
            };
            ws::run(t, ws::Opts { move_win: o.move_win, drop_late: o.drop_late })?
        }
        Some(Cmd::Motion { cmd }) => match cmd {
            MotionCmd::Preset { name } => {
                if !config::MOTION_PRESETS.contains(&name.as_str()) {
                    bail!("preset desconhecido '{name}' — use: {}", config::MOTION_PRESETS.join(", "));
                }
                s.apply_motion_preset(&name);
                s.save()?;
                println!("animações: preset '{name}'");
                apply_and_report(&s, true)?;
            }
            MotionCmd::Toggle => {
                s.appearance.animations = !s.appearance.animations;
                s.save()?;
                println!("animações: {}", if s.appearance.animations { "ligadas" } else { "desligadas" });
                apply_and_report(&s, true)?;
            }
            MotionCmd::Status => println!(
                "{} · preset base: {}{} · velocidade {}% · curva {}",
                if s.appearance.animations { "ligadas" } else { "desligadas" },
                s.motion.preset,
                if s.motion.matches_preset() { "" } else { " (personalizado)" },
                s.motion.speed,
                s.motion.curve
            ),
        },
        Some(Cmd::Display { cmd }) => display_cmd(cmd, &mut s)?,
        Some(Cmd::Night { cmd }) => match cmd {
            NightCmd::Status => println!("{}", night::status()),
            NightCmd::Toggle => night::toggle(&s)?,
            NightCmd::Auto => night::auto(&s)?,
            NightCmd::Start => {
                std::fs::write(night::conf_path(), night::render_conf(&s))?;
                night::start()?
            }
            NightCmd::Stop => night::stop(),
            NightCmd::Preview { secs, temp, brightness } => {
                if let Some(t) = temp {
                    s.night.temperature = t;
                }
                if let Some(b) = brightness {
                    s.night.brightness = b;
                }
                night::preview(&s, secs)?
            }
        },
        Some(Cmd::Clip { cmd }) => match cmd {
            ClipCmd::Daemon => clip::daemon()?,
            ClipCmd::Pause { minutes } => {
                clip::pause(minutes.unwrap_or(0))?;
                println!("histórico PAUSADO{}: o que você copiar agora não será guardado", minutes.map(|m| format!(" por {m} min")).unwrap_or_default());
                let _ = std::process::Command::new("notify-send").args(["-a", "serp", "Clipboard em modo privado", "O histórico não está gravando (serp clip resume volta ao normal)"]).spawn();
            }
            ClipCmd::Resume => {
                clip::resume();
                println!("histórico gravando de novo");
            }
            ClipCmd::Status => match clip::pause_until(clip::now()) {
                None => println!("gravando"),
                Some(0) => println!("pausado (até `serp clip resume`)"),
                Some(t) => println!("pausado por mais {}", clip::age(t - clip::now())),
            },
            ClipCmd::Pick => clip::pick()?,
            ClipCmd::List => {
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                for (i, e) in clip::load_pruned(&s).iter().rev().enumerate() {
                    println!("{:>3}  {:>5}  {}", i + 1, clip::age(at.saturating_sub(e.ts)), clip::preview(e));
                }
            }
            ClipCmd::Clear => println!("{} item(ns) apagado(s)", clip::clear()?),
            ClipCmd::Copy { n } => {
                let all = clip::load_pruned(&s);
                let e = all.iter().rev().nth(n.saturating_sub(1)).with_context(|| format!("não há item {n}"))?;
                clip::copy(e)?;
            }
            ClipCmd::Stats => {
                let (n, b, old) = clip::stats();
                println!("{n} itens · {} KB · mais antigo há {}", b / 1024, clip::age(old));
            }
        },
        Some(Cmd::Weather) => weather::print(&s)?,
    }
    Ok(())
}

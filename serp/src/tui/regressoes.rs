// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Regressões do configurador: comandos, eventos e persistência, direto no `App` (sem desenhar a tela e sem X11).
//! Cada teste usa SERP_DIR/HOME descartáveis e SEM `DISPLAY`: nunca consulta nem muda a sessão real.
use super::*;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;

pub struct Env {
    _g: std::sync::MutexGuard<'static, ()>,
    pub dir: PathBuf,
}

/// Perfil de teste isolado (com um settings.toml inicial gravado) + `App` aberto sobre ele.
pub fn app(tag: &str) -> (Env, App) {
    let g = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("nori-tui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("root")).unwrap();
    std::fs::create_dir_all(dir.join("home")).unwrap();
    unsafe {
        std::env::set_var("SERP_DIR", dir.join("root"));
        std::env::set_var("HOME", dir.join("home"));
        std::env::set_var("SERP_NO_RELOAD", "1");
        std::env::set_var("SERP_NO_THEMES", "1");
        std::env::set_var("SERP_NO_WATCHDOG", "1");
        std::env::remove_var("DISPLAY");
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::remove_var("DBUS_SESSION_BUS_ADDRESS");
    }
    let mut s = Settings::default();
    s.theme.matugen = false;
    s.save().unwrap();
    let a = App::new(Previews::new()).unwrap();
    (Env { _g: g, dir }, a)
}

pub fn press(a: &mut App, c: char) {
    a.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
}
pub fn code(a: &mut App, k: KeyCode) {
    a.on_key(KeyEvent::new(k, KeyModifiers::NONE));
}
pub fn ctrl(a: &mut App, c: char) {
    a.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}
/// Digita `:comando` + Enter.
pub fn cmd(a: &mut App, line: &str) {
    press(a, ':');
    for c in line.chars() {
        press(a, c);
    }
    code(a, KeyCode::Enter);
}
pub fn type_keys(a: &mut App, keys: &str) {
    for c in keys.chars() {
        press(a, c);
    }
}
pub fn status(a: &App) -> (String, bool) {
    a.status.clone().unwrap_or_default()
}
pub fn disk(env: &Env) -> String {
    std::fs::read_to_string(env.dir.join("root/settings.toml")).unwrap_or_default()
}

// ───────────────────────── P0: salvar é recuperável ─────────────────────────
#[test]
fn obstaculo_em_generated_mantem_rascunho_e_nao_grava_o_toml() {
    let (env, mut a) = app("obst");
    let toml0 = disk(&env);
    cmd(&mut a, "set bar.position top");
    // o caso confirmado na referência: um arquivo comum no lugar da pasta generated/
    let g = env.dir.join("root/generated");
    let _ = std::fs::remove_dir_all(&g);
    std::fs::write(&g, "obstáculo").unwrap();
    cmd(&mut a, "w");
    let (msg, ok) = status(&a);
    assert!(!ok && msg.contains("NÃO salvo"), "{msg}");
    assert_eq!(disk(&env), toml0, "o TOML em disco continua sem a alteração");
    assert_eq!(a.s.bar.position, "top", "o rascunho foi mantido");
    assert!(a.dirty());
    // remove o obstáculo: o MESMO rascunho salva
    std::fs::remove_file(&g).unwrap();
    cmd(&mut a, "w");
    assert!(status(&a).1, "{:?}", status(&a));
    assert!(disk(&env).contains("position = \"top\""));
    assert!(!a.dirty());
}

#[test]
fn salvar_de_novo_sem_mudancas_nao_regrava() {
    let (env, mut a) = app("repete");
    cmd(&mut a, "set bar.position top");
    cmd(&mut a, "w");
    let m1 = std::fs::metadata(env.dir.join("root/settings.toml")).unwrap().modified().unwrap();
    let n = std::fs::read_dir(env.dir.join("root/backups")).map(|r| r.count()).unwrap_or(0);
    std::thread::sleep(Duration::from_millis(20));
    cmd(&mut a, "w");
    assert!(status(&a).0.contains("Nada a salvar"), "{:?}", status(&a));
    assert_eq!(std::fs::metadata(env.dir.join("root/settings.toml")).unwrap().modified().unwrap(), m1);
    assert_eq!(std::fs::read_dir(env.dir.join("root/backups")).map(|r| r.count()).unwrap_or(0), n);
}

#[test]
fn edicao_externa_oferece_recarregar_ver_diferencas_ou_sobrescrever() {
    let (env, mut a) = app("ext");
    cmd(&mut a, "set bar.position top");
    let externo = "# mudei fora do Nori\n";
    std::fs::write(env.dir.join("root/settings.toml"), externo).unwrap();
    cmd(&mut a, "w");
    assert!(matches!(a.mode, Mode::External { .. }), "devia perguntar");
    assert_eq!(disk(&env), externo, "nada foi gravado por cima");
    // ver as diferenças
    press(&mut a, 'd');
    assert!(matches!(&a.mode, Mode::Info { lines, .. } if lines.iter().any(|l| l.starts_with("+ ") || l.starts_with("- "))));
    code(&mut a, KeyCode::Esc);
    // recarregar: o rascunho vai para um arquivo
    cmd(&mut a, "w");
    press(&mut a, 'r');
    let drafts: Vec<_> = std::fs::read_dir(env.dir.join("root/backups")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("rascunho-")).collect();
    assert_eq!(drafts.len(), 1, "o rascunho foi guardado");
    assert!(std::fs::read_to_string(drafts[0].path()).unwrap().contains("position = \"top\""));
    assert!(!a.dirty());
    // sobrescrever: a versão externa vai para o backup
    cmd(&mut a, "set bar.position bottom");
    std::fs::write(env.dir.join("root/settings.toml"), "# outra edição externa\n").unwrap();
    cmd(&mut a, "w");
    assert!(matches!(a.mode, Mode::External { .. }));
    press(&mut a, 's');
    assert!(disk(&env).contains("position = \"bottom\""));
    let bks: Vec<String> = std::fs::read_dir(env.dir.join("root/backups")).unwrap().flatten().filter_map(|e| std::fs::read_to_string(e.path()).ok()).collect();
    assert!(bks.iter().any(|b| b == "# outra edição externa\n"));
}

#[test]
fn wq_nao_sai_se_falhou_e_sai_se_salvou() {
    let (env, mut a) = app("wq");
    cmd(&mut a, "set bar.position top");
    let g = env.dir.join("root/generated");
    let _ = std::fs::remove_dir_all(&g);
    std::fs::write(&g, "x").unwrap();
    cmd(&mut a, "wq");
    assert!(!a.quit, "falhou: não pode sair");
    std::fs::remove_file(&g).unwrap();
    cmd(&mut a, "wq");
    assert!(a.quit, "salvou: sai");
}

#[test]
fn wq_espera_a_confirmacao_de_tela_antes_de_sair() {
    let (_env, mut a) = app("wqtela");
    a.s.monitors = vec![MonitorCfg { name: "HDMI-A-0".into(), ..MonitorCfg::default() }];
    a.mode = Mode::Browse;
    // simula o que save_apply faz quando a tela mudou: abre a confirmação
    a.save_apply();
    a.mode = Mode::DisplayConfirm { deadline: Instant::now() + Duration::from_secs(15), revert: vec![], token: String::new() };
    a.quit_if_saved();
    assert!(!a.quit && a.quit_after, "espera a confirmação");
    press(&mut a, 's');
    assert!(a.quit, "confirmou e não sobrou nada por salvar: sai");
}

#[test]
fn cancelar_tela_nao_grava_nada_e_preserva_o_rascunho() {
    let (env, mut a) = app("revtela");
    cmd(&mut a, "set bar.position top"); // edição que NÃO foi salva
    let antes = disk(&env);
    a.s.monitors = vec![MonitorCfg { name: "HDMI-A-0".into(), ..MonitorCfg::default() }];
    // cancelar a confirmação: nada foi persistido antes, então o disco continua byte a byte igual
    a.revert_display(vec![], "");
    assert_eq!(disk(&env), antes, "cancelar não pode gravar nem os monitores nem o resto");
    assert_eq!(a.s.bar.position, "top", "a outra edição segue no rascunho");
    assert!(a.s.monitors.is_empty(), "os monitores voltam ao último estado confirmado");
    assert!(status(&a).0.contains("tela"), "{:?}", status(&a));
}

#[test]
fn confirmar_so_grava_os_monitores_depois_do_enter() {
    let (env, mut a) = app("conftela");
    cmd(&mut a, "set bar.position top");
    a.saved.monitors = a.s.monitors.clone();
    a.s.monitors = vec![MonitorCfg { name: "HDMI-A-0".into(), ..MonitorCfg::default() }];
    let antes = disk(&env);
    // enquanto não confirma, o disco não mudou
    assert_eq!(disk(&env), antes);
    a.mode = Mode::DisplayConfirm { deadline: Instant::now() + Duration::from_secs(15), revert: vec![], token: String::new() };
    press(&mut a, 's');
    let d: Settings = toml::from_str(&disk(&env)).unwrap();
    assert_eq!(d.monitors.len(), 1, "o Enter/confirmação persiste só a mudança de monitores");
    assert_ne!(d.bar.position, "top", "o resto do rascunho não vai junto");
    assert_eq!(a.saved.monitors.len(), 1);
}

#[test]
fn wallpaper_pendente_sobrevive_a_falha_e_conta_como_alteracao() {
    let (env, mut a) = app("wallp");
    let img = env.dir.join("w.png");
    std::fs::write(&img, "x").unwrap();
    a.pending_wall = Some(img.display().to_string());
    assert!(a.dirty(), "wallpaper pendente é alteração não salva");
    let g = env.dir.join("root/generated");
    let _ = std::fs::remove_dir_all(&g);
    std::fs::write(&g, "obstáculo").unwrap();
    a.save_apply();
    assert!(!status(&a).1);
    assert_eq!(a.pending_wall.as_deref(), Some(img.display().to_string().as_str()), "continua pendente após a falha");
}

// ───────────────────────── P1: atalhos, busca e prevenção de erros ─────────────────────────
fn bind(id: &str) -> &'static keybinds::Bind {
    BINDS.iter().find(|b| b.id == id).unwrap()
}
fn central_id() -> &'static str {
    BINDS.iter().find(|b| b.desc.contains("Central de controle")).unwrap().id
}
fn key_now(a: &App, id: &str) -> String {
    keybinds::key_of(&a.s, bind(id)).to_string()
}

#[test]
fn sequencia_do_usuario_gera_super_ctrl_k() {
    let (_e, mut a) = app("seq");
    cmd(&mut a, "tab atalhos");
    press(&mut a, '/');
    type_keys(&mut a, "central");
    code(&mut a, KeyCode::Enter); // vai até a ação
    code(&mut a, KeyCode::Enter); // abre a captura
    assert!(matches!(a.mode, Mode::Capture(_)));
    press(&mut a, '2'); // liga Ctrl (o Super já estava ativo no padrão)
    press(&mut a, 'k');
    assert_eq!(key_now(&a, central_id()), "super + ctrl + k");
    assert!(status(&a).1, "{:?}", status(&a));
}

#[test]
fn letra_solta_e_recusada_em_todos_os_caminhos_e_o_valor_antigo_fica() {
    let (_e, mut a) = app("solta");
    cmd(&mut a, "tab atalhos");
    press(&mut a, '/');
    type_keys(&mut a, "central");
    code(&mut a, KeyCode::Enter);
    let antes = key_now(&a, central_id());
    // 1. captura direta: 1 desliga o Super e x é a tecla
    code(&mut a, KeyCode::Enter);
    press(&mut a, '1');
    press(&mut a, 'x');
    assert!(status(&a).0.contains("sozinha"), "{:?}", status(&a));
    assert!(matches!(a.mode, Mode::Capture(_)), "continua na captura para corrigir");
    assert_eq!(key_now(&a, central_id()), antes);
    code(&mut a, KeyCode::Esc);
    // 2. digitação manual (Ctrl+E)
    code(&mut a, KeyCode::Enter);
    ctrl(&mut a, 'e');
    assert!(matches!(a.mode, Mode::Text { .. }));
    code(&mut a, KeyCode::Backspace);
    for _ in 0..30 {
        code(&mut a, KeyCode::Backspace);
    }
    press(&mut a, 'x');
    code(&mut a, KeyCode::Enter);
    assert!(status(&a).0.contains("recusado"), "{:?}", status(&a));
    assert_eq!(key_now(&a, central_id()), antes, "o valor anterior foi preservado");
    // 3. persistência: `:set keybinds.<id> x`
    cmd(&mut a, &format!("set keybinds.{} x", central_id()));
    assert_eq!(key_now(&a, central_id()), antes);
    // legítimos continuam: F5, multimídia, Print
    for ok in ["F5", "XF86AudioMute", "Print"] {
        assert!(a.set_keybind(bind(central_id()).id, ok.to_string()) || matches!(a.mode, Mode::KeyConflict { .. }), "{ok}");
        a.mode = Mode::Browse;
    }
}

#[test]
fn conflito_oferece_outra_tecla_trocar_ou_cancelar() {
    let (_e, mut a) = app("conf");
    let (t, p) = ("terminal", "perf_menu");
    let tp = key_now(&a, p);
    let antes_t = key_now(&a, t);
    // terminal quer a combinação do perfil de desempenho
    assert!(!a.set_keybind(bind(t).id, tp.clone()));
    let Mode::KeyConflict { conflicts, .. } = &a.mode else { panic!("devia abrir o diálogo") };
    assert!(conflicts.iter().any(|c| c.id == p && !c.desc.is_empty()), "mostra ação e identificador");
    assert_eq!(key_now(&a, t), antes_t, "nada mudou enquanto o diálogo está aberto");
    // cancelar
    press(&mut a, 'c');
    assert_eq!(key_now(&a, t), antes_t);
    // trocar: uma operação, sem terceiro conflito
    a.set_keybind(bind(t).id, tp.clone());
    press(&mut a, 't');
    assert_eq!(key_now(&a, t), tp);
    assert_eq!(key_now(&a, p), antes_t);
    assert!(keybinds::conflicts(&a.s, t).is_empty() && keybinds::conflicts(&a.s, p).is_empty());
    // escolher outra tecla reabre a captura
    a.set_keybind(bind(t).id, key_now(&a, p));
    press(&mut a, 'o');
    assert!(matches!(a.mode, Mode::Capture(_)), "reabre a captura para escolher outra tecla");
}

#[test]
fn abnt2_cedilha_e_acentos_viram_nomes_de_keysym() {
    assert_eq!(keysym(KeyCode::Char('ç')).as_deref(), Some("ccedilla"));
    assert_eq!(keysym(KeyCode::Char('Ç')).as_deref(), Some("ccedilla"));
    assert_eq!(keysym(KeyCode::Char('é')).as_deref(), Some("eacute"));
    assert_eq!(keysym(KeyCode::Char('~')).as_deref(), Some("asciitilde"));
    assert_eq!(keysym(KeyCode::Char('´')).as_deref(), Some("acute"));
    assert_eq!(keysym(KeyCode::Char('+')).as_deref(), Some("plus"), "o '+' quebraria a sintaxe se fosse literal");
    let (_e, mut a) = app("abnt2");
    cmd(&mut a, "tab atalhos");
    press(&mut a, '/');
    type_keys(&mut a, "central");
    code(&mut a, KeyCode::Enter);
    code(&mut a, KeyCode::Enter);
    press(&mut a, 'ç');
    assert_eq!(key_now(&a, central_id()), "super + ccedilla");
}

#[test]
fn busca_filtro_vazio_esc_e_restaurar_com_r() {
    let (_e, mut a) = app("busca");
    cmd(&mut a, "tab atalhos");
    let sel0 = a.sel[a.tab];
    // sem resultados: Enter não muda a seleção
    press(&mut a, '/');
    type_keys(&mut a, "zzzxyz");
    code(&mut a, KeyCode::Enter);
    assert_eq!(a.sel[a.tab], sel0);
    // Esc cancela a busca
    press(&mut a, '/');
    type_keys(&mut a, "central");
    code(&mut a, KeyCode::Esc);
    assert_eq!(a.sel[a.tab], sel0);
    // altera e restaura com r
    press(&mut a, '/');
    type_keys(&mut a, "super+c");
    code(&mut a, KeyCode::Enter);
    let id = BINDS[a.sel[a.tab]].id;
    assert_eq!(id, central_id(), "super+c (sem espaços) acha a central primeiro");
    let padrao = bind(id).key.to_string();
    code(&mut a, KeyCode::Enter);
    press(&mut a, '1');
    press(&mut a, 'q'); // alt/ctrl? só Shift/Alt marcados: vira outra coisa — o ponto é que r restaura
    code(&mut a, KeyCode::Esc);
    a.s.keybinds.insert(id.to_string(), "super + ctrl + k".into());
    press(&mut a, 'r');
    assert_eq!(key_now(&a, id), padrao);
}

#[test]
fn navegacao_alcanca_a_ultima_acao_do_grupo_programas() {
    let (_e, mut a) = app("ultima");
    cmd(&mut a, "tab atalhos");
    press(&mut a, '/');
    type_keys(&mut a, "programas");
    let n = keybinds::search(&a.s, "programas").len();
    assert!(n > 12, "o grupo tem {n} ações, mais que a janela de 12");
    for _ in 0..n {
        code(&mut a, KeyCode::Down);
    }
    code(&mut a, KeyCode::Enter);
    let last = *keybinds::search(&a.s, "programas").last().unwrap();
    assert_eq!(a.sel[a.tab], last, "a última ação da lista é alcançável");
}

// ───────────────────────── P1: revisar e desfazer ─────────────────────────
#[test]
fn desfazer_e_refazer_por_operacao_e_nova_edicao_limpa_so_o_refazer() {
    let (_e, mut a) = app("undo");
    let p0 = a.s.bar.position.clone();
    cmd(&mut a, "set bar.position top");
    cmd(&mut a, "set bar.position bottom");
    assert_eq!(a.hist.undo.len(), 2, "uma entrada por operação");
    // navegar não cria entradas
    cmd(&mut a, "tab barra");
    code(&mut a, KeyCode::Down);
    code(&mut a, KeyCode::Up);
    press(&mut a, 'j');
    assert_eq!(a.hist.undo.len(), 2);
    press(&mut a, 'u');
    assert_eq!(a.s.bar.position, "top");
    press(&mut a, 'u');
    assert_eq!(a.s.bar.position, p0);
    assert!(status(&a).1);
    press(&mut a, 'u');
    assert!(!status(&a).1 && status(&a).0.contains("Nada a desfazer"));
    ctrl(&mut a, 'r');
    assert_eq!(a.s.bar.position, "top", "Ctrl+R refaz (e não é o 'r' de restaurar)");
    ctrl(&mut a, 'r');
    assert_eq!(a.s.bar.position, "bottom");
    // nova edição depois de desfazer: só a sequência de refazer some
    press(&mut a, 'u');
    cmd(&mut a, "set bar.position right");
    assert!(a.hist.redo.is_empty());
    assert_eq!(a.hist.undo.len(), 2);
    press(&mut a, 'u');
    assert_eq!(a.s.bar.position, "top");
}

#[test]
fn desfazer_inclui_wallpaper_pendente_e_dirty_o_considera() {
    let (_e, mut a) = app("undo-wall");
    a.pending_wall = Some("/tmp/x.png".into());
    a.record_history((a.s.clone(), None));
    assert!(a.dirty());
    press(&mut a, 'u');
    assert!(a.pending_wall.is_none());
    assert!(!a.dirty());
}

#[test]
fn ctrl_u_continua_navegando_e_letras_em_campos_nao_sao_comandos() {
    let (_e, mut a) = app("ctrlu");
    cmd(&mut a, "set bar.position top");
    let n = a.hist.undo.len();
    ctrl(&mut a, 'u');
    assert_eq!(a.hist.undo.len(), n, "Ctrl+U rola, não desfaz");
    assert_eq!(a.s.bar.position, "top");
    // dentro de um campo de texto, 'u' é texto
    a.mode = Mode::Text { path: "terminal.command".into(), title: "t".into(), buf: String::new() };
    press(&mut a, 'u');
    assert!(matches!(&a.mode, Mode::Text { buf, .. } if buf == "u"), "a letra foi para o texto");
    assert_eq!(a.hist.undo.len(), n);
}

#[test]
fn diff_lista_secao_propriedade_valores_e_arquivos_e_desfaz_um_item() {
    let (_e, mut a) = app("diff");
    cmd(&mut a, "set bar.position top");
    cmd(&mut a, "set bar.width 40");
    cmd(&mut a, "diff");
    let Mode::Diff { items, files, .. } = &a.mode else { panic!("devia abrir o :diff") };
    assert_eq!(items.len(), 2);
    assert!(items.iter().any(|c| c.line().contains("bar.position") && c.line().contains("→")));
    assert!(files.iter().any(|f| f.ends_with("settings.toml")), "{files:?}");
    assert!(files.iter().any(|f| f.contains("generated") || f.contains("eww")), "mostra arquivos gerados afetados: {files:?}");
    // desfaz só o item selecionado (o primeiro, em ordem alfabética: bar.position)
    press(&mut a, 'x');
    assert_ne!(a.s.bar.position, "top");
    assert_eq!(a.s.bar.width, 40, "o outro item continua");
    assert_eq!(a.hist.undo.len(), 3, "reverter um item também é uma operação desfazível");
}

#[test]
fn diff_sem_mudancas_avisa_e_o_contador_aparece() {
    let (_e, mut a) = app("count");
    cmd(&mut a, "diff");
    assert!(matches!(a.mode, Mode::Browse) && status(&a).0.contains("Sem alterações"));
    cmd(&mut a, "set bar.position top");
    cmd(&mut a, "set bar.width 40");
    assert_eq!(a.changes, 2, "contagem de alterações");
}

#[test]
fn check_nao_escreve_e_explica_dependencia_e_conflito() {
    let (env, mut a) = app("check");
    cmd(&mut a, "set weather.location Curitiba");
    a.s.keybinds.insert("terminal".into(), "super + ctrl + p".into());
    let tree = || {
        let mut v: Vec<(String, Vec<u8>)> = vec![];
        fn walk(p: &std::path::Path, base: &std::path::Path, v: &mut Vec<(String, Vec<u8>)>) {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), base, v);
                } else {
                    v.push((e.path().strip_prefix(base).unwrap().display().to_string(), std::fs::read(e.path()).unwrap()));
                }
            }
        }
        walk(&env.dir, &env.dir, &mut v);
        v.sort();
        v
    };
    let antes = tree();
    cmd(&mut a, "check");
    let Mode::Info { lines, .. } = &a.mode else { panic!("devia abrir o :check") };
    let txt = lines.join("\n");
    assert!(txt.contains("INATIVO") && txt.contains("weather.enabled"), "{txt}");
    assert!(txt.contains("em conflito"), "{txt}");
    assert_eq!(tree(), antes, ":check não escreveu nada");
}

#[test]
fn history_e_restore_carregam_no_rascunho_sem_gravar() {
    let (env, mut a) = app("hist");
    cmd(&mut a, "set bar.position top");
    cmd(&mut a, "w"); // o settings.toml inicial vira o backup 1
    cmd(&mut a, "set bar.position bottom");
    cmd(&mut a, "w");
    cmd(&mut a, "history");
    assert!(matches!(&a.mode, Mode::Info { lines, .. } if lines.iter().any(|l| l.trim_start().starts_with("1 "))), "lista os backups numerados");
    code(&mut a, KeyCode::Esc);
    cmd(&mut a, "history 1");
    assert!(matches!(&a.mode, Mode::Info { title, .. } if title.contains("history")), "compara antes de carregar");
    code(&mut a, KeyCode::Esc);
    let disco = disk(&env);
    cmd(&mut a, "restore 1");
    assert_eq!(a.s.bar.position, "top", "carregado no rascunho");
    assert_eq!(disk(&env), disco, "NADA foi gravado: só :w confirma");
    assert!(a.dirty());
    press(&mut a, 'u');
    assert_eq!(a.s.bar.position, "bottom", "e dá para desfazer");
    cmd(&mut a, "restore 99");
    assert!(!status(&a).1);
}

#[test]
fn defaults_restaura_so_a_secao_atual_com_confirmacao() {
    let (_e, mut a) = app("defaults");
    cmd(&mut a, "set bar.position top");
    cmd(&mut a, "set bar.width 55");
    cmd(&mut a, "set notifications.timeout 20");
    cmd(&mut a, "tab barra");
    cmd(&mut a, "defaults");
    assert!(matches!(a.mode, Mode::ConfirmDefaults { .. }));
    press(&mut a, 'n'); // cancela
    assert_eq!(a.s.bar.position, "top");
    cmd(&mut a, "defaults");
    press(&mut a, 's');
    let d = Settings::default();
    assert_eq!(a.s.bar.position, d.bar.position);
    assert_eq!(a.s.bar.width, d.bar.width);
    assert_eq!(a.s.notifications.timeout, 20, "as outras seções ficam como estão");
    press(&mut a, 'u');
    assert_eq!(a.s.bar.position, "top", "desfaz a restauração inteira numa operação");
}

#[test]
fn q_q_bang_e_wq_mantem_o_significado() {
    {
        let (_e, mut a) = app("quit");
        cmd(&mut a, "q");
        assert!(a.quit, "sem alterações, :q sai");
    } // solta a trava do ambiente antes de abrir outro perfil
    let (_e2, mut b) = app("quit2");
    cmd(&mut b, "set bar.position top");
    cmd(&mut b, "q");
    assert!(!b.quit && matches!(b.mode, Mode::ConfirmQuit), ":q com alterações pergunta");
    code(&mut b, KeyCode::Esc);
    cmd(&mut b, "q!");
    assert!(b.quit, ":q! descarta e sai");
}

// ───────────────────────── renderização (Ratatui TestBackend) ─────────────────────────
/// Desenha o `App` num terminal de teste e devolve o texto da tela (uma linha por linha).
fn render(a: &mut App, w: u16, h: u16) -> String {
    use ratatui::{Terminal, backend::TestBackend};
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| a.draw(f)).unwrap();
    let buf = t.backend().buffer().clone();
    (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
}

#[test]
fn tela_mostra_o_contador_de_alteracoes_nao_salvas() {
    let (_e, mut a) = app("r-contador");
    cmd(&mut a, "set bar.position top");
    cmd(&mut a, "set bar.width 40");
    let tela = render(&mut a, 140, 40);
    assert!(tela.contains("2 alteração(ões) não salva(s)"), "{tela}");
}

#[test]
fn tela_do_conflito_mostra_acao_combinacao_e_identificador() {
    let (_e, mut a) = app("r-conflito");
    let pk = key_now(&a, "perf_menu");
    a.set_keybind(bind("terminal").id, pk);
    let tela = render(&mut a, 140, 40);
    assert!(tela.contains("Atalho em conflito"), "{tela}");
    assert!(tela.contains("perf_menu") && tela.contains("Perfil de desempenho"), "ação e identificador na tela");
    assert!(tela.contains("[o] escolher outra tecla") && tela.contains("[t] trocar as duas") && tela.contains("[c] cancelar"));
}

#[test]
fn tela_da_edicao_externa_oferece_as_tres_saidas() {
    let (env, mut a) = app("r-externa");
    cmd(&mut a, "set bar.position top");
    std::fs::write(env.dir.join("root/settings.toml"), "# fora\n").unwrap();
    cmd(&mut a, "w");
    let tela = render(&mut a, 140, 40);
    assert!(tela.contains("Edição externa") && tela.contains("[r] recarregar") && tela.contains("[d] ver as diferenças") && tela.contains("[s] sobrescrever"), "{tela}");
}

#[test]
fn busca_de_atalhos_mostra_a_janela_de_12_com_o_total_e_a_selecao_visivel() {
    let (_e, mut a) = app("r-busca");
    cmd(&mut a, "tab atalhos");
    press(&mut a, '/');
    type_keys(&mut a, "programas");
    let total = keybinds::search(&a.s, "programas").len();
    assert!(total > 12);
    for _ in 0..total - 1 {
        code(&mut a, KeyCode::Down);
    }
    let tela = render(&mut a, 140, 40);
    assert!(tela.contains(&format!("{total} resultado(s)")), "{tela}");
    let ultimo = BINDS[*keybinds::search(&a.s, "programas").last().unwrap()].desc;
    assert!(tela.contains(ultimo), "a última ação ({ultimo}) está visível depois de navegar até o fim");
    let linhas = tela.lines().filter(|l| l.contains("super")).count();
    assert!(linhas >= 1);
}

#[test]
fn tela_do_diff_lista_propriedades_arquivos_e_a_dica_de_desfazer() {
    let (_e, mut a) = app("r-diff");
    cmd(&mut a, "set bar.position top");
    cmd(&mut a, "diff");
    let tela = render(&mut a, 160, 40);
    assert!(tela.contains("bar.position") && tela.contains("→"), "{tela}");
    assert!(tela.contains("Arquivos que o salvamento tocaria") && tela.contains("settings.toml"));
    assert!(tela.contains("desfaz ESTE item"));
}

#[test]
fn tela_do_check_mostra_contagem_de_erros_e_avisos() {
    let (_e, mut a) = app("r-check");
    cmd(&mut a, "set weather.location Curitiba");
    cmd(&mut a, "check");
    let tela = render(&mut a, 160, 40);
    assert!(tela.contains("erro(s)") && tela.contains("aviso(s)") && tela.contains("nada foi gravado"), "{tela}");
    assert!(tela.contains("INATIVO"));
}

// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Animações de janelas para o picom: gera os `animations = (...)` a partir das configurações.
//! Sintaxe de referência: picom(1), seção ANIMATIONS (gatilhos, variáveis de saída e de contexto).
use crate::config::{Motion, Settings};

pub const CURVES: &[&str] = &["ease-out", "pop", "ios", "hypr", "hypr-overshot", "ease", "ease-in-out", "snappy", "overshoot", "bounce", "linear", "custom"];
/// Opções da curva só do deslize de workspace ("follow" = a curva global sem overshoot).
pub const WS_CURVES: &[&str] = &["follow", "ease-out", "pop", "ios", "hypr", "hypr-overshot", "ease", "ease-in-out", "snappy", "overshoot", "bounce", "linear", "custom"];
/// Curva da tela cheia: "follow" usa a curva global (a que passa de 1 é permitida aqui: a janela estoura um pouco e volta).
pub const FS_CURVES: &[&str] = &["hypr-overshot", "follow", "ease-out", "ios", "hypr", "ease", "ease-in-out", "snappy", "overshoot", "bounce", "linear", "custom"];
pub const STYLES: &[&str] = &["zoom", "fade", "slide-up", "slide-down", "slide-left", "slide-right"];
/// Estilos da troca de workspace (os mesmos nomes do `animation = workspaces, …, <estilo>` do Hyprland).
/// slide = horizontal · slidevert = vertical · *fade = deslize curto + fade · zoom = a janela afasta/aproxima · fade = só some/aparece
pub const WS_STYLES: &[&str] = &["slide", "slidevert", "slidefade", "slidevertfade", "zoom", "fade"];

/// Pontos de controle (x1, y1, x2, y2) de uma curva nomeada; `None` = linear.
pub fn bezier_of(m: &Motion) -> Option<[f32; 4]> {
    bezier_named(&m.curve, &m.bezier)
}

/// Mesma coisa por nome (o `custom` usa o texto `custom_bezier`).
pub fn bezier_named(name: &str, custom_bezier: &str) -> Option<[f32; 4]> {
    match name {
        "linear" => None,
        // "pop" do repositório picom-conf: overshoot forte (1.5) só na saída; "ios": a curva de deslize do iOS
        "pop" => Some([0.0, 1.5, 1.0, 1.0]),
        "ios" => Some([0.32, 0.72, 0.0, 1.0]),
        "hypr" => Some([0.05, 0.9, 0.1, 1.05]),
        // `overshot` do animations.lua do Hyprland: hl.curve("overshot", 0.13,0.99 · 0.29,1.05)
        "hypr-overshot" => Some([0.13, 0.99, 0.29, 1.05]),
        "ease" => Some([0.25, 0.1, 0.25, 1.0]),
        "ease-in-out" => Some([0.65, 0.0, 0.35, 1.0]),
        "snappy" => Some([0.22, 1.0, 0.36, 1.0]),
        "overshoot" => Some([0.34, 1.56, 0.64, 1.0]),
        "bounce" => Some([0.68, -0.55, 0.27, 1.55]),
        "custom" => parse_bezier(custom_bezier).or(Some([0.16, 1.0, 0.3, 1.0])),
        _ => Some([0.16, 1.0, 0.3, 1.0]), // ease-out
    }
}

/// "x1,y1,x2,y2" -> pontos; x1 e x2 precisam estar em 0..1 (regra da curva de Bézier de tempo).
pub fn parse_bezier(t: &str) -> Option<[f32; 4]> {
    let v: Vec<f32> = t.split(',').map(|x| x.trim().parse::<f32>()).collect::<Result<_, _>>().ok()?;
    if v.len() != 4 || !(0.0..=1.0).contains(&v[0]) || !(0.0..=1.0).contains(&v[2]) || v.iter().any(|x| !x.is_finite() || x.abs() > 5.0) {
        return None;
    }
    Some([v[0], v[1], v[2], v[3]])
}

/// Valor da curva no instante `x` (0..1) — mesma definição do CSS cubic-bezier. Pode passar de 1 (overshoot).
pub fn eval(c: Option<[f32; 4]>, x: f32) -> f32 {
    let Some([x1, y1, x2, y2]) = c else { return x.clamp(0.0, 1.0) };
    let x = x.clamp(0.0, 1.0);
    let bez = |a: f32, b: f32, t: f32| 3.0 * a * (1.0 - t).powi(2) * t + 3.0 * b * (1.0 - t) * t * t + t.powi(3);
    // resolve x(t) = x por bisseção
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < x {
            lo = mid
        } else {
            hi = mid
        }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

fn curve_str(c: Option<[f32; 4]>) -> String {
    match c {
        None => "linear".to_string(),
        Some([a, b, c, d]) => format!("cubic-bezier({a:.3}, {b:.3}, {c:.3}, {d:.3})"),
    }
}

/// A mesma curva sem overshoot: mover/redimensionar e o deslize de workspace não podem passar do alvo.
fn no_overshoot(c: Option<[f32; 4]>) -> String {
    match c {
        Some([x1, y1, x2, y2]) => curve_str(Some([x1, y1.clamp(0.0, 1.0), x2, y2.clamp(0.0, 1.0)])),
        None => curve_str(None),
    }
}

/// Opacidade não pode passar de 1: curvas com overshoot viram ease-out só para a opacidade.
fn opacity_curve(c: Option<[f32; 4]>) -> String {
    match c {
        Some([_, y1, _, y2]) if !(0.0..=1.0).contains(&y1) || !(0.0..=1.0).contains(&y2) => curve_str(Some([0.16, 1.0, 0.3, 1.0])),
        other => curve_str(other),
    }
}

/// Duração em segundos, já com o multiplicador de velocidade global.
pub fn secs(ms: u32, speed: u32) -> f32 {
    (ms.max(20) as f32 / 1000.0) * (100.0 / speed.clamp(25, 300) as f32)
}

/// Função de tempo: `start`/`end` já vêm como literais do libconfig (número ou "expressão").
fn tf(curve: &str, dur: f32, start: &str, end: &str) -> String {
    format!("{{ curve = \"{curve}\"; duration = {dur:.3}; start = {start}; end = {end}; }}")
}
fn num(x: f32) -> String {
    format!("{x:.3}")
}
fn ex(e: &str) -> String {
    format!("\"{e}\"")
}

/// Script de "entrada" (abrir/mostrar) ou "saída" (fechar/esconder) no estilo escolhido.
/// Em `slide-*` o estilo é a DIREÇÃO do movimento, tanto ao entrar quanto ao sair.
fn appear_script(triggers: &str, style: &str, closing: bool, m: &Motion, ms: u32, scale_pct: u32) -> String {
    let c = bezier_of(m);
    let (cs, ops) = (curve_str(c), opacity_curve(c));
    let d = secs(ms, m.speed);
    // abrir: 0 -> opacidade final; fechar: opacidade atual -> 0 (sem isso a janela some na hora)
    let opacity = if closing { tf(&ops, d, &ex("window-raw-opacity-before"), "0") } else { tf(&ops, d, "0", &ex("window-raw-opacity")) };
    // o blur (de janelas translúcidas) acompanha a opacidade; ao fechar, "hide" e "close" chegam em seguida
    // (desmapear e destruir): sem suprimi-los, o segundo REINICIA a animação que o primeiro acabou de começar
    let sup = if closing { "  suppressions = [\"close\", \"hide\"];\n" } else { "" };
    let mut body = format!("  triggers = [{triggers}];\n{sup}  opacity = {opacity};\n  blur-opacity = \"opacity\";\n  shadow-opacity = \"opacity\";\n");
    match style {
        "fade" => {}
        "slide-up" | "slide-down" | "slide-left" | "slide-right" => {
            let dist = m.slide_px.clamp(8, 200) as f32;
            let (axis, sign) = match style {
                "slide-up" => ("y", 1.0),
                "slide-down" => ("y", -1.0),
                "slide-left" => ("x", 1.0),
                _ => ("x", -1.0),
            };
            // entra: começa deslocada (sign*dist) e chega em 0; sai: 0 e continua na mesma direção
            let (a, b) = if closing { (num(0.0), num(-sign * dist)) } else { (num(sign * dist), num(0.0)) };
            body.push_str(&format!("  offset-{axis} = {};\n  shadow-offset-{axis} = \"offset-{axis}\";\n", tf(&cs, d, &a, &b)));
        }
        _ => {
            // zoom: escala a partir do centro (o offset compensa a origem no canto superior esquerdo)
            let sc = (scale_pct.clamp(30, 160) as f32) / 100.0;
            let (a, b) = if closing { (num(1.0), num(sc)) } else { (num(sc), num(1.0)) };
            body.push_str(&format!(
                "  scale-x = {};\n  scale-y = \"scale-x\";\n  offset-x = \"(1 - scale-x) / 2 * window-width\";\n  offset-y = \"(1 - scale-y) / 2 * window-height\";\n  shadow-scale-x = \"scale-x\";\n  shadow-scale-y = \"scale-y\";\n  shadow-offset-x = \"offset-x\";\n  shadow-offset-y = \"offset-y\";\n",
                tf(&cs, d, &a, &b)
            ));
        }
    }
    format!("{{\n{body}}}")
}

fn geometry_script(m: &Motion) -> String {
    let cs = no_overshoot(bezier_of(m));
    let d = secs(m.geometry_ms, m.speed);
    format!(
        "{{\n  triggers = [\"geometry\"];\n  suppressions = [\"decrease-opacity\", \"increase-opacity\"];\n  offset-x = {};\n  offset-y = {};\n  scale-x = {};\n  scale-y = {};\n  shadow-offset-x = \"offset-x\";\n  shadow-offset-y = \"offset-y\";\n  shadow-scale-x = \"scale-x\";\n  shadow-scale-y = \"scale-y\";\n}}",
        tf(&cs, d, &ex("window-x-before - window-x"), "0"),
        tf(&cs, d, &ex("window-y-before - window-y"), "0"),
        tf(&cs, d, &ex("window-width-before / window-width"), "1"),
        tf(&cs, d, &ex("window-height-before / window-height"), "1"),
    )
}

/// Tela cheia, no estilo do `windowsMove` do Hyprland: a janela vai do tamanho/posição antigos até a tela toda com a curva
/// escolhida (por padrão a `overshot` do Hyprland, que passa um pouco do alvo e volta). Fade opcional.
fn fullscreen_script(m: &Motion) -> String {
    let b = if m.fullscreen_curve == "follow" { bezier_of(m) } else { bezier_named(&m.fullscreen_curve, &m.fullscreen_bezier) };
    let c = curve_str(b);
    let d = secs(m.fullscreen_ms, m.speed);
    let fade = if m.fullscreen_fade {
        format!("  opacity = {};\n", tf(&opacity_curve(b), d, &num(m.fullscreen_fade_from.clamp(0, 100) as f32 / 100.0), &ex("window-raw-opacity")))
    } else {
        String::new()
    };
    format!(
        "{{\n  triggers = [\"geometry\"];\n  suppressions = [\"decrease-opacity\", \"increase-opacity\"];\n  offset-x = {};\n  offset-y = {};\n  scale-x = {};\n  scale-y = {};\n{fade}  shadow-offset-x = \"offset-x\";\n  shadow-offset-y = \"offset-y\";\n  shadow-scale-x = \"scale-x\";\n  shadow-scale-y = \"scale-y\";\n}}",
        tf(&c, d, &ex("window-x-before - window-x"), "0"),
        tf(&c, d, &ex("window-y-before - window-y"), "0"),
        tf(&c, d, &ex("window-width-before / window-width"), "1"),
        tf(&c, d, &ex("window-height-before / window-height"), "1"),
    )
}

fn focus_script(m: &Motion) -> String {
    let oc = opacity_curve(bezier_of(m));
    let d = secs(m.focus_ms, m.speed);
    format!(
        "{{\n  triggers = [\"increase-opacity\", \"decrease-opacity\"];\n  opacity = {};\n  shadow-opacity = \"opacity\";\n}}",
        tf(&oc, d, &ex("window-raw-opacity-before"), &ex("window-raw-opacity"))
    )
}

/// Curva da troca de workspace: a própria (`workspace_curve`) ou a global, sempre sem overshoot
/// (passar uma tela inteira do ponto fica feio).
fn ws_curve(m: &Motion) -> String {
    let c = if m.workspace_curve == "follow" || m.workspace_curve.is_empty() { bezier_of(m) } else { bezier_named(&m.workspace_curve, &m.bezier) };
    no_overshoot(c)
}

/// Curva da troca de workspace em CSS (a barra do eww usa a mesma, com a mesma duração, para andar junto com as janelas).
pub fn ws_css_curve(m: &Motion) -> String {
    ws_curve(m)
}

/// Duração do deslize de workspace em ms, já com a velocidade global; 0 se as animações estiverem desligadas.
pub fn ws_ms(s: &Settings) -> u32 {
    if s.appearance.animations && s.motion.workspace { (secs(s.motion.workspace_ms, s.motion.speed) * 1000.0).round() as u32 } else { 0 }
}

/// Troca de workspace: `dir` 1 = indo para a frente (o atual sai pela esquerda/cima e o novo entra
/// pela direita/baixo), 2 = voltando. Estilos como no Hyprland: slide | slidefade | slidevert | fade.
fn slide_rule(m: &Motion, dir: u8) -> String {
    let cs = ws_curve(m);
    let oc = opacity_curve(bezier_of(m));
    let d = secs(m.workspace_ms, m.speed);
    let style = if WS_STYLES.contains(&m.workspace_style.as_str()) { m.workspace_style.as_str() } else { "slide" };
    // (eixo, distância) do movimento; None = fade puro
    let mv: Option<(&str, &str)> = match style {
        "slidevert" => Some(("y", "window-monitor-height")),
        "slidefade" => Some(("x", "window-monitor-width * 0.2")),
        "slidevertfade" => Some(("y", "window-monitor-height * 0.2")),
        "fade" | "zoom" => None,
        _ => Some(("x", "window-monitor-width")),
    };
    // Sem fade, a opacidade é FOTOGRAFADA no disparo (função plana start == end): `window-raw-opacity(-before)` usado como
    // expressão solta vale só no primeiro quadro e depois zera, e a janela que sai sumiria na hora.
    let (op_in, op_out) = if matches!(style, "slidefade" | "slidevertfade" | "fade" | "zoom") {
        (tf(&oc, d, "0", &ex("window-raw-opacity")), tf(&oc, d, &ex("window-raw-opacity-before"), "0"))
    } else {
        (snap(d, "window-raw-opacity"), snap(d, "window-raw-opacity-before"))
    };
    let mut enter = format!("    triggers = [\"open\", \"show\"];\n    opacity = {op_in};\n    blur-opacity = \"opacity\";\n    shadow-opacity = \"opacity\";\n");
    let mut leave = format!("    triggers = [\"close\", \"hide\"];\n    opacity = {op_out};\n    blur-opacity = \"opacity\";\n    shadow-opacity = \"opacity\";\n");
    if style == "zoom" {
        // a janela que chega cresce de 92 % a 100 % e a que sai cresce de 100 % a 108 % sumindo (como o "disappear" do picom)
        let (a, b) = (if dir == 1 { ("0.920", "1.080") } else { ("1.080", "0.920") }, ());
        let _ = b;
        let sc = |from: &str, to: &str| format!("    scale-x = {};\n    scale-y = \"scale-x\";\n    offset-x = \"(1 - scale-x) / 2 * window-width\";\n    offset-y = \"(1 - scale-y) / 2 * window-height\";\n    shadow-scale-x = \"scale-x\";\n    shadow-scale-y = \"scale-y\";\n    shadow-offset-x = \"offset-x\";\n    shadow-offset-y = \"offset-y\";\n", tf(&cs, d, from, to));
        enter.push_str(&sc(a.0, "1"));
        leave.push_str(&sc("1", a.1));
    }
    if let Some((axis, dist)) = mv {
        let (pos, neg) = (ex(&format!("({dist})")), ex(&format!("0 - ({dist})")));
        let (from, to) = if dir == 1 { (pos, neg) } else { (neg, pos) };
        enter.push_str(&format!("    offset-{axis} = {};\n    shadow-offset-{axis} = \"offset-{axis}\";\n", tf(&cs, d, &from, "0")));
        leave.push_str(&format!("    offset-{axis} = {};\n    shadow-offset-{axis} = \"offset-{axis}\";\n", tf(&cs, d, "0", &to)));
    }
    format!(", {{\n  match = \"_PICOM_SLIDE@ = {dir}\";\n  animations = ({{\n{enter}  }}, {{\n{leave}  }})\n}}")
}

fn indent(s: &str, n: usize) -> String {
    let pad = " ".repeat(n);
    s.lines().map(|l| format!("{pad}{l}")).collect::<Vec<_>>().join("\n")
}

/// Função de tempo "plana" (start == end): fotografa um valor de contexto no instante do gatilho. As variáveis
/// `window-*` ficam velhas assim que o X começa a desmontar a janela; sem a foto, a animação de fechar some.
fn snap(dur: f32, src: &str) -> String {
    tf("linear", dur, &ex(src), &ex(src))
}

/// Menus de contexto: "rolam" como uma cortina (a área visível cresce de 0 até a altura inteira), saindo do ponto
/// do clique. `up` = o menu abriu ACIMA do cursor (marcado `_PICOM_ROLL = 'u'` pelo `serp menu-tag`): a cortina
/// fica presa à borda de baixo. A direção não dá para calcular no script (não há comparação nem posição do
/// cursor), então vem de uma marca na janela, como no `_PICOM_SLIDE`.
fn menu_roll_rule(m: &Motion, up: bool) -> String {
    let d_in = secs(m.menu_roll_ms, m.speed);
    let d_out = d_in * 0.7;
    let crop_y = if up { "var-y + var-h - var-reveal" } else { "var-y" };
    let cond = if up { "(window_type = 'popup_menu' || window_type = 'dropdown_menu') && _PICOM_ROLL@ = 'u'" } else { "window_type = 'popup_menu' || window_type = 'dropdown_menu'" };
    // EXPERIMENTAL: no backend xrender (testado em servidor X virtual) o `crop` animado não repinta quadro a quadro;
    // o repositório de origem usa glx, que não consegui testar aqui. Por isso `menu_roll` vem desligado por padrão.
    let script = |trig: &str, sup: &str, d: f32, from: &str, to: &str, op: &str, bl: &str| {
        format!(
            "    {{\n      triggers = [{trig}];\n{sup}      var-reveal = {};\n      var-x = {};\n      var-w = {};\n      var-y = {};\n      var-h = {};\n      var-opacity = {};\n      var-blur-opacity = {};\n      crop-x = \"var-x\";\n      crop-width = \"var-w\";\n      crop-height = \"var-reveal\";\n      crop-y = \"{crop_y}\";\n      opacity = \"var-opacity\";\n      blur-opacity = \"var-blur-opacity\";\n    }}",
            tf("linear", d, from, to),
            snap(d, "window-x"),
            snap(d, "window-width"),
            snap(d, "window-y"),
            snap(d, "window-height"),
            snap(d, op),
            snap(d, bl),
        )
    };
    let open = script("\"open\", \"show\"", "", d_in, "0", &ex("window-height"), "window-raw-opacity", "window-blur-opacity");
    let close = script("\"close\", \"hide\"", "      suppressions = [\"close\", \"hide\"];\n", d_out, &ex("window-height"), "0", "window-raw-opacity-before", "window-blur-opacity-before");
    format!(", {{\n  match = \"{cond}\";\n  animations = (\n{open},\n{close}\n  );\n}}")
}

/// Tela de bloqueio (i3lock): desce do alto ao bloquear e sobe ao desbloquear.
fn lock_rule(m: &Motion) -> String {
    let d = secs(m.lock_ms, m.speed);
    format!(
        ", {{\n  match = \"class_g = 'i3lock'\";\n  animations = (\n    {{\n      triggers = [\"open\", \"show\"];\n      offset-y = {};\n      opacity = {};\n      shadow-offset-y = \"offset-y\";\n      shadow-opacity = \"opacity\";\n    }},\n    {{\n      triggers = [\"close\", \"hide\"];\n      suppressions = [\"close\", \"hide\"];\n      offset-y = {};\n      opacity = {};\n      shadow-offset-y = \"offset-y\";\n      shadow-opacity = \"opacity\";\n    }}\n  );\n}}",
        tf("cubic-bezier(0.000, 1.000, 1.000, 1.000)", d, &ex("0 - window-height"), "0"),
        tf("linear", d, "0", &ex("window-raw-opacity")),
        tf("cubic-bezier(1.000, 0.000, 1.000, 1.000)", d * 2.0, "0", &ex("0 - window-height")),
        tf("linear", d * 2.0, &ex("window-raw-opacity-before"), "0"),
    )
}

/// Regras do picom (já com a vírgula inicial) que implementam todas as animações escolhidas.
/// Vazio se as animações estiverem desligadas.
pub fn rules(s: &Settings) -> String {
    if !s.appearance.animations {
        return String::new();
    }
    let m = &s.motion;
    let mut out = String::new();

    // janelas normais: abrir/fechar, mover/redimensionar, foco (e uma variante para quem está em tela cheia)
    let build = |geo: Option<String>| -> Vec<String> {
        let mut v: Vec<String> = vec![];
        if m.open {
            v.push(appear_script("\"open\", \"show\"", &m.open_style, false, m, m.open_ms, m.open_scale));
        }
        if m.close {
            v.push(appear_script("\"close\", \"hide\"", &m.close_style, true, m, m.close_ms, m.close_scale));
        }
        if let Some(g) = geo {
            v.push(g);
        }
        if m.focus {
            v.push(focus_script(m));
        }
        v
    };
    let scripts = build(m.geometry.then(|| geometry_script(m)));
    let fs_scripts = build(m.fullscreen.then(|| fullscreen_script(m)));
    if !scripts.is_empty() {
        out.push_str(&format!(", {{\n  match = \"window_type = 'normal'\";\n  animations = (\n{}\n  );\n}}", indent(&scripts.join(",\n"), 4)));
    }
    if m.fullscreen && !fs_scripts.is_empty() {
        out.push_str(&format!(", {{\n  match = \"window_type = 'normal' && fullscreen\";\n  animations = (\n{}\n  );\n}}", indent(&fs_scripts.join(",\n"), 4)));
    }

    // popups: launcher (rofi), notificações (dunst), menus, tooltips e diálogos — vêm DEPOIS e
    // sobrescrevem abrir/fechar (só esses gatilhos) das janelas normais
    if m.popups {
        let ps = [appear_script("\"open\", \"show\"", &m.popup_style, false, m, m.popup_ms, m.popup_scale), appear_script("\"close\", \"hide\"", &m.popup_style, true, m, (m.popup_ms as f32 * 0.8) as u32, m.popup_scale)];
        let menus = if m.menu_roll { "" } else { " || window_type = 'popup_menu' || window_type = 'dropdown_menu'" };
        out.push_str(&format!(
            ", {{\n  match = \"class_g = 'Rofi' || class_g = 'Dunst'{menus} || window_type = 'tooltip' || window_type = 'dialog' || window_type = 'utility'\";\n  animations = (\n{}\n  );\n}}",
            indent(&ps.join(",\n"), 4)
        ));
    }

    // troca de workspace: o `serp ws` marca as janelas com _PICOM_SLIDE (1 = avançando, 2 = voltando)
    if m.workspace {
        out.push_str(&slide_rule(m, 1));
        out.push_str(&slide_rule(m, 2));
    }
    // menus de contexto: a regra "para baixo" vale para todos; a "para cima" vem depois e vence nos marcados
    if m.menu_roll {
        out.push_str(&menu_roll_rule(m, false));
        out.push_str(&menu_roll_rule(m, true));
    }
    if m.lock {
        out.push_str(&lock_rule(m));
    }
    out
}

/// Animações do fork picom-ftlabs/compfy (que não entende os scripts do picom v13): física de MOLA + estilos prontos.
/// `fading` fica ligado no template porque o fade é parte do fechar. Troca de workspace não existe aqui: o fork só
/// anima "tags" (awesome/dwm/herb), não o bspwm; esse deslize é do picom v13.
pub fn ftlabs_block(s: &Settings) -> String {
    if !s.appearance.animations {
        return "animations = false;\n".into();
    }
    let m = &s.motion;
    let k = m.speed.clamp(25, 300) as f32 / 100.0;
    let style = |on: bool, st: &str| -> &'static str {
        if !on {
            return "none";
        }
        match st {
            "zoom" => "zoom",
            "slide-up" => "slide-up",
            "slide-down" => "slide-down",
            "slide-left" => "slide-left",
            "slide-right" => "slide-right",
            _ => "none", // fade: o fade clássico (fading = true)
        }
    };
    let any = m.open || m.close || m.popups;
    format!(
        "animations = {any};\nanimation-stiffness-in-tag = {:.0};\nanimation-window-mass = {:.2};\nanimation-dampening = {:.0};\nanimation-clamping = {};\nanimation-for-open-window = \"{}\";\nanimation-for-unmap-window = \"{}\";\nanimation-for-transient-window = \"{}\";\n",
        m.spring_stiffness as f32 * k,
        m.spring_mass as f32 / 100.0,
        m.spring_damping as f32 * k.sqrt(),
        m.spring_clamp,
        style(m.open, &m.open_style),
        style(m.close, &m.close_style),
        style(m.popups, &m.popup_style),
    )
}

/// Regra de opacidade das janelas sem foco. (Com `rules` em uso, `inactive-opacity` global não vale.)
/// Animação da janela do bloqueio (`SerpLock`): sem animação de abrir (a própria tela faz o fade da interface) e, ao fechar,
/// um fade que revela a área de trabalho. Vem com o `animations = (...)` já formatado, ou vazio com as animações desligadas.
pub fn lock_anim(s: &Settings) -> String {
    if !s.appearance.animations {
        return String::new();
    }
    // o fade do bloqueio é feito pela própria tela (opacidade da janela, quadro a quadro): aqui as animações de abrir/fechar do
    // picom ficam praticamente instantâneas, senão fariam um segundo fade por cima
    "  animations = (\n    {\n      triggers = [\"open\", \"show\"];\n      opacity = { curve = \"linear\"; duration = 0.010; start = \"window-raw-opacity\"; end = \"window-raw-opacity\"; };\n    },\n    {\n      triggers = [\"close\", \"hide\"];\n      suppressions = [\"close\", \"hide\"];\n      opacity = { curve = \"linear\"; duration = 0.010; start = \"window-raw-opacity-before\"; end = \"window-raw-opacity-before\"; };\n    }\n  );\n".to_string()
}

pub fn inactive_rule(s: &Settings) -> String {
    if s.appearance.inactive_opacity >= 100 {
        return String::new();
    }
    format!(", {{\n  match = \"window_type = 'normal' && !focused && class_g != 'SerpLock'\";\n  opacity = {:.2};\n}}", s.appearance.inactive_opacity as f32 / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_validacao() {
        assert_eq!(parse_bezier("0.1, 0.2, 0.3, 0.4"), Some([0.1, 0.2, 0.3, 0.4]));
        assert_eq!(parse_bezier("0.34,1.56,0.64,1"), Some([0.34, 1.56, 0.64, 1.0]));
        assert!(parse_bezier("1.5,0,0,1").is_none(), "x1 fora de 0..1");
        assert!(parse_bezier("0,0,0").is_none());
        assert!(parse_bezier("a,b,c,d").is_none());
    }

    #[test]
    fn curva_comeca_em_zero_termina_em_um_e_overshoot_passa_de_um() {
        let m = |c: &str| Motion { curve: c.into(), ..Motion::default() };
        for c in CURVES {
            let b = bezier_of(&m(c));
            assert!(eval(b, 0.0).abs() < 0.02, "{c} começa em 0");
            assert!((eval(b, 1.0) - 1.0).abs() < 0.02, "{c} termina em 1");
        }
        let over = (0..=100).map(|i| eval(bezier_of(&m("overshoot")), i as f32 / 100.0)).fold(0.0f32, f32::max);
        assert!(over > 1.05, "overshoot deveria passar de 1, máx={over}");
        let eo = (0..=100).map(|i| eval(bezier_of(&m("ease-out")), i as f32 / 100.0)).fold(0.0f32, f32::max);
        assert!(eo <= 1.001, "ease-out não passa de 1");
    }

    #[test]
    fn opacidade_nunca_usa_curva_com_overshoot() {
        let c = opacity_curve(Some([0.34, 1.56, 0.64, 1.0]));
        assert!(c.contains("0.160, 1.000, 0.300, 1.000"), "{c}");
    }

    #[test]
    fn velocidade_divide_a_duracao() {
        assert!((secs(200, 100) - 0.2).abs() < 1e-6);
        assert!((secs(200, 200) - 0.1).abs() < 1e-6);
        assert!((secs(200, 50) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn fechar_define_opacidade_senao_a_janela_some_na_hora() {
        let r = rules(&Settings::default());
        let close = r.split_once("\"close\", \"hide\"").unwrap().1;
        assert!(close.contains("window-raw-opacity-before"), "{r}");
    }

    #[test]
    fn desligado_nao_gera_nada() {
        let mut s = Settings::default();
        s.appearance.animations = false;
        assert!(rules(&s).is_empty());
    }

    #[test]
    fn deslize_de_workspace_so_se_ligado_e_com_as_duas_direcoes() {
        let mut s = Settings::default();
        s.motion.workspace = false;
        assert!(!rules(&s).contains("_PICOM_SLIDE"));
        s.motion.workspace = true;
        let r = rules(&s);
        assert!(r.contains("_PICOM_SLIDE@ = 1") && r.contains("_PICOM_SLIDE@ = 2"));
    }

    #[test]
    fn todos_os_estilos_geram_chaves_balanceadas() {
        for style in STYLES {
            let mut s = Settings::default();
            s.motion.open_style = style.to_string();
            s.motion.close_style = style.to_string();
            s.motion.popup_style = style.to_string();
            let r = rules(&s);
            assert_eq!(r.matches('{').count(), r.matches('}').count(), "estilo {style}: chaves desbalanceadas\n{r}");
            assert_eq!(r.matches('(').count(), r.matches(')').count(), "estilo {style}: parênteses desbalanceados");
        }
    }

    #[test]
    fn slide_entra_do_lado_oposto_a_direcao() {
        let mut s = Settings::default();
        s.motion.open_style = "slide-up".into();
        s.motion.slide_px = 50;
        let open = appear_script("\"open\"", "slide-up", false, &s.motion, 200, 90);
        // sobe: começa 50 px abaixo (offset-y positivo) e chega em 0
        assert!(open.contains("start = 50.000; end = 0.000"), "{open}");
        let close = appear_script("\"close\"", "slide-up", true, &s.motion, 200, 90);
        // sai subindo: de 0 até -50
        assert!(close.contains("start = 0.000; end = -50.000"), "{close}");
    }

    /// O picom IGNORA em silêncio gatilhos e variáveis com nome errado; este teste confere cada nome
    /// usado contra as listas do manual (picom(1), ANIMATIONS).
    #[test]
    fn so_usa_gatilhos_e_variaveis_documentados() {
        const TRIGGERS: &[&str] = &["open", "close", "show", "hide", "increase-opacity", "decrease-opacity", "size", "position", "color", "geometry"];
        const OUTPUT_VARS: &[&str] = &["offset-x", "offset-y", "shadow-offset-x", "shadow-offset-y", "opacity", "blur-opacity", "shadow-opacity", "scale-x", "scale-y", "shadow-scale-x", "shadow-scale-y", "saved-image-blend", "triggers", "suppressions", "animations", "match", "curve", "duration", "start", "end", "delay", "crop-x", "crop-y", "crop-width", "crop-height"];
        const CONTEXT_VARS: &[&str] = &["window-x", "window-y", "window-width", "window-height", "window-x-before", "window-y-before", "window-width-before", "window-height-before", "window-monitor-x", "window-monitor-y", "window-monitor-width", "window-monitor-height", "window-raw-opacity", "window-raw-opacity-before", "window-blur-opacity", "window-blur-opacity-before"];
        let mut s = Settings::default();
        s.motion.workspace = true;
        for (i, style) in STYLES.iter().enumerate() {
            s.motion.open_style = style.to_string();
            s.motion.close_style = style.to_string();
            s.motion.popup_style = style.to_string();
            s.motion.workspace_style = WS_STYLES[i % WS_STYLES.len()].to_string();
            let r = rules(&s);
            // gatilhos: triggers = ["a", "b"]
            for line in r.lines().filter(|l| l.trim_start().starts_with("triggers")) {
                for t in line.split('"').skip(1).step_by(2) {
                    assert!(TRIGGERS.contains(&t), "gatilho desconhecido: {t}");
                }
            }
            for line in r.lines().filter(|l| l.trim_start().starts_with("suppressions")) {
                for t in line.split('"').skip(1).step_by(2) {
                    assert!(TRIGGERS.contains(&t), "supressão desconhecida: {t}");
                }
            }
            // variáveis de saída: o que vem antes do " = " de cada linha de nível de script
            for line in r.lines().map(str::trim) {
                if let Some((k, _)) = line.split_once(" = ") {
                    // `var-*` são variáveis próprias do script (livres), como no repositório picom-conf
                    if k.chars().all(|c| c.is_ascii_lowercase() || c == '-') && !k.starts_with("var-") {
                        assert!(OUTPUT_VARS.contains(&k), "variável de saída desconhecida: {k} (linha: {line})");
                    }
                }
            }
            // variáveis de contexto usadas dentro de expressões "..."
            for tok in r.split(|c: char| !(c.is_ascii_lowercase() || c == '-')).filter(|t| t.starts_with("window-")) {
                assert!(CONTEXT_VARS.contains(&tok), "variável de contexto desconhecida: {tok}");
            }
        }
    }

    #[test]
    fn estilos_de_workspace_estilo_hyprland() {
        for st in WS_STYLES {
            let mut s = Settings::default();
            s.motion.workspace_style = st.to_string();
            let r = rules(&s);
            assert!(r.contains("_PICOM_SLIDE@ = 1") && r.contains("_PICOM_SLIDE@ = 2"), "{st}");
            assert_eq!(r.matches('{').count(), r.matches('}').count(), "{st}: chaves\n{r}");
            assert_eq!(r.matches('(').count(), r.matches(')').count(), "{st}: parênteses\n{r}");
        }
        let mut s = Settings::default();
        s.motion.workspace_style = "slide".into();
        let fwd = slide_rule(&s.motion, 1);
        // avançando: entra pela direita (+largura) e sai pela esquerda (-largura)
        assert!(fwd.contains("start = \"(window-monitor-width)\"; end = 0"), "{fwd}");
        assert!(fwd.contains("start = 0; end = \"0 - (window-monitor-width)\""), "{fwd}");
        s.motion.workspace_style = "slidevert".into();
        assert!(slide_rule(&s.motion, 2).contains("offset-y"));
        s.motion.workspace_style = "fade".into();
        assert!(!slide_rule(&s.motion, 1).contains("offset-"));
    }

    #[test]
    fn preset_hyprland_nao_faz_overshoot_na_troca_de_workspace() {
        let mut s = Settings::default();
        s.apply_motion_preset("hyprland");
        assert!(s.appearance.animations && s.motion.curve == "hypr" && s.motion.matches_preset());
        let r = rules(&s);
        // janelas usam a curva do Hyprland (com o leve overshoot)…
        assert!(r.contains("cubic-bezier(0.050, 0.900, 0.100, 1.050)"), "{r}");
        // …mas o deslize de workspace não passa do ponto
        let ws = slide_rule(&s.motion, 1);
        assert!(ws.contains("cubic-bezier(0.050, 0.900, 0.100, 1.000)") && !ws.contains("1.050"), "{ws}");
    }

    #[test]
    fn inativas_so_quando_menor_que_100() {
        let mut s = Settings::default();
        assert!(inactive_rule(&s).is_empty());
        s.appearance.inactive_opacity = 80;
        assert!(inactive_rule(&s).contains("opacity = 0.80"));
    }

    #[test]
    fn presets_trocam_parametros_e_o_interruptor_geral() {
        let mut s = Settings::default();
        s.apply_motion_preset("nenhuma");
        assert!(!s.appearance.animations);
        s.apply_motion_preset("elastica");
        assert!(s.appearance.animations && s.motion.curve == "overshoot");
        assert!(s.motion.matches_preset());
        s.motion.speed = 150;
        assert!(!s.motion.matches_preset(), "editar um parâmetro vira personalizado");
    }

    #[test]
    fn fechar_suprime_close_e_hide_para_nao_reiniciar() {
        let r = rules(&Settings::default());
        let close = r.split_once("\"close\", \"hide\"").unwrap().1;
        assert!(close.contains("suppressions = [\"close\", \"hide\"]"), "{r}");
        // abrir NÃO suprime nada
        let open = appear_script("\"open\", \"show\"", "zoom", false, &Motion::default(), 200, 90);
        assert!(!open.contains("suppressions"), "{open}");
    }

    #[test]
    fn fechar_pode_crescer_como_o_disappear_do_picom() {
        let m = Motion { close_scale: 140, ..Motion::default() };
        let c = appear_script("\"close\", \"hide\"", "zoom", true, &m, 200, 140);
        assert!(c.contains("start = 1.000; end = 1.400"), "{c}");
        // a escala é limitada a 160 %
        assert!(appear_script("\"close\"", "zoom", true, &m, 200, 400).contains("end = 1.600"));
    }

    #[test]
    fn mover_e_redimensionar_nao_passam_do_alvo_mesmo_com_curva_pop() {
        let mut s = Settings::default();
        s.apply_motion_preset("fluida");
        let g = geometry_script(&s.motion);
        assert!(g.contains("cubic-bezier(0.000, 1.000, 1.000, 1.000)") && !g.contains("1.500"), "{g}");
        // …mas abrir usa o overshoot
        assert!(rules(&s).contains("cubic-bezier(0.000, 1.500, 1.000, 1.000)"));
    }

    #[test]
    fn preset_fluida_reproduz_os_parametros_do_repositorio() {
        let m = Motion::from_preset("fluida");
        assert_eq!((m.open_ms, m.open_scale, m.close_ms, m.close_scale, m.geometry_ms, m.workspace_ms, m.popup_ms), (200, 80, 200, 140, 200, 220, 100));
        assert_eq!((m.curve.as_str(), m.workspace_curve.as_str(), m.popup_style.as_str()), ("pop", "ios", "slide-up"));
        let mut s = Settings::default();
        s.apply_motion_preset("fluida");
        // deslize de workspace com a curva do iOS (0.32, 0.72, 0, 1)
        assert!(slide_rule(&s.motion, 1).contains("cubic-bezier(0.320, 0.720, 0.000, 1.000)"));
    }

    #[test]
    fn menu_roll_tem_as_duas_direcoes_e_fotografa_a_geometria() {
        let mut s = Settings::default();
        assert!(!s.motion.menu_roll, "experimental: desligado por padrão");
        s.motion.menu_roll = true;
        let r = rules(&s);
        assert!(r.contains("_PICOM_ROLL@ = 'u'"), "{r}");
        let down = menu_roll_rule(&s.motion, false);
        let up = menu_roll_rule(&s.motion, true);
        assert!(down.contains("crop-y = \"var-y\"") && up.contains("crop-y = \"var-y + var-h - var-reveal\""));
        // fotografia plana (start == end) da geometria e da opacidade
        assert!(down.contains("var-x = { curve = \"linear\"; duration = 0.140; start = \"window-x\"; end = \"window-x\"; }"), "{down}");
        // ao fechar usa a opacidade de ANTES (a atual já é 0 quando o X derruba a janela)
        assert!(down.contains("window-raw-opacity-before") && down.contains("window-blur-opacity-before"));
        assert_eq!(down.matches('{').count(), down.matches('}').count());
        // sem o roll (o padrão), os menus ficam na regra dos popups
        let mut s2 = Settings::default();
        let r2 = rules(&s2);
        assert!(!r2.contains("crop-") && r2.contains("window_type = 'popup_menu'"));
    }

    #[test]
    fn bloqueio_desce_do_alto_e_sobe() {
        let r = lock_rule(&Motion::default());
        assert!(r.contains("class_g = 'i3lock'") && r.contains("0 - window-height"), "{r}");
        assert_eq!(r.matches('{').count(), r.matches('}').count());
        let mut s = Settings::default();
        s.motion.lock = false;
        assert!(!rules(&s).contains("i3lock"));
    }

    #[test]
    fn bloco_do_fork_ftlabs() {
        let mut s = Settings::default();
        s.apply_motion_preset("suave");
        let b = ftlabs_block(&s);
        assert!(b.contains("animations = true") && b.contains("animation-for-open-window = \"zoom\""), "{b}");
        assert!(!b.contains("tag-change") && !b.contains("next-tag"), "o fork só anima tags de awesome/dwm/herb: {b}");
        // preset fluida = valores do compfy.conf (stiffness 120, mass 0.5, dampening 12, sem clamping)
        s.apply_motion_preset("fluida");
        let b = ftlabs_block(&s);
        assert!(b.contains("animation-stiffness-in-tag = 120") && b.contains("animation-window-mass = 0.50") && b.contains("animation-dampening = 12") && b.contains("animation-clamping = false"), "{b}");
        s.motion.speed = 200;
        assert!(ftlabs_block(&s).contains("animation-stiffness-in-tag = 240"));
        s.appearance.animations = false;
        assert_eq!(ftlabs_block(&s), "animations = false;\n");
    }
}

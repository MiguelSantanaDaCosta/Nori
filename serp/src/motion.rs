//! Animações de janelas para o picom: gera os `animations = (...)` a partir das configurações.
//! Sintaxe de referência: picom(1), seção ANIMATIONS (gatilhos, variáveis de saída e de contexto).
use crate::config::{Motion, Settings};

pub const CURVES: &[&str] = &["ease-out", "ease", "ease-in-out", "snappy", "overshoot", "bounce", "linear", "custom"];
pub const STYLES: &[&str] = &["zoom", "fade", "slide-up", "slide-down", "slide-left", "slide-right"];

/// Pontos de controle (x1, y1, x2, y2) de uma curva nomeada; `None` = linear.
pub fn bezier_of(m: &Motion) -> Option<[f32; 4]> {
    match m.curve.as_str() {
        "linear" => None,
        "ease" => Some([0.25, 0.1, 0.25, 1.0]),
        "ease-in-out" => Some([0.65, 0.0, 0.35, 1.0]),
        "snappy" => Some([0.22, 1.0, 0.36, 1.0]),
        "overshoot" => Some([0.34, 1.56, 0.64, 1.0]),
        "bounce" => Some([0.68, -0.55, 0.27, 1.55]),
        "custom" => parse_bezier(&m.bezier).or(Some([0.16, 1.0, 0.3, 1.0])),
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
    let mut body = format!("  triggers = [{triggers}];\n  opacity = {opacity};\n  shadow-opacity = \"opacity\";\n");
    match style {
        "fade" => {}
        "slide-up" | "slide-down" | "slide-left" | "slide-right" => {
            let dist = m.slide_px as f32;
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
            let sc = (scale_pct.clamp(30, 100) as f32) / 100.0;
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
    let cs = curve_str(bezier_of(m));
    let d = secs(m.geometry_ms, m.speed);
    format!(
        "{{\n  triggers = [\"geometry\"];\n  suppressions = [\"decrease-opacity\", \"increase-opacity\"];\n  offset-x = {};\n  offset-y = {};\n  scale-x = {};\n  scale-y = {};\n  shadow-offset-x = \"offset-x\";\n  shadow-offset-y = \"offset-y\";\n  shadow-scale-x = \"scale-x\";\n  shadow-scale-y = \"scale-y\";\n}}",
        tf(&cs, d, &ex("window-x-before - window-x"), "0"),
        tf(&cs, d, &ex("window-y-before - window-y"), "0"),
        tf(&cs, d, &ex("window-width-before / window-width"), "1"),
        tf(&cs, d, &ex("window-height-before / window-height"), "1"),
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

/// Deslize de workspace: `dir` 1 = indo para a frente (sai pela esquerda, entra pela direita), 2 = voltando.
fn slide_rule(m: &Motion, dir: u8) -> String {
    let cs = curve_str(bezier_of(m));
    let d = secs(m.workspace_ms, m.speed);
    let (enter_from, leave_to) = if dir == 1 { (ex("window-monitor-width"), ex("0 - window-monitor-width")) } else { (ex("0 - window-monitor-width"), ex("window-monitor-width")) };
    format!(
        ", {{\n  match = \"_PICOM_SLIDE@ = {dir}\";\n  animations = ({{\n    triggers = [\"open\", \"show\"];\n    opacity = \"window-raw-opacity\";\n    shadow-opacity = \"opacity\";\n    offset-x = {};\n    shadow-offset-x = \"offset-x\";\n  }}, {{\n    triggers = [\"close\", \"hide\"];\n    opacity = \"window-raw-opacity-before\";\n    shadow-opacity = \"opacity\";\n    offset-x = {};\n    shadow-offset-x = \"offset-x\";\n  }})\n}}",
        tf(&cs, d, &enter_from, "0"),
        tf(&cs, d, "0", &leave_to),
    )
}

fn indent(s: &str, n: usize) -> String {
    let pad = " ".repeat(n);
    s.lines().map(|l| format!("{pad}{l}")).collect::<Vec<_>>().join("\n")
}

/// Regras do picom (já com a vírgula inicial) que implementam todas as animações escolhidas.
/// Vazio se as animações estiverem desligadas.
pub fn rules(s: &Settings) -> String {
    if !s.appearance.animations {
        return String::new();
    }
    let m = &s.motion;
    let mut out = String::new();

    // janelas normais: abrir/fechar, mover/redimensionar, foco
    let mut scripts: Vec<String> = vec![];
    if m.open {
        scripts.push(appear_script("\"open\", \"show\"", &m.open_style, false, m, m.open_ms, m.open_scale));
    }
    if m.close {
        scripts.push(appear_script("\"close\", \"hide\"", &m.close_style, true, m, m.close_ms, m.close_scale));
    }
    if m.geometry {
        scripts.push(geometry_script(m));
    }
    if m.focus {
        scripts.push(focus_script(m));
    }
    if !scripts.is_empty() {
        out.push_str(&format!(", {{\n  match = \"window_type = 'normal'\";\n  animations = (\n{}\n  );\n}}", indent(&scripts.join(",\n"), 4)));
    }

    // popups: launcher (rofi), notificações (dunst), menus, tooltips e diálogos — vêm DEPOIS e
    // sobrescrevem abrir/fechar (só esses gatilhos) das janelas normais
    if m.popups {
        let ps = [appear_script("\"open\", \"show\"", &m.popup_style, false, m, m.popup_ms, m.popup_scale), appear_script("\"close\", \"hide\"", &m.popup_style, true, m, (m.popup_ms as f32 * 0.8) as u32, m.popup_scale)];
        out.push_str(&format!(
            ", {{\n  match = \"class_g = 'Rofi' || class_g = 'Dunst' || window_type = 'popup_menu' || window_type = 'dropdown_menu' || window_type = 'tooltip' || window_type = 'dialog' || window_type = 'utility'\";\n  animations = (\n{}\n  );\n}}",
            indent(&ps.join(",\n"), 4)
        ));
    }

    // troca de workspace: o `serp ws` marca as janelas com _PICOM_SLIDE (1 = avançando, 2 = voltando)
    if m.workspace {
        out.push_str(&slide_rule(m, 1));
        out.push_str(&slide_rule(m, 2));
    }
    out
}

/// Regra de opacidade das janelas sem foco. (Com `rules` em uso, `inactive-opacity` global não vale.)
pub fn inactive_rule(s: &Settings) -> String {
    if s.appearance.inactive_opacity >= 100 {
        return String::new();
    }
    format!(", {{\n  match = \"window_type = 'normal' && !focused\";\n  opacity = {:.2};\n}}", s.appearance.inactive_opacity as f32 / 100.0)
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
        let close = r.split("\"close\", \"hide\"").nth(1).unwrap();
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
        const OUTPUT_VARS: &[&str] = &["offset-x", "offset-y", "shadow-offset-x", "shadow-offset-y", "opacity", "blur-opacity", "shadow-opacity", "scale-x", "scale-y", "shadow-scale-x", "shadow-scale-y", "saved-image-blend", "triggers", "suppressions", "animations", "match", "curve", "duration", "start", "end", "delay"];
        const CONTEXT_VARS: &[&str] = &["window-x", "window-y", "window-width", "window-height", "window-x-before", "window-y-before", "window-width-before", "window-height-before", "window-monitor-x", "window-monitor-y", "window-monitor-width", "window-monitor-height", "window-raw-opacity", "window-raw-opacity-before"];
        let mut s = Settings::default();
        s.motion.workspace = true;
        for style in STYLES {
            s.motion.open_style = style.to_string();
            s.motion.close_style = style.to_string();
            s.motion.popup_style = style.to_string();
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
                    if k.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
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
}

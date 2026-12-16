# GERADO pelo serp — não edite; mude nas configurações (serp).
# picom-ftlabs-git: rules + animations

shadow = {{shadows}};
shadow-radius = {{shadow_radius}};
shadow-opacity = 0.45;
shadow-offset-x = 0;
shadow-offset-y = 6;
crop-shadow-to-monitor = true;

# o fade embutido do picom fica desligado: abrir/fechar/foco são controlados pelos scripts de animação
# (assim o preset "nenhuma" realmente não anima nada)
fading = false;
fade-in-step = 0.04;
fade-out-step = 0.04;
fade-delta = 8;

frame-opacity = 1.0;

corner-radius = {{corner_radius}};

# "none" desliga o blur de verdade (blur-background=false por regra não bastou neste picom)
blur-method = "{{blur_method}}";
blur-strength = {{blur_strength}};
blur-background = false;          # ligado por regra abaixo
blur-background-fixed = true;

backend = "glx";                  # troque para "egl" se o glx falhar
vsync = true;
detect-rounded-corners = true;
detect-client-opacity = true;
use-ewmh-active-win = true;
unredir-if-possible = true;
detect-transient = true;
use-damage = true;

rules: ({
  # barra do eww e desktop: sem sombra/blur/canto (a barra já é arredondada pelo CSS)
  match = "window_type = 'dock' || window_type = 'desktop' || class_g = 'Eww'";
  corner-radius = 0;
  shadow = false;
  blur-background = false;
}, {
  match = "window_type = 'dnd' || window_type = 'popup_menu' || window_type = 'dropdown_menu'"
          " || window_type = 'tooltip' || override_redirect = true || _GTK_FRAME_EXTENTS@";
  shadow = false;
  blur-background = false;
}, {
  # blur atrás das janelas normais (terminal translúcido)
  match = "window_type = 'normal' || window_type = 'dialog'";
  blur-background = {{blur}};
}, {
  # launcher (rofi) e notificações (dunst) desenham os próprios cantos
  match = "class_g = 'Rofi' || class_g = 'Dunst'";
  corner-radius = 0;
  blur-background = {{blur}};
}{{inactive_rule}}{{app_rules}}{{anim_rule}}, {
  # tela de bloqueio do serp: por último, para vencer a regra de "janela sem foco" (70%); sempre opaca e sem efeitos
  match = "class_g = 'SerpLock'";
  shadow = false;
  corner-radius = 0;
  blur-background = false;
{{lock_anim}}})

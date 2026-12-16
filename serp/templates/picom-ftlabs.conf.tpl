# GERADO pelo serp — não edite; mude nas configurações (serp).
# Para o fork picom-ftlabs: ele NÃO entende `rules:` nem os scripts de animação, então este arquivo usa as
# opções antigas. Para o desempenho e as animações completas, instale o picom oficial:  sudo pacman -S picom

shadow = {{shadows}};
shadow-radius = {{shadow_radius}};
shadow-opacity = 0.45;
shadow-offset-x = 0;
shadow-offset-y = 6;
crop-shadow-to-monitor = true;
shadow-exclude = [
  "window_type = 'dock'", "window_type = 'desktop'", "class_g = 'Eww'", "window_type = 'dnd'",
  "window_type = 'popup_menu'", "window_type = 'dropdown_menu'", "window_type = 'tooltip'",
  "override_redirect = true", "_GTK_FRAME_EXTENTS@:c"
];

fading = {{ft_fading}};
# o fade é necessário para a animação de fechar (compfy: "FADING IS REQUIRED FOR CLOSING ANIMATIONS")
fade-in-step = 0.03;
fade-out-step = 0.03;
fade-delta = 8;

frame-opacity = 1.0;
inactive-opacity = {{inactive_opacity}};
inactive-opacity-override = false;
opacity-rule = [{{ft_opacity_rules}}];

corner-radius = {{corner_radius}};
rounded-corners-exclude = [
  "window_type = 'dock'", "window_type = 'desktop'", "class_g = 'Eww'", "class_g = 'Rofi'", "class_g = 'Dunst'"
];

blur-method = "{{blur_method}}";
blur-strength = {{blur_strength}};
blur-background = {{blur}};
blur-background-fixed = true;
blur-background-exclude = [
  "window_type = 'dock'", "window_type = 'desktop'", "class_g = 'Eww'", "window_type = 'dnd'",
  "window_type = 'popup_menu'", "window_type = 'dropdown_menu'", "window_type = 'tooltip'", "_GTK_FRAME_EXTENTS@:c"
];

backend = "glx";                  # troque para "egl" se o glx falhar
vsync = true;
detect-rounded-corners = true;
detect-client-opacity = true;
use-ewmh-active-win = true;
unredir-if-possible = true;
detect-transient = true;
use-damage = true;

{{ft_anim}}

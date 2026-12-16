/* GERADO pelo serp (Nori) */
* {
  bg: {{bg}}{{launcher_alpha}};
  surface: {{surface}};
  surface-hi: {{surface_hi}};
  text: {{text}};
  subtext: {{subtext}};
  outline: {{outline}};
  primary: {{primary}};
  secondary: {{secondary}};
  tertiary: {{tertiary}};
  on-primary: {{on_primary}};
}

configuration {
  modi: "drun,run";
  show-icons: {{launcher_icons}};
  drun-display-format: "{name}";
  font: "{{font_ui}} {{launcher_font_pt}}";
  icon-theme: "{{launcher_icon_theme}}";
  display-drun: "󰀻  Apps";
  display-run: "󰆍  Comandos";
  display-calc: "󰃬  Calc";
  display-janelas: "󰖲  Janelas";
  display-servidores: "󰣀  SSH";
  display-emoji: "󰞅  Emoji";
  display-arquivos: "󰈔  Arquivos";
  display-web: "󰖟  Web";
}

window {
  location: {{launcher_loc}};
  anchor: {{launcher_loc}};
  y-offset: {{launcher_yoff}}px;
  width: {{launcher_width}}px;
  background-color: @bg;
  border: {{launcher_border}};
  border-color: {{launcher_border_color}};
  border-radius: {{launcher_radius}}px;
  padding: {{launcher_padding}}px;
}

mainbox { children: {{launcher_main}}; spacing: 12px; background-color: transparent; }

inputbar {
  background-color: @surface;
  border-radius: {{launcher_item_radius}}px;
  padding: 10px 16px;
  spacing: 12px;
  children: {{launcher_input_children}};
}
avatar {
  expand: false;
  padding: 24px;
  border-radius: 50%;
  background-color: transparent;
  background-image: url("{{nori_icon}}", height);
}
textbox-lupa {
  expand: false;
  str: "󰍉";
  text-color: @primary;
  vertical-align: 0.5;
  background-color: transparent;
}
entry {
  background-color: transparent;
  text-color: @text;
  vertical-align: 0.5;
  placeholder: "{{launcher_placeholder}}";
  placeholder-color: @outline;
}

listview {
  lines: {{launcher_lines}};
  columns: {{launcher_columns}};
  fixed-height: false;
  scrollbar: false;
  spacing: 4px;
  background-color: transparent;
}

element {
  orientation: {{launcher_orient}};
  padding: 8px 12px;
  border-radius: {{launcher_item_radius}}px;
  spacing: 12px;
  background-color: transparent;
  text-color: @text;
}
element-icon { size: {{launcher_icon_size}}px; background-color: transparent; horizontal-align: 0.5; }
element-text { background-color: transparent; text-color: inherit; vertical-align: 0.5; horizontal-align: {{launcher_text_align}}; }
element selected.normal { {{launcher_sel}} }
element selected.active, element selected.urgent { {{launcher_sel}} }

mode-switcher { spacing: 8px; background-color: transparent; }
button {
  padding: 8px 12px;
  border-radius: {{launcher_item_radius}}px;
  background-color: @surface;
  text-color: @subtext;
  horizontal-align: 0.5;
}
button selected { background-color: @primary; text-color: @on-primary; }

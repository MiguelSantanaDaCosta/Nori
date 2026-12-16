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
  primary-container: {{primary_container}};
  on-primary-container: {{on_primary_container}};
}

configuration {
  modi: "drun,run";
  show-icons: {{launcher_icons}};
  drun-display-format: "{{launcher_drun_fmt}}";
  font: "{{font_ui}} {{launcher_font_pt}}";
  icon-theme: "{{launcher_icon_theme}}";
  sort: true;
  sorting-method: "fzf";
  matching: "fuzzy";
  case-sensitive: false;
  drun-match-fields: "name,generic,exec,categories,keywords";
  display-drun: "󰀻 Apps";
  display-run: "󰆍 Cmd";
  display-calc: "󰃬 Calc";
  display-janelas: "󰖲 Janelas";
  display-servidores: "󰣀 SSH";
  display-emoji: "󰞅 Emoji";
  display-arquivos: "󰈔 Arquivos";
  display-web: "󰖟 Web";
}

window {
  location: {{launcher_loc}};
  anchor: {{launcher_loc}};
  y-offset: {{launcher_yoff}}px;
  width: {{launcher_width_total}}px;
  background-color: @bg;
  border: {{launcher_border}};
  border-color: {{launcher_border_color}};
  border-radius: {{launcher_radius}}px;
  padding: {{launcher_padding}}px;
}

mainbox { orientation: horizontal; children: {{launcher_side}}; spacing: 14px; background-color: transparent; }
content { orientation: vertical; children: {{launcher_main}}; spacing: 10px; background-color: transparent; expand: true; }

/* painel lateral: a Nori, a saudação e o modo atual */
side-panel {
  orientation: vertical;
  children: [ nori-img, textbox-greet, textbox-sub ];
  expand: false;
  width: 200px;
  spacing: 6px;
  padding: 18px 12px;
  border-radius: {{launcher_item_radius}}px;
  background-color: @primary-container;
}
nori-img {
  expand: false;
  padding: 80px 0px;
  background-color: transparent;
  background-image: url("{{nori_big}}", width);
}
textbox-greet {
  expand: false;
  content: "{{launcher_greet}}";
  horizontal-align: 0.5;
  text-color: @on-primary-container;
  background-color: transparent;
}
textbox-sub {
  expand: false;
  content: "Nori ao seu dispor";
  horizontal-align: 0.5;
  text-color: @on-primary-container;
  background-color: transparent;
  font: "{{font_ui}} 9";
}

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

message { enabled: {{launcher_hints_show}}; background-color: transparent; padding: 0px 6px; }
textbox { background-color: transparent; text-color: @subtext; font: "{{font_ui}} 9"; }

listview {
  lines: {{launcher_lines}};
  columns: {{launcher_columns}};
  fixed-height: true;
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
element alternate.normal { background-color: transparent; }
element-icon { size: {{launcher_icon_size}}px; background-color: transparent; horizontal-align: 0.5; vertical-align: 0.5; }
element-text { markup: true; background-color: transparent; text-color: inherit; vertical-align: 0.5; horizontal-align: {{launcher_text_align}}; }
element selected.normal { {{launcher_sel}} }
element selected.active, element selected.urgent { {{launcher_sel}} }

mode-switcher { spacing: 6px; background-color: transparent; }
button {
  padding: 8px 4px;
  font: "{{font_ui}} 9";
  border-radius: {{launcher_item_radius}}px;
  background-color: @surface;
  text-color: @subtext;
  horizontal-align: 0.5;
}
button selected { background-color: @primary; text-color: @on-primary; }

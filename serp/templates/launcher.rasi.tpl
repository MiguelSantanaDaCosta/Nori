/* GERADO pelo serp */
* {
  bg: {{bg}}{{launcher_alpha}};
  surface: {{surface}};
  text: {{text}};
  outline: {{outline}};
  primary: {{primary}};
  on-primary: {{on_primary}};
}

configuration {
  modi: "drun,run";
  show-icons: {{launcher_icons}};
  drun-display-format: "{name}";
  font: "{{font_ui}} {{font_ui_pt}}";
  icon-theme: "{{launcher_icon_theme}}";
}

window {
  location: {{launcher_loc}};
  anchor: {{launcher_loc}};
  y-offset: {{launcher_yoff}}px;
  width: {{launcher_width}}px;
  background-color: @bg;
  border-radius: {{launcher_radius}}px;
  padding: 14px;
}

mainbox { children: [ inputbar, listview ]; spacing: 12px; background-color: transparent; }

inputbar {
  background-color: @surface;
  border-radius: 12px;
  padding: 12px 16px;
  children: [ entry ];
}
entry {
  background-color: transparent;
  text-color: @text;
  placeholder: "{{launcher_placeholder}}";
  placeholder-color: @outline;
}

listview {
  lines: {{launcher_lines}};
  columns: 1;
  fixed-height: false;
  scrollbar: false;
  spacing: 4px;
  background-color: transparent;
}

element {
  padding: 8px 12px;
  border-radius: 12px;
  spacing: 12px;
  background-color: transparent;
  text-color: @text;
}
element-icon { size: 32px; background-color: transparent; }
element-text { background-color: transparent; text-color: inherit; vertical-align: 0.5; }
element selected.normal { background-color: @primary; text-color: @on-primary; }

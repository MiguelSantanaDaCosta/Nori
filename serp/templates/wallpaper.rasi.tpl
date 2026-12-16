/* GERADO pelo serp */
* {
  bg: {{bg}};
  surface: {{surface}};
  surface-hi: {{surface_hi}};
  text: {{text}};
  subtext: {{subtext}};
  outline: {{outline}};
  primary: {{primary}};
  on-primary: {{on_primary}};
}
configuration { font: "{{font_ui}} {{font_ui_pt}}"; show-icons: true; }
window {
  location: center;
  width: 1110px;
  background-color: @bg;
  border: 2px;
  border-color: @surface-hi;
  border-radius: {{launcher_radius}}px;
  padding: 22px;
}
mainbox { children: [ inputbar, message, listview ]; spacing: 14px; background-color: transparent; }
inputbar {
  background-color: @surface;
  border-radius: 16px;
  padding: 14px 20px;
  spacing: 12px;
  children: [ prompt, entry ];
}
prompt { background-color: transparent; text-color: @primary; font: "{{font_ui}} Bold {{font_ui_pt}}"; }
entry { background-color: transparent; text-color: @text; placeholder: "digite para filtrar…"; placeholder-color: @outline; }
message { background-color: transparent; padding: 0px 6px; }
textbox { background-color: transparent; text-color: @subtext; markup: true; }
listview {
  columns: 4;
  lines: 3;
  spacing: 14px;
  fixed-columns: true;
  scrollbar: false;
  cycle: false;
  background-color: transparent;
}
element {
  orientation: vertical;
  padding: 12px;
  border: 2px;
  border-color: transparent;
  border-radius: 24px;
  background-color: @surface;
  text-color: @subtext;
  spacing: 8px;
}
element-icon { size: 200px; background-color: transparent; horizontal-align: 0.5; }
element-text { background-color: transparent; text-color: inherit; horizontal-align: 0.5; vertical-align: 0.5; }
element normal.active { text-color: @primary; border-color: @outline; }
element selected.normal { background-color: @surface-hi; text-color: @text; border-color: @primary; }
element selected.active { background-color: @surface-hi; text-color: @primary; border-color: @primary; }

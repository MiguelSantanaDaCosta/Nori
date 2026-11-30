/* GERADO pelo serp — histórico do clipboard (Super+V) */
* {
  bg: {{bg}};
  surface: {{surface}};
  text: {{text}};
  subtext: {{subtext}};
  outline: {{outline}};
  primary: {{primary}};
  on-primary: {{on_primary}};
}
configuration { font: "{{font_mono}} {{font_ui_pt}}"; show-icons: true; }
window {
  location: center;
  width: 760px;
  background-color: @bg;
  border-radius: {{launcher_radius}}px;
  padding: 14px;
}
mainbox { children: [ message, inputbar, listview ]; spacing: 10px; background-color: transparent; }
message { background-color: transparent; padding: 0 4px; }
textbox { text-color: @subtext; background-color: transparent; }
inputbar { background-color: @surface; border-radius: 12px; padding: 10px 16px; children: [ entry ]; }
entry { background-color: transparent; text-color: @text; placeholder: "Buscar no histórico…"; placeholder-color: @outline; }
listview { lines: 12; scrollbar: false; spacing: 3px; background-color: transparent; }
element { padding: 8px 12px; border-radius: 10px; spacing: 10px; background-color: transparent; text-color: @text; }
element-icon { size: 36px; background-color: transparent; }
element-text { background-color: transparent; text-color: inherit; vertical-align: 0.5; }
element selected.normal { background-color: @primary; text-color: @on-primary; }

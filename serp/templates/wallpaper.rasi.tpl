/* GERADO pelo serp */
* {
  bg: {{bg}};
  surface: {{surface}};
  text: {{text}};
  subtext: {{subtext}};
  outline: {{outline}};
  primary: {{primary}};
  on-primary: {{on_primary}};
}
configuration { font: "{{font_ui}} {{font_ui_pt}}"; show-icons: true; }
window {
  location: center;
  width: 1000px;
  background-color: @bg;
  border-radius: {{launcher_radius}}px;
  padding: 14px;
}
mainbox { children: [ inputbar, listview ]; spacing: 12px; background-color: transparent; }
inputbar { background-color: @surface; border-radius: 12px; padding: 10px 16px; children: [ entry ]; }
entry { background-color: transparent; text-color: @text; placeholder: "Wallpapers..."; placeholder-color: @outline; }
listview { columns: 4; lines: 3; spacing: 10px; fixed-columns: true; scrollbar: false; background-color: transparent; }
element {
  orientation: vertical;
  padding: 8px;
  border-radius: 14px;
  background-color: @surface;
  text-color: @subtext;
  spacing: 6px;
}
element-icon { size: 160px; background-color: transparent; horizontal-align: 0.5; }
element-text { background-color: transparent; text-color: inherit; horizontal-align: 0.5; }
element selected.normal { background-color: @primary; text-color: @on-primary; }

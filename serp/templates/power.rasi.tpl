/* GERADO pelo serp */
* {
  bg: {{bg}};
  surface: {{surface}};
  text: {{text}};
  primary: {{primary}};
  on-primary: {{on_primary}};
}
configuration { font: "{{font_ui}} {{font_ui_pt}}"; }
window {
  location: center;
  width: 320px;
  background-color: @bg;
  border-radius: {{launcher_radius}}px;
  padding: 12px;
}
mainbox { children: [ listview ]; background-color: transparent; }
listview { lines: 4; scrollbar: false; spacing: 4px; background-color: transparent; }
element {
  padding: 12px 16px;
  border-radius: 12px;
  background-color: @surface;
  text-color: @text;
}
element-icon { size: 0px; }
element-text { background-color: transparent; text-color: inherit; vertical-align: 0.5; }
element selected.normal { background-color: @primary; text-color: @on-primary; }

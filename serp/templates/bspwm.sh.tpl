#!/usr/bin/env bash
# GERADO pelo serp — aplicado pelo bspwmrc e a cada `serp apply`.
bspc config border_width          {{border_width}}
bspc config window_gap            {{gap}}
bspc config focus_follows_pointer {{focus_follows_mouse}}
bspc config focused_border_color  "{{primary}}"
bspc config active_border_color   "{{outline}}"
bspc config normal_border_color   "{{surface_hi}}"
bspc config presel_feedback_color "{{tertiary}}"
{{bspc_rules}}{{cursor_cmd}}

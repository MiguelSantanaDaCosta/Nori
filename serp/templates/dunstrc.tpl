# GERADO pelo serp
[global]
{{dunst_sound}}
    monitor = 0
    follow = mouse
    width = ({{dunst_width}}, {{dunst_width}})
    height = (0, 220)
    origin = {{dunst_origin}}
    offset = {{dunst_offset}}
    notification_limit = {{dunst_max}}
    gap_size = 8
    padding = 14
    horizontal_padding = 16
    frame_width = {{n_frame}}
    corner_radius = {{corner_radius}}
    separator_height = 0
    font = {{font_ui}} {{font_ui_pt}}
    markup = full
    format = "{{n_format}}"
    alignment = left
    icon_position = left
    max_icon_size = {{dunst_icon}}
    enable_recursive_icon_lookup = true
    icon_corner_radius = {{n_icon_radius}}
    stack_duplicates = true
    hide_duplicate_count = false
    show_age_threshold = 120
    layer = overlay
    progress_bar = {{dunst_progress}}
    progress_bar_height = 8
    progress_bar_corner_radius = 4
    mouse_left_click = close_current
    mouse_middle_click = close_all
    mouse_right_click = {{dunst_right}}
    timeout = {{dunst_timeout}}

[urgency_low]
    background = "{{n_bg_low}}"
    foreground = "{{subtext}}"
    frame_color = "{{surface_hi}}"
    highlight = "{{outline}}"
    default_icon = "{{n_icon_low}}"

[urgency_normal]
    background = "{{n_bg_normal}}"
    foreground = "{{n_fg_normal}}"
    frame_color = "{{primary}}"
    highlight = "{{primary}}"
    default_icon = "{{n_icon_norm}}"

[urgency_critical]
    background = "{{n_bg_crit}}"
    foreground = "{{on_error_container}}"
    frame_color = "{{error}}"
    highlight = "{{error}}"
    default_icon = "{{n_icon_crit}}"
    timeout = 0

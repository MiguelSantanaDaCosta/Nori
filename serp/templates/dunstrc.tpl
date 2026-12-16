# GERADO pelo serp
[global]
    monitor = 0
    follow = mouse
    width = ({{dunst_width}}, {{dunst_width}})
    height = (0, 220)
    origin = {{dunst_origin}}
    offset = (16, 16)
    notification_limit = {{dunst_max}}
    gap_size = 8
    padding = 14
    horizontal_padding = 16
    frame_width = 2
    corner_radius = {{corner_radius}}
    separator_height = 0
    font = {{font_ui}} {{font_ui_pt}}
    markup = full
    format = "<b>%s</b>\n%b"
    alignment = left
    icon_position = left
    max_icon_size = {{dunst_icon}}
    enable_recursive_icon_lookup = true
    progress_bar = {{dunst_progress}}
    progress_bar_height = 8
    progress_bar_corner_radius = 4
    mouse_left_click = close_current
    mouse_middle_click = close_all
    mouse_right_click = {{dunst_right}}
    timeout = {{dunst_timeout}}

[nori_avatar]
    default_icon = "{{nori_icon}}"

[urgency_low]
    background = "{{surface}}"
    foreground = "{{subtext}}"
    frame_color = "{{surface_hi}}"
    highlight = "{{outline}}"

[urgency_normal]
    background = "{{bg}}"
    foreground = "{{text}}"
    frame_color = "{{primary}}"
    highlight = "{{primary}}"

[urgency_critical]
    background = "{{error_container}}"
    foreground = "{{on_error_container}}"
    frame_color = "{{error}}"
    highlight = "{{error}}"
    timeout = 0

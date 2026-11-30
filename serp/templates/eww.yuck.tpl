;; GERADO pelo serp — não edite; mude em serp/templates/eww.yuck.tpl ou nas configurações.

;; ── dados ────────────────────────────────────────────────────
(deflisten ws  :initial "[]"                    "$HOME/.config/bspwm-serp/eww/scripts/workspaces.sh")
(deflisten vol :initial "{\"v\":0,\"m\":false}" "$HOME/.config/bspwm-serp/eww/scripts/volume.sh")
(defpoll dev :interval "{{dev_interval}}s" :run-while {{run_dev}}
  :initial "{\"git_on\":false,\"git\":\"\",\"git_dirty\":false,\"ct_on\":false,\"ct\":0,\"ct_tip\":\"\",\"ports\":0,\"ports_tip\":\"\",\"vpn_on\":false,\"proxy_on\":false,\"net_tip\":\"\",\"disks\":0,\"disks_tip\":\"\"}"
  `$HOME/.config/bspwm-serp/bin/serp dev bar`)
(defpoll clock :interval "1s" :initial "{\"h\":\"00\",\"m\":\"00\",\"s\":\"00\",\"d\":\"01\",\"mo\":\"Jan\"}"
  `date +'{"h":"{{clock_h}}","m":"%M","s":"%S","d":"%d","mo":"%b"}'`)
(defpoll sys   :interval "5s" :initial "{\"net\":\"off\",\"bt\":false,\"bat\":100,\"chg\":false,\"hasbat\":false}"
  "$HOME/.config/bspwm-serp/eww/scripts/sys.sh")
(defpoll kb    :interval "1s" :initial "BR"
  `setxkbmap -query | awk '/layout/{print toupper($2)}'`)
(defpoll player :interval "2s" :initial "Stopped"
  `playerctl status 2>/dev/null || echo Stopped`)
(defpoll weather :interval "{{weather_interval}}m" :run-while {{run_weather}}
  :initial "{\"icon\":\"󰖐\",\"temp\":\"--\",\"desc\":\"\"}"
  "$HOME/.config/bspwm-serp/bin/serp weather")

(defpoll stats :interval "3s" :run-while {{cv_run_stats}} :initial "{\"cpu\":0,\"ram\":0,\"disk\":0,\"temp\":0}"
  "$HOME/.config/bspwm-serp/eww/scripts/stats.sh")
(defpoll cdate :interval "60s" :initial "" `date +'%A, %d de %B'`)
(defpoll nowplaying :interval "2s" :run-while {{cv_run_media}} :initial ""
  "$HOME/.config/bspwm-serp/eww/scripts/media.sh")

;; ── widgets ──────────────────────────────────────────────────
(defwidget power-btn []
  (eventbox :onclick "$HOME/.config/bspwm-serp/scripts/power.sh" :cursor "pointer"
    (box :class "btn" (label :text "{{ic_power}}"))))

(defwidget workspaces []
  (box :class "ws" :orientation "{{o}}" :space-evenly false :spacing 8
    (for w in ws
      (eventbox :onclick "bspc desktop -f '${w.id}'" :cursor "pointer"
        (box :class "ws-dot ${w.state} {{ws_class}}" {{center_attr}} {{ws_label}})))))

(defwidget media []
  (box :class "media ${player == 'Stopped' ? 'idle' : ''}" :orientation "{{o}}" :space-evenly false :spacing 6
    (eventbox :onclick "playerctl previous" :cursor "pointer" (box :class "btn" (label :text "{{ic_prev}}")))
    (eventbox :onclick "playerctl play-pause" :cursor "pointer"
      (box :class "btn ${player == 'Playing' ? 'accent' : ''}"
        (label :text {player == "Playing" ? "{{ic_pause}}" : "{{ic_play}}"})))
    (eventbox :onclick "playerctl next" :cursor "pointer" (box :class "btn" (label :text "{{ic_next}}")))))

(defwidget clockw []
  (box :class "clock" :orientation "{{o}}" :space-evenly false :spacing 2 {{center_attr}}
    (label :class "h"  :text {clock.h})
    (label :class "m"  :text {clock.m})
    (label :class "s"  :visible {{show_seconds}} :text {clock.s})
    (box :class "sep")
    (label :class "d"  :text {clock.d})
    (label :class "mo" :text {clock.mo})))

(defwidget weatherw []
  (box :class "weather" :orientation "{{o}}" :space-evenly false :spacing 2 {{center_attr}}
    (label :class "wi" :text {weather.icon})
    (label :class "wt" :text {weather.temp})))

(defwidget devtools []
  (box :class "devtools" :orientation "{{o}}" :space-evenly false :spacing 6
    (eventbox :onclick "$HOME/.config/bspwm-serp/bin/serp dev menu git" :cursor "pointer" :visible {dev.git_on && {{show_git}}}
      (box :class "btn dev ${dev.git_dirty ? 'on dirty' : 'on'}" :tooltip {dev.git}
        (box :halign "center" :hexpand true :space-evenly false :spacing 4
          (label :text "{{dev_ic_git}}")
          (label :class "devtxt" :visible {"{{o}}" == "h"} :text {dev.git}))))
    (eventbox :onclick "$HOME/.config/bspwm-serp/bin/serp dev menu containers" :cursor "pointer" :visible {{show_containers}}
      (box :class "btn dev ${dev.ct_on ? 'on' : 'off'}" :tooltip {dev.ct_tip}
        (box :halign "center" :hexpand true :space-evenly false :spacing 4
          (label :text "{{dev_ic_containers}}")
          (label :class "devtxt" :visible {"{{o}}" == "h" && dev.ct > 0} :text {dev.ct}))))
    (eventbox :onclick "$HOME/.config/bspwm-serp/bin/serp dev menu ports" :cursor "pointer" :visible {{show_ports}}
      (box :class "btn dev ${dev.ports > 0 ? 'on' : 'off'}" :tooltip {dev.ports_tip}
        (box :halign "center" :hexpand true :space-evenly false :spacing 4
          (label :text "{{dev_ic_ports}}")
          (label :class "devtxt" :visible {"{{o}}" == "h" && dev.ports > 0} :text {dev.ports}))))
    (eventbox :onclick "$HOME/.config/bspwm-serp/bin/serp dev menu vpn" :cursor "pointer" :visible {{show_vpn}}
      (box :class "btn dev ${dev.vpn_on || dev.proxy_on ? 'on' : 'off'}" :tooltip {dev.net_tip}
        (label :text "{{dev_ic_vpn}}")))
    (eventbox :onclick "$HOME/.config/bspwm-serp/bin/serp dev menu disks" :cursor "pointer" :visible {{show_disks}}
      (box :class "btn dev ${dev.disks > 0 ? 'on' : 'off'}" :tooltip {dev.disks_tip}
        (label :text "{{dev_ic_disks}}")))
    (eventbox :onclick "$HOME/.config/bspwm-serp/bin/serp dev menu resources" :cursor "pointer" :visible {{show_resources}}
      (box :class "btn dev on" :tooltip "CPU, RAM, disco, rede e processos"
        (label :text "{{dev_ic_resources}}")))))

(defwidget status []
  (box :class "status" :orientation "{{o}}" :space-evenly false :spacing 6
    (devtools)
    (box :class "btn kb" :visible {{show_keyboard}} (label :text kb))
    (eventbox :onclick "$HOME/.config/bspwm-serp/scripts/toggle.sh wifi" :cursor "pointer" :visible {{show_network}}
      (box :class "btn ${sys.net == 'off' ? 'off' : 'on net'}"
        (label :text {sys.net == "off" ? "{{ic_wifi_off}}" : "{{ic_wifi}}"})))
    (eventbox :onclick "$HOME/.config/bspwm-serp/scripts/toggle.sh bt" :cursor "pointer" :visible {{show_bluetooth}}
      (box :class "btn ${sys.bt ? 'on bt' : 'off'}"
        (label :text {sys.bt ? "{{ic_bluetooth}}" : "{{ic_bluetooth_off}}"})))
    (eventbox :onclick "pamixer -t"
              :onscroll "pamixer $([ {} = up ] && echo -i || echo -d) 5"
              :cursor "pointer" :visible {{show_volume}}
      (box :class "btn ${vol.m ? 'off' : 'on vol'}"
        (label :text {vol.m ? "{{ic_volume_muted}}" : "{{ic_volume}}"})))
    (box :class "btn ${sys.chg ? 'on bat chg' : (sys.bat <= 20 ? 'low' : 'on bat')}" :visible {sys.hasbat && {{show_battery}}}
      (label :text {sys.chg ? "{{ic_battery_charging}}" : "{{ic_battery}}"}))))

(defwidget bar []
  (box :class "bar {{o}}" :orientation "{{o}}" :space-evenly false {{fill_attr}}
    (box :orientation "{{o}}" :space-evenly false :spacing 14 {{start_attr}}
      (box :visible {{show_power}}      (power-btn))
      (box :visible {{show_workspaces}} (workspaces))
      (box :visible {{show_media}}      (media))
      (box :visible {{show_clock}}      (clockw))
      (box :visible {{show_weather}}    (weatherw)))
    (box :hexpand true :vexpand true)
    (box :orientation "{{o}}" :space-evenly false {{end_attr}}
      (status))))

;; ── janela ───────────────────────────────────────────────────
(defwindow bar
  :monitor 0
  :geometry (geometry :x "{{bar_x}}" :y "{{bar_y}}" :width "{{bar_w}}" :height "{{bar_h}}" :anchor "{{bar_anchor}}")
  :stacking "fg"
  :windowtype "dock"
  :reserve (struts :side "{{bar_side}}" :distance "{{bar_reserve}}px")
  (bar))

;; ── canvas: widgets fixos ATRÁS das janelas ──────────────────
{{stat_def}}

(defwidget cvweather []
  (box :class "cv-weather" :orientation "h" :space-evenly false :spacing 10
    (label :class "cv-wi" :text {weather.icon})
    (label :class "cv-wt" :text "${weather.temp}  ${weather.desc}")))

(defwidget cvroot []
  (box :class "cv-panel" :orientation "v" :space-evenly false :spacing {{cv_gap}} {{cv_align}}
    (box :visible {{cv_clock}} :class "cv-clock" :orientation "v" :space-evenly false
      (label :class "cv-time" :halign "start" :text "${clock.h}:${clock.m}")
      (label :class "cv-date" :halign "start" :text cdate))
    (box :visible {{cv_stats_any}} (statlist))
    (box :visible {{cv_weather}} (cvweather))
    (label :class "cv-media" :halign "start" :limit-width 34 :visible {nowplaying != "" && {{cv_media}}} :text nowplaying)))

(defwindow canvas
  :monitor 0
  :geometry (geometry :x "{{cv_x}}" :y "{{cv_y}}" :width "{{cv_w}}px" :height "{{cv_h}}px" :anchor "{{cv_anchor}}")
  :stacking "bg"
  :windowtype "desktop"
  :focusable false
  (cvroot))

#!/usr/bin/env python3
"""Overlay de captura (estilo Serpantinum) para X11.

Mostra a tela congelada (--image) escurecida; a região escolhida fica clara, com alças para
mover/redimensionar e uma barra de ações. Imprime uma linha em stdout e sai:
    capture|edit|record|qr|ocr  X Y W H  [desk=0|1 mic=0|1]
Sai com código 1 se cancelado (Esc / botão ✕).

Uso: shot_overlay.py --image F.png [--colors palette.json] [--on-release] [--geom "x y w h"]
                     [--video] [--desk 1] [--mic 0] [--can-record] [--can-qr] [--can-ocr] [--can-edit]
"""
import argparse
import json
import os
import sys
import time

_T0 = time.time()

os.environ.setdefault("GDK_SCALE", "1")
import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")
import cairo
from gi.repository import Gdk, GLib, Gtk, Pango, PangoCairo

ap = argparse.ArgumentParser()
ap.add_argument("--image", required=True)
ap.add_argument("--colors", default="")
ap.add_argument("--on-release", action="store_true")
ap.add_argument("--geom", default="")
ap.add_argument("--video", action="store_true")
ap.add_argument("--desk", type=int, default=1)
ap.add_argument("--mic", type=int, default=0)
ap.add_argument("--can-record", action="store_true")
ap.add_argument("--can-qr", action="store_true")
ap.add_argument("--can-ocr", action="store_true")
ap.add_argument("--can-edit", action="store_true")
ap.add_argument("--font", default="JetBrainsMono Nerd Font")
args = ap.parse_args()


def hexrgb(h, fallback):
    try:
        h = h.lstrip("#")
        return tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    except Exception:
        return fallback


pal = {}
try:
    pal = json.load(open(args.colors)).get("colors", {})
except Exception:
    pass
C = {
    "accent": hexrgb(pal.get("primary", ""), (0.54, 0.71, 0.98)),
    "on_accent": hexrgb(pal.get("on_primary", ""), (0.07, 0.07, 0.1)),
    "bar": hexrgb(pal.get("surface", ""), (0.12, 0.12, 0.17)),
    "bar_hi": hexrgb(pal.get("surface_hi", ""), (0.2, 0.2, 0.27)),
    "text": hexrgb(pal.get("text", ""), (0.9, 0.9, 0.95)),
    "sub": hexrgb(pal.get("subtext", ""), (0.7, 0.7, 0.75)),
    "err": hexrgb(pal.get("error", ""), (0.95, 0.55, 0.66)),
}

pix = __import__("gi.repository.GdkPixbuf", fromlist=["GdkPixbuf"]).Pixbuf.new_from_file(args.image)
IW, IH = pix.get_width(), pix.get_height()

# superfícies: original e escurecida (pré-renderizadas, o redesenho fica barato)
bright = cairo.ImageSurface(cairo.FORMAT_RGB24, IW, IH)
cr = cairo.Context(bright)
Gdk.cairo_set_source_pixbuf(cr, pix, 0, 0)
cr.paint()
dim = cairo.ImageSurface(cairo.FORMAT_RGB24, IW, IH)
cr = cairo.Context(dim)
cr.set_source_surface(bright, 0, 0)
cr.paint()
cr.set_source_rgba(0, 0, 0, 0.55)
cr.paint()

HANDLE = 9
PAD = 8
BTN_H = 34


class Btn:
    def __init__(self, key, label, w, primary=False, toggled=None, danger=False):
        self.key, self.label, self.w = key, label, w
        self.primary, self.toggled, self.danger = primary, toggled, danger
        self.rect = (0, 0, 0, 0)


class Overlay(Gtk.Window):
    def __init__(self):
        super().__init__(type=Gtk.WindowType.POPUP)
        self.set_app_paintable(True)
        self.set_decorated(False)
        self.set_default_size(IW, IH)
        self.move(0, 0)
        self.set_accept_focus(True)
        scr = self.get_screen()
        vis = scr.get_rgba_visual()
        if vis:
            self.set_visual(vis)
        self.da = Gtk.DrawingArea()
        self.add(self.da)
        self.da.add_events(
            Gdk.EventMask.BUTTON_PRESS_MASK | Gdk.EventMask.BUTTON_RELEASE_MASK |
            Gdk.EventMask.POINTER_MOTION_MASK | Gdk.EventMask.KEY_PRESS_MASK)
        self.add_events(Gdk.EventMask.KEY_PRESS_MASK)
        self.da.connect("draw", self.on_draw)
        self.da.connect("button-press-event", self.on_press)
        self.da.connect("button-release-event", self.on_release)
        self.da.connect("motion-notify-event", self.on_motion)
        self.connect("key-press-event", self.on_key)
        self.sel = None          # (x, y, w, h)
        self.mode = None         # None | new | move | resize
        self.video = args.video
        self.desk = bool(args.desk)
        self.mic = bool(args.mic)
        self.maxed = False
        self.prev = None
        self.mx = self.my = 0
        self.buttons = []
        self.hover = None
        self.result = None
        if args.geom:
            try:
                x, y, w, h = [int(float(v)) for v in args.geom.split()]
                if w > 8 and h > 8 and x >= 0 and y >= 0 and x + w <= IW and y + h <= IH:
                    self.sel = (x, y, w, h)
            except Exception:
                pass

    # ── geometria ──
    def norm(self, x0, y0, x1, y1):
        x0, x1 = sorted((max(0, min(IW, x0)), max(0, min(IW, x1))))
        y0, y1 = sorted((max(0, min(IH, y0)), max(0, min(IH, y1))))
        return (x0, y0, x1 - x0, y1 - y0)

    def handles(self):
        if not self.sel:
            return {}
        x, y, w, h = self.sel
        xs = {"w": x, "c": x + w / 2, "e": x + w}
        ys = {"n": y, "m": y + h / 2, "s": y + h}
        out = {}
        for yk, yv in ys.items():
            for xk, xv in xs.items():
                if xk == "c" and yk == "m":
                    continue
                out[yk + xk] = (xv, yv)
        return out

    def hit(self, px, py):
        """'new' | 'move' | handle-name"""
        if self.sel:
            for name, (hx, hy) in self.handles().items():
                if abs(px - hx) <= HANDLE and abs(py - hy) <= HANDLE:
                    return name
            x, y, w, h = self.sel
            if x <= px <= x + w and y <= py <= y + h:
                return "move"
        return "new"

    CURSORS = {"nw": "nw-resize", "n": "n-resize", "ne": "ne-resize", "w": "w-resize", "e": "e-resize",
               "sw": "sw-resize", "s": "s-resize", "se": "se-resize", "move": "move", "new": "crosshair"}

    def set_cursor(self, name):
        cur = Gdk.Cursor.new_from_name(self.get_display(), self.CURSORS.get(name, "crosshair"))
        w = self.get_window()
        if w:
            w.set_cursor(cur)

    # ── barra de ações ──
    def build_buttons(self):
        b = []
        if args.can_record:
            b.append(Btn("mode_img", "󰄀  Foto", 78, toggled=not self.video))
            b.append(Btn("mode_vid", "󰕧  Vídeo", 84, toggled=self.video))
        if self.video:
            b.append(Btn("desk", "󰕾" if self.desk else "󰖁", 38, toggled=self.desk))
            b.append(Btn("mic", "󰍬" if self.mic else "󰍭", 38, toggled=self.mic))
            b.append(Btn("record", "󰑊  Gravar", 100, primary=True))
        else:
            b.append(Btn("capture", "󰄀  Capturar", 110, primary=True))
            if args.can_edit:
                b.append(Btn("edit", "󰏫  Editar", 92))
            if args.can_ocr:
                b.append(Btn("ocr", "󰗊  Texto", 92))
            if args.can_qr:
                b.append(Btn("qr", "󰐲  QR", 70))
        b.append(Btn("cancel", "󰅖", 38, danger=True))
        return b

    def layout_bar(self):
        self.buttons = self.build_buttons()
        total = sum(b.w for b in self.buttons) + PAD * (len(self.buttons) + 1) + 4 * (len(self.buttons) - 1)
        bh = BTN_H + PAD * 2
        x, y, w, h = self.sel
        bx = min(max(x + w / 2 - total / 2, 6), IW - total - 6)
        by = y + h + 12
        if by + bh > IH - 6:
            by = y - bh - 12
        if by < 6:
            by = min(y + h - bh - 12, IH - bh - 6)
        self.bar = (bx, by, total, bh)
        cx = bx + PAD
        for btn in self.buttons:
            btn.rect = (cx, by + PAD, btn.w, BTN_H)
            cx += btn.w + 4

    # ── desenho ──
    def text(self, cr, s, x, y, size=11, color=None, bold=False, center_w=None):
        lay = PangoCairo.create_layout(cr)
        lay.set_font_description(Pango.FontDescription(f"{args.font} {'Bold ' if bold else ''}{size}"))
        lay.set_text(s, -1)
        tw, th = lay.get_pixel_size()
        if center_w is not None:
            x = x + (center_w - tw) / 2
        cr.set_source_rgb(*(color or C["text"]))
        cr.move_to(x, y - th / 2)
        PangoCairo.show_layout(cr, lay)
        return tw

    @staticmethod
    def rrect(cr, x, y, w, h, r):
        cr.new_sub_path()
        cr.arc(x + w - r, y + r, r, -1.5708, 0)
        cr.arc(x + w - r, y + h - r, r, 0, 1.5708)
        cr.arc(x + r, y + h - r, r, 1.5708, 3.1416)
        cr.arc(x + r, y + r, r, 3.1416, 4.7124)
        cr.close_path()

    def on_draw(self, _w, cr):
        if os.environ.get("SERP_SHOT_DEBUG") and not getattr(self, "_drawn", False):
            self._drawn = True
            print(f"primeiro desenho em {time.time() - _T0:.3f}s", file=sys.stderr)
        cr.set_source_surface(dim, 0, 0)
        cr.paint()
        if not self.sel or self.sel[2] < 1 or self.sel[3] < 1:
            msg = "Arraste para selecionar a região  ·  duplo clique = tela toda  ·  Esc cancela"
            lay = PangoCairo.create_layout(cr)
            lay.set_font_description(Pango.FontDescription(f"{args.font} 12"))
            lay.set_text(msg, -1)
            tw, th = lay.get_pixel_size()
            px, py = IW / 2 - tw / 2 - 18, 40
            self.rrect(cr, px, py, tw + 36, th + 20, 14)
            cr.set_source_rgba(*C["bar"], 0.92)
            cr.fill()
            self.text(cr, msg, px + 18, py + 10 + th / 2, 12)
            return False
        x, y, w, h = self.sel
        cr.save()
        cr.rectangle(x, y, w, h)
        cr.clip()
        cr.set_source_surface(bright, 0, 0)
        cr.paint()
        cr.restore()
        cr.set_source_rgb(*C["accent"])
        cr.set_line_width(2)
        cr.rectangle(x + 1, y + 1, w - 2, h - 2)
        cr.stroke()
        # alças
        if self.mode != "new":
            for hx, hy in self.handles().values():
                cr.rectangle(hx - 4, hy - 4, 8, 8)
                cr.set_source_rgb(*C["accent"])
                cr.fill_preserve()
                cr.set_source_rgb(*C["on_accent"])
                cr.set_line_width(1)
                cr.stroke()
        # tamanho
        label = f"{int(w)} × {int(h)}"
        lay = PangoCairo.create_layout(cr)
        lay.set_font_description(Pango.FontDescription(f"{args.font} 10"))
        lay.set_text(label, -1)
        tw, th = lay.get_pixel_size()
        ly = y - th - 12 if y > th + 18 else y + 6
        self.rrect(cr, x, ly, tw + 14, th + 6, 6)
        cr.set_source_rgba(*C["bar"], 0.92)
        cr.fill()
        self.text(cr, label, x + 7, ly + 3 + th / 2, 10)
        # barra de ações
        if self.mode is None or self.mode == "move":
            self.layout_bar()
            bx, by, bw, bh = self.bar
            self.rrect(cr, bx, by, bw, bh, 14)
            cr.set_source_rgba(*C["bar"], 0.96)
            cr.fill()
            for btn in self.buttons:
                rx, ry, rw, rh = btn.rect
                hov = self.hover == btn.key
                self.rrect(cr, rx, ry, rw, rh, 10)
                if btn.primary:
                    cr.set_source_rgb(*C["accent"])
                elif btn.toggled:
                    cr.set_source_rgba(*C["accent"], 0.35)
                elif btn.danger and hov:
                    cr.set_source_rgba(*C["err"], 0.4)
                elif hov:
                    cr.set_source_rgb(*C["bar_hi"])
                else:
                    cr.set_source_rgba(*C["bar_hi"], 0.0)
                cr.fill()
                col = C["on_accent"] if btn.primary else (C["err"] if btn.danger else C["text"])
                self.text(cr, btn.label, rx, ry + rh / 2, 11, col, bold=btn.primary, center_w=rw)
        return False

    # ── eventos ──
    def finish(self, action):
        if action == "cancel":
            self.result = None
        else:
            x, y, w, h = [int(round(v)) for v in self.sel]
            extra = f" desk={int(self.desk)} mic={int(self.mic)}" if action == "record" else ""
            self.result = f"{action} {x} {y} {w} {h}{extra}"
        Gtk.main_quit()

    def button_at(self, px, py):
        if self.sel and self.mode is None:
            for b in self.buttons:
                x, y, w, h = b.rect
                if x <= px <= x + w and y <= py <= y + h:
                    return b.key
        return None

    def on_press(self, _w, e):
        px, py = e.x, e.y
        if e.button == 3:
            self.sel, self.mode, self.maxed = None, None, False
            self.da.queue_draw()
            return True
        if e.button != 1:
            return False
        k = self.button_at(px, py)
        if k:
            self.click(k)
            return True
        if e.type == Gdk.EventType.DOUBLE_BUTTON_PRESS and self.hit(px, py) in ("move", "new"):
            self.toggle_max()
            return True
        if e.type != Gdk.EventType.BUTTON_PRESS:
            return True
        h = self.hit(px, py)
        self.anchor = (px, py)
        self.orig = self.sel
        if h == "new":
            self.mode = "new"
            self.sel = None            # só existe depois de arrastar (senão o 2º clique do duplo cai numa alça)
            self.start = (px, py)
        elif h == "move":
            self.mode = "move"
        else:
            self.mode = "resize"
            self.handle = h
        return True

    def on_motion(self, _w, e):
        px, py = e.x, e.y
        if self.mode is None:
            self.set_cursor(self.hit(px, py))
            k = self.button_at(px, py)
            if k != self.hover:
                self.hover = k
                self.da.queue_draw()
            if k:
                self.set_cursor("new")
                self.get_window().set_cursor(Gdk.Cursor.new_from_name(self.get_display(), "pointer"))
            return True
        self.maxed = False        # arrastando de verdade: deixa de ser "tela toda"
        if self.mode == "new":
            if abs(px - self.start[0]) < 3 and abs(py - self.start[1]) < 3 and not self.sel:
                return True
            self.sel = self.norm(self.start[0], self.start[1], px, py)
        elif self.mode == "move":
            ox, oy, w, h = self.orig
            nx = max(0, min(IW - w, ox + px - self.anchor[0]))
            ny = max(0, min(IH - h, oy + py - self.anchor[1]))
            self.sel = (nx, ny, w, h)
        elif self.mode == "resize":
            x, y, w, h = self.orig
            l, t, r, b = x, y, x + w, y + h
            hn = self.handle
            if "w" in hn: l = px
            if "e" in hn: r = px
            if "n" in hn: t = py
            if "s" in hn: b = py
            self.sel = self.norm(l, t, r, b)
        self.da.queue_draw()
        return True

    def on_release(self, _w, e):
        if self.mode is None:
            return True
        was = self.mode
        self.mode = None
        if self.sel and (self.sel[2] < 4 or self.sel[3] < 4):
            self.sel = None
        elif was == "new" and args.on_release and self.sel:
            self.finish("record" if self.video else "capture")
            return True
        self.da.queue_draw()
        return True

    def toggle_max(self):
        if self.maxed and self.prev:
            self.sel, self.maxed = self.prev, False
        else:
            self.prev, self.sel, self.maxed = self.sel, (0, 0, IW, IH), True
        self.mode = None
        self.da.queue_draw()

    def click(self, k):
        if k == "mode_img":
            self.video = False
        elif k == "mode_vid":
            self.video = True
        elif k == "desk":
            self.desk = not self.desk
        elif k == "mic":
            self.mic = not self.mic
        else:
            self.finish(k)
            return
        self.da.queue_draw()

    def on_key(self, _w, e):
        name = Gdk.keyval_name(e.keyval)
        step = 10 if e.state & Gdk.ModifierType.SHIFT_MASK else 1
        if name == "Escape":
            self.finish("cancel")
        elif name in ("Return", "KP_Enter") and self.sel:
            self.finish("record" if self.video else "capture")
        elif name in ("e", "E") and self.sel and args.can_edit and not self.video:
            self.finish("edit")
        elif name in ("t", "T") and self.sel and args.can_ocr and not self.video:
            self.finish("ocr")
        elif name in ("a", "A") and e.state & Gdk.ModifierType.CONTROL_MASK:
            self.sel, self.maxed = (0, 0, IW, IH), True
            self.da.queue_draw()
        elif name in ("Left", "Right", "Up", "Down") and self.sel:
            x, y, w, h = self.sel
            dx = {"Left": -step, "Right": step}.get(name, 0)
            dy = {"Up": -step, "Down": step}.get(name, 0)
            self.sel = (max(0, min(IW - w, x + dx)), max(0, min(IH - h, y + dy)), w, h)
            self.da.queue_draw()
        return True


def grab(win):
    seat = Gdk.Display.get_default().get_default_seat()
    gw = win.get_window()
    for _ in range(40):
        st = seat.grab(gw, Gdk.SeatCapabilities.ALL, True, Gdk.Cursor.new_from_name(win.get_display(), "crosshair"), None, None)
        if st == Gdk.GrabStatus.SUCCESS:
            return False
        GLib.usleep(25000)
    return False


win = Overlay()
win.show_all()
GLib.idle_add(lambda: grab(win))
Gtk.main()
if win.result:
    print(win.result)
    sys.exit(0)
sys.exit(1)

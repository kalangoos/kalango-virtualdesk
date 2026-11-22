"""The parts every Kalango VirtualDesk screen shares: the desktop around the window (copied from the Kalango Audio
frames so the three apps sit on the same desktop), the main window's rail and bar, and small building blocks."""
import json
import os

from fclib import C, SYM, _id, children, cmd, f, find, frame, icon, image, inst, paint, set_texts, text, bind

PAGE = int(os.environ.get("VD_PAGE", "193340"))
HERE = os.path.dirname(os.path.abspath(__file__))
# the KalangoOS repository sits next to this one; FigCraft only reads and writes under it
SDRUSTOS = os.environ.get("SDRUSTOS_DIR", os.path.normpath(os.path.join(HERE, "../../../SDRustOS")))
ROOT = SDRUSTOS + "/target/design/virtualdesk"
IMG = ROOT + "/img"
DESKTOP_DARK = 150704  # "Kalango Audio · Sessões (início)": wallpaper, top bar, dock
DESKTOP_LIGHT = 180224
IDS_FILE = os.path.join(os.path.dirname(__file__), "frames.json")


def save_id(key, nid):
    d = json.load(open(IDS_FILE)) if os.path.exists(IDS_FILE) else {}
    d[key] = nid
    json.dump(d, open(IDS_FILE, "w"), indent=1, ensure_ascii=False)


def remove(title):
    """Deletes a screen (and its label) built before, by title, to build it again."""
    d = f.tool("inspect_document", {"depth": 1})
    pg = [p for p in d["pages"] if p["id"] == PAGE][0]
    ids = [c["id"] for c in pg.get("children", []) if c["name"] == title]
    if ids:
        cmd("edit.delete", {"ids": ids})


def desktop(x, y, title, light=False):
    """A 1920×1080 desktop (wallpaper, top bar, dock with our icon) with an empty window; returns (frame, window)."""
    remove(title)
    r = cmd("edit.duplicate", {"ids": [DESKTOP_LIGHT if light else DESKTOP_DARK], "map": True})
    new, m = r["ids"][0], r["map"]
    cmd("node.reparent", {"ids": [new], "parent": PAGE})
    cmd("node.set", {"ids": [new], "x": x, "y": y, "name": title})
    src = DESKTOP_LIGHT if light else DESKTOP_DARK
    kids = children(src, 1)["children"]
    win = dock_icon = None
    for k in kids:
        if k["name"].startswith("Janela"):
            win = m[str(k["id"])]
        if k["name"].startswith("dock ·"):
            dock_icon = m[str(k["id"])]
    for c in children(win, 1).get("children", []):
        cmd("edit.delete", {"ids": [c["id"]]})
    cmd("node.set", {"ids": [win], "name": "Janela · Kalango VirtualDesk", "cornerRadius": 8})
    paint(win, "bg")
    paint(win, "border", 1.0, "strokes")
    cmd("node.set", {"ids": [win], "strokeWeight": 1, "strokeAlign": "inside"})
    if dock_icon:
        cmd("node.set", {"ids": [dock_icon], "fills": [], "name": "dock · Kalango VirtualDesk"})
        cmd("image.place", {"path": IMG + "/icone-256.png", "target": dock_icon, "mode": "fit"})
    label = text(PAGE, x, y - 70, title, 40, 600, name=title)
    _ = label
    return new, win


RAIL = [("maquinas", "display", "Máquinas"), ("sistemas", "download", "Sistemas para baixar"),
        ("apps", "apps", "Apps das máquinas"), ("desempenho", "cpu", "Desempenho"), ("ajustes", "gear", "Ajustes")]


def chrome(win, active="maquinas", w=1500, h=910, search=True):
    """The main window's rail (Item do trilho instances) and bar (title, Buscar ou pedir, menu, window controls).
    Returns the content frame (below the bar, right of the rail)."""
    rail = frame(win, 0, 0, 64, h, "Trilho", fill="base", stroke="border", sides=[0, 1, 0, 0], clip=True)
    cmd("node.set", {"ids": [rail], "strokeRightWeight": 1})
    logo = frame(rail, 14, 12, 36, 36, "app/Kalango VirtualDesk")
    cmd("image.place", {"path": IMG + "/icone-256.png", "target": logo, "mode": "fit"})
    frame(rail, 18, 52, 28, 1, "div", fill="border")
    for i, (key, glyph, tip) in enumerate(RAIL):
        it = inst("rail_sel" if key == active else "rail", rail, 10, 57 + 44 * i, name=tip)
        nested = [c["id"] for c in children(it, 1)["children"] if c["type"] == "INSTANCE"]
        if nested:
            cmd("instance.swap", {"ids": nested, "component": SYM[glyph]})
    bar = frame(win, 64, 0, w - 64, 48, "Barra de ferramentas")
    text(bar, 12, 16, "Kalango VirtualDesk", 13, 600)
    if search:
        s = inst("ask_medium", bar, w - 64 - 12 - 64 - 10 - 30 - 10 - 340, 8, {"Texto": "Buscar ou pedir: “crie uma máquina com…”"}, w=340)
        _ = s
    menu = frame(bar, w - 64 - 12 - 64 - 10 - 30, 9, 30, 30, "menu", radius=4)
    icon(menu, "menu", 3, 3, "muted")
    inst("window_controls", bar, w - 64 - 12 - 64, 16)
    frame(win, 64, 48, w - 64, 1, "linha", fill="border")
    content = frame(win, 64, 49, w - 64, h - 49, "Conteúdo")
    return content


def caps(parent, x, y, s, color="dim"):
    return text(parent, x, y, s.upper(), 10, 600, color, spacing=1)


def chip(parent, x, y, s, color="accent", alpha=0.16, w=None):
    """A small status chip (radius 4, tinted fill, text in the colour)."""
    est = int(len(s) * 6.2 + 14)
    c = frame(parent, x, y, w or est, 20, f"chip · {s}", fill=color, alpha=alpha, radius=4)
    text(c, 7, 3, s, 11, 500, color if color not in ("muted", "text2", "dim") else "text2")
    return c


def dot(parent, x, y, color, size=8):
    d = frame(parent, x, y, size, size, "ponto", fill=color, radius=99)
    return d


def button(parent, x, y, label, kind="secondary", w=None):
    return inst({"primary": "btn_primary", "secondary": "btn_secondary", "flat": "btn_flat", "danger": "btn_danger"}[kind], parent, x, y, {"Rótulo": label}, w=w)


def icon_button(parent, x, y, glyph, color="text", fill="control", size=30, alpha=1.0, name=None):
    b = frame(parent, x, y, size, size, name or f"botão · {glyph}", fill=fill, alpha=alpha, radius=4)
    icon(b, glyph, (size - 24) / 2, (size - 24) / 2, color)
    return b


def tool_button(parent, x, y, glyph, label, color="text", fill=None, alpha=1.0, chevron=False, w=None):
    """A toolbar button: glyph + label (+ chevron) on a 30 px control."""
    width = w or int(16 + 18 + 6 + len(label) * 6.6 + (18 if chevron else 0) + 10)
    b = frame(parent, x, y, width, 30, f"ferramenta · {label}", fill=fill, alpha=alpha, radius=4)
    icon(b, glyph, 3, 3, color)
    text(b, 30, 8, label, 12, 500, color)
    if chevron:
        icon(b, "chevdown", width - 24, 3, "muted")
    return b, width


def thumb(parent, x, y, w, h, kind, name="miniatura"):
    """A machine's screen: a picture of what the guest shows (its pixels do not follow our theme)."""
    t = frame(parent, x, y, w, h, name, fill="sunken", radius=4)
    img = frame(t, 0, 0, w, h, "tela")
    cmd("image.place", {"path": f"{IMG}/{kind}.png", "target": img, "mode": "fill"})
    return t


def annotate(nid, note):
    cmd("annotation.add", {"id": nid, "text": note})


def export(nid, name):
    os.makedirs(ROOT, exist_ok=True)
    return cmd("file.export", {"ids": [nid], "format": "png", "scale": 1, "path": f"{ROOT}/{name}.png"})


def light_copy(nid, x, y, title):
    """A light copy of a dark screen: the Claro mode of the colour variables on the copy, and the light wallpaper."""
    r = cmd("edit.duplicate", {"ids": [nid]})
    new = r["ids"][0]
    cmd("node.set", {"ids": [new], "x": x, "y": y, "name": title})
    cmd("variable.setMode", {"ids": [new], "collection": "KalangoOS · Cores", "mode": "Claro"})
    lf = children(DESKTOP_LIGHT, 0).get("fills")
    if lf:
        cmd("node.set", {"ids": [new], "fills": lf})
    text(PAGE, x, y - 70, title, 40, 600, name=title)
    return new


LOGOS = json.load(open(os.path.join(HERE, "logos.json")))


def logo(parent, os_id, x, y, size, radius=None):
    """A system's mark (Simple Icons, CC0; the marks belong to their owners) on a neutral light tile (cor/knob with a
    cor/border line), so its brand colour reads in both themes. KalangoOS uses its own symbol, and so does any
    system without a mark (unknown, an imported disk)."""
    r = radius if radius is not None else (6 if size >= 40 else 4)
    if os_id not in LOGOS:
        # a system without a mark of its own (unknown, imported disk) shows the KalangoOS symbol
        os_id = "kalangoos"
    t = frame(parent, x, y, size, size, f"sistema · {os_id}", fill="knob", radius=r, stroke="border")
    inner = round(size * (0.78 if os_id == "kalangoos" else 0.6))
    off = (size - inner) / 2
    # the same picture the app draws (rendered by GDK from the CC0 SVG: kalango-virtualdesk --logo-png)
    img = frame(t, off, off, inner, inner, os_id)
    src = IMG + ("/kalangoos.png" if os_id == "kalangoos" else f"/logos/{os_id}.png")
    cmd("image.place", {"path": src, "target": img, "mode": "fit"})
    return t


WHEN = {"agora": ("na hora", "teal"), "religar": ("ao religar", "gold"), "nao": ("indisponível", "muted")}


def when_chip(parent, x, y, kind, extra=""):
    """How a setting takes effect: 'na hora' (live), 'ao religar' (next boot) or 'indisponível' (with the reason)."""
    t, col = WHEN[kind]
    return chip(parent, x, y, t + (f" · {extra}" if extra else ""), col, 0.16 if col != "muted" else 0.08)


# the settings' side list as the app has it (src/gui/settings.rs SECTIONS), Tela included
APP_SECTIONS = [("info", "Geral"), ("cpu", "Processador e memória"), ("disk", "Discos"), ("display", "Tela"), ("layers", "Vídeo e GPU"),
                ("power", "Inicialização"), ("network", "Rede"), ("usb", "USB"), ("folder", "Pastas compartilhadas"),
                ("clip", "Área de transferência"), ("volume", "Som e câmera"), ("snapshot", "Snapshots")]


def app_side(screen, active):
    """Replaces a settings screen's side list ("Seções") by the app's sections, with `active` selected."""
    def find_side(n):
        for c in n.get("children", []):
            if c.get("name") == "Seções":
                return c, n
            r = find_side(c)
            if r:
                return r
        return None
    old, parent = find_side(children(screen, 6))
    x, y = old["x"], old["y"]
    cmd("edit.delete", {"ids": [old["id"]]})
    S = frame(parent["id"], x, y, 260, 12 * 42, "Seções")
    for i, (g, lab) in enumerate(APP_SECTIONS):
        it = inst("side_item_sel" if lab == active else "side_item", S, 0, i * 42, {"Rótulo": lab}, w=260)
        cmd("component.detach", {"ids": [it]})
        for v in children(it, 1)["children"]:
            if v["type"] == "VECTOR":
                cmd("edit.delete", {"ids": [v["id"]]})
        ic = icon(it, g, 6, 7, "text" if lab == active else "muted")
        cmd("node.reparent", {"ids": [ic], "parent": it, "index": 0})
    return S


# the settings' group and row (as s05_ajustes.py draws them), for the screens built from copies
def settings_group(c, x, y, w, h, title):
    g = frame(c, x, y, w, h, f"Grupo · {title}", fill="surface", radius=6, stroke="border")
    caps(g, 16, 14, title)
    return g


def settings_row(g, y, w, a, b=None, ctl=None, value=None, sep=True, glyph=None, when=None, why=""):
    tx = 16
    if glyph:
        icon(g, glyph, 12, y + (8 if b else 2), "muted")
        tx = 44
    tt = text(g, tx, y + 2, a, 13, 500)
    if when:
        tw0 = children(tt, 0)["width"]
        when_chip(g, tx + tw0 + 8, y + 1, when, why)
    if b:
        text(g, tx, y + 21, b, 11, 400, "muted")
    if ctl == "on" or ctl == "off":
        inst("switch_on" if ctl == "on" else "switch_off", g, w - 16 - 40, y + (8 if b else 0))
    elif ctl == "select":
        s = inst("select", g, w - 16 - 240, y + (4 if b else -6), {"Valor": value})
        _ = s
    elif ctl == "value":
        t = text(g, 0, y + (10 if b else 2), value, 12, 500, "text2")
        tw = children(t, 0)["width"]
        cmd("node.set", {"ids": [t], "x": w - 16 - tw})
    elif ctl and ctl.startswith("btn:"):
        bb = button(g, 0, y + (4 if b else -6), ctl[4:], "secondary")
        bw = children(bb, 0)["width"]
        cmd("node.set", {"ids": [bb], "x": w - 16 - bw})
    if sep:
        frame(g, 16, y + (52 if b else 34), w - 32, 1, "linha", fill="border")



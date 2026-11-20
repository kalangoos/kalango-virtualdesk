"""Helpers to draw Kalango VirtualDesk screens in the open FigCraft app (the KalangoOS Design System file).

Everything is drawn with the Design System's variables (colour tokens) and component instances (buttons,
switches, selectors, rail items, window controls…). Run with the app open as
`figcraft --control 47800 --automation-read-root <SDRustOS> --automation-write-root <SDRustOS>`.
"""
import os
import sys

# the small MCP client for the open app (fc.py, class FC); FC_CLIENT_DIR points at its folder
sys.path.insert(0, os.environ.get("FC_CLIENT_DIR", os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../SDRustOS-worktrees/figcraft"))))
from fc import FC  # noqa: E402

f = FC()

# dark values of the tokens (KalangoOS · Cores, mode Escuro); bound as variables, the value is only the fallback
TOK = {
    "accent": "#A5A1E2", "accent_fg": "#1C1D24", "accent_text": "#A5A1E2", "base": "#121317", "bg": "#16171B",
    "blue": "#7CC3DF", "border": "#26272F", "control": "#24252D", "control2": "#202027", "coral": "#EFA2A6",
    "cream": "#F1DDB0", "dim": "#7A7B88", "divider": "#2E2F3A", "field": "#1A1B21", "gold": "#E5C98C",
    "muted": "#8E8F99", "panel": "#101114", "purple": "#C7A7DC", "raised": "#2A2B35", "realce": "#FFFFFF",
    "red": "#E06C75", "scrim": "#0B0C10", "sunken": "#18191E", "surface": "#1C1D23", "surface2": "#22232B",
    "teal": "#8ED2C3", "text": "#E2E2E6", "text2": "#B9BAC4", "tile": "#3B3E4D", "knob": "#DCD3D3", "knob_borda": "#C9C0C0", "pink": "#F2A9A9",
}

# Design System components (page "03 · Componentes" and "02 · Ícones")
C = {
    "btn_primary": 905, "btn_secondary": 907, "btn_flat": 909, "btn_danger": 911, "icon_button": 914,
    "switch_off": 924, "switch_on": 926, "slider": 936, "search": 974, "list_row_arrow": 977, "list_row_switch": 983,
    "list_row_value": 989, "side_item": 996, "side_item_sel": 999, "window_controls": 1012, "title_bar": 1019,
    "context_menu": 1150, "tooltip": 1163, "ask_medium": 21593, "ask_compact": 21587, "filter_on": 21614,
    "filter_off": 21616, "tab_on": 21626, "tab_off": 21629, "rail": 21649, "rail_sel": 21652, "check_off": 38244,
    "check_on": 38247, "radio_off": 38259, "radio_on": 38263, "segmented": 38268, "field": 38299, "field_focus": 38306,
    "field_error": 38315, "select": 38330, "select_open": 38335, "progress25": 38360, "progress60": 38366,
    "progress100": 38372, "notice_info": 38379, "notice_ok": 38384, "notice_warn": 38389, "notice_error": 38394,
    "toast": 38400, "dialog": 38408, "badge_num": 38435, "badge_dot": 38437, "badge_text": 38438, "key_ctrl": 38441,
    "rich_tip": 38443, "steps": 38454, "top_bar": 722, "dock_bottom": 820,
}
SYM = {
    n: i for n, i in [
        ("wifi", 475), ("bt", 479), ("plane", 483), ("volume", 487), ("battery", 491), ("power", 495), ("search", 499),
        ("grid", 503), ("chev", 507), ("chevdown", 511), ("back", 515), ("close", 519), ("min", 523), ("max", 527),
        ("menu", 531), ("dots", 535), ("folder", 539), ("file", 543), ("home", 547), ("clock", 551), ("gear", 555),
        ("moon", 559), ("bell", 563), ("lock", 571), ("user", 575), ("display", 579), ("palette", 583), ("info", 587),
        ("network", 591), ("keyboard", 595), ("mouse", 599), ("plus", 603), ("star", 607), ("trash", 611),
        ("download", 615), ("image", 619), ("music", 623), ("video", 627), ("doc", 631), ("terminal", 635),
        ("sun", 639), ("headphones", 647), ("prev", 651), ("next", 655), ("play", 659), ("pause", 663),
        ("camera", 667), ("list", 675), ("share", 679), ("eye", 683), ("check", 687), ("printer", 691),
        ("region", 695), ("apps", 699), ("spark", 21521), ("stop", 21525), ("mic", 21529), ("clip", 21533),
        ("shield", 21537), ("alert", 21541), ("cpu", 21545), ("code", 21549), ("send", 21553), ("ring", 21557),
        ("bolt", 21561), ("brain", 21565), ("sliders", 21569),
    ]
}
# glyphs the library does not have yet, drawn in the same 1.5 px stroke on a 24 px box (our own drawings)
EXTRA = {
    "usb": "M12 4 L12 18 M12 4 L10 6.5 M12 4 L14 6.5 M12 13 L8 10.5 L8 8.5 M12 15 L16 12.5 L16 10.5 M10.5 18 L13.5 18 L13.5 20 L10.5 20 Z",
    "disk": "M5 6 L19 6 L19 18 L5 18 Z M5 14 L19 14 M15.5 16 L16 16",
    "branch": "M7 5 L7 19 M17 5 L17 9 C17 12 7 11 7 15",
    "copy": "M9 9 L19 9 L19 19 L9 19 Z M5 15 L5 5 L15 5",
    "fullscreen": "M5 9 L5 5 L9 5 M15 5 L19 5 L19 9 M19 15 L19 19 L15 19 M9 19 L5 19 L5 15",
    "restart": "M18 12 C18 15.3 15.3 18 12 18 C8.7 18 6 15.3 6 12 C6 8.7 8.7 6 12 6 L15 6 M13 3.5 L15.5 6 L13 8.5",
    "snapshot": "M5 8 L8 8 L9.5 6 L14.5 6 L16 8 L19 8 L19 18 L5 18 Z M12 10 C13.7 10 15 11.3 15 13 C15 14.7 13.7 16 12 16 C10.3 16 9 14.7 9 13 C9 11.3 10.3 10 12 10 Z",
    "memory": "M4 8 L20 8 L20 16 L4 16 Z M7 16 L7 18 M10 16 L10 18 M14 16 L14 18 M17 16 L17 18 M7.5 11 L9.5 11 L9.5 13 L7.5 13 Z M14.5 11 L16.5 11 L16.5 13 L14.5 13 Z",
    "window": "M4 6 L20 6 L20 18 L4 18 Z M4 9 L20 9",
    "layers": "M12 5 L20 9 L12 13 L4 9 Z M4 13 L12 17 L20 13",
    "disc": "M12 4 C16.4 4 20 7.6 20 12 C20 16.4 16.4 20 12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 Z M12 10.5 C12.8 10.5 13.5 11.2 13.5 12 C13.5 12.8 12.8 13.5 12 13.5 C11.2 13.5 10.5 12.8 10.5 12 C10.5 11.2 11.2 10.5 12 10.5 Z",
    "upload": "M12 16 L12 5 M8 9 L12 5 L16 9 M5 15 L5 19 L19 19 L19 15",
    "dockpin": "M5 15 L19 15 L19 19 L5 19 Z M9 12 L9 8 M15 12 L15 8 M8 5 L16 5",
}

CORES = "KalangoOS · Cores"


def _id(r):
    if isinstance(r, dict):
        if "id" in r:
            return r["id"]
        if "ids" in r:
            return r["ids"][0]
    if isinstance(r, list) and r and isinstance(r[0], dict):
        return _id(r[0])
    raise RuntimeError(f"no id in {r}")


def cmd(c, p=None, ids=None):
    return f.cmd(c, p or {}, ids)


def bind(nid, field, token):
    cmd("variable.bind", {"ids": [nid], "field": field, "variable": f"cor/{token}"})


def paint(nid, token, alpha=1.0, field="fills"):
    """A solid paint in a token colour (alpha kept as paint opacity, as the notes say), bound to the variable."""
    cmd("node.set", {"ids": [nid], field: [{"type": "solid", "color": TOK[token], "opacity": alpha}]})
    bind(nid, f"{field}/0/color", token)


def frame(parent, x, y, w, h, name, fill=None, alpha=1.0, radius=0, stroke=None, stroke_alpha=1.0, sw=1, clip=True, sides=None):
    props = {"clip": clip}
    if radius:
        props["cornerRadius"] = radius
    nid = _id(cmd("node.create", {"type": "frame", "x": x, "y": y, "width": w, "height": h, "parent": parent, "name": name, "props": props, "select": False}))
    if fill:
        paint(nid, fill, alpha)
    else:
        cmd("node.set", {"ids": [nid], "fills": []})
    if stroke:
        paint(nid, stroke, stroke_alpha, "strokes")
        p = {"ids": [nid], "strokeWeight": sw, "strokeAlign": "inside"}
        if sides:
            p["strokeSides"] = sides
        cmd("node.set", p)
    return nid


WEIGHT = {400: "Regular", 500: "Medium", 600: "SemiBold", 700: "Bold"}


def text(parent, x, y, s, size=13, weight=400, color="text", name=None, width=None, align=None, mono=False, alpha=1.0, spacing=None, caps=False):
    props = {"fontFamily": "JetBrains Mono" if mono else "Inter", "fontStyle": WEIGHT[weight], "fontSize": size}
    if width:
        props["width"] = width
        props["textAutoResize"] = "height"
    if align:
        props["textAlign"] = align
    if spacing is not None:
        props["letterSpacing"] = spacing
    p = {"text": s, "x": x, "y": y, "parent": parent, "name": name or s[:40], "props": props, "select": False}
    if width:
        p["width"] = width
    nid = _id(cmd("text.create", p))
    paint(nid, color, alpha)
    return nid


def inst(comp, parent, x, y, texts=None, w=None, h=None, name=None):
    nid = _id(cmd("instance.create", {"component": C.get(comp, comp), "x": x, "y": y, "parent": parent}))
    if texts:
        set_texts(nid, texts)
    p = {"ids": [nid]}
    if w:
        p["width"] = w
    if h:
        p["height"] = h
    if name:
        p["name"] = name
    if len(p) > 1:
        cmd("node.set", p)
    return nid


def children(nid, depth=6):
    return f.tool("get_node", {"id": nid, "depth": depth})


def find(nid, name, depth=6, kind=None):
    """Ids of descendants named `name` (of type `kind` when given)."""
    out = []

    def walk(n):
        for c in n.get("children", []):
            if c.get("name") == name and (kind is None or c.get("type") == kind):
                out.append(c["id"])
            walk(c)

    walk(children(nid, depth))
    return out


def set_texts(nid, texts):
    for layer, chars in texts.items():
        for t in find(nid, layer, kind="TEXT"):
            cmd("node.set", {"ids": [t], "characters": chars})


def icon(parent, glyph, x, y, color="text", alpha=1.0):
    """A system glyph (24 px box, 1.5 px stroke) in a token colour: an instance of sym/<glyph>, detached so it
    can take the colour; our extra glyphs are drawn with the same stroke."""
    if glyph in EXTRA:
        box = frame(parent, x, y, 24, 24, f"ic/{glyph}")
        v = _id(cmd("node.create", {"type": "vector", "parent": box, "path": EXTRA[glyph], "name": f"icon/{glyph}", "select": False}))
        cmd("node.set", {"ids": [v], "fills": [], "strokeWeight": 1.5, "strokeCap": "round", "strokeJoin": "round"})
        paint(v, color, alpha, "strokes")
        # the vector sits at its own bounding box: put it where the path says on the 24 px grid
        xs = [float(t) for t in EXTRA[glyph].replace("M", " ").replace("L", " ").replace("C", " ").replace("Z", " ").split()]
        cmd("node.set", {"ids": [v], "x": min(xs[0::2]), "y": min(xs[1::2])})
    else:
        box = _id(cmd("instance.create", {"component": SYM[glyph], "x": x, "y": y, "parent": parent}))
        cmd("component.detach", {"ids": [box]})
        for c in children(box, 2).get("children", []):
            if c.get("strokes"):
                paint(c["id"], color, alpha, "strokes")
            if c.get("fills") and c.get("type") == "VECTOR":
                cmd("node.set", {"ids": [c["id"]], "fills": []})
        cmd("node.set", {"ids": [box], "name": f"ic/{glyph}"})
    return box


def annotate(nid, note):
    cmd("annotation.add", {"id": nid, "text": note})


def image(parent, path, x, y, w, h, name="Imagem", mode="fill"):
    return _id(cmd("image.place", {"path": path, "x": x, "y": y, "width": w, "height": h, "parent": parent, "name": name, "mode": mode}))

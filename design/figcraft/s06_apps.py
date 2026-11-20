"""10 · Apps das máquinas na dock."""
import sys

from common import *  # noqa: F403

X, Y = int(sys.argv[1]), int(sys.argv[2])
APPS = [(365, "Editor de Texto", True), (323, "Terminal", True), (293, "Arquivos", False), (305, "Navegador", False),
        (90820, "Calculadora", False), (395, "Imagens", False), (359, "Calendário", False), (401, "VLC", False)]


def build():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Apps das máquinas na dock")
    c = chrome(win, "apps")
    text(c, 24, 20, "Apps das máquinas", 22, 600)
    text(c, 24, 52, "Fixe programas de uma máquina na dock: um clique liga a máquina sem janela e abre o programa.", 12, 400, "muted")
    fx = 24
    for i, lab in enumerate(["Laboratório KalangoOS 0.3 · 24 apps", "Escola Digital · 31 apps", "Estúdio de design · 18 apps"]):
        fi = inst("filter_on" if i == 0 else "filter_off", c, fx, 92, {"Texto": lab})
        fx += children(fi, 0)["width"] + 8
    sx = 1412 - 260
    s = inst("ask_compact", c, sx, 88, {"Texto": "Buscar apps da máquina"}, w=260)
    _ = s
    for i, (comp, name, pinned) in enumerate(APPS):
        x = 24 + (i % 4) * 351
        y = 140 + (i // 4) * 196
        k = frame(c, x, y, 335, 180, f"App · {name}", fill="surface", radius=6, stroke="accent" if pinned else "border", stroke_alpha=0.45 if pinned else 1)
        ic = inst(comp, k, 16, 16)
        _ = ic
        text(k, 96, 26, name, 14, 600)
        text(k, 96, 48, "na máquina Laboratório", 12, 400, "muted")
        frame(k, 16, 104, 303, 1, "linha", fill="border")
        text(k, 16, 128, "Fixar na dock", 13, 500)
        inst("switch_on" if pinned else "switch_off", k, 335 - 16 - 40, 124)
        if pinned:
            chip(k, 335 - 16 - 70, 22, "na dock", "accent")
    info = inst("notice_info", c, 24, 540, {"Texto": "O programa abre dentro da máquina e a janela dela vem para a frente. Precisa do qemu-guest-agent na máquina: encontrado.", "Ação": "Saiba mais"}, w=1388)
    _ = info
    caps(c, 24, 604, "Abertos agora")
    r = frame(c, 24, 628, 1388, 56, "Aberto · Editor de Texto", fill="sunken", radius=6)
    inst(365, r, 0, 0, w=None)
    for n in children(r, 1)["children"]:
        cmd("node.set", {"ids": [n["id"]], "x": 4, "y": -4})
    text(r, 76, 10, "Editor de Texto · notas.md", 13, 500)
    text(r, 76, 30, "na máquina Laboratório · aberto há 3 min", 11, 400, "muted")
    b = button(r, 1388 - 12 - 150, 10, "Mostrar a máquina", "secondary")
    _ = b
    # the host dock gets the pinned apps, with the machine's mark
    ext = frame(fr, 1240, 1018, 112, 54, "Dock · apps da máquina", fill="surface", alpha=0.94, radius=8)
    for j, comp in enumerate([365, 323]):
        holder = frame(ext, 8 + j * 52, 5, 44, 44, "app da máquina")
        a = inst(comp, holder, 0, 0)
        cmd("object.scale", {"ids": [a], "scale": 0.625}) if False else None
        cmd("node.set", {"ids": [a], "width": 40, "height": 40, "x": 2, "y": 0})
        badge = frame(holder, 28, 26, 16, 16, "marca da máquina", fill="accent", radius=4)
        text(badge, 0, 1, "K", 10, 700, "accent_fg", width=16, align="center")
    tip = inst("tooltip", fr, 1196, 976)
    set_texts(tip, {"Mostrar aplicativos": "Editor de Texto · na máquina Laboratório"})
    annotate(win, "Motion: fixar um app faz o ícone voar do cartão até a dock (curva, mola suave 300/30/1, 320 ms) e a "
                  "dock abre espaço com a mola rápida. A marca da máquina no canto do ícone entra com a mola elástica. "
                  "Clicar no app na dock: o ponto de 'abrindo' pulsa enquanto a máquina liga sem janela; quando o "
                  "programa abre, a janela da máquina vem para a frente (fade 180 ms).")
    save_id("apps", fr)
    print(fr, export(fr, "10-apps-das-maquinas"))


build()

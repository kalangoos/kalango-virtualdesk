"""02 · Máquinas (lista + detalhe)."""
import sys

from common import *  # noqa: F403
from data import VMS
from s01_biblioteca import header

X, Y = int(sys.argv[1]), int(sys.argv[2])
TITLE = "Kalango VirtualDesk · Máquinas (lista e detalhe)"


def bar(parent, x, y, w, frac, color):
    frame(parent, x, y, w, 4, "trilho", fill="realce", alpha=0.08, radius=2)
    frame(parent, x, y, max(4, int(w * frac)), 4, "valor", fill=color, radius=2)


def build():
    fr, win = desktop(X, Y, TITLE)
    c = chrome(win, "maquinas")
    header(c, "6 máquinas · 2 rodando · 1 pausada · 108 GB em disco", grid=False)
    L = frame(c, 24, 84, 900, 760, "Lista")
    cols = [(16, "MÁQUINA"), (380, "ESTADO"), (560, "USO AGORA"), (720, "DISCO"), (820, "SNAPSHOTS")]
    for x, lab in cols:
        caps(L, x, 8, lab)
    frame(L, 0, 30, 900, 1, "linha", fill="border")
    for i, vm in enumerate(VMS):
        y = 38 + i * 72
        sel = i == 0
        row = frame(L, 0, y, 900, 64, f"Linha · {vm['name']}", fill="accent" if sel else None, alpha=0.10 if sel else 1, radius=6,
                    stroke="accent" if sel else None, stroke_alpha=0.35)
        thumb(row, 12, 10, 78, 44, vm["thumb"])
        text(row, 104, 14, vm["name"], 13, 600)
        logo(row, vm["logo"], 104, 33, 16)
        text(row, 126, 34, vm["os"], 12, 400, "muted")
        dot(row, 380, 28, vm["color"])
        text(row, 394, 23, vm["state"], 12, 500, vm["color"] if vm["color"] != "dim" else "text2")
        if vm["cpu"]:
            text(row, 560, 14, f"CPU {vm['cpu']}%", 12, 500, "text2")
            bar(row, 560, 36, 120, vm["cpu"] / 100, "teal")
        else:
            text(row, 560, 23, "—", 12, 400, "dim")
        text(row, 720, 23, vm["disk"].split(" · ")[1].replace("usa ", ""), 12, 400, "text2")
        text(row, 820, 23, str(vm["snaps"]), 12, 400, "text2")
        icon_button(row, 860, 17, "dots", "muted", fill=None)
    # detail
    D = frame(c, 948, 84, 464, 760, "Detalhe · Laboratório KalangoOS 0.3", fill="surface", radius=6, stroke="border")
    vm = VMS[0]
    thumb(D, 16, 16, 432, 243, vm["thumb"])
    logo(D, vm["logo"], 16, 273, 24)
    text(D, 48, 275, vm["name"], 16, 600)
    dot(D, 16, 303, "teal")
    text(D, 30, 298, "Rodando · há 42 min · 10.0.2.15", 12, 500, "teal")
    x = 16
    for g, lab, kind in [("window", "Mostrar", "primary"), ("pause", "Pausar", None), ("snapshot", "Snapshot", None), ("power", "Desligar", None)]:
        b, w = tool_button(D, x, 326, g, lab, "accent_fg" if kind else "text", fill="accent" if kind else "control")
        x += w + 8
    frame(D, 16, 372, 432, 1, "linha", fill="border")
    caps(D, 16, 388, "Recursos")
    rows = [("cpu", "Processador", "4 de 16 núcleos", 0.23, "CPU 23%"), ("memory", "Memória", "8 GB", 0.64, "5,1 GB em uso"),
            ("disk", "Disco", "64 GB qcow2", 0.29, "18,4 GB usados"), ("network", "Rede", "NAT · 2 portas", 0.08, "↓ 1,2 MB/s")]
    for i, (g, a, b, frac, v) in enumerate(rows):
        y = 410 + i * 44
        icon(D, g, 12, y + 2, "muted")
        text(D, 42, y + 2, a, 12, 500)
        text(D, 42, y + 19, b, 11, 400, "muted")
        text(D, 330, y + 2, v, 11, 500, "text2", width=118, align="right")
        bar(D, 330, y + 22, 118, frac, "teal" if g != "memory" else "gold")
    frame(D, 16, 590, 432, 1, "linha", fill="border")
    caps(D, 16, 606, "Snapshots")
    text(D, 380, 604, "Ver todos", 12, 500, "accent_text")
    frame(D, 28, 645, 400, 2, "linha do tempo", fill="divider")
    for i, (lab, when) in enumerate([("Sistema limpo", "12 nov"), ("Drivers", "15 nov"), ("Antes da atualização", "ontem"), ("Agora", "")]):
        cx = 28 + i * 133
        last = i == 3
        dot(D, cx - 6, 640, "accent" if last else "text2", 12)
        text(D, cx - 6, 660, lab, 11, 600 if last else 500, "accent_text" if last else "text")
        if when:
            text(D, cx - 6, 676, when, 11, 400, "muted")
    frame(D, 16, 702, 432, 1, "linha", fill="border")
    icon(D, "folder", 12, 716, "muted")
    text(D, 42, 720, "2 pastas compartilhadas · área de transferência ligada", 12, 400, "text2")
    annotate(win, "Motion: trocar grade↔lista é um dissolve de 180 ms com as miniaturas em mola rápida até o novo tamanho. "
                  "Selecionar uma linha desliza o detalhe (mola suave, 12 px da direita + opacidade). As barras de uso "
                  "animam de valor em valor (mola suave), sem saltos. Abaixo de 1280 px o detalhe vira uma folha por cima "
                  "da lista; abaixo de 900 px, uma página própria.")
    save_id("lista", fr)
    print(fr, export(fr, "02-maquinas-lista"))


build()

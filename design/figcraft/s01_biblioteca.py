"""01 · Máquinas (grade) — the library."""
import sys

from common import *  # noqa: F403
from data import VMS

TITLE = "Kalango VirtualDesk · Máquinas (grade)"


def header(c, subtitle, grid=True):
    text(c, 24, 20, "Máquinas", 22, 600)
    text(c, 24, 52, subtitle, 12, 400, "muted")
    W = 1436
    nb = button(c, 0, 18, "Nova máquina", "primary")
    nw = children(nb, 0)["width"]
    cmd("node.set", {"ids": [nb], "x": W - 24 - nw})
    ib = button(c, 0, 18, "Importar disco", "secondary")
    iw = children(ib, 0)["width"]
    cmd("node.set", {"ids": [ib], "x": W - 24 - nw - 8 - iw})
    seg = frame(c, W - 24 - nw - 8 - iw - 12 - 72, 18, 72, 36, "Grade ou lista", fill="field", radius=4, stroke="border")
    a = frame(seg, 4, 4, 32, 28, "grade", fill="surface2" if grid else None, radius=4)
    icon(a, "grid", 4, 2, "text" if grid else "muted")
    b = frame(seg, 36, 4, 32, 28, "lista", fill=None if grid else "surface2", radius=4)
    icon(b, "list", 4, 2, "muted" if grid else "text")
    return seg


def card(c, x, y, vm, w=452, h=316):
    running = vm["state"].startswith("Rodando")
    k = frame(c, x, y, w, h, f"Máquina · {vm['name']}", fill="surface", radius=6, stroke="teal" if vm["name"].startswith("Lab") else "border",
              stroke_alpha=0.55 if vm["name"].startswith("Lab") else 1.0)
    th = h - 116
    t = thumb(k, 12, 12, w - 24, th, vm["thumb"])
    if running:
        lv = frame(t, w - 24 - 74, 10, 64, 20, "ao vivo", fill="raised", alpha=0.95, radius=4)
        dot(lv, 8, 6, "teal")
        text(lv, 22, 3, "ao vivo", 11, 500, "text")
    if vm["state"] == "Pausada":
        veil = frame(t, 0, 0, w - 24, th, "véu", fill="scrim", alpha=0.45)
        p = frame(veil, (w - 24) / 2 - 22, th / 2 - 22, 44, 44, "pausada", fill="scrim", alpha=0.8, radius=99)
        icon(p, "pause", 10, 10, "gold")
    if vm["state"] == "Suspensa":
        veil = frame(t, 0, 0, w - 24, th, "véu", fill="scrim", alpha=0.35)
        _ = veil
    text(k, 16, th + 24, vm["name"], 14, 600)
    logo(k, vm["logo"], 16, th + 42, 20)
    text(k, 44, th + 44, f"{vm['os']} · {vm['cpus']} {'CPU' if vm['cpus'] == 1 else 'CPUs'} · {vm['ram']}", 12, 400, "muted")
    dot(k, 16, th + 79, vm["color"])
    st = text(k, 30, th + 74, vm["state"], 12, 500, vm["color"] if vm["color"] != "dim" else "text2")
    stw = children(st, 0)["width"]
    text(k, 30 + stw + 6, th + 74, "· " + vm["since"], 12, 400, "muted")
    if running:
        text(k, 16, th + 96, f"CPU {vm['cpu']}%  ·  memória {vm['mem']}", 11, 500, "text2")
    else:
        text(k, 16, th + 96, f"{vm['snaps']} snapshots · disco {vm['disk'].split(' · ')[0]}", 11, 400, "dim")
    # actions
    bx = w - 16 - 30
    icon_button(k, bx, th + 68, "dots", "muted", fill=None, name="mais")
    if running:
        icon_button(k, bx - 36, th + 68, "pause", "text", name="pausar")
        icon_button(k, bx - 72, th + 68, "window", "text", name="mostrar janela")
    else:
        icon_button(k, bx - 36, th + 68, "play", "accent_fg", fill="accent", name="ligar")
    return k


def build(X=0, Y=70):
    fr, win = desktop(X, Y, TITLE)
    c = chrome(win, "maquinas")
    header(c, "5 máquinas · 2 rodando · 1 pausada · 86 GB em disco")
    sug = frame(c, 24, 84, 1388, 56, "Sugestão do agente", fill="accent", alpha=0.08, radius=6, stroke="accent", stroke_alpha=0.35)
    sp = frame(sug, 12, 12, 32, 32, "spark", fill="accent", alpha=0.18, radius=6)
    icon(sp, "spark", 4, 4, "accent")
    text(sug, 56, 11, "O Laboratório KalangoOS 0.3 está usando 92% da memória", 13, 600)
    text(sug, 56, 30, "O agente pode dar 12 GB a ela no próximo desligamento. Nada muda sem a sua aprovação.", 12, 400, "muted")
    bt = button(sug, 0, 10, "Ver o ajuste", "primary")
    bw = children(bt, 0)["width"]
    cmd("node.set", {"ids": [bt], "x": 1388 - 12 - bw})
    text(sug, 1388 - 12 - bw - 16 - 66, 20, "Agora não", 12, 500, "text2")
    # filters
    fx = 24
    for i, lab in enumerate(["Todas · 5", "Rodando · 2", "Pausadas · 1", "Desligadas · 2"]):
        fi = inst("filter_on" if i == 0 else "filter_off", c, fx, 160, {"Texto": lab})
        fx += children(fi, 0)["width"] + 8
    caps(c, 1412 - 150, 166, "Ordenar: uso recente", "muted")
    xs = [24, 492, 960]
    for i, vm in enumerate(VMS[:5]):
        card(c, xs[i % 3], 196 + (i // 3) * 332, vm)
    new = frame(c, 960, 528, 452, 316, "Nova máquina (cartão)", radius=6, stroke="divider")
    cmd("node.set", {"ids": [new], "dashes": [4, 4]})
    pl = frame(new, 204, 104, 44, 44, "mais", fill="control", radius=6)
    icon(pl, "plus", 10, 10, "text")
    text(new, 0, 164, "Nova máquina", 14, 600, width=452, align="center")
    text(new, 0, 186, "De um arquivo ISO, de um sistema para baixar ou de uma cópia", 12, 400, "muted", width=452, align="center")
    annotate(win, "Motion: os cartões entram em cascata (mola suave 300/30/1, 24 ms entre itens, no máximo 8). "
                  "Miniaturas das máquinas rodando se renovam a cada 2 s com dissolve de 180 ms. Hover no cartão: borda "
                  "border→divider em 120 ms. Abrir a máquina: o cartão cresce até a janela da máquina (mola suave). "
                  "Ligar: o botão vira anel de progresso e o ponto de estado pulsa até a tela aparecer. "
                  "Colunas: 3 a partir de 1280 px, 2 entre 900 e 1280, 1 abaixo (janela estreita).")
    save_id("biblioteca", fr)
    print(fr, export(fr, "01-maquinas-grade"))
    return fr


if __name__ == "__main__":
    build(int(sys.argv[1]), int(sys.argv[2]))

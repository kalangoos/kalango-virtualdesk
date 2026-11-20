"""11 · Desempenho das máquinas."""
import math
import sys

from common import *  # noqa: F403
from fclib import TOK, _id

X, Y = int(sys.argv[1]), int(sys.argv[2])


def series(n, base, amp, seed):
    return [max(0.02, min(0.98, base + amp * math.sin(i * 0.55 + seed) * math.cos(i * 0.21 + seed * 2) + (0.04 * math.sin(i * 1.7 + seed)))) for i in range(n)]


def line(parent, x, y, w, h, vals, color, area=False, name="série"):
    pts = [(w * i / (len(vals) - 1), h * (1 - v)) for i, v in enumerate(vals)]
    d = "M" + " L".join(f"{px:.1f} {py:.1f}" for px, py in pts)
    if area:
        d2 = d + f" L{w:.1f} {h:.1f} L0 {h:.1f} Z"
        a = _id(cmd("node.create", {"type": "vector", "parent": parent, "path": d2, "name": name + " · área", "select": False}))
        cmd("node.set", {"ids": [a], "strokes": [], "x": x, "y": y + min(p[1] for p in pts)})
        paint(a, color, 0.14)
    v = _id(cmd("node.create", {"type": "vector", "parent": parent, "path": d, "name": name, "select": False}))
    cmd("node.set", {"ids": [v], "fills": [], "strokeWeight": 1.5, "strokeJoin": "round", "strokeCap": "round", "x": x, "y": y + min(p[1] for p in pts)})
    paint(v, color, 1.0, "strokes")
    return v


def tile(c, x, y, w, title, value, sub, vals, color):
    k = frame(c, x, y, w, 132, f"Resumo · {title}", fill="surface", radius=6, stroke="border")
    caps(k, 16, 14, title)
    text(k, 16, 34, value, 22, 600)
    text(k, 16, 64, sub, 11, 400, "muted")
    line(k, 16, 86, w - 32, 34, vals, color, area=True)


def build():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Desempenho")
    c = chrome(win, "desempenho")
    text(c, 24, 20, "Desempenho", 22, 600)
    text(c, 24, 52, "2 máquinas rodando · medido a cada segundo, direto no processo de cada uma", 12, 400, "muted")
    seg = inst("segmented", c, 1412 - 300, 22, {"Flutuante": "1 minuto", "Fixa": "10 minutos", "Lateral": "1 hora"})
    _ = seg
    tile(c, 24, 92, 335, "Processador", "27%", "das 16 CPUs deste computador", series(40, 0.35, 0.2, 1), "teal")
    tile(c, 375, 92, 335, "Memória", "5,7 GB", "de 10 GB reservados · 46 GB no total", series(40, 0.55, 0.05, 2), "gold")
    tile(c, 726, 92, 335, "Disco", "12 MB/s", "leitura 9 · escrita 3", series(40, 0.25, 0.2, 3), "blue")
    tile(c, 1077, 92, 335, "Rede", "1,4 MB/s", "recebendo 1,2 · enviando 0,2", series(40, 0.2, 0.15, 4), "purple")
    # big chart of the selected machine
    B = frame(c, 24, 240, 900, 604, "Gráfico · Laboratório KalangoOS 0.3", fill="surface", radius=6, stroke="border")
    text(B, 20, 18, "Laboratório KalangoOS 0.3", 15, 600)
    text(B, 20, 42, "KalangoOS 0.3 · 4 CPUs · 8 GB · rodando há 42 min", 12, 400, "muted")
    lx = 900 - 20
    for lab, col in [("Memória", "gold"), ("Processador", "teal")]:
        t = text(B, 0, 22, lab, 12, 500, "text2")
        tw = children(t, 0)["width"]
        lx -= tw
        cmd("node.set", {"ids": [t], "x": lx})
        dot(B, lx - 14, 27, col)
        lx -= 30
    G = frame(B, 20, 80, 860, 440, "área do gráfico")
    for i in range(5):
        frame(G, 0, i * 110, 860, 1, "grade", fill="border")
        text(G, 0, i * 110 + 4, f"{100 - i * 25}%", 10, 400, "dim")
    line(G, 0, 0, 860, 440, series(60, 0.3, 0.22, 1.3), "teal", area=True, name="processador")
    line(G, 0, 0, 860, 440, series(60, 0.64, 0.03, 0.4), "gold", name="memória")
    for i, lab in enumerate(["-60 s", "-45 s", "-30 s", "-15 s", "agora"]):
        text(B, 20 + i * 205, 530, lab, 10, 400, "dim")
    caps(B, 20, 560, "Agora")
    text(B, 90, 557, "CPU 23% · memória 5,1 de 8 GB · disco 9 MB/s · rede ↓ 1,2 MB/s", 12, 500, "text2")
    # per machine
    L = frame(c, 940, 240, 472, 604, "Por máquina", fill="surface", radius=6, stroke="border")
    caps(L, 16, 16, "Por máquina")
    rows = [("Laboratório KalangoOS 0.3", "teal", "23%", "5,1 GB", series(30, 0.3, 0.2, 1.3), True),
            ("Servidor de testes", "teal", "4%", "612 MB", series(30, 0.06, 0.04, 2.2), False),
            ("Estúdio de design", "gold", "pausada", "12 GB reservados", [0.02] * 30, False)]
    for i, (n, col, cpu, mem, vals, sel) in enumerate(rows):
        y = 44 + i * 96
        r = frame(L, 8, y, 456, 88, f"Máquina · {n}", fill="accent" if sel else None, alpha=0.08, radius=6, stroke="accent" if sel else None, stroke_alpha=0.35)
        dot(r, 12, 18, col)
        text(r, 28, 12, n, 13, 600)
        text(r, 28, 32, f"CPU {cpu} · {mem}", 12, 400, "muted")
        line(r, 12, 54, 432, 24, vals, "teal" if col == "teal" else "dim")
    frame(L, 16, 340, 440, 1, "linha", fill="border")
    caps(L, 16, 356, "Dicas")
    t1 = frame(L, 16, 380, 440, 72, "dica", fill="gold", alpha=0.08, radius=6, stroke="gold", stroke_alpha=0.35)
    icon(t1, "alert", 8, 8, "gold")
    text(t1, 40, 10, "Estúdio de design pausada segura 12 GB", 12, 600)
    text(t1, 40, 30, "Salvar o estado e fechar devolve a memória a este", 11, 400, "muted")
    text(t1, 40, 46, "computador; ela volta de onde parou.", 11, 400, "muted")
    b = button(L, 16, 470, "Salvar estado e fechar", "secondary")
    _ = b
    annotate(win, "Motion: as linhas andam da direita para a esquerda a cada segundo (deslize contínuo, sem saltos; com "
                  "'reduzir movimento' trocam de valor sem deslizar). Os números grandes contam até o novo valor (mola "
                  "rápida). Selecionar uma máquina na lista troca o gráfico grande com cross-fade de 180 ms. As cores são "
                  "as dos tokens: teal processador, gold memória, blue disco, purple rede.")
    save_id("desempenho", fr)
    print(fr, export(fr, "11-desempenho"))


_ = TOK
build()

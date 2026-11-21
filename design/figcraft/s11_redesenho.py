"""30–33 · Apps das máquinas e Desempenho, redesenhados (escuro e claro).

    python3 s11_redesenho.py apps 2160 14070
    python3 s11_redesenho.py desempenho 4320 14070
    python3 s11_redesenho.py claro            (as cópias claras, em 0/2160 × 15470)

Uma cor por máquina, a mesma em toda tela (purple, teal, gold, blue, nesta ordem de criação; distintas no escuro e no claro); vermelho só para
alerta. Os gráficos seguem o Monitor do sistema do KalangoOS: cartão com título em caixa alta, número grande, a linha
na cor da série, unidade e janela de tempo escritas, legenda com pontos.
"""
import json
import math
import sys

from common import *  # noqa: F403
from fclib import _id

MODE = sys.argv[1]

# machines on these screens, each with its colour (the same everywhere)
M = [
    dict(name="Laboratório KalangoOS 0.3", short="Laboratório", logo="kalangoos", color="purple", state="Rodando", chip=("rodando", "teal")),
    dict(name="Servidor de testes", short="Servidor", logo="debian", color="teal", state="Rodando sem janela", chip=("rodando", "teal")),
    dict(name="Estúdio de design", short="Estúdio", logo="fedora", color="gold", state="Pausada", chip=("pausada", "gold")),
    dict(name="Rede da oficina", short="Oficina", logo="alpinelinux", color="blue", state="Desligada", chip=("desligada", "muted")),
]
# app icons of the Design System (the guest's own icons are read from its .desktop / icon theme)
ICON = {"Editor de Texto": 365, "Terminal": 323, "Arquivos": 293, "Navegador": 305, "Calculadora": 90820, "Imagens": 395,
        "Calendário": 359, "VLC": 401}


def series(n, base, amp, seed):
    return [max(0.02, min(0.98, base + amp * math.sin(i * 0.55 + seed) * math.cos(i * 0.21 + seed * 2) + 0.03 * math.sin(i * 1.7 + seed))) for i in range(n)]


def line(parent, x, y, w, h, vals, color, area=False, name="série", weight=1.5, alpha=1.0):
    pts = [(w * i / (len(vals) - 1), h * (1 - v)) for i, v in enumerate(vals)]
    d = "M" + " L".join(f"{px:.1f} {py:.1f}" for px, py in pts)
    top = min(p[1] for p in pts)
    if area:
        a = _id(cmd("node.create", {"type": "vector", "parent": parent, "path": d + f" L{w:.1f} {h:.1f} L0 {h:.1f} Z", "name": name + " · área", "select": False}))
        cmd("node.set", {"ids": [a], "strokes": [], "x": x, "y": y + top})
        paint(a, color, 0.12)
    v = _id(cmd("node.create", {"type": "vector", "parent": parent, "path": d, "name": name, "select": False}))
    cmd("node.set", {"ids": [v], "fills": [], "strokeWeight": weight, "strokeJoin": "round", "strokeCap": "round", "x": x, "y": y + top})
    paint(v, color, alpha, "strokes")
    return v


def legend(parent, x, y, items):
    """Dots and names, left to right; returns the width used."""
    cx = x
    for lab, col in items:
        dot(parent, cx, y + 4, col)
        t = text(parent, cx + 14, y, lab, 11, 500, "text2")
        cx += 14 + children(t, 0)["width"] + 16
    return cx - x


def apps():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Apps das máquinas (redesenho)")
    c = chrome(win, "apps")
    text(c, 24, 20, "Apps das máquinas", 22, 600)
    text(c, 24, 52, "Clique num app e ele abre como uma janela do KalangoOS, ao lado das suas; a máquina liga sozinha se estiver desligada.", 12, 400, "muted")
    inst("ask_compact", c, 1412 - 300, 22, {"Texto": "Buscar em todas as máquinas"}, w=300)
    # recently used, across machines
    caps(c, 24, 88, "Usados há pouco")
    for i, (app, m, when, pinned) in enumerate([("Editor de Texto", 0, "há 3 min", True), ("Terminal", 1, "há 20 min", True), ("Navegador", 0, "há 1 h", False), ("Imagens", 2, "ontem", False)]):
        k = frame(c, 24 + i * 351, 108, 335, 64, f"Recente · {app}", fill="surface", radius=6, stroke="border")
        ic = frame(k, 12, 8, 48, 48, "ícone")
        a = inst(ICON[app], ic, 0, 0)
        cmd("node.set", {"ids": [a], "width": 48, "height": 48})
        text(k, 72, 13, app, 13, 600)
        dot(k, 72, 38, M[m]["color"])
        text(k, 86, 34, f"{M[m]['short']} · {when}", 11, 400, "muted")
        if pinned:
            chip(k, 335 - 12 - 60, 22, "na dock", "accent")

    def machine_card(y, h, m, count, action, action_kind="secondary"):
        k = frame(c, 24, y, 1388, h, f"Máquina · {m['name']}", fill="surface", radius=6, stroke="border")
        bar = frame(k, 0, 0, 4, h, "cor da máquina", fill=m["color"])
        _ = bar
        logo(k, m["logo"], 20, 14, 32)
        text(k, 64, 14, m["name"], 14, 600)
        t = text(k, 64, 34, f"{m['state']} · {count}", 11, 400, "muted")
        _ = t
        chip(k, 64 + int(len(m["name"]) * 7.7) + 10, 14, m["chip"][0], m["chip"][1], 0.16 if m["chip"][1] != "muted" else 0.08)
        bx = 1388 - 16
        if action:
            b = button(k, 0, 14, action, action_kind)
            bw = children(b, 0)["width"]
            cmd("node.set", {"ids": [b], "x": bx - bw})
            bx -= bw + 8
        return k, bx

    def tile(k, x, y, app, used, pinned, dim=False):
        t = frame(k, x, y, 214, 118, f"App · {app}", fill="sunken", radius=6, stroke="accent" if pinned else None, stroke_alpha=0.45)
        ic = frame(t, 14, 14, 48, 48, "ícone")
        a = inst(ICON[app], ic, 0, 0)
        cmd("node.set", {"ids": [a], "width": 48, "height": 48, "opacity": 0.45 if dim else 1})
        text(t, 14, 72, app, 13, 600, "muted" if dim else "text")
        text(t, 14, 92, used, 11, 400, "muted")
        pin = icon_button(t, 214 - 14 - 30, 14, "dockpin", "accent" if pinned else "muted", fill="accent" if pinned else "control", alpha=0.16 if pinned else 1, name="Fixar na dock")
        _ = pin

    # running machine with apps
    k, bx = machine_card(192, 212, M[0], "14 apps", "Integrar", "primary")
    b = button(k, 0, 14, "Mostrar a máquina", "flat")
    cmd("node.set", {"ids": [b], "x": bx - children(b, 0)["width"]})
    for i, (app, used, pinned) in enumerate([("Editor de Texto", "aberto agora", True), ("Navegador", "há 1 h", False), ("Arquivos", "ontem", False),
                                              ("Calculadora", "nunca", False), ("Calendário", "nunca", False), ("VLC", "nunca", False)]):
        tile(k, 64 + i * 222, 64, app, used, pinned)
    # paused: the apps known from last time, dimmed; continuing opens them
    k, bx = machine_card(420, 196, M[2], "9 apps · da última vez que rodou", "Continuar", "secondary")
    for i, (app, used) in enumerate([("Imagens", "ontem"), ("Editor de Texto", "há 3 dias"), ("Arquivos", "há 3 dias"), ("Navegador", "há 1 semana")]):
        tile(k, 64 + i * 222, 64, app, used, False, dim=True)
    note = frame(k, 64 + 4 * 222, 64, 1388 - 64 - 4 * 222 - 16, 118, "aviso pausada", fill="gold", alpha=0.06, radius=6)
    icon(note, "pause", 12, 12, "gold")
    text(note, 44, 14, "Pausada", 13, 600)
    text(note, 44, 36, "Clicar num app continua a máquina e abre o app; ela volta de onde parou.", 11, 400, "muted", width=1388 - 64 - 4 * 222 - 16 - 60)
    # running without the guest agent: say how to get it
    k, bx = machine_card(632, 96, M[1], "apps desconhecidos", None)
    st = frame(k, 64, 58, 1388 - 64 - 16, 30, "estado vazio · agente")
    icon(st, "info", 0, 3, "blue")
    text(st, 30, 7, "Instale o agente da máquina para ver os apps dela:", 12, 500, "text2")
    cd = frame(st, 352, 0, 330, 30, "comando", fill="sunken", radius=4)
    text(cd, 10, 8, "sudo apt install qemu-guest-agent", 12, 400, "text2", mono=True)
    b = button(st, 692, 0, "Copiar o comando", "flat")
    _ = b
    # off: start it to see the apps
    k, bx = machine_card(744, 96, M[3], "apps aparecem com a máquina ligada", "Ligar", "secondary")
    st = frame(k, 64, 58, 900, 30, "estado vazio · desligada")
    icon(st, "power", 0, 3, "muted")
    text(st, 30, 7, "Ligue a máquina para ver os apps dela. Os que você fixar na dock ligam a máquina sozinhos.", 12, 500, "text2")
    annotate(win, "Motion: os cartões das máquinas entram em cascata (mola suave, 24 ms entre eles); os ícones dos apps "
                  "aparecem com fade de 120 ms quando o agente da máquina responde. Fixar na dock: o ícone voa do cartão "
                  "até a dock (curva, mola suave) e o alfinete acende. Buscar filtra todas as máquinas ao mesmo tempo; um "
                  "cartão sem resultado encolhe a altura (mola rápida). Clicar num app: o cartão do app pulsa (accent 8%) "
                  "enquanto a máquina liga ou continua, e a janela do app aparece no desktop pelo modo integrado.")
    save_id("apps_v2", fr)
    print(fr, export(fr, "30-apps-das-maquinas-v2"))


def desempenho():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Desempenho (redesenho)")
    c = chrome(win, "desempenho")
    text(c, 24, 20, "Desempenho", 22, 600)
    text(c, 24, 52, "3 máquinas ligadas · medido a cada segundo, direto no processo de cada uma", 12, 400, "muted")
    inst("segmented", c, 1412 - 300, 22, {"Flutuante": "1 minuto", "Fixa": "10 minutos", "Lateral": "1 hora"})
    # 1 · in plain words, per machine
    for i, (m, title, sub, act, tone) in enumerate([
        (M[0], "O Laboratório está trabalhando", "CPU 62% de 4 CPUs · compilando há 6 min · memória 5,1 de 8 GB", None, None),
        (M[2], "O Estúdio está sem memória", "11,6 de 12 GB há 10 min · ela está usando o disco como memória", "Dar 4 GB a mais", "red"),
        (M[1], "O Servidor está tranquilo", "CPU 4% · 612 MB de 2 GB · rede quase parada", None, None),
    ]):
        k = frame(c, 24 + i * 468, 88, 452, 96, f"Resumo · {m['short']}", fill="red" if tone else "surface", alpha=0.06 if tone else 1, radius=6,
                  stroke="red" if tone else "border", stroke_alpha=0.35 if tone else 1)
        logo(k, m["logo"], 16, 16, 28)
        dot(k, 36, 36, m["color"], 10)
        text(k, 56, 16, title, 14, 600)
        text(k, 56, 38, sub, 11, 400, "muted", width=452 - 72)
        if act:
            b = button(k, 56, 54, act, "secondary")
            text(k, 56 + children(b, 0)["width"] + 10, 62, "ao religar · pede aprovação", 11, 400, "muted")
    # 2 · how much of this computer each machine takes
    sh = frame(c, 24, 196, 1388, 118, "Quanto deste computador", fill="surface", radius=6, stroke="border")
    caps(sh, 16, 14, "Quanto deste computador cada máquina usa")
    legend(sh, 1388 - 16 - 520, 12, [(m["short"], m["color"]) for m in M[:3]] + [("o próprio computador", "dim"), ("livre", "control")])

    def share_bar(y, label, total, parts):
        text(sh, 16, y + 2, label, 12, 600)
        text(sh, 16, y + 20, total, 11, 400, "muted")
        bx, bw = 200, 1388 - 200 - 16
        frame(sh, bx, y + 6, bw, 14, "trilho", fill="control", radius=4)
        x = bx
        for frac, col, lab in parts:
            w = round(bw * frac)
            seg = frame(sh, x, y + 6, w, 14, f"parte · {lab}", fill=col, radius=0)
            _ = seg
            if w > 70:
                text(sh, x + 4, y + 24, lab, 10, 500, "text2")
            x += w
    share_bar(40, "Processador", "16 CPUs", [(0.155, "purple", "Lab 2,5 CPUs"), (0.016, "teal", ""), (0.0, "gold", ""), (0.12, "dim", "computador 1,9")])
    share_bar(76, "Memória", "46 GB", [(0.11, "purple", "Lab 5,1 GB"), (0.013, "teal", ""), (0.252, "gold", "Estúdio 11,6 GB"), (0.17, "dim", "computador 7,8 GB")])

    # 3 · the charts: one line per machine, its colour
    names = [M[0], M[1], M[2]]

    def chart(x, y, w, h, title, now, unit, sets, scale, extra=None):
        k = frame(c, x, y, w, h, f"Gráfico · {title}", fill="surface", radius=6, stroke="border")
        caps(k, 16, 14, title)
        text(k, 16, 30, now, 20, 600)
        text(k, 16, 58, unit, 11, 400, "muted")
        G = frame(k, 52, 84, w - 68, h - 84 - 34, "área")
        gh = h - 84 - 34
        for i in range(3):
            frame(G, 0, round(i * gh / 2), w - 68, 1, "grade", fill="border")
            text(k, 16, 84 + round(i * gh / 2) - 6, scale[i], 10, 400, "dim")
        for m, vals, extra_line in sets:
            if extra_line is not None:
                line(G, 0, 0, w - 68, gh, [extra_line] * 2, m["color"], name=f"{m['short']} · reservado", weight=1, alpha=0.5)
            line(G, 0, 0, w - 68, gh, vals, m["color"], name=m["short"])
        for i, lab in enumerate(["−60 s", "−30 s", "agora"]):
            t = text(k, 52 + round(i * (w - 68) / 2) - (0 if i == 0 else (16 if i == 1 else 32)), h - 26, lab, 10, 400, "dim")
            _ = t
        if extra:
            text(k, w - 16 - 260, 34, extra, 11, 400, "muted", width=260, align="right")
        return k

    leg = frame(c, 24, 330, 1388, 20, "legenda")
    legend(leg, 0, 2, [(m["name"], m["color"]) for m in names])
    text(leg, 640, 2, "linha fina: a memória reservada para a máquina", 11, 400, "muted")
    chart(24, 356, 452, 244, "Processador", "27%", "% das 16 CPUs deste computador", [(names[0], series(40, 0.55, 0.25, 1), None), (names[1], series(40, 0.05, 0.03, 2), None), (names[2], [0.02] * 40, None)], ["100%", "50%", "0%"])
    chart(492, 356, 452, 244, "Memória", "17,3 GB", "usada · de 22 GB reservados (46 GB no computador)",
          [(names[0], series(40, 0.34, 0.02, 2), 0.53), (names[1], series(40, 0.04, 0.005, 3), 0.13), (names[2], series(40, 0.76, 0.01, 4), 0.8)], ["15 GB", "7,5 GB", "0"])
    chart(960, 356, 452, 244, "GPU", "38%", "RTX 3090 · 3D compartilhado (virgl) do Laboratório", [(names[0], series(40, 0.38, 0.18, 5), None)], ["100%", "50%", "0%"])
    chart(24, 616, 452, 228, "Disco", "21 MB/s", "leitura + escrita · MB/s", [(names[0], series(40, 0.18, 0.1, 6), None), (names[2], series(40, 0.42, 0.25, 7), None), (names[1], series(40, 0.03, 0.02, 8), None)], ["50", "25", "0"])
    chart(492, 616, 452, 228, "Rede", "1,4 MB/s", "recebido + enviado · MB/s", [(names[0], series(40, 0.22, 0.12, 9), None), (names[1], series(40, 0.05, 0.04, 10), None)], ["5", "2,5", "0"])
    # 4 · what the agent suggests, one click each (approval as usual)
    s = frame(c, 960, 616, 452, 228, "O que o agente sugere", fill="surface", radius=6, stroke="border")
    icon(s, "spark", 12, 10, "accent")
    text(s, 42, 15, "O QUE O AGENTE SUGERE", 11, 600, "accent", spacing=1)
    for i, (t, sub, act) in enumerate([("Dar 4 GB a mais ao Estúdio", "ela troca memória com o disco há 10 min · vale ao religar", "Aplicar"),
                                        ("Pausar o Servidor à noite", "ninguém usa entre 22 h e 7 h · devolve 2 GB", "Criar rotina"),
                                        ("O disco do Estúdio está lento", "21 MB/s de troca · a memória resolve", None)]):
        y = 44 + i * 60
        frame(s, 12, y - 6, 428, 1, "div", fill="border") if i else None
        text(s, 16, y, t, 13, 600)
        text(s, 16, y + 20, sub, 11, 400, "muted", width=300)
        if act:
            b = button(s, 0, y + 2, act, "secondary")
            cmd("node.set", {"ids": [b], "x": 452 - 16 - children(b, 0)["width"]})
    annotate(win, "Motion: as linhas andam da direita para a esquerda a cada segundo, sem saltos (com 'reduzir movimento' "
                  "só trocam de valor). Os números grandes contam até o novo valor (mola rápida). As partes da barra 'quanto "
                  "deste computador' crescem com a mola suave. Um resumo que muda de estado (tranquila → sem memória) troca "
                  "com cross-fade de 180 ms e o fundo vermelho a 6% entra junto. Passar o ponteiro num gráfico mostra a linha "
                  "do momento e os valores de cada máquina. Uma cor por máquina em todas as telas; vermelho só para alerta.")
    save_id("desempenho_v2", fr)
    print(fr, export(fr, "31-desempenho-v2"))


if MODE == "claro":
    ids = json.load(open(IDS_FILE))
    for key, x, y, title, png in [("apps_v2", 0, 15470, "Kalango VirtualDesk · Apps das máquinas (redesenho) · claro", "32-apps-das-maquinas-v2-claro"),
                                  ("desempenho_v2", 2160, 15470, "Kalango VirtualDesk · Desempenho (redesenho) · claro", "33-desempenho-v2-claro")]:
        remove(title)
        n = light_copy(ids[key], x, y, title)
        save_id(key + "_claro", n)
        print(n, export(n, png))
else:
    X, Y = int(sys.argv[2]), int(sys.argv[3])
    {"apps": apps, "desempenho": desempenho}[MODE]()

"""06–07 · A janela da máquina: rodando (dispositivos abertos) e pausada (linha do tempo dos snapshots)."""
import sys

from common import *  # noqa: F403

WHICH, X, Y = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
WX, WY, WW, WH = 110, 44, 1700, 962


def vm_window(title, paused=False):
    fr, win = desktop(X, Y, title)
    cmd("node.set", {"ids": [win], "x": WX, "y": WY, "width": WW, "height": WH, "name": "Janela · Laboratório KalangoOS 0.3"})
    head = frame(win, 0, 0, WW, 48, "Barra da máquina", fill="bg")
    frame(win, 0, 48, WW, 1, "linha", fill="border")
    tile = frame(head, 12, 10, 28, 28, "sistema", fill="accent", alpha=0.18, radius=6)
    text(tile, 0, 6, "K", 13, 700, "accent", width=28, align="center")
    text(head, 50, 9, "Laboratório KalangoOS 0.3", 13, 600)
    if paused:
        dot(head, 50, 33, "gold")
        text(head, 64, 28, "Pausada às 14:02", 11, 500, "gold")
    else:
        dot(head, 50, 33, "teal")
        text(head, 64, 28, "Rodando · 00:42:13", 11, 500, "teal")
    # the toolbar, centred
    group = frame(head, 0, 6, 10, 36, "Ferramentas", fill="surface", radius=6, stroke="border")
    x = 4
    btns = [("play" if paused else "pause", "Continuar" if paused else "Pausar", "accent_fg" if paused else "text", "accent" if paused else None, False),
            ("snapshot", "Snapshot", "text", None, False), ("usb", "Dispositivos", "text", None if paused else "control", True),
            ("folder", "Pastas", "text", None, False), ("clip", "Área de transferência", "accent_text", "accent", False)]
    ids = {}
    for g, lab, col, fill, chev in btns:
        b, w = tool_button(group, x, 3, g, lab, col, fill=fill, alpha=0.16 if fill == "accent" and not paused or (fill == "accent" and lab != "Continuar") else 1.0, chevron=chev)
        ids[lab] = (b, x, w)
        x += w + 2
    frame(group, x + 4, 8, 1, 20, "div", fill="divider")
    x += 10
    for g, lab, col, chev in [("keyboard", "Teclas", "text", True), ("fullscreen", "Tela cheia", "text", False), ("power", "Desligar", "red", True)]:
        b, w = tool_button(group, x, 3, g, lab, col, chevron=chev)
        ids[lab] = (b, x, w)
        x += w + 2
    gw = x + 2
    gx = (WW - gw) / 2
    cmd("node.set", {"ids": [group], "width": gw, "x": gx})
    text(head, WW - 12 - 64 - 16 - 150, 16, "CPU 0% · 5,1 GB reservados" if paused else "CPU 23% · memória 5,1 GB", 11, 500, "muted", width=150, align="right")
    inst("window_controls", head, WW - 12 - 64, 16)
    body = frame(win, 0, 49, WW, WH - 49, "Tela da máquina", fill="scrim")
    gwid = int((WH - 49) * 16 / 9)
    screen = frame(body, (WW - gwid) / 2, 0, gwid, WH - 49, "tela do convidado")
    cmd("image.place", {"path": f"{IMG}/convidado-desktop.png", "target": screen, "mode": "fill"})
    return fr, win, head, group, gx, ids, body


def device_row(p, y, glyph, a, b, on=None, action=None, color="muted"):
    icon(p, glyph, 10, y + 6, color)
    text(p, 42, y + 4, a, 13, 500)
    text(p, 42, y + 22, b, 11, 400, "muted")
    if on is not None:
        inst("switch_on" if on else "switch_off", p, 340 - 12 - 40, y + 9)
    if action:
        t = text(p, 0, y + 12, action, 12, 500, "accent_text")
        w = children(t, 0)["width"]
        cmd("node.set", {"ids": [t], "x": 340 - 12 - w})


def running():
    fr, win, head, group, gx, ids, body = vm_window("Kalango VirtualDesk · Janela da máquina (rodando, dispositivos)")
    b, bx, bw = ids["Dispositivos"]
    px = gx + bx
    p = frame(win, px, 50, 340, 452, "Dispositivos (popover)", fill="sunken", radius=8, stroke="border")
    caps(p, 12, 14, "USB deste computador")
    device_row(p, 32, "usb", "Pendrive 32 GB", "conectado à máquina", True, color="teal")
    device_row(p, 76, "camera", "Webcam HD", "fica neste computador", False)
    device_row(p, 120, "usb", "Leitor de cartões", "fica neste computador", False)
    frame(p, 12, 168, 316, 1, "linha", fill="border")
    caps(p, 12, 182, "CD/DVD")
    device_row(p, 200, "disc", "debian-13.2.0-netinst.iso", "650 MB · somente leitura", action="Ejetar")
    frame(p, 12, 248, 316, 1, "linha", fill="border")
    caps(p, 12, 262, "Rede")
    device_row(p, 280, "network", "Internet (NAT)", "10.0.2.15 · porta 2222 → 22", True)
    frame(p, 12, 328, 316, 1, "linha", fill="border")
    caps(p, 12, 342, "Som e câmera")
    device_row(p, 360, "volume", "Som da máquina", "sai pelos alto-falantes daqui", True)
    device_row(p, 404, "mic", "Microfone", "a máquina não ouve", False)
    # captured input hint
    hint = frame(body, (WW - 360) / 2, WH - 49 - 56, 360, 36, "teclado capturado", fill="raised", alpha=0.96, radius=6)
    icon(hint, "keyboard", 8, 6, "text")
    text(hint, 40, 10, "Teclado e mouse na máquina · Ctrl+Alt solta", 12, 500, "text")
    annotate(win, "Motion: o popover nasce do botão (escala 0,96→1 e opacidade, mola rápida 520/38/1); as chaves usam a "
                  "mola elástica. Conectar um USB: a linha pisca accent 8% e o subtítulo troca com fade de 120 ms. "
                  "A barra se esconde em tela cheia e desce do topo quando o ponteiro encosta (mola suave). O aviso de "
                  "teclado capturado sobe de baixo (mola rápida) e some sozinho em 3 s. A tela da máquina acompanha o "
                  "tamanho da janela sem bordas pretas quando o convidado aceita mudar de resolução.")
    save_id("janela_rodando", fr)
    print(fr, export(fr, "06-janela-maquina-rodando"))


SNAPS = [("Agora", "estado atual · pausada", None, True), ("Antes da atualização", "ontem 21:04 · com memória · 1,2 GB", "convidado-desktop", False),
         ("Drivers de vídeo", "15 nov · só disco · 640 MB", "convidado-config", False), ("Sistema limpo", "12 nov · só disco · 2,1 GB", "convidado-arquivos", False)]


def paused():
    fr, win, head, group, gx, ids, body = vm_window("Kalango VirtualDesk · Janela da máquina (pausada, snapshots)", paused=True)
    veil = frame(body, 0, 0, WW, WH - 49, "véu", fill="scrim", alpha=0.6)
    cx = (WW - 420) / 2
    badge = frame(veil, cx + 210 - 28, 300, 56, 56, "pausada", fill="gold", alpha=0.16, radius=99)
    icon(badge, "pause", 16, 16, "gold")
    text(veil, cx, 372, "Pausada", 20, 600, width=420 - 0, align="center")
    text(veil, cx, 402, "A memória continua reservada. Nada roda até você continuar.", 12, 400, "text2", width=420, align="center")
    b1 = button(veil, cx + 60, 436, "Continuar", "primary")
    b1w = children(b1, 0)["width"]
    b2 = button(veil, cx + 60 + b1w + 8, 436, "Salvar estado e fechar", "secondary")
    _ = b2
    # snapshots sheet
    S = frame(win, WW - 420, 49, 420, WH - 49, "Snapshots (folha)", fill="sunken", stroke="border", sides=[0, 0, 0, 1])
    cmd("node.set", {"ids": [S], "strokeLeftWeight": 1})
    text(S, 20, 18, "Snapshots", 16, 600)
    text(S, 20, 42, "4 pontos · 3,9 GB no disco da máquina", 12, 400, "muted")
    nb = button(S, 0, 16, "Tirar snapshot", "primary")
    nw = children(nb, 0)["width"]
    cmd("node.set", {"ids": [nb], "x": 420 - 20 - nw})
    icon_button(S, 420 - 20 - nw - 8 - 30, 19, "close", "muted", fill=None)
    frame(S, 34, 98, 2, 560, "linha do tempo", fill="divider")
    for i, (n, d, th, now) in enumerate(SNAPS):
        y = 84 + i * 142
        sel = i == 1
        if sel:
            frame(S, 12, y - 8, 396, 134, "selecionado", fill="accent", alpha=0.08, radius=6, stroke="accent", stroke_alpha=0.35)
        dot(S, 28, y + 4, "accent" if now else ("accent" if sel else "text2"), 14)
        if now:
            frame(S, 31, y + 7, 8, 8, "miolo", fill="sunken", radius=99)
        tx = 56
        if th:
            thumb(S, 56, y, 112, 63, th)
            tx = 182
        text(S, tx, y, n, 13, 600, "accent_text" if now else "text")
        text(S, tx, y + 20, d, 11, 400, "muted", width=220)
        if sel:
            for j, (lab, col) in enumerate([("Voltar para este", "accent_text"), ("Nova máquina daqui", "text2"), ("Apagar", "red")]):
                pass
            ax = 56
            for lab, kind in [("Voltar para este", "primary"), ("Nova máquina daqui", "secondary")]:
                bb = button(S, ax, y + 78, lab, kind)
                ax += children(bb, 0)["width"] + 8
            icon_button(S, 420 - 24 - 36, y + 81, "trash", "red", fill=None)
    # the branch
    frame(S, 36, 465, 26, 2, "ramo", fill="divider")
    br = frame(S, 62, 452, 330, 30, "Ramo · Teste do driver", fill="surface", radius=4, stroke="border")
    icon(br, "branch", 4, 3, "purple")
    text(br, 32, 8, "Teste do driver · 16 nov · ramo descartado", 11, 500, "text2")
    toast = inst("toast", win, (WW - 420 - 380) / 2, WH - 80, {"Texto": "Snapshot “Antes da atualização” salvo · 1,2 GB", "Desfazer": "Desfazer"})
    _ = toast
    annotate(win, "Motion: pausar escurece a tela com um véu (opacidade 0→60% em 220 ms) e o selo de pausa entra com a "
                  "mola elástica. A folha de snapshots desliza da direita (mola suave 300/30/1); os pontos da linha do "
                  "tempo entram em cascata de 24 ms. Tirar snapshot: a tela da máquina encolhe numa miniatura que voa até "
                  "o topo da linha (mola suave, 320 ms) e o aviso sobe de baixo. Voltar para um snapshot pede "
                  "confirmação e a tela faz um cross-fade de 260 ms para o estado restaurado.")
    save_id("janela_pausada", fr)
    print(fr, export(fr, "07-janela-maquina-pausada-snapshots"))


{"rodando": running, "pausada": paused}[WHICH]()

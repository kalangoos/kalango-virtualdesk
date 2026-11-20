"""08–09 · Ajustes da máquina: hardware e compartilhamento."""
import sys

from common import *  # noqa: F403

WHICH, X, Y = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
SECTIONS = [("info", "Geral"), ("cpu", "Processador e memória"), ("disk", "Discos"), ("display", "Vídeo e GPU"), ("power", "Inicialização"),
            ("network", "Rede"), ("usb", "USB"), ("folder", "Pastas compartilhadas"), ("clip", "Área de transferência"),
            ("volume", "Som e câmera"), ("snapshot", "Snapshots")]


def side(c, active):
    S = frame(c, 24, 92, 260, 760, "Seções")
    for i, (g, lab) in enumerate(SECTIONS):
        it = inst("side_item_sel" if lab in active else "side_item", S, 0, i * 42, {"Rótulo": lab}, w=260)
        # the glyph is part of the item: detached to put each section's own
        cmd("component.detach", {"ids": [it]})
        for v in children(it, 1)["children"]:
            if v["type"] == "VECTOR":
                cmd("edit.delete", {"ids": [v["id"]]})
        ic = icon(it, g, 6, 7, "text" if lab in active else "muted")
        cmd("node.reparent", {"ids": [ic], "parent": it, "index": 0})
    return S


def head(c, title, sub):
    text(c, 24, 20, title, 22, 600)
    text(c, 24, 52, sub, 12, 400, "muted")


def group(c, x, y, w, h, title):
    g = frame(c, x, y, w, h, f"Grupo · {title}", fill="surface", radius=6, stroke="border")
    caps(g, 16, 14, title)
    return g


def row(g, y, w, a, b=None, ctl=None, value=None, sep=True, glyph=None, when=None, why=""):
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


def mini_slider(g, x, y, w, frac, color="accent"):
    frame(g, x, y, w, 6, "trilho", fill="realce", alpha=0.08, radius=3)
    frame(g, x, y, int(w * frac), 6, "valor", fill=color, radius=3)
    k = frame(g, x + int(w * frac) - 9, y - 6, 18, 18, "botão", fill="knob", radius=99, stroke="knob_borda")
    _ = k


def hardware():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Ajustes da máquina (hardware)")
    c = chrome(win, "maquinas")
    head(c, "Ajustes · Laboratório KalangoOS 0.3", "Máquinas › Laboratório KalangoOS 0.3 · rodando")
    side(c, ["Processador e memória"])
    W = 1108
    inst("notice_warn", c, 304, 92, {"Texto": "2 mudanças aplicam ao religar: processadores (4 → 6) e firmware (UEFI → BIOS).", "Ação": "Religar agora"}, w=W)
    g = group(c, 304, 146, W, 236, "Processador e memória")
    text(g, 16, 44, "Processadores", 13, 500)
    when_chip(g, 120, 43, "religar")
    text(g, W - 16 - 200, 44, "4 de 16 núcleos", 13, 600, width=200, align="right")
    mini_slider(g, 16, 74, W - 32, 4 / 16)
    text(g, 16, 92, "1", 11, 400, "dim")
    text(g, W - 30, 92, "16", 11, 400, "dim")
    text(g, 16, 116, "Memória", 13, 500)
    when_chip(g, 82, 115, "religar")
    text(g, W - 16 - 200, 116, "8 GB de 46 GB", 13, 600, width=200, align="right")
    mini_slider(g, 16, 146, W - 32, 8 / 46, "gold")
    text(g, 16, 164, "Usada agora: 5,1 GB. Acima de 32 GB este computador fica sem folga.", 11, 400, "muted")
    row(g, 192, W, "Virtualização aninhada", "Rodar máquinas dentro desta máquina", "on", sep=False, when="religar")
    g2 = group(c, 304, 398, W, 176, "Discos")
    row(g2, 40, W, "Disco principal · 64 GB", "qcow2 · usa 18,4 GB · virtio · com descarte de blocos (TRIM)", "btn:Aumentar…", glyph="disk", when="nao", why="desligue a máquina")
    row(g2, 100, W, "debian-13.2.0-netinst.iso", "CD/DVD · somente leitura", "btn:Ejetar", glyph="disc", sep=False, when="agora")
    text(g2, 16, 148, "+ Adicionar disco", 12, 500, "accent_text")
    text(g2, 150, 148, "Compactar disco (recupera 3,2 GB)", 12, 500, "accent_text")
    g3 = group(c, 304, 590, 546, 254, "Vídeo e GPU")
    row(g3, 40, 546, "Aceleração", "OpenGL pelo virgl · a GPU continua neste computador", "btn:Mudar…", when="religar")
    row(g3, 100, 546, "Resolução", "a imagem se ajusta à janela", "value", "pela janela", when="nao", why="convidado decide")
    row(g3, 160, 546, "Abrir em tela cheia", None, "off", sep=False, when="agora")
    g4 = group(c, 866, 590, 546, 254, "Inicialização")
    row(g4, 40, 546, "Firmware", None, "select", "BIOS", when="religar")
    row(g4, 80, 546, "Começar pelo CD/DVD", "durante a instalação", "on", when="religar")
    row(g4, 140, 546, "TPM 2.0", "Precisa do swtpm neste computador", "off", sep=False, when="nao")
    annotate(win, "Motion: trocar de seção é um cross-fade de 180 ms com 8 px de deslize vertical (mola suave). Os "
                  "valores dos controles deslizantes contam até o novo número (mola rápida). O aviso de 'muda no próximo "
                  "desligamento' aparece só quando um valor que exige desligar mudou (altura 0→auto, mola suave). "
                  "Abaixo de 1280 px a lista de seções vira um seletor no topo.")
    save_id("ajustes_hardware", fr)
    print(fr, export(fr, "08-ajustes-hardware"))


def sharing():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Ajustes da máquina (compartilhar)")
    c = chrome(win, "maquinas")
    head(c, "Ajustes · Laboratório KalangoOS 0.3", "Máquinas › Laboratório KalangoOS 0.3 · rodando")
    side(c, ["Pastas compartilhadas"])
    W = 1108
    g = group(c, 304, 92, W, 286, "Pastas compartilhadas")
    when_chip(g, 170, 11, "religar")
    for i, (path, tag, ro) in enumerate([("~/Downloads", "Downloads", False), ("~/Projetos/site", "site", True)]):
        y = 40 + i * 56
        r = frame(g, 16, y, W - 32, 48, f"Pasta · {path}", fill="sunken", radius=6)
        icon(r, "folder", 10, 12, "accent")
        text(r, 44, 8, path, 13, 500)
        text(r, 44, 26, f"na máquina: etiqueta “{tag}”", 11, 400, "muted")
        chip(r, W - 32 - 16 - 30 - 12 - 120, 14, "somente leitura" if ro else "leitura e escrita", "gold" if ro else "muted", 0.16 if ro else 0.08)
        icon_button(r, W - 32 - 16 - 30, 9, "trash", "muted", fill=None)
    text(g, 16, 160, "+ Adicionar pasta", 12, 500, "accent_text")
    caps(g, 16, 192, "Para montar no Linux da máquina")
    code = frame(g, 16, 212, W - 32, 56, "comando", fill="scrim", radius=4)
    text(code, 12, 10, "sudo mount -t 9p -o trans=virtio,version=9p2000.L Downloads /mnt/Downloads", 12, 400, "teal", mono=True)
    text(code, 12, 30, "# ou deixe o agente da máquina montar sozinho ao ligar", 12, 400, "dim", mono=True)
    icon_button(code, W - 32 - 12 - 30, 13, "copy", "muted", fill=None)
    g2 = group(c, 304, 394, W, 132, "Área de transferência")
    row(g2, 40, W, "Copiar e colar entre este computador e a máquina", "Texto nos dois sentidos", "on", when="agora")
    row(g2, 96, W, "spice-vdagent encontrado na máquina", None, "value", "pronto", sep=False)
    g3 = group(c, 304, 542, 546, 302, "USB")
    row(g3, 40, 546, "Pendrive 32 GB", "0781:5581 · conectado", "on", glyph="usb", when="agora")
    row(g3, 96, 546, "Webcam HD", "046d:0825", "off", glyph="camera", when="agora")
    row(g3, 152, 546, "Leitor de cartões", "0bda:0129 · sem permissão", "off", glyph="usb", when="nao")
    row(g3, 208, 546, "Novos dispositivos", None, "select", "Perguntar", sep=False)
    text(g3, 16, 262, "Sem permissão no /dev/bus/usb? Veja como liberar", 12, 500, "accent_text")
    g4 = group(c, 866, 542, 546, 302, "Rede")
    row(g4, 40, 546, "Modo", "A máquina sai pela internet daqui", "select", "NAT", when="religar")
    caps(g4, 16, 110, "Portas redirecionadas")
    when_chip(g4, 186, 106, "agora")
    for i, (a, b) in enumerate([("TCP 2222 → 22", "SSH"), ("TCP 8080 → 80", "Painel web")]):
        y = 132 + i * 44
        r = frame(g4, 16, y, 514, 36, f"Porta · {a}", fill="sunken", radius=4)
        text(r, 12, 10, a, 12, 500, mono=True)
        text(r, 190, 10, b, 12, 400, "muted")
        icon_button(r, 514 - 6 - 30, 3, "trash", "muted", fill=None)
    text(g4, 16, 228, "+ Redirecionar porta", 12, 500, "accent_text")
    row(g4, 256, 546, "Isolar da rede", None, "off", sep=False, when="religar")
    annotate(win, "Motion: adicionar uma pasta abre o seletor de arquivos do sistema; a linha nova entra deslizando de "
                  "cima (mola suave) e o chip de permissão alterna com a mola elástica. Copiar o comando mostra um "
                  "visto no lugar do ícone por 1,2 s. Conectar um USB com a máquina ligada acontece na hora (sem "
                  "reiniciar) e a chave confirma só depois que o QEMU aceitou.")
    save_id("ajustes_compartilhar", fr)
    print(fr, export(fr, "09-ajustes-compartilhar"))


if __name__ == "__main__":
    {"hardware": hardware, "compartilhar": sharing}[WHICH]()

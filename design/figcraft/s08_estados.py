"""12 · Estados: primeiro uso (vazio), sem KVM (erro), ligando (carregando); 13 · janela estreita."""
import sys

from common import *  # noqa: F403
from data import VMS
from fclib import _id
from s01_biblioteca import card

WHICH, X, Y = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])


def mini(fr, x, y, w, h, title):
    win = frame(fr, x, y, w, h, f"Janela · {title}", fill="bg", radius=8, stroke="border")
    rail = frame(win, 0, 0, 64, h, "Trilho", fill="base", stroke="border", sides=[0, 1, 0, 0])
    cmd("node.set", {"ids": [rail], "strokeRightWeight": 1})
    logo = frame(rail, 14, 12, 36, 36, "app/Kalango VirtualDesk")
    cmd("image.place", {"path": IMG + "/icone-256.png", "target": logo, "mode": "fit"})
    frame(rail, 18, 52, 28, 1, "div", fill="border")
    for i, (key, glyph, tip) in enumerate(RAIL):
        it = inst("rail_sel" if i == 0 else "rail", rail, 10, 57 + 44 * i, name=tip)
        nested = [c["id"] for c in children(it, 1)["children"] if c["type"] == "INSTANCE"]
        if nested:
            cmd("instance.swap", {"ids": nested, "component": SYM[glyph]})
    bar = frame(win, 64, 0, w - 64, 48, "Barra")
    text(bar, 12, 16, "Kalango VirtualDesk", 13, 600)
    inst("window_controls", bar, w - 64 - 12 - 64, 16)
    frame(win, 64, 48, w - 64, 1, "linha", fill="border")
    c = frame(win, 64, 49, w - 64, h - 49, "Conteúdo")
    return win, c


def states():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Estados (vazio, sem KVM, ligando)")
    cmd("edit.delete", {"ids": [win]})
    W, H, top = 560, 860, 110
    # empty
    w1, c = mini(fr, 80, top, W, H, "primeiro uso")
    cw = W - 64
    t = frame(c, cw / 2 - 48, 170, 96, 96, "ilustração", fill="accent", alpha=0.12, radius=8)
    big = frame(t, 18, 18, 60, 60, "ícone")
    cmd("image.place", {"path": IMG + "/icone-256.png", "target": big, "mode": "fit"})
    text(c, 0, 290, "Nenhuma máquina ainda", 18, 600, width=cw, align="center")
    text(c, 32, 320, "Uma máquina virtual é um computador inteiro dentro de uma janela: teste sistemas sem medo de estragar este.", 12, 400, "muted", width=cw - 64, align="center")
    b1 = button(c, 0, 384, "Criar a primeira máquina", "primary")
    b1w = children(b1, 0)["width"]
    cmd("node.set", {"ids": [b1], "x": (cw - b1w) / 2})
    b2 = button(c, 0, 428, "Baixar um sistema livre", "flat")
    b2w = children(b2, 0)["width"]
    cmd("node.set", {"ids": [b2], "x": (cw - b2w) / 2})
    caps(c, 32, 520, "Este computador está pronto")
    for i, (a, ok) in enumerate([("Virtualização (KVM) liberada", True), ("QEMU 8.2 instalado", True), ("84 GB livres para discos", True), ("swtpm (TPM) não instalado · opcional", False)]):
        y = 548 + i * 30
        icon(c, "check" if ok else "info", 28, y - 4, "teal" if ok else "muted")
        text(c, 58, y, a, 12, 400, "text2" if ok else "muted")
    annotate(w1, "Motion: a ilustração entra com a mola elástica e flutua 4 px para cima e para baixo a cada 4 s (desligado "
                 "com 'reduzir movimento'). Os itens da lista de conferência aparecem em cascata de 24 ms.")
    # error
    w2, c = mini(fr, 680, top, W, H, "sem KVM")
    t = frame(c, 32, 40, 48, 48, "erro", fill="red", alpha=0.16, radius=6)
    icon(t, "alert", 12, 12, "red")
    text(c, 32, 104, "Sem acesso à virtualização", 18, 600)
    text(c, 32, 134, "Seu usuário não pode usar o /dev/kvm. As máquinas até ligam, mas emuladas: umas 10 vezes mais lentas.", 12, 400, "muted", width=cw - 64)
    caps(c, 32, 194, "Para liberar (pede a sua senha)")
    code = frame(c, 32, 216, cw - 64, 64, "comando", fill="scrim", radius=4)
    text(code, 12, 12, "sudo usermod -aG kvm $USER", 12, 400, "teal", mono=True)
    text(code, 12, 34, "# depois saia e entre de novo na sessão", 12, 400, "dim", mono=True)
    icon_button(code, cw - 64 - 12 - 30, 17, "copy", "muted", fill=None)
    b = button(c, 32, 300, "Conferir de novo", "primary")
    bw = children(b, 0)["width"]
    button(c, 32 + bw + 8, 300, "Continuar sem KVM", "secondary")
    inst("notice_info", c, 32, 360, {"Texto": "O agente do sistema pode fazer isso por você, com aprovação.", "Ação": "Pedir"}, w=cw - 64)
    caps(c, 32, 430, "Outros problemas que este app explica")
    for i, (a, b_) in enumerate([("QEMU não instalado", "mostra o pacote que falta e o comando"), ("Disco cheio", "pausa a máquina antes de corromper o disco"),
                                 ("A máquina não ligou", "mostra a última mensagem do QEMU"), ("USB sem permissão", "explica a regra do udev")]):
        y = 456 + i * 52
        r = frame(c, 32, y, cw - 64, 44, f"problema · {a}", fill="surface", radius=6, stroke="border")
        text(r, 12, 6, a, 12, 600)
        text(r, 12, 24, b_, 11, 400, "muted")
    annotate(w2, "Motion: o aviso de erro entra com um tremor curto (±4 px, mola elástica) uma única vez. 'Conferir de "
                 "novo' vira um anel girando até a resposta; se resolveu, o cartão vira o estado vazio com cross-fade.")
    # loading
    w3, c = mini(fr, 1280, top, W, H, "ligando")
    text(c, 24, 20, "Máquinas", 22, 600)
    text(c, 24, 52, "Ligando Laboratório KalangoOS 0.3…", 12, 400, "accent_text")
    k = frame(c, 24, 84, cw - 48, 300, "Ligando", fill="surface", radius=6, stroke="accent", stroke_alpha=0.55)
    sc = frame(k, 12, 12, cw - 72, 200, "tela", fill="scrim", radius=4)
    ring = frame(sc, (cw - 72) / 2 - 20, 70, 40, 40, "anel", radius=99, stroke="divider", sw=3)
    arc = _id(cmd("node.create", {"type": "vector", "parent": sc, "path": "M0 20 C0 9 9 0 20 0", "name": "arco", "select": False}))
    cmd("node.set", {"ids": [arc], "fills": [], "strokeWeight": 3, "strokeCap": "round", "x": (cw - 72) / 2 - 20 + 1.5, "y": 71.5})
    paint(arc, "accent", 1.0, "strokes")
    _ = ring
    text(sc, 0, 124, "Firmware UEFI · preparando a tela", 11, 400, "text2", width=cw - 72, align="center")
    text(k, 16, 224, "Laboratório KalangoOS 0.3", 14, 600)
    dot(k, 16, 255, "accent")
    text(k, 30, 250, "Ligando · 3 s", 12, 500, "accent_text")
    for i in range(2):
        y = 404 + i * 196
        sk = frame(c, 24, y, cw - 48, 180, "esqueleto", fill="surface", radius=6, stroke="border")
        frame(sk, 12, 12, cw - 72, 100, "bloco", fill="realce", alpha=0.05, radius=4)
        frame(sk, 12, 126, 180, 12, "linha", fill="realce", alpha=0.07, radius=4)
        frame(sk, 12, 148, 120, 10, "linha", fill="realce", alpha=0.05, radius=4)
    annotate(w3, "Motion: o anel gira (1 volta/s, linear). Os esqueletos têm um brilho que passa da esquerda para a "
                 "direita a cada 1,4 s (gradiente de realce 0→5%→0). Quando o primeiro quadro da máquina chega, a tela "
                 "entra com dissolve de 180 ms e o anel some com a mola rápida.")
    _ = _id
    save_id("estados", fr)
    print(fr, export(fr, "12-estados"))


def narrow():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Janela estreita (lado a lado)")
    W, H = 760, 964
    cmd("node.set", {"ids": [win], "x": 8, "y": 40, "width": W, "height": H})
    c = chrome(win, "maquinas", w=W, h=H, search=False)
    text(c, 16, 16, "Máquinas", 20, 600)
    text(c, 16, 44, "5 máquinas · 2 rodando", 12, 400, "muted")
    nb = button(c, 0, 14, "Nova", "primary")
    nw = children(nb, 0)["width"]
    cmd("node.set", {"ids": [nb], "x": W - 64 - 16 - nw})
    icon_button(c, W - 64 - 16 - nw - 8 - 36, 17, "search", "text", name="buscar")
    fx = 16
    for i, lab in enumerate(["Todas · 5", "Rodando · 2", "Pausadas · 1"]):
        fi = inst("filter_on" if i == 0 else "filter_off", c, fx, 76, {"Texto": lab})
        fx += children(fi, 0)["width"] + 8
    cw = W - 64 - 32
    for i, vm in enumerate(VMS[:3]):
        card(c, 16, 112 + i * 272, vm, w=cw, h=256)
    # the other half of the screen: another window
    other = frame(fr, 776, 40, 1136, H, "Outra janela (Terminal)", fill="scrim", radius=8, stroke="border")
    text(other, 20, 20, "dev@kalango:~$ ssh -p 2222 dev@localhost", 12, 400, "text2", mono=True)
    text(other, 20, 40, "dev@servidor-testes:~$ _", 12, 400, "teal", mono=True)
    annotate(win, "Janela estreita (lado a lado, 760 px): uma coluna de cartões, a busca vira um botão, os filtros rolam "
                  "na horizontal se não couberem e o detalhe da máquina abre como página própria. Motion: ao estreitar, "
                  "os cartões se reorganizam com a mola suave (cada um da posição antiga para a nova).")
    save_id("estreita", fr)
    print(fr, export(fr, "13-janela-estreita"))


{"estados": states, "estreita": narrow}[WHICH]()

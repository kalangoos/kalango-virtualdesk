"""34–35 · Ajustes › Rede de uma cópia de sandbox: os três modos de rede (escuro e claro).

    python3 s12_rede.py 4320 15470      (o escuro; a cópia clara vai para 0 × 16870)

Parte de "Ajustes da máquina (compartilhar)" e muda o grupo Rede: o seletor Modo aberto com os três modos
(Internet e rede de casa · Só internet · Sem rede), a linha que explica o modo escolhido, as portas que escutam só
neste computador e quantas tentativas de alcançar a rede de casa foram recusadas desde que a máquina ligou. Uma
cópia de sandbox não leva pastas da pessoa: o grupo Pastas compartilhadas diz isso.
"""
import sys

from common import *  # noqa: F403
from fclib import _id

X, Y = int(sys.argv[1]), int(sys.argv[2])
TITLE = "Kalango VirtualDesk · Ajustes · Rede (cópia de sandbox)"
TITLE_LIGHT = TITLE + " · claro"
SRC = json.load(open(IDS_FILE))["ajustes_compartilhar"]

remove(TITLE)
remove(TITLE_LIGHT)
new = cmd("edit.duplicate", {"ids": [SRC]})["ids"][0]
cmd("node.set", {"ids": [new], "x": X, "y": Y, "name": TITLE})
text(PAGE, X, Y - 70, TITLE, 40, 600, name=TITLE)


def tree(nid):
    out = []

    def walk(n):
        out.append(n)
        for c in n.get("children", []):
            walk(c)

    walk(children(nid, 12))
    return out


def by_text(nodes, s):
    return [n["id"] for n in nodes if n.get("type") == "TEXT" and n.get("characters") == s]


def by_name(nodes, s):
    return [n["id"] for n in nodes if n.get("name") == s]


nodes = tree(new)
# the machine: a sandbox copy of the Alpine template
for t in by_text(nodes, "Ajustes · Laboratório KalangoOS 0.3"):
    cmd("node.set", {"ids": [t], "characters": "Ajustes · sandbox-4821"})
for t in by_text(nodes, "Máquinas › Laboratório KalangoOS 0.3 · rodando"):
    cmd("node.set", {"ids": [t], "characters": "Máquinas › sandbox-4821 · cópia descartável de modelo-alpine · rodando"})

# shared folders: none (a sandbox copy takes nothing of the person's)
folders = by_name(nodes, "Grupo · Pastas compartilhadas")[0]
for name in ("Pasta · ~/Downloads", "Pasta · ~/Projetos/site"):
    cmd("edit.delete", {"ids": by_name(nodes, name)})
note = text(folders, 16, 46, "Nenhuma. Uma cópia de sandbox não leva pastas suas; compartilhar uma pede a sua aprovação.", 13, 400, "text2", name="sem pastas")
for t in by_text(nodes, "+ Adicionar pasta"):
    cmd("node.set", {"ids": [t], "y": 76})
# no folder shared: nothing to mount (the app shows no mount command then)
cmd("edit.delete", {"ids": by_text(nodes, "PARA MONTAR NO LINUX DA MÁQUINA") + by_name(nodes, "comando")})
cmd("node.set", {"ids": [folders], "height": 110})
# the chip stands 8 px after the group's title (it touched it)
ft = tree(folders)
title = [n for n in ft if n.get("characters") == "PASTAS COMPARTILHADAS"]
if title:
    tw = children(title[0]["id"], 0)
    for n in ft:
        if n.get("name") == "chip · ao religar":
            cmd("node.set", {"ids": [n["id"]], "x": tw["x"] + tw["width"] + 8})
# the groups below come up by what the folders group lost
for name in ("Grupo · Área de transferência", "Grupo · USB", "Grupo · Rede"):
    for g in by_name(nodes, name):
        n = children(g, 0)
        cmd("node.set", {"ids": [g], "y": n["y"] - 176})

# the clipboard of a copy starts off (vm.clonar turns it off; turning it on asks the person when an agent asks)
clip = by_name(nodes, "Grupo · Área de transferência")[0]
for n in tree(clip):
    if n.get("type") == "INSTANCE" and n.get("name") == "Switch":
        b = n["absoluteBounds"]
        cb = children(clip, 0)["absoluteBounds"]
        cmd("edit.delete", {"ids": [n["id"]]})
        inst("switch_off", clip, b["x"] - cb["x"], b["y"] - cb["y"], name="Switch")
for t in by_text(tree(clip), "Texto nos dois sentidos"):
    cmd("node.set", {"ids": [t], "characters": "Desligada na cópia; ligar pede a sua aprovação quando é um agente que pede"})

# USB: a copy takes no device of this computer (the app shows this instead of the list)
usb = by_name(nodes, "Grupo · USB")[0]
for n in children(usb, 1).get("children", []):
    if n.get("characters") != "USB":
        cmd("edit.delete", {"ids": [n["id"]]})
icon(usb, "shield", 12, 40, "teal")
text(usb, 44, 42, "Uma cópia de sandbox não recebe dispositivos deste computador.", 13, 400, "text2", name="sem usb")
text(usb, 44, 61, "Nem pendrives, nem câmera, nem microfone: o que ela roda foi escolhido por um agente.", 11, 400, "dim", name="sem usb · por quê")
cmd("node.set", {"ids": [usb], "height": 302})
# the side list: the app's sections, Rede the one shown
app_side(new, "Rede")
for item in []:
    kids = children(item, 1).get("children", [])
    label = [c for c in kids if c.get("name") == "Rótulo"]
    if not label:
        continue
    if label[0].get("characters") == "Rede":
        paint(item, "accent", 0.18)
        cmd("node.set", {"ids": [label[0]["id"]], "fontStyle": "SemiBold"})
    elif label[0].get("characters") == "Pastas compartilhadas":
        cmd("node.set", {"ids": [item], "fills": []})
        cmd("node.set", {"ids": [label[0]["id"]], "fontStyle": "Regular"})

# network: "Só internet", explained, ports on this computer only, refusals counted
net = by_name(nodes, "Grupo · Rede")[0]
group_nodes = tree(net)
nodes = tree(new)
sel = [n for n in group_nodes if n.get("name") == "Seletor"][0]
for t in [n["id"] for n in tree(sel["id"]) if n.get("name") == "Valor"]:
    cmd("node.set", {"ids": [t], "characters": "Só internet"})
for t in by_text(group_nodes, "A máquina sai pela internet daqui"):
    cmd("node.set", {"ids": [t], "characters": "Sem a rede de casa e este computador"})
for t in by_text(group_nodes, "PORTAS REDIRECIONADAS"):
    cmd("node.set", {"ids": [t], "characters": "PORTAS REDIRECIONADAS · SÓ NESTE COMPUTADOR"})
for n in group_nodes:
    if n.get("name") == "chip · na hora":
        cmd("node.set", {"ids": [n["id"]], "x": 330})
# a copy has no forwarded port (vm.clonar leaves them out unless the network is NAT)
cmd("edit.delete", {"ids": by_name(group_nodes, "Porta · TCP 8080 → 80") + by_name(group_nodes, "Porta · TCP 2222 → 22")})
text(net, 16, 140, "Nenhuma.", 13, 400, "text2", name="sem portas")
for t in by_text(group_nodes, "+ Redirecionar porta"):
    cmd("node.set", {"ids": [t], "y": 184})
# "Isolar da rede" is now the "Sem rede" mode: the row goes
for n in group_nodes:
    if n.get("characters") == "Isolar da rede" or (n.get("type") == "INSTANCE" and n.get("name") == "Switch") or (
        n.get("name") == "chip · ao religar" and n["absoluteBounds"]["y"] - children(net, 0)["absoluteBounds"]["y"] > 200
    ):
        cmd("edit.delete", {"ids": [n["id"]]})
frame(net, 16, 214, 514, 1, "linha", fill="divider")
icon(net, "shield", 12, 228, "teal")
text(net, 44, 230, "3 tentativas de alcançar a rede de casa recusadas desde que ligou", 13, 400, "text2", name="recusadas")
text(net, 44, 249, "192.168.0.1, 10.0.2.2 (este computador) e 169.254.169.254", 11, 400, "dim", name="recusadas · onde")

# the selector open over the ports: the three modes, the current one ticked (component "Seletor · Estado=Aberto")
sx = sel["absoluteBounds"]["x"] - X
sy = sel["absoluteBounds"]["y"] - Y
cmd("edit.delete", {"ids": [sel["id"]]})
open_sel = inst("select_open", new, sx, sy, name="Seletor · aberto")
items = [n for n in tree(open_sel) if n.get("type") == "TEXT"]
for t, s in zip(items, ["Só internet", "Internet e rede de casa", "Só internet", "Sem rede"]):
    cmd("node.set", {"ids": [t["id"]], "characters": s})

# sound and camera, as the app shows them under USB and Network (a copy's sound plays here; its microphone is off)
def parent_of(root, nid):
    def walk(n):
        for c in n.get("children", []):
            if c["id"] == nid:
                return n
            r = walk(c)
            if r:
                return r
        return None
    return walk(children(root, 8))


usb_now = children(usb, 0)
holder = parent_of(new, usb)["id"]
som = settings_group(holder, usb_now["x"], usb_now["y"] + usb_now["height"] + 16, 1108, 136, "SOM E CÂMERA")
settings_row(som, 40, 1108, "Som da máquina", "sai pelos alto-falantes deste computador", ctl="on", glyph="volume", when="religar")
settings_row(som, 96, 1108, "Microfone", "a máquina ouve o microfone deste computador", ctl="off", sep=False, glyph="mic", when="religar")

annotate(
    new,
    "Rede da máquina, em Ajustes › Rede (ao religar). Três modos: 'Internet e rede de casa' (NAT: alcança o roteador, a "
    "impressora e os serviços deste computador), 'Só internet' (o padrão das cópias de sandbox: a rede de casa, este "
    "computador e as faixas especiais ficam de fora; DNS funciona) e 'Sem rede' (o cabo desligado). A linha embaixo do "
    "Modo explica o escolhido. Com 'Só internet' as portas redirecionadas escutam só em 127.0.0.1 e o grupo mostra "
    "quantas tentativas de alcançar a rede de casa foram recusadas desde que a máquina ligou, com os destinos. Uma cópia "
    "de sandbox não leva pastas da pessoa; abrir a rede de uma cópia ou compartilhar uma pasta com ela pede aprovação.",
)
save_id("rede_sandbox", new)
print(new, export(new, "34-ajustes-rede-sandbox"))
light = light_copy(new, 0, Y + 1400, TITLE_LIGHT)
save_id("rede_sandbox_claro", light)
print(light, export(light, "35-ajustes-rede-sandbox-claro"))

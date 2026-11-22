"""36–37 · Ajustes › Geral: "Modelo para sandboxes" (escuro e claro).

    python3 s13_modelo.py 2160 16870      (o escuro; a cópia clara vai para 4320 × 16870)

Parte de "Ajustes da máquina (hardware)": o conteúdo vira a seção Geral como o app a mostra (nome, sistema, pasta,
apagar) com o grupo novo "Sandbox dos agentes": a chave "Modelo para sandboxes". Só uma máquina marcada assim pode
ser copiada por um agente pedindo só na primeira vez; copiar qualquer outra pede sempre.
"""
import sys

from common import *  # noqa: F403

X, Y = int(sys.argv[1]), int(sys.argv[2])
TITLE = "Kalango VirtualDesk · Ajustes · Geral (modelo para sandboxes)"
TITLE_LIGHT = TITLE + " · claro"
SRC = json.load(open(IDS_FILE))["ajustes_hardware"]


# the same group and row as "Ajustes da máquina" (s05_ajustes.py)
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
    elif ctl and ctl.startswith("danger:"):
        bb = button(g, 0, y + (4 if b else -6), ctl[7:], "danger")
        bw = children(bb, 0)["width"]
        cmd("node.set", {"ids": [bb], "x": w - 16 - bw})
    elif ctl and ctl.startswith("btn:"):
        bb = button(g, 0, y + (4 if b else -6), ctl[4:], "secondary")
        bw = children(bb, 0)["width"]
        cmd("node.set", {"ids": [bb], "x": w - 16 - bw})
    if sep:
        frame(g, 16, y + (52 if b else 34), w - 32, 1, "linha", fill="border")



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


nodes = tree(new)
content = [n for n in nodes if n.get("name") == "Conteúdo"][0]["id"]
for n in nodes:
    if n.get("name", "").startswith("Grupo · ") or n.get("name") == "Aviso em linha":
        cmd("edit.delete", {"ids": [n["id"]]})
for t in [n["id"] for n in nodes if n.get("characters") == "Ajustes · Laboratório KalangoOS 0.3"]:
    cmd("node.set", {"ids": [t], "characters": "Ajustes · Alpine de testes"})
for t in [n["id"] for n in nodes if n.get("characters") == "Máquinas › Laboratório KalangoOS 0.3 · rodando"]:
    cmd("node.set", {"ids": [t], "characters": "Máquinas › Alpine de testes · desligada"})
# the side list: the app's sections, Geral the one shown
app_side(new, "Geral")
for item in []:
    kids = children(item, 1).get("children", [])
    label = [c for c in kids if c.get("name") == "Rótulo"]
    if not label:
        continue
    if label[0].get("characters") == "Geral":
        paint(item, "accent", 0.18)
        cmd("node.set", {"ids": [label[0]["id"]], "fontStyle": "SemiBold"})
    elif label[0].get("characters") == "Processador e memória":
        cmd("node.set", {"ids": [item], "fills": []})
        cmd("node.set", {"ids": [label[0]["id"]], "fontStyle": "Regular"})

# Geral: name, system, folder (as the app shows them)
W = 1108
g = group(content, 304, 92, W, 214, "GERAL")
inst("field", g, 16, 36, {"Rótulo": "Nome", "Valor": "Alpine de testes", "Ajuda": "Aparece na biblioteca e na dock"}, w=W - 32)
inst("field", g, 16, 122, {"Rótulo": "Sistema", "Valor": "alpine-virt 3.24.4 x86_64", "Ajuda": "Pasta: ~/.local/share/kalango/virtualdesk/maquinas/alpine-de-testes"}, w=W - 32)
# the new group
s = group(content, 304, 322, W, 96, "SANDBOX DOS AGENTES")
row(s, 40, W, "Modelo para sandboxes", "Agentes podem fazer cópias descartáveis desta máquina, pedindo só na primeira vez. Copiar uma máquina que não é modelo pede sempre.",
    ctl="on", sep=False, glyph="shield", when="agora")
# delete
d = group(content, 304, 434, W, 90, "APAGAR")
row(d, 40, W, "Apagar esta máquina", "O disco, os snapshots e os ajustes vão embora.", ctl="danger:Apagar…", sep=False)

annotate(
    new,
    "Ajustes › Geral de uma máquina da pessoa. Grupo 'Sandbox dos agentes' com a chave 'Modelo para sandboxes' (na hora): "
    "marcada, um agente pode fazer cópias descartáveis dela (vm.clonar) pedindo só na primeira vez; desmarcada (o padrão), "
    "copiar a máquina pede sempre, porque ela tem as coisas da pessoa. Numa cópia de sandbox o grupo não aparece.",
)
save_id("geral_modelo", new)
print(new, export(new, "36-ajustes-geral-modelo"))
light = light_copy(new, X + 2160, Y, TITLE_LIGHT)
save_id("geral_modelo_claro", light)
print(light, export(light, "37-ajustes-geral-modelo-claro"))

"""38–39 · Ajustes › O que os agentes podem fazer, com a coluna "Em cópias de sandbox" (escuro e claro).

    python3 s14_copias.py 0 18270      (o escuro; a cópia clara vai para 2160 × 18270)

O que entra numa cópia de sandbox ou sai dela (arquivos, pastas, ajustes que ligam a cópia a coisas da pessoa) pede
sempre; a pessoa pode escolher "nunca pedir" para as cópias, por grupo, explicitamente. A aprovação da "primeira vez"
nas máquinas da pessoa nunca vale para uma cópia.

A tela inteira de Ajustes como o app a mostra (substitui o frame 26): a pasta das máquinas, depois as permissões —
nomes e descrições das ferramentas como o app os tem.
"""
import sys

from common import *  # noqa: F403

X, Y = int(sys.argv[1]), int(sys.argv[2])
TITLE = "Kalango VirtualDesk · Ajustes · o que os agentes podem fazer (cópias de sandbox)"
TITLE_LIGHT = TITLE + " · claro"

remove(TITLE)
remove(TITLE_LIGHT)
fr, win = desktop(X, Y, TITLE)
c = chrome(win, "ajustes")
text(c, 24, 20, "Ajustes", 22, 600)
W = 1388
# where the machines live (the page's first group)
p = frame(c, 24, 64, W, 74, "Grupo · Onde ficam as máquinas", fill="surface", radius=6, stroke="border")
caps(p, 16, 14, "Onde ficam as máquinas")
icon(p, "folder", 12, 36, "muted")
text(p, 44, 34, "~/.local/share/kalango/virtualdesk/maquinas", 13, 600)
text(p, 44, 52, "44,7 GB livres", 11, 400, "muted")
b = button(p, 0, 34, "Abrir pasta", "secondary")
cmd("node.set", {"ids": [b], "x": W - 16 - children(b, 0)["width"]})
# what the agents can do
PITCH = 46
g = frame(c, 24, 154, W, 104 + 11 * PITCH + 60, "Grupo · O que os agentes podem fazer", fill="surface", radius=6, stroke="border")
caps(g, 16, 14, "O que os agentes podem fazer")
text(g, 16, 36, "O que os agentes do KalangoOS podem fazer com o VirtualDesk (ferramentas MCP pelo kalangod).", 12, 400, "text2")
COLS = [16, 300, 860, 1028, 1196]
SEL = [COLS[4] - COLS[3] - 16, W - COLS[4] - 16]
for i, h_ in enumerate(["Ferramenta", "O que faz", "Nível", "Pede aprovação", "Em cópias de sandbox"]):
    caps(g, COLS[i], 66, h_, "muted")
# (group tools, what it does — the app's own texts —, level, asks, in copies: a select value, or a muted text)
rows = [("vm.listar", "lista as máquinas e o estado de cada uma", "1 · ler", "nunca", "-só lê"),
        ("vm.captura_de_tela", "uma imagem da tela de uma máquina ligada", "1 · ler", "nunca", "-só lê"),
        ("vm.ajustes", "lê e muda processadores, memória, rede, som, CD…", "2 · mudar", "na primeira vez", "pergunta sempre"),
        ("vm.ligar · vm.pausar · vm.continuar", "liga uma máquina (ou retoma o estado salvo)", "2 · mudar", "na primeira vez", "-fica dentro da cópia"),
        ("vm.snapshot", "tira, lista, volta e apaga snapshots", "2 · mudar", "ao voltar", "-fica dentro da cópia"),
        ("vm.clonar", "faz uma cópia descartável de uma máquina (um modelo) para a sandbox de um agente, começando de um snapshot", "2 · mudar", "na primeira vez", "-—"),
        ("vm.criar", "cria uma máquina, com um disco de instalação (ISO) se quiser", "2 · mudar", "sempre", "-—"),
        ("vm.pastas", "compartilha pastas suas com uma máquina", "3 · seus arquivos", "sempre", "pergunta sempre"),
        ("vm.copiar_arquivo", "copia arquivos para dentro ou para fora", "3 · seus arquivos", "sempre", "nunca"),
        ("vm.executar", "roda um comando dentro da máquina (pelo agente dela)", "3 · sistema da máquina", "sempre", "-fica dentro da cópia"),
        ("vm.desligar · vm.apagar", "desliga uma máquina (pede ao sistema dela, ou na hora com forcar)", "4 · destrutivo", "sempre", "-fica dentro da cópia")]
for i, (t_, d, lv, ap, cp) in enumerate(rows):
    y = 88 + i * PITCH
    if i:
        frame(g, 16, y, W - 32, 1, "linha", fill="border")
    text(g, COLS[0], y + 15, t_, 12, 400, mono=True)
    text(g, COLS[1], y + 15, d, 12, 400, "text2", width=COLS[2] - COLS[1] - 24)
    col = {"1": "teal", "2": "blue", "3": "gold", "4": "red"}[lv[0]]
    chip(g, COLS[2], y + 13, lv, col)
    inst("select", g, COLS[3], y + 5, {"Valor": ap}, w=SEL[0])
    if cp.startswith("-"):
        text(g, COLS[4], y + 15, cp[1:], 12, 400, "muted")
    else:
        inst("select", g, COLS[4], y + 5, {"Valor": cp}, w=SEL[1])
y = 88 + len(rows) * PITCH + 8
text(g, 16, y, "Os níveis são os do kalangod (1 ler … 4 destrutivo); o nível 4 sempre pede. Tudo o que um agente faz entra na linha do tempo do sistema, com Desfazer quando dá para desfazer.",
     12, 400, "muted", width=W - 32)
text(g, 16, y + 22, "Em cópias de sandbox: o que entra na cópia ou sai dela pergunta sempre — a aprovação da primeira vez nas suas máquinas não vale para uma cópia. "
     "“Nunca” só vale para o que você escolher aqui. Microfone, área de transferência e rede maior que “só internet” perguntam sempre; um CD entra numa cópia só pela janela.",
     12, 400, "muted", width=W - 32)
annotate(win, "Ajustes do VirtualDesk (a página rola: depois vêm Este computador, USB e área de transferência). Coluna 'Em cópias "
              "de sandbox' (padrão: pergunta sempre): só os grupos que levam coisas suas para dentro ou para fora de uma cópia têm a "
              "escolha (vm.ajustes, vm.pastas, vm.copiar_arquivo); o resto fica dentro da cópia e não pede, ou não é sobre cópias. "
              "Linhas separadas por fios; nomes das ferramentas em JetBrains Mono, o resto em Inter. Motion: trocar uma opção mostra "
              "um visto ao lado por 1,2 s.")
save_id("mcp_permissoes_copias", fr)
print(fr, export(fr, "38-ajustes-permissoes-copias"))
light = light_copy(fr, X + 2160, Y, TITLE_LIGHT)
save_id("mcp_permissoes_copias_claro", light)
print(light, export(light, "39-ajustes-permissoes-copias-claro"))

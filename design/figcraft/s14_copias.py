"""38–39 · Ajustes › O que os agentes podem fazer, com a coluna "Em cópias de sandbox" (escuro e claro).

    python3 s14_copias.py 0 18270      (o escuro; a cópia clara vai para 2160 × 18270)

O que entra numa cópia de sandbox ou sai dela (arquivos, pastas, ajustes que ligam a cópia a coisas da pessoa) pede
sempre; a pessoa pode escolher "nunca pedir" para as cópias, por grupo, explicitamente. A aprovação da "primeira vez"
nas máquinas da pessoa nunca vale para uma cópia.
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
text(c, 24, 52, "O que os agentes do KalangoOS podem fazer com o VirtualDesk (ferramentas MCP pelo kalangod)", 12, 400, "muted")
W = 1388
g = frame(c, 24, 92, W, 770, "Permissões por ferramenta", fill="surface", radius=6, stroke="border")
caps(g, 16, 14, "O que os agentes podem fazer")
COLS = [16, 236, 724, 900, 1140]
for i, h_ in enumerate(["Ferramenta", "O que faz", "Nível", "Pede aprovação", "Em cópias de sandbox"]):
    caps(g, COLS[i], 44, h_, "muted")
# (group tools, what it does, level, asks, in copies: a select value, or a muted text)
rows = [("vm.listar", "lista as máquinas e o estado de cada uma", "1 · ler", "nunca", "-só lê"),
        ("vm.captura_de_tela", "uma imagem da tela de uma máquina ligada", "1 · ler", "nunca", "-só lê"),
        ("vm.ajustes", "lê e muda processadores, memória, pastas, rede…", "2 · mudar", "na primeira vez", "pergunta sempre"),
        ("vm.ligar · vm.pausar", "liga, pausa e continua", "2 · mudar", "na primeira vez", "-fica dentro da cópia"),
        ("vm.snapshot", "tira, lista e volta a snapshots", "2 · mudar", "ao voltar", "-fica dentro da cópia"),
        ("vm.clonar", "faz uma cópia descartável de um modelo", "2 · mudar", "na primeira vez", "-—"),
        ("vm.criar", "cria de um ISO ou do catálogo", "2 · mudar", "sempre", "-—"),
        ("vm.pastas", "compartilha pastas suas com uma máquina", "3 · seus arquivos", "sempre", "pergunta sempre"),
        ("vm.copiar_arquivo", "copia arquivos para dentro ou para fora", "3 · seus arquivos", "sempre", "nunca"),
        ("vm.executar", "roda um comando dentro da máquina", "3 · sistema da máquina", "sempre", "-fica dentro da cópia"),
        ("vm.desligar · vm.apagar", "desliga ou apaga uma máquina", "4 · destrutivo", "sempre", "-fica dentro da cópia")]
for i, (t, d, lv, ap, cp) in enumerate(rows):
    y = 70 + i * 56
    if i:
        frame(g, 16, y - 6, W - 32, 1, "linha", fill="border")
    text(g, COLS[0], y + 12, t, 12, 600, mono=True)
    text(g, COLS[1], y + 12, d, 12, 400, "text2")
    col = {"1": "teal", "2": "blue", "3": "gold", "4": "red"}[lv[0]]
    chip(g, COLS[2], y + 10, lv, col)
    inst("select", g, COLS[3], y + 4, {"Valor": ap}, w=COLS[4] - COLS[3] - 20)
    if cp.startswith("-"):
        text(g, COLS[4], y + 12, cp[1:], 12, 400, "muted")
    else:
        inst("select", g, COLS[4], y + 4, {"Valor": cp}, w=W - COLS[4] - 16)
y = 70 + len(rows) * 56 + 4
text(g, 16, y, "Os níveis são os do kalangod (1 ler … 4 destrutivo); o nível 4 pede sempre. Tudo o que um agente faz vai para a linha do tempo do sistema, com Desfazer quando dá.",
     12, 400, "muted", width=W - 32)
text(g, 16, y + 26, "Em cópias de sandbox: o que entra na cópia ou sai dela pergunta sempre — a aprovação da primeira vez nas suas máquinas não vale para uma cópia. "
     "“Nunca” só vale para o que você escolher aqui. Microfone, área de transferência e rede maior que “só internet” perguntam sempre; um CD entra numa cópia só pela janela.",
     12, 400, "muted", width=W - 32)
annotate(win, "Coluna nova 'Em cópias de sandbox' (padrão: pergunta sempre). Só os grupos que levam coisas suas para dentro "
              "ou para fora de uma cópia têm a escolha (vm.ajustes, vm.pastas, vm.copiar_arquivo); o resto fica dentro da cópia "
              "e não pede, ou não é sobre cópias. Motion: trocar uma opção mostra um visto ao lado por 1,2 s.")
save_id("mcp_permissoes_copias", fr)
print(fr, export(fr, "38-ajustes-permissoes-copias"))
light = light_copy(fr, X + 2160, Y, TITLE_LIGHT)
save_id("mcp_permissoes_copias_claro", light)
print(light, export(light, "39-ajustes-permissoes-copias-claro"))

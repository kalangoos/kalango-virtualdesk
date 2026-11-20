"""03–05 · Nova máquina: origem, sistema e recursos, criando."""
import sys

from common import *  # noqa: F403

WHICH, X, Y = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])

CATALOG = [("KalangoOS 0.3", "pré-lançamento · 3,2 GB", "accent", "K"), ("Ubuntu 26.04 LTS", "Desktop · 6,1 GB", "coral", "U"),
           ("Fedora 43", "Workstation · 2,4 GB", "blue", "F"), ("Debian 13", "Instalação pela rede · 650 MB", "red", "D"),
           ("Linux Mint 22", "Cinnamon · 2,8 GB", "teal", "M"), ("Alpine 3.22", "Virtual · 64 MB", "purple", "A")]


def steps(c, active):
    s = inst("steps", c, 0, 24)
    set_texts(s, {"Boas-vindas": "Origem", "Aparência": "Sistema e recursos", "Agentes": "Criar"})
    w = children(s, 0)["width"]
    cmd("node.set", {"ids": [s], "x": 1436 - 24 - w})
    _ = active
    return s


def footer(c, primary, secondary="Voltar", note=""):
    frame(c, 0, 861 - 64, 1436, 1, "linha", fill="border")
    if note:
        text(c, 24, 861 - 40, note, 12, 400, "muted")
    p = button(c, 0, 861 - 50, primary, "primary")
    pw = children(p, 0)["width"]
    cmd("node.set", {"ids": [p], "x": 1436 - 24 - pw})
    s = button(c, 0, 861 - 50, secondary, "flat")
    sw = children(s, 0)["width"]
    cmd("node.set", {"ids": [s], "x": 1436 - 24 - pw - 8 - sw})


def origem():
    title = "Kalango VirtualDesk · Nova máquina · origem"
    fr, win = desktop(X, Y, title)
    c = chrome(win, "maquinas")
    text(c, 24, 20, "Nova máquina", 22, 600)
    text(c, 24, 52, "De onde vem o sistema?", 12, 400, "muted")
    steps(c, 0)
    cards = [("disc", "Arquivo de imagem", "Um .iso que você já tem", "accent"), ("download", "Baixar um sistema livre", "Da lista verificada abaixo", "teal"),
             ("copy", "Copiar uma máquina", "Clone completo ou ligado", "gold"), ("disk", "Usar um disco existente", ".qcow2, .img, .vmdk ou .vdi", "blue")]
    for i, (g, a, b, col) in enumerate(cards):
        x = 24 + i * 351
        sel = i == 0
        k = frame(c, x, 92, 335, 112, f"Origem · {a}", fill="accent" if sel else "surface", alpha=0.10 if sel else 1, radius=6,
                  stroke="accent" if sel else "border", stroke_alpha=0.6 if sel else 1, sw=2 if sel else 1)
        t = frame(k, 16, 16, 40, 40, "tile", fill=col, alpha=0.16, radius=6)
        icon(t, g, 8, 8, col)
        text(k, 16, 68, a, 14, 600)
        text(k, 16, 88, b, 12, 400, "muted")
        if sel:
            ck = frame(k, 335 - 16 - 20, 16, 20, 20, "marcado", fill="accent", radius=99)
            icon(ck, "check", -2, -2, "accent_fg")
    # the chosen file
    drop = frame(c, 24, 224, 1388, 92, "Arquivo escolhido", fill="sunken", radius=6, stroke="divider")
    cmd("node.set", {"ids": [drop], "dashes": [4, 4]})
    t = frame(drop, 16, 22, 48, 48, "iso", fill="accent", alpha=0.16, radius=6)
    icon(t, "disc", 12, 12, "accent")
    text(drop, 80, 24, "debian-13.2.0-amd64-netinst.iso", 14, 600)
    text(drop, 80, 46, "650 MB · em Downloads · reconhecido: Debian 13 (64 bits, UEFI)", 12, 400, "muted")
    chip(drop, 1388 - 16 - 92 - 120 - 12, 36, "SHA-256 confere", "teal")
    b = button(drop, 1388 - 16 - 92, 28, "Trocar…", "secondary", w=92)
    _ = b
    caps(c, 24, 344, "Sistemas livres para baixar")
    text(c, 1412 - 260, 342, "Baixados direto do site oficial de cada um", 12, 400, "muted", width=260, align="right")
    for i, (n, d, col, letter) in enumerate(CATALOG):
        x = 24 + (i % 3) * 468
        y = 372 + (i // 3) * 92
        k = frame(c, x, y, 452, 80, f"Sistema · {n}", fill="surface", radius=6, stroke="border")
        tile = frame(k, 16, 16, 48, 48, "inicial", fill=col, alpha=0.18, radius=6)
        text(tile, 0, 13, letter, 18, 700, col, width=48, align="center")
        text(k, 80, 20, n, 14, 600)
        text(k, 80, 42, d, 12, 400, "muted")
        icon_button(k, 452 - 16 - 30, 25, "download", "text")
    note = frame(c, 24, 572, 1388, 0, "x")
    cmd("edit.delete", {"ids": [note]})
    hint = inst("notice_info", c, 24, 576, {"Texto": "Arraste um arquivo .iso para qualquer lugar da janela para começar por ele.", "Ação": "Abrir pasta"}, w=1388)
    _ = hint
    footer(c, "Continuar", "Cancelar", "Passo 1 de 3")
    annotate(win, "Motion: os quatro cartões de origem entram em cascata (mola suave, 24 ms). Escolher um cartão: a borda "
                  "cresce para 2 px e o visto aparece com a mola elástica (380/20/1). Soltar um .iso na janela: um véu de "
                  "accent 8% com borda tracejada pulsa enquanto o arquivo está por cima; ao soltar, o cartão 'Arquivo "
                  "escolhido' desliza de cima (mola suave). Avançar de passo: as páginas deslizam para a esquerda (320 ms).")
    save_id("assistente_origem", fr)
    print(fr, export(fr, "03-nova-maquina-origem"))


def slider_row(c, x, y, label, value, frac, note):
    text(c, x, y, label, 13, 500)
    v = text(c, x + 400, y, value, 13, 600, "text", width=160, align="right")
    _ = v
    s = inst("slider", c, x, y + 26, w=560)
    # detached: the knob's position and the glyph change per row (an instance keeps the main's)
    cmd("component.detach", {"ids": [s]})
    for v in find(s, "icon/volume"):
        cmd("edit.delete", {"ids": [v]})
    for vid in find(s, "valor"):
        cmd("node.set", {"ids": [vid], "width": max(10, int(530 * frac))})
    for kid in find(s, "botão"):
        cmd("node.set", {"ids": [kid], "x": max(0, int(530 * frac) - 9)})
    text(c, x, y + 52, note, 11, 400, "muted")


def recursos():
    title = "Kalango VirtualDesk · Nova máquina · sistema e recursos"
    fr, win = desktop(X, Y, title)
    c = chrome(win, "maquinas")
    text(c, 24, 20, "Sistema e recursos", 22, 600)
    text(c, 24, 52, "debian-13.2.0-amd64-netinst.iso · Debian 13", 12, 400, "muted")
    steps(c, 1)
    L = frame(c, 24, 92, 600, 690, "Formulário")
    fld = inst("field", L, 0, 0, {"Rótulo": "Nome", "Valor": "Servidor de testes", "Ajuda": "Aparece na biblioteca e na dock"}, w=600)
    _ = fld
    text(L, 0, 98, "Sistema", 12, 400, "muted")
    sel = inst("select", L, 0, 118, {"Valor": "Debian 13 (64 bits)"}, w=600)
    _ = sel
    slider_row(L, 0, 178, "Processadores", "2 de 16", 2 / 16, "Recomendado: 2. Mais do que a metade deixa este computador lento.")
    slider_row(L, 0, 262, "Memória", "2 GB de 46 GB", 2 / 46, "Recomendado: 2 GB. A máquina só usa o que precisa até esse limite.")
    slider_row(L, 0, 346, "Disco", "20 GB", 0.2, "Cresce conforme o uso (qcow2): hoje ocupa quase nada. 84 GB livres aqui.")
    text(L, 0, 432, "Inicialização", 13, 500)
    seg = inst("segmented", L, 0, 456, {"Flutuante": "UEFI", "Fixa": "UEFI + Secure Boot", "Lateral": "BIOS"}, w=420)
    _ = seg
    for i, (lab, on) in enumerate([("Compartilhar a pasta Downloads com a máquina", True), ("Área de transferência compartilhada", True),
                                    ("Ligar a máquina e abrir a instalação ao terminar", True), ("Sem rede (máquina isolada)", False)]):
        inst("check_on" if on else "check_off", L, 0, 516 + i * 34, {"Rótulo": lab})
    # summary
    R = frame(c, 664, 92, 748, 690, "Resumo", fill="surface", radius=6, stroke="border")
    caps(R, 20, 20, "Resumo")
    text(R, 20, 44, "Servidor de testes", 18, 600)
    text(R, 20, 70, "Debian 13 · 2 CPUs · 2 GB · disco de 20 GB · UEFI · NAT", 12, 400, "muted")
    caps(R, 20, 116, "Este computador")
    items = [("Processadores", "2 de 16 núcleos", 2 / 16, 0.31, "teal"), ("Memória", "2 de 46 GB", 2 / 46, 0.48, "gold"), ("Disco", "até 20 de 84 GB livres", 20 / 84, 0.0, "blue")]
    for i, (a, b, frac, used, col) in enumerate(items):
        y = 142 + i * 64
        text(R, 20, y, a, 13, 500)
        text(R, 528, y, b, 12, 400, "text2", width=200, align="right")
        frame(R, 20, y + 26, 708, 10, "trilho", fill="realce", alpha=0.08, radius=4)
        if used:
            frame(R, 20, y + 26, int(708 * used), 10, "outras máquinas", fill="text2", alpha=0.35, radius=4)
        frame(R, 20 + int(708 * used), y + 26, max(8, int(708 * frac)), 10, "esta", fill=col, radius=4)
    text(R, 20, 340, "Cinza: o que as outras máquinas ligadas já usam.", 11, 400, "muted")
    sug = frame(R, 20, 380, 708, 88, "Sugestão do agente", fill="accent", alpha=0.08, radius=6, stroke="accent", stroke_alpha=0.35)
    sp = frame(sug, 12, 12, 32, 32, "spark", fill="accent", alpha=0.18, radius=6)
    icon(sp, "spark", 4, 4, "accent")
    text(sug, 56, 12, "Instalação sem perguntas", 13, 600)
    text(sug, 56, 32, "O agente pode responder o instalador do Debian por você: usuário 'dev', fuso de", 12, 400, "muted")
    text(sug, 56, 50, "São Paulo, SSH ligado. Você revê tudo antes de começar.", 12, 400, "muted")
    sw = inst("switch_on", sug, 708 - 12 - 40, 14)
    _ = sw
    caps(R, 20, 500, "Pastas compartilhadas")
    row = frame(R, 20, 524, 708, 44, "pasta", fill="sunken", radius=6)
    icon(row, "folder", 8, 10, "accent")
    text(row, 40, 13, "~/Downloads", 12, 500)
    text(row, 160, 13, "→  na máquina: /mnt/Downloads", 12, 400, "muted")
    chip(row, 708 - 12 - 82, 12, "leitura e escrita", "muted", 0.08)
    text(R, 20, 584, "+ Adicionar pasta", 12, 500, "accent_text")
    footer(c, "Criar máquina", "Voltar", "Passo 2 de 3 · tudo pode ser mudado depois em Ajustes da máquina")
    annotate(win, "Motion: os controles deslizantes movem o preenchimento das barras do resumo ao vivo (mola rápida "
                  "520/38/1). Passar do recomendado pinta o valor de gold e mostra o aviso embaixo com fade de 120 ms. "
                  "A sugestão do agente entra por último (mola suave, 180 ms depois).")
    save_id("assistente_recursos", fr)
    print(fr, export(fr, "04-nova-maquina-recursos"))


def criando():
    title = "Kalango VirtualDesk · Nova máquina · criando"
    fr, win = desktop(X, Y, title)
    c = chrome(win, "maquinas")
    text(c, 24, 20, "Criando a máquina", 22, 600)
    text(c, 24, 52, "Servidor de testes · Debian 13", 12, 400, "muted")
    steps(c, 2)
    k = frame(c, 418, 140, 600, 470, "Progresso", fill="surface", radius=6, stroke="border")
    t = frame(k, 24, 24, 56, 56, "ícone", fill="red", alpha=0.18, radius=6)
    text(t, 0, 15, "D", 20, 700, "red", width=56, align="center")
    text(k, 96, 30, "Baixando o Debian 13", 16, 600)
    text(k, 96, 54, "do site oficial · 390 de 650 MB · 18 MB/s · falta 15 s", 12, 400, "muted")
    p = inst("progress60", k, 24, 104, {"Rótulo": "Download", "Valor": "60%"}, w=552)
    _ = p
    rows = [("check", "teal", "Espaço em disco conferido", "84 GB livres"), ("download", "accent", "Baixando a imagem", "60%"),
            ("shield", "dim", "Conferir SHA-256", "esperando"), ("disk", "dim", "Criar disco de 20 GB (qcow2)", "esperando"),
            ("play", "dim", "Ligar e abrir a instalação", "esperando")]
    for i, (g, col, a, b) in enumerate(rows):
        y = 160 + i * 48
        bx = frame(k, 24, y, 32, 32, "passo", fill=col, alpha=0.16 if col != "dim" else 0.08, radius=99)
        icon(bx, g, 4, 4, col if col != "dim" else "muted")
        text(k, 72, y + 8, a, 13, 500 if col != "dim" else 400, "text" if col != "dim" else "muted")
        text(k, 376, y + 8, b, 12, 400, "text2" if col != "dim" else "dim", width=200, align="right")
    frame(k, 0, 410, 600, 1, "linha", fill="border")
    text(k, 24, 432, "Pode fechar esta janela: o download continua e avisa quando terminar.", 12, 400, "muted")
    b = button(k, 600 - 24 - 90, 422, "Cancelar", "secondary", w=90)
    _ = b
    annotate(win, "Motion: a barra avança em mola suave (nunca salta para trás). Cada passo concluído troca o ícone por um "
                  "visto com a mola elástica e a linha de baixo acende (fade 120 ms). Ao terminar, o cartão encolhe até o "
                  "cartão da máquina na biblioteca (mola suave) e a janela da máquina abre ligando.")
    save_id("assistente_criando", fr)
    print(fr, export(fr, "05-nova-maquina-criando"))


{"origem": origem, "recursos": recursos, "criando": criando}[WHICH]()

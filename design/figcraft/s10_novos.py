"""17–26 · GPU, modo integrado, agentes e MCP."""
import sys

from common import *  # noqa: F403
from fclib import _id
from s05_ajustes import group, head, row, side

WHICH, X, Y = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])


def right_text(parent, xr, y, s, size=12, weight=400, color="text2"):
    t = text(parent, 0, y, s, size, weight, color)
    w = children(t, 0)["width"]
    cmd("node.set", {"ids": [t], "x": xr - w})
    return t


def right_button(parent, xr, y, label, kind="secondary"):
    b = button(parent, 0, y, label, kind)
    w = children(b, 0)["width"]
    cmd("node.set", {"ids": [b], "x": xr - w})
    return b, w


# ---------------------------------------------------------------- GPU

def gpu():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Ajustes · Vídeo e GPU")
    c = chrome(win, "maquinas")
    head(c, "Ajustes · Laboratório KalangoOS 0.3", "Máquinas › Laboratório KalangoOS 0.3 · desligada")
    side(c, ["Vídeo e GPU"])
    W = 1108
    det = frame(c, 304, 92, W, 92, "Detecção", fill="surface", radius=6, stroke="border")
    caps(det, 16, 14, "Este computador")
    for i, (ok, t) in enumerate([(True, "QEMU com virgl: OpenGL na máquina"), (False, "Vulkan (Venus) precisa do QEMU 9.2"), (True, "IOMMU ligado · 18 grupos"),
                                 (True, "2 GPUs: GeForce RTX 4070 (tela) · Radeon RX 7600 (livre)"), (False, "Nenhuma GPU particionável (SR-IOV ou vGPU)")]):
        x = 16 + (i % 3) * 360
        y = 38 + (i // 3) * 24
        icon(det, "check" if ok else "info", x - 4, y - 4, "teal" if ok else "muted")
        text(det, x + 22, y, t, 12, 400, "text2" if ok else "muted")
    caps(c, 304, 204, "Como a máquina usa a GPU")
    modes = [("Compartilhada (3D)", "virgl · a GPU fica com este computador e com as outras máquinas", "teal", "Recomendado", True, False),
             ("Dedicada (passagem)", "a máquina recebe uma GPU inteira (VFIO) · quase o desempenho nativo", "gold", "Radeon RX 7600 livre", False, False),
             ("Particionada", "uma fatia da GPU (SR-IOV ou vGPU) · várias máquinas ao mesmo tempo", "muted", "indisponível", False, True)]
    for i, (t, sub, col, ch, sel, off) in enumerate(modes):
        x = 304 + i * 377
        k = frame(c, x, 228, 361, 132, f"Modo · {t}", fill="accent" if sel else "surface", alpha=0.10 if sel else 1, radius=6,
                  stroke="accent" if sel else "border", stroke_alpha=0.6 if sel else 1, sw=2 if sel else 1)
        tl = frame(k, 16, 16, 40, 40, "tile", fill=col, alpha=0.16 if col != "muted" else 0.08, radius=6)
        icon(tl, "cpu" if i != 2 else "layers", 8, 8, col)
        text(k, 16, 68, t, 14, 600, "muted" if off else "text")
        text(k, 16, 90, sub, 11, 400, "muted", width=329)
        chip(k, 361 - 16 - int(len(ch) * 6.2 + 14), 24, ch, col, 0.16 if col != "muted" else 0.08)
        if sel:
            ck = frame(k, 361 - 16 - 20 - 0, 104, 20, 20, "marcado", fill="accent", radius=99)
            icon(ck, "check", -2, -2, "accent_fg")
    g = group(c, 304, 380, W, 200, "Compartilhada (3D)")
    row(g, 40, W, "OpenGL na máquina (virgl)", "virtio-gpu-gl · funciona com qualquer GPU deste computador", "on", when="religar")
    row(g, 96, W, "Vulkan na máquina (Venus)", "o QEMU 8.2 instalado não tem Venus; chega com o QEMU 9.2", "off", when="nao", why="QEMU antigo")
    row(g, 152, W, "Memória de vídeo para a máquina", None, "select", "Automática", sep=False, when="religar")
    g2 = group(c, 304, 596, W, 248, "Dedicada (passagem VFIO)")
    gp = [("GeForce RTX 4070", "grupo IOMMU 14 · vídeo + áudio · mostra a tela deste computador", "nao", "usada pela tela"),
          ("Radeon RX 7600", "grupo IOMMU 15 · vídeo 0c:00.0 + áudio 0c:00.1 · livre", "religar", "")]
    for i, (n, sub, w_, why) in enumerate(gp):
        y = 40 + i * 64
        r = frame(g2, 16, y, W - 32, 56, f"GPU · {n}", fill="sunken", radius=6)
        icon(r, "cpu", 10, 16, "muted" if w_ == "nao" else "text")
        text(r, 42, 10, n, 13, 600, "muted" if w_ == "nao" else "text")
        text(r, 42, 30, sub, 11, 400, "muted")
        when_chip(r, 42 + int(len(n) * 7.6) + 8, 9, w_, why)
        if w_ != "nao":
            right_button(r, W - 32 - 12, 10, "Reservar para a máquina", "secondary")
    inst("notice_warn", g2, 16, 176, {"Texto": "Passar a GPU que mostra a tela deixaria este computador sem imagem: o VirtualDesk não oferece.", "Ação": "Saiba mais"}, w=W - 32)
    annotate(win, "Motion: os três cartões de modo entram em cascata; escolher um faz a borda crescer (mola elástica) e o "
                  "grupo de baixo troca com cross-fade de 180 ms. A detecção roda ao abrir a seção: cada linha aparece com um "
                  "visto ou um i cinza assim que a resposta chega (sem esperar as outras). 'Reservar para a máquina' abre a "
                  "aprovação do sistema (quadro 18).")
    save_id("gpu", fr)
    print(fr, export(fr, "17-ajustes-video-gpu"))


def dialog_box(parent, x, y, w, h, title, sub, steps, primary, secondary="Cancelar", tone="accent"):
    d = frame(parent, x, y, w, h, f"Diálogo · {title}", fill="surface", radius=8, stroke="border")
    sp = frame(d, 20, 20, 36, 36, "ícone", fill=tone, alpha=0.18, radius=6)
    icon(sp, "shield", 6, 6, tone)
    text(d, 68, 20, title, 15, 600, width=w - 88)
    text(d, 68, 44, sub, 12, 400, "muted", width=w - 88)
    yy = 92
    for i, (a, b, ch) in enumerate(steps):
        r = frame(d, 20, yy, w - 40, 52, f"passo {i + 1}", fill="sunken", radius=6)
        n = frame(r, 12, 15, 22, 22, "n", fill="control", radius=99)
        text(n, 0, 3, str(i + 1), 11, 600, "text2", width=22, align="center")
        text(r, 46, 9, a, 12, 600)
        text(r, 46, 28, b, 11, 400, "muted", width=w - 40 - 46 - 120)
        if ch:
            chip(r, w - 40 - 12 - int(len(ch) * 6.2 + 14), 16, ch, "accent")
        yy += 60
    right_button(d, w - 20, h - 56, primary, "primary")
    pw = children(d, 1)["children"][-1]["width"]
    right_button(d, w - 20 - pw - 8, h - 56, secondary, "flat")
    return d


def gpu_approval():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · GPU dedicada · aprovação e IOMMU")
    cmd("node.set", {"ids": [win], "visible": True})
    c = chrome(win, "maquinas")
    veil = frame(win, 0, 0, 1500, 910, "véu", fill="scrim", alpha=0.6)
    _ = veil
    dialog_box(win, 90, 150, 640, 470, "Reservar a Radeon RX 7600 para o Laboratório?",
               "O sistema tira a GPU do driver deste computador e entrega à máquina. Ao desligar a máquina, ela volta.",
               [("Soltar o vídeo e o áudio do driver amdgpu", "0c:00.0 e 0c:00.1 · grupo IOMMU 15 inteiro", "kalangod"),
                ("Ligar os dois ao vfio-pci", "só enquanto a máquina roda", "kalangod"),
                ("Ligar o Laboratório com a GPU", "-device vfio-pci · o monitor ligado nela mostra a máquina", ""),
                ("Ao desligar: devolver ao amdgpu", "fica na linha do tempo · Desfazer volta na hora", "")],
               "Aprovar e ligar")
    dialog_box(win, 770, 150, 640, 410, "Ligar o IOMMU neste computador?",
               "A passagem de GPU precisa do IOMMU. O sistema acrescenta uma opção na linha de inicialização e pede para reiniciar.",
               [("Acrescentar amd_iommu=on iommu=pt", "em /etc/default/grub · cópia guardada para desfazer", "kalangod"),
                ("Atualizar o GRUB", "update-grub", "kalangod"),
                ("Reiniciar quando você quiser", "nada muda até reiniciar", "")],
               "Aprovar", "Agora não", tone="gold")
    _ = c
    annotate(win, "Motion: o véu escurece em 220 ms e o diálogo nasce do botão que o abriu (escala 0,96→1, mola rápida). Os "
                  "passos marcados 'kalangod' são os que pedem privilégio: o sistema mostra a aprovação dele, e cada passo "
                  "vira um item da linha do tempo com Desfazer. Recusar fecha com a mola rápida e não muda nada.")
    save_id("gpu_aprovacao", fr)
    print(fr, export(fr, "18-gpu-aprovacao-iommu"))


# ---------------------------------------------------------------- modo integrado

def guest_window(parent, x, y, w, h, title, kind):
    g = frame(parent, x, y, w, h, f"Janela da máquina · {title}", fill="surface", radius=8, stroke="border")
    bar = frame(g, 0, 0, w, 36, "barra", fill="base")
    logo(bar, "ubuntu", 10, 8, 20)
    text(bar, 38, 10, title, 12, 600)
    chip(bar, w - 64 - 12 - 108, 8, "da máquina Dev", "accent")
    inst("window_controls", bar, w - 12 - 64, 10)
    body = frame(g, 0, 36, w, h - 36, "conteúdo", fill="sunken")
    if kind == "editor":
        for i, l in enumerate(["fn main() {", "    let maquina = \"Ubuntu Dev\";", "    println!(\"olá de {maquina}\");", "}", "", "// rodando como janela do KalangoOS"]):
            text(body, 52, 16 + i * 20, l, 12, 400, "teal" if i == 2 else "text2", mono=True)
            text(body, 16, 16 + i * 20, str(i + 1), 12, 400, "dim", mono=True)
    else:
        for i, l in enumerate(["dev@ubuntu-dev:~/projeto$ cargo build", "   Compiling projeto v0.1.0", "    Finished dev in 3.2s", "dev@ubuntu-dev:~/projeto$ _"]):
            text(body, 14, 14 + i * 20, l, 12, 400, "teal" if "Finished" in l else "text2", mono=True)
    return g


def integrated_desktop():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Modo integrado · apps da máquina como janelas")
    cmd("edit.delete", {"ids": [win]})
    guest_window(fr, 120, 90, 880, 560, "main.rs — Editor de Texto", "editor")
    guest_window(fr, 1040, 380, 720, 380, "Terminal", "terminal")
    # the integrated-mode pill
    pill = frame(fr, 1500, 44, 380, 44, "Modo integrado (controle)", fill="raised", alpha=0.96, radius=8)
    logo(pill, "ubuntu", 10, 10, 24)
    text(pill, 44, 7, "Ubuntu Dev · modo integrado", 12, 600)
    text(pill, 44, 24, "2 apps abertos · a área de trabalho dela está escondida", 11, 400, "muted")
    sair = frame(pill, 380 - 10 - 48, 8, 48, 28, "Sair", fill="control", radius=4)
    text(sair, 0, 7, "Sair", 12, 600, width=48, align="center")
    # the dock gets the guest apps with the guest system's mark
    ext = frame(fr, 1240, 1018, 160, 54, "Dock · apps da máquina", fill="surface", alpha=0.94, radius=8)
    for j, comp in enumerate([365, 323, 305]):
        holder = frame(ext, 8 + j * 50, 5, 44, 44, "app da máquina")
        a = inst(comp, holder, 0, 0)
        cmd("node.set", {"ids": [a], "width": 40, "height": 40, "x": 2, "y": 0})
        logo(holder, "ubuntu", 26, 26, 18, radius=4)
        if j < 2:
            frame(holder, 18, 41, 8, 3, "aberto", fill="accent", radius=2)
    tip = inst("tooltip", fr, 1200, 976)
    set_texts(tip, {"Mostrar aplicativos": "Editor de Texto (Ubuntu Dev)"})
    annotate(fr, "Modo integrado (Linux, waypipe sobre vsock): cada app da máquina é uma janela Wayland de verdade no niri, "
                 "com a borda e os controles do KalangoOS, e um ícone próprio na dock com a marca do sistema da máquina. "
                 "Motion: ao entrar, a janela da máquina encolhe até a pílula do topo (mola suave, 320 ms) e os apps "
                 "abertos aparecem um a um (cascata 24 ms, escala 0,96→1). Ao sair, o caminho inverso: as janelas "
                 "voltam para dentro da janela da máquina. Apps da máquina abrem em niri como qualquer outro (lado a lado, "
                 "espaço de trabalho, tela cheia).")
    save_id("integrado_desktop", fr)
    print(fr, export(fr, "19-modo-integrado-desktop"))


def integrated_launcher():
    import s04_janela
    s04_janela.EXTRA_TOOL = ("layers", "Integrar", "accent_text", "accent", False)
    from s04_janela import vm_window, WW, WH
    fr, win, head_, group_, gx, ids, body = vm_window("Kalango VirtualDesk · Modo integrado · entrar e lançador")
    veil = frame(body, 0, 0, WW, WH - 49, "véu", fill="scrim", alpha=0.6)
    _ = veil
    P = frame(win, (WW - 560) / 2, 120, 560, 640, "Entrar no modo integrado", fill="sunken", radius=8, stroke="border")
    logo(P, "kalangoos", 20, 20, 40)
    text(P, 72, 22, "Apps do Laboratório no seu desktop", 16, 600)
    text(P, 72, 46, "Cada programa vira uma janela do KalangoOS; a área de trabalho da máquina some.", 12, 400, "muted", width=470)
    caps(P, 20, 92, "Preparando")
    for i, (g, col, a, b2) in enumerate([("check", "teal", "Canal vsock 3:7000", "aberto"), ("check", "teal", "waypipe na máquina", "1.0.0 · já instalado"),
                                         ("clock", "accent", "Esconder a área de trabalho da máquina", "agora…")]):
        y = 116 + i * 40
        bxx = frame(P, 20, y, 28, 28, "passo", fill=col, alpha=0.16, radius=99)
        icon(bxx, g, 2, 2, col)
        text(P, 60, y + 6, a, 13, 500)
        right_text(P, 540, y + 7, b2, 12, 400, "text2")
    frame(P, 20, 244, 520, 1, "linha", fill="border")
    caps(P, 20, 260, "Abrir como janela")
    inst("ask_compact", P, 340, 254, {"Texto": "Buscar programa"}, w=200)
    apps = [(365, "Editor de Texto"), (323, "Terminal"), (305, "Navegador"), (293, "Arquivos"), (90820, "Calculadora")]
    for i, (comp, n) in enumerate(apps):
        y = 294 + i * 56
        r = frame(P, 12, y, 536, 48, f"App · {n}", radius=6, fill="accent" if i == 0 else None, alpha=0.08)
        a = inst(comp, r, 0, 0)
        cmd("node.set", {"ids": [a], "width": 36, "height": 36, "x": 8, "y": 6})
        text(r, 56, 8, n, 13, 600)
        text(r, 56, 26, f"{n} (Laboratório) · fica na dock", 11, 400, "muted")
        if i < 2:
            chip(r, 536 - 12 - 60, 14, "na dock", "accent")
        else:
            text(r, 536 - 12 - 46, 15, "Abrir", 12, 600, "accent_text")
    right_button(P, 540, 640 - 56, "Integrar agora", "primary")
    annotate(win, "Motion: o botão Integrar acende (accent 16%) e a folha nasce dele (mola rápida). Os passos de preparo "
                  "trocam o relógio por um visto com a mola elástica. 'Integrar agora': a tela da máquina dissolve (260 ms) "
                  "e a janela encolhe até a pílula do modo integrado no topo (quadro 19). O mesmo botão, aceso, sai do modo.")
    save_id("integrado_lancador", fr)
    print(fr, export(fr, "20-modo-integrado-entrar"))


def integrated_variants():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Modo integrado · Windows e indisponível")
    cmd("edit.delete", {"ids": [win]})
    # windows (RemoteApp) app window
    g = frame(fr, 80, 100, 820, 520, "Janela · Planilha (Windows 11 · RemoteApp)", fill="surface", radius=8, stroke="border")
    bar = frame(g, 0, 0, 820, 36, "barra", fill="base")
    logo(bar, "windows", 10, 8, 20)
    text(bar, 38, 10, "Relatório.xlsx — Planilha", 12, 600)
    chip(bar, 820 - 64 - 12 - 150, 8, "da máquina Escritório", "accent")
    inst("window_controls", bar, 820 - 12 - 64, 10)
    body = frame(g, 0, 36, 820, 484, "conteúdo", fill="sunken")
    for r_ in range(10):
        for c_ in range(6):
            frame(body, 16 + c_ * 130, 16 + r_ * 30, 128, 28, "célula", fill="surface2" if r_ == 0 else "surface", radius=2)
    # unavailable cards
    for i, (lid, t, why, act) in enumerate([
            ("windows", "Escritório (Windows 11) · RemoteApp", "O FreeRDP não está instalado neste computador. Sem ele, os apps do Windows ficam na janela da máquina.", "Pedir ao agente para instalar"),
            ("alpinelinux", "Rede da oficina (Alpine) · sem tela", "Esta máquina não tem programas gráficos: não há o que integrar.", ""),
            ("debian", "Servidor de testes (Debian)", "O waypipe não está na máquina. O agente da máquina pode instalar (apt install waypipe) com a sua aprovação.", "Instalar pela máquina")]):
        y = 100 + i * 170
        k = frame(fr, 960, y, 860, 150, f"Indisponível · {t}", fill="surface", radius=8, stroke="border")
        logo(k, lid, 20, 20, 40)
        text(k, 76, 22, t, 14, 600)
        chip(k, 76, 46, "modo integrado indisponível", "muted", 0.08)
        text(k, 76, 76, why, 12, 400, "text2", width=760)
        if act:
            right_button(k, 860 - 20, 104, act, "secondary")
    annotate(fr, "Windows: cada app abre por RemoteApp do FreeRDP (/app:) numa janela própria, com a marca do sistema na "
                 "barra e na dock. Indisponível sempre diz o motivo e o caminho (instalar o FreeRDP aqui, o waypipe na "
                 "máquina) — nunca um botão morto. Motion: os cartões entram em cascata; 'Instalar pela máquina' abre o "
                 "plano do agente (quadro 23).")
    save_id("integrado_variantes", fr)
    print(fr, export(fr, "21-modo-integrado-windows-e-indisponivel"))


# ---------------------------------------------------------------- agentes

def agent_panel(parent, x, y, w, h, title, request, steps, limits, primary, status=("espera você", "gold")):
    P = frame(parent, x, y, w, h, f"Agente · {title}", fill="surface", radius=8, stroke="border")
    icon(P, "spark", 12, 14, "accent")
    text(P, 42, 18, f"Agente · {title}", 14, 600)
    chip(P, w - 20 - 30 - int(len(status[0]) * 6.2 + 14) - 8, 16, status[0], status[1])
    icon_button(P, w - 20 - 30, 13, "close", "muted", fill=None)
    bub = frame(P, 100, 56, w - 120, 50, "pedido", fill="control", radius=6)
    text(bub, 12, 8, request, 13, 400, width=w - 144)
    text(P, 20, 122, "Vou fazer assim. Nada acontece na máquina sem a sua aprovação:", 12, 400, "text2")
    yy = 146
    for i, (a, b, ch, col) in enumerate(steps):
        r = frame(P, 20, yy, w - 40, 56, f"passo {i + 1}", radius=6, stroke="border", fill="accent" if col == "accent_now" else None, alpha=0.08)
        n = frame(r, 12, 17, 22, 22, "n", fill="teal" if col == "teal" else "control", alpha=0.18 if col == "teal" else 1, radius=99)
        if col == "teal":
            icon(n, "check", -1, -1, "teal")
        else:
            text(n, 0, 3, str(i + 1), 11, 600, "text2", width=22, align="center")
        text(r, 46, 10, a, 13, 500)
        text(r, 46, 30, b, 11, 400, "muted", mono=b.startswith("$"), width=w - 40 - 46 - 110)
        if ch:
            c2 = "teal" if col == "teal" else ("accent" if col in ("accent", "accent_now") else "gold")
            chip(r, w - 40 - 12 - int(len(ch) * 6.2 + 14), 18, ch, c2)
        yy += 64
    lim = frame(P, 20, yy + 4, w - 40, 52, "limites", fill="sunken", radius=6)
    icon(lim, "shield", 6, 14, "muted")
    text(lim, 38, 9, limits, 11, 400, "text2", width=w - 40 - 50)
    by = h - 56
    pb, pw = right_button(P, w - 20, by, primary, "primary")
    text(P, w - 20 - pw - 16 - 96, by + 10, "Ajustar o plano", 13, 600, "text2")
    b2 = button(P, 20, by, "Cancelar", "secondary")
    _ = (pb, b2)
    return P


def agent_library():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Pedir ao agente (biblioteca)")
    c = chrome(win, "maquinas")
    from s01_biblioteca import card, header
    from data import VMS
    header(c, "5 máquinas · 2 rodando · 1 pausada · 86 GB em disco")
    for i, vm in enumerate(VMS[:2]):
        card(c, 24 + i * 468, 160, vm, w=452, h=316)
    ask = frame(c, 24, 500, 920, 200, "Pedir ao agente", fill="surface", radius=6, stroke="border")
    icon(ask, "spark", 12, 12, "accent")
    caps(ask, 42, 18, "Pedir ao agente")
    text(ask, 16, 44, "Diga o que precisa. O agente cria, liga e mexe nas máquinas por você, e cada passo pede a sua aprovação.", 13, 400, "text2", width=880)
    inst("ask_medium", ask, 16, 84, {"Texto": "“crie uma máquina Ubuntu com 8 GB e compartilhe Projetos”"}, w=888)
    for i, s_ in enumerate(["Tirar um snapshot de todas antes da atualização de hoje", "Por que o Estúdio de design está lento?"]):
        text(ask, 26, 136 + i * 28, s_, 12, 600, "text")
    agent_panel(c, 964, 92, 448, 752, "plano para uma máquina nova", "Crie uma máquina Ubuntu com 8 GB e compartilhe a pasta Projetos",
                [("Baixar o Ubuntu 26.04 LTS", "do site oficial · confere o SHA-256 · 6 GB", "aprovar", "accent"),
                 ("Criar “Ubuntu Projetos”", "4 CPUs · 8 GB · disco de 64 GB · UEFI", "aprovar", "accent"),
                 ("Compartilhar ~/Projetos", "somente leitura · etiqueta “Projetos”", "você escolhe", "gold"),
                 ("Ligar e abrir a instalação", "a janela da máquina abre na sua frente", "", "accent")],
                "Limites: só cria e liga esta máquina; não apaga nada, não lê seus arquivos; Esc Esc para tudo.",
                "Aprovar e criar")
    annotate(win, "Motion: o pedido sobe do campo para o painel (mola suave); o plano aparece passo a passo em cascata de "
                  "24 ms enquanto o modelo local (LFM3) responde. 'Aprovar e criar' troca cada número por um anel e depois "
                  "por um visto (mola elástica) conforme o passo termina; o cartão da máquina nova entra na grade com a "
                  "mesma mola.")
    save_id("agente_biblioteca", fr)
    print(fr, export(fr, "22-pedir-ao-agente-biblioteca"))


def agent_vm():
    from s04_janela import vm_window, WW, WH
    fr, win, head_, group_, gx, ids, body = vm_window("Kalango VirtualDesk · Pedir ao agente (janela da máquina, executando)")
    P = agent_panel(win, WW - 480, 49, 480, WH - 49, "na máquina Servidor de testes", "Instale o Docker nesta máquina",
                    [("Tirar um snapshot", "“Antes do Docker” · com memória", "feito", "teal"),
                     ("Instalar o Docker", "$ sudo apt-get install -y docker.io", "rodando", "accent_now"),
                     ("Colocar o usuário dev no grupo docker", "$ sudo usermod -aG docker dev", "aprovar", "accent"),
                     ("Conferir", "$ docker run --rm hello-world", "aprovar", "accent")],
                    "Comandos rodam pelo agente da máquina (qemu-guest-agent), um por vez, cada um com a sua aprovação. "
                    "Se algo der errado: voltar ao snapshot.",
                    "Aprovar o próximo", status=("passo 2 de 4", "accent"))
    out = frame(P, 20, 500, 440, 160, "saída", fill="scrim", radius=4)
    for i, l in enumerate(["Lendo listas de pacotes... Pronto", "Os NOVOS pacotes a seguir serão instalados:", "  containerd docker.io runc", "Obter:1 http://deb.debian.org ... 38,2 MB",
                           "Configurando docker.io (27.3.1) ..."]):
        text(out, 10, 10 + i * 18, l, 11, 400, "text2", mono=True)
    annotate(win, "Motion: a saída do comando rola sozinha enquanto ele roda (linhas entram com fade de 90 ms). O passo em "
                  "execução tem um anel girando no lugar do número; ao terminar, vira visto e o próximo passo acende pedindo "
                  "aprovação (pulso accent 8%). 'Voltar ao snapshot' aparece se um passo falhar.")
    save_id("agente_janela", fr)
    print(fr, export(fr, "23-pedir-ao-agente-janela-da-maquina"))


def agent_results():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Sugestões e resultados do agente")
    c = chrome(win, "maquinas")
    from s01_biblioteca import header
    header(c, "5 máquinas · 2 rodando · 1 pausada · 86 GB em disco")
    sugs = [("spark", "accent", "O Laboratório KalangoOS 0.3 está usando 92% da memória há 10 minutos",
             "Dar 12 GB a ela no próximo desligamento? Este computador tem 46 GB e as outras máquinas usam 6.", "Ver o ajuste"),
            ("snapshot", "gold", "O Estúdio de design vai atualizar 214 pacotes",
             "Tirar um snapshot “Antes da atualização” agora? Se algo quebrar, ela volta em segundos.", "Tirar snapshot"),
            ("disk", "blue", "Rede da oficina não liga há 3 semanas e ocupa 8 GB",
             "Compactar o disco (recupera 2,1 GB) ou salvar uma cópia e apagar?", "Ver opções")]
    for i, (g, col, t, s_, act) in enumerate(sugs):
        y = 92 + i * 92
        k = frame(c, 24, y, 1388, 80, f"Sugestão · {t}", fill=col, alpha=0.08, radius=6, stroke=col, stroke_alpha=0.35)
        tl = frame(k, 14, 22, 36, 36, "ícone", fill=col, alpha=0.18, radius=6)
        icon(tl, g, 6, 6, col)
        text(k, 64, 18, t, 13, 600)
        text(k, 64, 40, s_, 12, 400, "muted", width=1000)
        _, bw = right_button(k, 1388 - 16, 22, act, "primary")
        right_text(k, 1388 - 16 - bw - 16, 32, "Agora não", 12, 600, "text2")
    caps(c, 24, 380, "Feito pelo agente")
    res = [("check", "teal", "Docker 27.3 instalado no Servidor de testes", "4 passos aprovados · snapshot “Antes do Docker” guardado · há 3 min", "Desfazer"),
           ("check", "teal", "Ubuntu Projetos criada e ligada", "baixou 6 GB · pasta Projetos somente leitura · há 1 h", "Abrir"),
           ("alert", "red", "A atualização do Estúdio de design parou no passo 2", "apt saiu com o código 100 · nada foi mudado depois do snapshot", "Ver a saída")]
    for i, (g, col, t, s_, act) in enumerate(res):
        y = 404 + i * 72
        k = frame(c, 24, y, 1388, 64, f"Resultado · {t}", fill="surface", radius=6, stroke="border")
        tl = frame(k, 14, 16, 32, 32, "ícone", fill=col, alpha=0.16, radius=99)
        icon(tl, g, 4, 4, col)
        text(k, 60, 13, t, 13, 600)
        text(k, 60, 34, s_, 12, 400, "muted")
        right_button(k, 1388 - 16, 14, act, "secondary")
    annotate(win, "As sugestões vêm de regras sobre os números reais (memória > 90% por 10 min, apt com atualizações "
                  "pendentes pelo agente da máquina, máquina parada há semanas) e o texto é escrito pelo modelo local. "
                  "Motion: entram de cima com a mola suave; 'Agora não' encolhe a altura até zero (mola rápida). Os "
                  "resultados trazem Desfazer quando há snapshot ou passo reversível.")
    save_id("agente_sugestoes", fr)
    print(fr, export(fr, "24-sugestoes-e-resultados-do-agente"))


# ---------------------------------------------------------------- MCP

def mcp_approval():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · MCP · aprovação do sistema e linha do tempo")
    cmd("edit.delete", {"ids": [win]})
    d = dialog_box(fr, 560, 220, 640, 440, "Dev Sync quer rodar um comando no Servidor de testes",
                   "Ferramenta vm.executar do Kalango VirtualDesk · nível 3 (muda coisas dentro da máquina).",
                   [("Comando", "$ sudo systemctl restart web", "vm.executar"),
                    ("Onde", "Servidor de testes (Debian 13) · pelo agente da máquina", ""),
                    ("Desfazer", "não dá para desfazer um comando: snapshot antes? (recomendado)", "")],
                   "Aprovar uma vez", "Recusar")
    s2 = button(d, 20, 440 - 56, "Snapshot e aprovar", "secondary")
    _ = s2
    T = frame(fr, 1520, 40, 400, 970, "Linha do tempo (barra lateral do sistema)", fill="panel", stroke="border", sides=[0, 0, 0, 1])
    cmd("node.set", {"ids": [T], "strokeLeftWeight": 1})
    text(T, 20, 20, "Linha do tempo", 16, 600)
    text(T, 20, 44, "o que os agentes fizeram hoje", 12, 400, "muted")
    items = [("vm.snapshot", "Dev Sync tirou o snapshot “Antes da atualização”", "Laboratório KalangoOS 0.3 · 14:02", "Desfazer", "teal"),
             ("vm.desligar", "Organizador desligou Rede da oficina", "pediu aprovação · você aprovou · 13:40", "Religar", "gold"),
             ("vm.executar", "Dev Sync rodou apt upgrade no Servidor de testes", "214 pacotes · saída guardada · 12:15", "Ver saída", "accent"),
             ("vm.criar", "Organizador criou Ubuntu Projetos", "Ubuntu 26.04 · 8 GB · 11:50", "Apagar", "accent"),
             ("vm.listar", "Dev Sync listou as máquinas", "só leitura · 11:48", "", "muted")]
    for i, (tool, a, b, act, col) in enumerate(items):
        y = 84 + i * 104
        dot(T, 24, y + 6, col)
        frame(T, 27, y + 18, 2, 86, "fio", fill="divider")
        chip(T, 44, y, tool, col if col != "muted" else "muted", 0.16 if col != "muted" else 0.08)
        text(T, 44, y + 28, a, 13, 500, width=336)
        text(T, 44, y + 66, b, 11, 400, "muted")
        if act:
            right_text(T, 380, y + 64, act, 12, 600, "accent_text")
    annotate(fr, "Toda ferramenta MCP do VirtualDesk passa pelo kalangod: as de leitura (vm.listar, vm.captura_de_tela) "
                 "entram direto na linha do tempo; as que mudam algo pedem aprovação pelo diálogo do sistema; as "
                 "destrutivas (vm.executar, vm.desligar, vm.apagar, voltar snapshot) pedem sempre. Motion: o diálogo "
                 "nasce do centro (mola rápida), a linha do tempo recebe o item novo no topo com a mola suave e o "
                 "Desfazer pisca uma vez (accent 8%).")
    save_id("mcp_aprovacao", fr)
    print(fr, export(fr, "25-mcp-aprovacao-e-linha-do-tempo"))


def mcp_permissions():
    fr, win = desktop(X, Y, "Kalango VirtualDesk · Ajustes · o que os agentes podem fazer")
    c = chrome(win, "ajustes")
    text(c, 24, 20, "Ajustes", 22, 600)
    text(c, 24, 52, "O que os agentes do KalangoOS podem fazer com o VirtualDesk (ferramentas MCP pelo kalangod)", 12, 400, "muted")
    W = 1388
    g = frame(c, 24, 92, W, 750, "Permissões por ferramenta", fill="surface", radius=6, stroke="border")
    caps(g, 16, 14, "Ferramentas")
    for i, h_ in enumerate(["Ferramenta", "O que faz", "Nível", "Pede aprovação"]):
        caps(g, [16, 260, 860, 1080][i], 44, h_, "muted")
    tools = [("vm.listar", "lista as máquinas e o estado de cada uma", "1 · ler", "nunca"),
             ("vm.captura_de_tela", "uma imagem da tela de uma máquina ligada", "1 · ler", "nunca"),
             ("vm.ajustes", "lê e muda processadores, memória, pastas, rede…", "2 · mudar", "na primeira vez"),
             ("vm.ligar · vm.pausar", "liga, pausa e continua", "2 · mudar", "na primeira vez"),
             ("vm.snapshot", "tira, lista e volta a snapshots", "2 · mudar", "ao voltar"),
             ("vm.criar", "cria de um ISO ou do catálogo", "2 · mudar", "sempre"),
             ("vm.pastas", "compartilha pastas suas com uma máquina", "3 · seus arquivos", "sempre"),
             ("vm.copiar_arquivo", "copia arquivos para dentro ou para fora", "3 · seus arquivos", "sempre"),
             ("vm.executar", "roda um comando dentro da máquina", "3 · sistema da máquina", "sempre"),
             ("vm.desligar · vm.apagar", "desliga ou apaga uma máquina", "4 · destrutivo", "sempre")]
    for i, (t, d, lv, ap) in enumerate(tools):
        y = 70 + i * 64
        if i:
            frame(g, 16, y - 6, W - 32, 1, "linha", fill="border")
        text(g, 16, y + 12, t, 12, 600, mono=True)
        text(g, 260, y + 12, d, 12, 400, "text2")
        col = {"1": "teal", "2": "blue", "3": "gold", "4": "red"}[lv[0]]
        chip(g, 860, y + 10, lv, col)
        inst("select", g, 1080, y + 4, {"Valor": ap}, w=W - 1080 - 16)
    annotate(win, "Os níveis são os do kalangod (1 ler … 4 destrutivo); 'sempre' não pode ser afrouxado para o nível 4. "
                  "Motion: trocar uma opção mostra um visto ao lado por 1,2 s; a mudança também entra na linha do tempo.")
    save_id("mcp_permissoes", fr)
    print(fr, export(fr, "26-ajustes-permissoes-dos-agentes"))


{"gpu": gpu, "gpu_aprovacao": gpu_approval, "integrado_desktop": integrated_desktop, "integrado_lancador": integrated_launcher,
 "integrado_variantes": integrated_variants, "agente_biblioteca": agent_library, "agente_janela": agent_vm, "agente_sugestoes": agent_results,
 "mcp_aprovacao": mcp_approval, "mcp_permissoes": mcp_permissions}[WHICH]()

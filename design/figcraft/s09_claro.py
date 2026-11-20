"""14–16 · Tema claro: cópias com o modo Claro das variáveis."""
import json

from common import *  # noqa: F403

ids = json.load(open(IDS_FILE))
for key, x, y, title, png in [("biblioteca", 2160, 5670, "Kalango VirtualDesk · Máquinas (grade) · claro", "14-maquinas-grade-claro"),
                              ("janela_rodando", 4320, 5670, "Kalango VirtualDesk · Janela da máquina · claro", "15-janela-maquina-claro"),
                              ("ajustes_hardware", 0, 7070, "Kalango VirtualDesk · Ajustes da máquina · claro", "16-ajustes-claro"),
                              ("integrado_desktop", 2160, 12670, "Kalango VirtualDesk · Modo integrado · claro", "27-modo-integrado-claro"),
                              ("agente_biblioteca", 4320, 12670, "Kalango VirtualDesk · Pedir ao agente · claro", "28-pedir-ao-agente-claro"),
                              ("gpu", 0, 14070, "Kalango VirtualDesk · Vídeo e GPU · claro", "29-ajustes-video-gpu-claro")]:
    remove(title)
    n = light_copy(ids[key], x, y, title)
    save_id(key + "_claro", n)
    print(n, export(n, png))

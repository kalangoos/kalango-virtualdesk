#!/bin/sh
# Builds every Kalango VirtualDesk screen in the open FigCraft app (page "27 · Kalango VirtualDesk") and exports the
# PNGs to SDRustOS/target/design/virtualdesk. Each script replaces the screen of the same title.
set -e
cd "$(dirname "$0")"
python3 s01_biblioteca.py 0 70
python3 s02_lista.py 2160 70
python3 s03_assistente.py origem 4320 70
python3 s03_assistente.py recursos 0 1470
python3 s03_assistente.py criando 2160 1470
python3 s04_janela.py rodando 4320 1470
python3 s04_janela.py pausada 0 2870
python3 s05_ajustes.py hardware 2160 2870
python3 s05_ajustes.py compartilhar 4320 2870
python3 s06_apps.py 0 4270
python3 s07_desempenho.py 2160 4270
python3 s08_estados.py estados 4320 4270
python3 s08_estados.py estreita 0 5670
python3 s10_novos.py gpu 0 8470
python3 s10_novos.py gpu_aprovacao 2160 8470
python3 s10_novos.py integrado_desktop 4320 8470
python3 s10_novos.py integrado_lancador 0 9870
python3 s10_novos.py integrado_variantes 2160 9870
python3 s10_novos.py agente_biblioteca 4320 9870
python3 s10_novos.py agente_janela 0 11270
python3 s10_novos.py agente_sugestoes 2160 11270
python3 s10_novos.py mcp_aprovacao 4320 11270
python3 s10_novos.py mcp_permissoes 0 12670
python3 s09_claro.py
python3 s11_redesenho.py apps 2160 14070
python3 s11_redesenho.py desempenho 4320 14070
python3 s11_redesenho.py claro
python3 s12_rede.py 4320 15470
python3 s13_modelo.py 2160 16870
python3 s14_copias.py 0 18270

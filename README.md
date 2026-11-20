# Kalango VirtualDesk

O app de máquinas virtuais do [KalangoOS](https://github.com/kalangoos): crie máquinas a partir de um `.iso`, de um
sistema livre para baixar ou de uma cópia; rode, pause, tire snapshots, compartilhe pastas, a área de
transferência e dispositivos USB, e acompanhe o desempenho — numa janela nossa, sobre QEMU/KVM.

Escrito em Rust com GTK 4, no visual do KalangoOS (tokens do Design System, molas do `kalango-movimento`, ícones do
sistema; segue o tema claro/escuro e o idioma do sistema). Licença GPL-3.0-or-later.

## Rodar

```sh
cargo run --release        # abre a janela
./install.sh               # instala para o seu usuário (binário, ícones e atalho "Kalango VirtualDesk")
cargo test --release       # testes automáticos
```

## O que precisa no computador

- **QEMU** (`qemu-system-x86`, `qemu-utils`) e **KVM** liberado para o seu usuário (grupo `kvm`). Sem KVM o app
  mostra como liberar; as máquinas ainda ligam, emuladas e lentas.
- `ovmf` para máquinas UEFI (sem ele, escolha BIOS).
- `curl` e `sha256sum` para baixar e conferir os sistemas livres.
- Dentro das máquinas Linux: `spice-vdagent` (copiar e colar) e `qemu-guest-agent` (apps na dock, IP e rede).
- Opcional: `swtpm` (TPM) e permissão nos dispositivos USB (regra do udev; o app explica em Ajustes).

## Onde ficam as coisas

- Máquinas: `$XDG_DATA_HOME/kalango/virtualdesk/maquinas/<máquina>/` (`machine.json`, `disk.qcow2`, variáveis
  UEFI, imagens dos snapshots). Imagens baixadas: `…/virtualdesk/imagens/`.
- Sockets de cada máquina ligada: `$XDG_RUNTIME_DIR/kalango-virtualdesk/`.
- As máquinas continuam rodando quando a janela fecha (cada uma é um processo próprio do QEMU).

## Para quem desenvolve

- `cargo test` roda os testes de unidade (linha de comando do QEMU, modelo, snapshots em árvore, VNC, catálogo,
  traduções, estilos).
- `kalango-virtualdesk --selftest <pasta> <imagem.iso>` passa por todo o motor com um QEMU de verdade numa
  biblioteca dentro de `<pasta>`: liga, tela por VNC, teclado, pasta 9p, agente do convidado, pausa, snapshot com
  memória e volta, estado salvo, clonar, apagar. Com o Alpine "virt" leva cerca de um minuto.
- Variáveis para testar sem tocar nas suas máquinas: `KALANGO_VIRTUALDESK_DIR=<pasta>` (a biblioteca),
  `KALANGO_VIRTUALDESK_PAGINA=<página>`, `KALANGO_VIRTUALDESK_TEMA=claro|escuro`,
  `KALANGO_VIRTUALDESK_TAMANHO=1500x910`, `KALANGO_VIRTUALDESK_CAPTURA=<arquivo.png>` (+ `_CAPTURA_SAIR`).
- `KALANGO_VIRTUALDESK_ROTEIRO=<arquivo>` roda um roteiro pela interface de verdade (os mesmos botões que um clique
  usa: ligar, pausar, snapshot, ajustes, assistente…) e salva capturas; o formato está em `src/gui/roteiro.rs`.

## Idioma e tema

Os textos são escritos em inglês no código (`tr("…")`) e traduzidos em `locales/pt_BR/*.json`. O tema segue a
escolha do KalangoOS (`~/.config/kalango/tema.json`) e, fora dele, a preferência de tema escuro do sistema.

## Documentos

- [`docs/ARQUITETURA.md`](docs/ARQUITETURA.md) — o ponto de partida, o backend (QEMU + KVM) e como cada função é feita.
- [`docs/PROVENIENCIA.md`](docs/PROVENIENCIA.md) — auditoria de origem: o que ficou de fora e por quê; as marcas dos sistemas.
- Design: página "27 · Kalango VirtualDesk" do Design System do KalangoOS (FigCraft); os scripts que desenham as
  telas estão em [`design/figcraft/`](design/figcraft/).

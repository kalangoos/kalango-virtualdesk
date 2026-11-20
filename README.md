# Kalango VirtualDesk

O app de máquinas virtuais do [KalangoOS](https://github.com/kalangoos): crie máquinas a partir de um `.iso`, de um
sistema livre para baixar ou de uma cópia; rode, pause, tire snapshots, compartilhe pastas e a área de
transferência, conecte USB e acompanhe o desempenho — numa janela nossa, sobre QEMU/KVM.

Escrito em Rust com GTK 4, no visual do KalangoOS. Licença GPL-3.0-or-later.

## Documentos

- [`docs/ARQUITETURA.md`](docs/ARQUITETURA.md) — o ponto de partida, o backend (QEMU + KVM) e como cada função é feita.
- [`docs/PROVENIENCIA.md`](docs/PROVENIENCIA.md) — auditoria de origem: o que ficou de fora e por quê.
- Design: página "27 · Kalango VirtualDesk" do Design System do KalangoOS (FigCraft); os scripts que desenham as
  telas estão em [`design/figcraft/`](design/figcraft/).

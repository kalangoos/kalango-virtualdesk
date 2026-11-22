<p align="center">
  <img src="assets/marca/logo-kalango-virtualdesk.png" alt="Logo do Kalango VirtualDesk" width="200">
</p>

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

- Rede de cada máquina: NAT (internet e rede de casa), só internet (o padrão das cópias de sandbox) ou sem rede. A
  guarda do "só internet" (`netguard/`) vai dentro do próprio programa: a cada vez que a máquina liga ela é escrita
  na pasta de execução da máquina, conferida byte a byte e conferida de novo no mapa de memória do QEMU. Ela recusa
  este computador, as redes dele (com o prefixo IPv6 delegado inteiro, /56 por padrão), as redes das VPNs e o endereço
  público do roteador quando ele responde NAT-PMP. Ajustes em `~/.config/kalango/virtualdesk/rede.json`:
  `{"prefixo_ipv6": 48, "vpn": ["wg", "tun"], "bloquear": ["203.0.113.0/24"]}`. O que ela não vê: o endereço público
  de um roteador sem NAT-PMP (escreva-o em `bloquear`), redes atrás de outro roteador da casa que não estejam em
  nenhuma interface nem rota daqui, e serviços que a pessoa expõe na internet de propósito. O DNS para um servidor
  de nomes da rede de casa passa só como pergunta DNS (um datagrama com cara de pergunta); o nome perguntado ainda
  pode carregar dados até esse servidor.
- Mudanças nas máquinas pela linha de comando (`kalango-virtualdesk ferramenta vm.…`) vêm só do kalangod, com uma prova
  de uso único que ele confirma no socket dele; sem ela (um script, um conector que saiu do slice dos agentes) são
  recusadas, e de dentro do slice dos agentes o programa só lê. A pessoa muda as máquinas na janela. No sistema, a
  prova é conferida no kalangod de root (`/run/kalango/mcp.sock`); numa sessão de desenvolvimento sem ele, vale o
  socket de `KALANGOD_SOCKET` respondido por um programa chamado kalangod do mesmo usuário — o que um programa desse
  usuário poderia imitar: a proteção completa é a do sistema instalado.
- Um agente (chamado pelo kalangod) nunca liga uma máquina com rede numa rede que a pessoa deixou sem agentes: o
  `qemu::start`, por onde passa todo início, recusa; e o kalangod desliga as cópias de sandbox com rede que estiverem
  ligadas quando o computador entra numa rede assim. Só uma máquina marcada como "Modelo para sandboxes" (Ajustes ›
  Geral) pode ser copiada por um agente pedindo só na primeira vez. O QEMU vem só das pastas do sistema
  (`/usr/bin`…), e uma máquina cujo QEMU carrega código de fora das pastas do sistema é desligada.
- O que entra numa cópia de sandbox ou sai dela (arquivos, pastas, ajustes que ligam a cópia a coisas suas) pergunta
  toda vez: a aprovação da "primeira vez" nas suas máquinas não vale para a cópia. Em Ajustes › O que os agentes
  podem fazer, a coluna "Em cópias de sandbox" deixa escolher "nunca" por grupo (vm.ajustes, vm.pastas,
  vm.copiar_arquivo); o padrão é perguntar sempre. Microfone, área de transferência e rede maior que "só internet"
  perguntam sempre. Numa cópia, um CD só entra pela janela, escolhido por você (um agente faria qualquer arquivo
  parecer uma imagem de disco); nas suas máquinas, um agente só põe no CD uma imagem de disco (ISO 9660, UDF ou
  tabela de partições). A cópia nunca leva o CD do modelo nem os snapshots dele: a lista de snapshots da cópia
  começa vazia e o disco dela não guarda nenhum (só pode voltar aos que ela mesma tirar). A memória do modelo só vai
  para a cópia quando está limpa: desde o último início a frio nada seu esteve ligado à máquina — um arquivo que não
  é imagem de disco no CD (mesmo ejetado antes do snapshot), pasta compartilhada, arquivo copiado para dentro, área de
  transferência, microfone, USB (`memoria-com-dados.json` na pasta da máquina). Senão, ou num snapshot sem essa marca
  (de uma versão antiga), a cópia liga do disco do snapshot. Renomear uma máquina sua pergunta
  sempre (o nome é o que as aprovações seguintes mostram).
- As escolhas sobre os agentes (`agentes.json`, `rede.json`) ficam em `~/.config/kalango/virtualdesk/` e as máquinas em
  `~/.local/share/kalango/virtualdesk/`, sempre na pasta pessoal do passwd (a que o kalangod protege dos agentes),
  nunca em `$XDG_CONFIG_HOME`/`$XDG_DATA_HOME`. Um `agentes.json`/`rede.json` que uma versão antiga deixou em
  `$XDG_CONFIG_HOME` vem uma vez, só no que é pelo menos tão estrito quanto o padrão. Máquinas guardadas em
  `$XDG_DATA_HOME` por uma versão antiga não são movidas (mova a pasta à mão). `kalango-virtualdesk --pastas` mostra
  onde estão. Testes usam `KALANGO_VIRTUALDESK_TEST_HOME` no lugar da pasta do passwd; o kalangod tira essa variável
  (e `KALANGO_VIRTUALDESK_DIR`) do que roda, a não ser numa sessão de teste.
- Abrir o programa (janela ou linha de comando) não cria nada na sua pasta pessoal: a pasta das máquinas nasce com a
  primeira máquina.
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
- `--testar-rede <pasta> <imagem.iso>`: os três modos de rede testados de dentro da máquina (NAT alcança um servidor
  neste computador; "só internet" e "sem rede" não; a internet responde com "só internet"). `--testar-baixar <pasta>`:
  o download de um sistema (servidor de mentira na própria máquina, SHA-256 certo e errado, e o Alpine "virt" de
  verdade, ~70 MB). `--testar-ajustes`, `--testar-gpu` e `--testar-integrado` cobrem os ajustes, o 3D e o modo
  integrado. `--testar-copias <pasta> <imagem.iso>`: o que uma cópia de sandbox recebe do modelo (nenhum snapshot;
  memória só limpa: um arquivo lido pelo CD, mesmo ejetado antes do snapshot, faz a cópia ligar do disco).
  `--preparar-modelo <pasta-das-maquinas> <id>`: deixa um Alpine ao vivo pronto como modelo de sandbox (um snapshot
  com memória limpa e o agente da máquina rodando).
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

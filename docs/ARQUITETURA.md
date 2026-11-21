# Kalango VirtualDesk — arquitetura

O Kalango VirtualDesk é o app de máquinas virtuais do KalangoOS: cria, roda, pausa, tira snapshots, compartilha
pastas e a área de transferência, mostra a tela da máquina numa janela nossa e mede o desempenho. Escrito em Rust
com GTK 4, no visual do KalangoOS (tokens, molas do `kalango-movimento`, ícones do sistema).

## 1. Ponto de partida: o que existia

O autor tinha uma reconstrução própria, em Rust + egui, de um app comercial de máquinas virtuais para macOS
(cerca de 7 800 linhas em 18 arquivos). Ela foi lida inteira para entender o comportamento esperado de um app
desse tipo. **Nenhuma linha dela entrou neste repositório**: o código daqui foi escrito do zero. O motivo e a lista
do que ficou de fora estão em [`PROVENIENCIA.md`](PROVENIENCIA.md).

### O que a reconstrução fazia de verdade

| Parte | Estado na reconstrução |
|---|---|
| Biblioteca de máquinas | Pasta por máquina com `config.json` e um disco **raw esparso**; clonar, mover, apagar, arquivar (gzip) e criptografar (AES-256-GCM + Argon2id) funcionavam sobre arquivos reais |
| Rodar | Opcional e desligado por padrão: lançava `qemu-system-x86_64` com KVM, CPUs, memória, disco virtio, CD, ordem de boot, USB (qemu-xhci + usb-host), pastas (virtio-9p), TPM (swtpm), UEFI (OVMF) e redirecionamento de portas (hostfwd) |
| Controle | Pausar, continuar, reiniciar e desligar por QMP; captura de tela por `screendump`; envio de teclas |
| Tela da máquina | **Não era do app**: abria a janela do próprio QEMU (`-display gtk` ou `spice-app`) |
| Snapshots | Cópias inteiras do disco esparso (sem estado de memória, sem snapshot com a máquina ligada) |
| Convidado | `exec` pelo qemu-guest-agent, quando instalado |
| Interface | egui imitando menus, diálogos e textos do app comercial; muita coisa só mostrava mensagens |
| Linha de comando | Uma cópia da superfície de comandos do app comercial (nomes, opções e mensagens) |

### O que faltava ou não funcionava

- A tela da máquina dentro do app (dependia da janela do QEMU).
- Snapshots de verdade (com memória, com a máquina ligada, em árvore) — eram cópias do disco.
- Discos qcow2 (crescem conforme o uso, snapshots internos); só havia raw.
- Área de transferência sem SPICE; desempenho por máquina; estados de erro reais (KVM sem permissão, QEMU ausente).
- O modo em que os apps da máquina aparecem na dock do sistema (precisava de componentes do app comercial).

## 2. Backend escolhido: QEMU + KVM, sem libvirt

| Opção | Por que sim / por que não |
|---|---|
| **QEMU + KVM direto (escolhido)** | Já vem no Ubuntu (`qemu-system-x86`, `qemu-utils`, `ovmf`), roda como o próprio usuário (grupo `kvm`), sem serviço com privilégio. Controlamos tudo por QMP e lemos `/proc` para o desempenho |
| libvirt | Exige o serviço `libvirtd` e permissões extras; esconde o QMP atrás de XML; mais uma peça a instalar e manter |
| VirtualBox | Módulo de kernel fora da árvore e licença do pacote de extensões incompatível com a nossa lista |
| Hypervisor próprio em Rust (rust-vmm) | Muito trabalho para dispositivos de desktop (vídeo, USB, som); fica para depois |

### Como cada função é feita

| Função | Como |
|---|---|
| Discos | `qemu-img create -f qcow2` (cresce conforme o uso); importar `.qcow2`, `.img`, `.raw`, `.vmdk`, `.vdi` por `qemu-img convert` |
| Rodar | Um processo `qemu-system-x86_64 -enable-kvm -cpu host` por máquina, com `-machine q35`, disco virtio, `usb-tablet` (ponteiro absoluto) e `virtio-vga` |
| Controle | QMP num socket Unix na pasta de execução da máquina: `stop`, `cont`, `system_powerdown`, `system_reset`, `quit`, `query-status`, `blockdev-change-medium`, `device_add` / `device_del` (USB) |
| **Tela no app** | O QEMU serve a tela por VNC num **socket Unix** (`-vnc unix:…`, sem rede); o app tem um cliente RFB próprio em Rust (`src/vnc.rs`) que desenha o quadro num `gtk::Picture` e manda teclado e ponteiro. Nada sai do computador |
| Área de transferência | `-chardev qemu-vdagent,clipboard=on` + porta virtio `com.redhat.spice.0`: com o `spice-vdagent` no convidado, o QEMU troca o texto copiado com o nosso cliente VNC (mensagens *cut text*) |
| Pastas compartilhadas | virtio-9p (`-virtfs local,…,mount_tag=<nome>`); o convidado monta com `mount -t 9p -o trans=virtio <nome> <pasta>`. Somente leitura opcional |
| USB | `qemu-xhci` + `usb-host,vendorid,productid` ligado e desligado com a máquina rodando (`device_add`/`device_del`); depende da permissão do usuário no `/dev/bus/usb` |
| Rede | Rede de usuário do QEMU (`-nic user,model=virtio-net-pci`), o mesmo cartão nos três modos (um snapshot com memória carrega em qualquer um): **NAT** com redirecionamentos de porta (`hostfwd`); **só internet**, o padrão das cópias de sandbox: o `kalango-netguard` (cdylib em `netguard/`, embutido no programa pelo `build.rs`, escrito na pasta de execução da máquina e conferido byte a byte, por `LD_PRELOAD` no QEMU) recusa `connect`/`sendto`/`sendmsg`/`sendmmsg` para RFC 1918, CGNAT, loopback, link-local, multicast, reservados, ULA, os endereços e as redes deste computador (o prefixo IPv6 delegado inteiro), as rotas das VPNs e o endereço público do roteador (NAT-PMP) (DNS só para os servidores do `resolv.conf`); a máquina é desligada se a guarda não estiver no `/proc/<pid>/maps` com o mesmo inode e os mesmos bytes; as portas escutam só em 127.0.0.1; **sem rede**: `restrict=on` e o cabo desligado (`set_link`) |
| Snapshots | **Snapshots internos do qcow2**: com a máquina ligada, `snapshot-save` / `snapshot-load` / `snapshot-delete` por QMP (memória + disco); desligada, `qemu-img snapshot -c/-a/-d/-l`. A árvore (pai de cada snapshot) e as miniaturas ficam no `machine.json` |
| UEFI / BIOS | OVMF (`/usr/share/OVMF/OVMF_CODE_4M.fd` + cópia própria das variáveis) ou SeaBIOS |
| TPM | `swtpm`, quando instalado; senão o ajuste aparece indisponível, com o motivo |
| Desempenho | CPU e memória do processo do QEMU (`/proc/<pid>/stat`, `status`), leitura e escrita (`/proc/<pid>/io`), tamanho real do disco |
| Apps da máquina na dock | qemu-guest-agent (`guest-exec`) lista os `.desktop` do convidado Linux e abre um app lá dentro; o app cria atalhos no menu do sistema que ligam a máquina e abrem o app. Ver limites abaixo |

### Limites conhecidos (honestos)

- **Janelas soltas do convidado** (cada app da máquina numa janela própria do sistema) precisam de integração do
  lado do convidado que ainda não existe; hoje o app abre o programa dentro da máquina e traz a janela da máquina
  para a frente.
- Aceleração 3D (virgl) não está ligada ao nosso cliente VNC (que copia quadros pela CPU).
- Sem `swtpm` não há TPM; sem permissão no `/dev/kvm` a máquina roda emulada e lenta (o app avisa).

## 3. Organização do código

| Arquivo | O quê |
|---|---|
| `src/model.rs` | A máquina (`Machine`): nome, sistema, CPUs, memória, discos, tela, rede, USB, pastas, snapshots; leitura e escrita do `machine.json` |
| `src/library.rs` | A biblioteca: a pasta das máquinas, criar, clonar, importar, apagar |
| `src/qemu.rs` | Monta a linha de comando do QEMU (função pura, testada) e cuida do processo |
| `src/qmp.rs` | Cliente QMP (JSON por socket Unix) |
| `src/vnc.rs` | Cliente RFB 3.8: quadro bruto, mudança de tamanho, ponteiro, teclado, área de transferência |
| `src/snapshots.rs` | Snapshots internos (QMP e `qemu-img`) e a árvore |
| `src/perf.rs` | Leituras de `/proc` |
| `src/guest.rs` | qemu-guest-agent: apps do convidado |
| `src/catalog.rs` | Sistemas livres para baixar (nomes, endereços oficiais, verificação) |
| `src/gui/*` | As telas |

Os dados ficam em `$XDG_DATA_HOME/kalango/virtualdesk/maquinas/<id>/` (disco, `machine.json`, variáveis UEFI,
miniaturas) e o estado de execução em `$XDG_RUNTIME_DIR/kalango-virtualdesk/<id>/` (sockets QMP e VNC).
`KALANGO_VIRTUALDESK_DIR` troca a pasta (testes e capturas usam `target/`).

## Agentes, MCP e GPU

- **Ferramentas `vm.*`** (`src/tools.rs`): `kalango-virtualdesk ferramenta NOME JSON` faz o trabalho; o kalangod
  (`crates/kalangod/src/tools/maquinas.rs` no KalangoOS) expõe as ferramentas por MCP, pede aprovação conforme
  Ajustes › O que os agentes podem fazer (`--aprovacao`) e registra tudo na linha do tempo com o inverso.
- **Pedir ao agente** (`src/agent.rs`, `src/gui/agente.rs`): o motor `kalango-agente --json --autonomia=sempre`
  (LFM3 local); cada passo que muda algo espera "Aprovar o próximo" no painel. "Feito pelo agente" fica em
  `agente-resultados.json` na pasta das máquinas; Desfazer chama `linha_do_tempo.desfazer` no kalangod.
- **Vídeo e GPU** (`src/gpu.rs`, `src/gui/gpu_page.rs`): 2D (`virtio-vga`), 3D compartilhado (virgl:
  `virtio-vga-gl` + `-display egl-headless,rendernode=…`, ainda mostrado por VNC; a captura de tela cai para um
  quadro do VNC porque o `screendump` não tem superfície GL), dedicada (VFIO; a GPU precisa estar no `vfio-pci`, o
  que o kalangod faz com `gpu.vfio_reservar`, nunca para a GPU que mostra a tela) e particionada (SR-IOV/mdev,
  detectada). Venus (Vulkan) precisa do QEMU 9.2.

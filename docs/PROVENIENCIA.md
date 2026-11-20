# Proveniência — auditoria de origem

O Kalango VirtualDesk parte de uma reconstrução em Rust, feita pelo próprio autor, de um app comercial de máquinas
virtuais para macOS. Este documento registra o que foi verificado antes do primeiro commit e o que ficou de fora.
O histórico do git começa no estado limpo: nada do que está listado como excluído entrou em nenhum commit.

## Decisão: nenhum código importado

A reconstrução foi lida para entender o comportamento esperado de um app de máquinas virtuais. Mas quase todo o
código dela reproduz a superfície do app comercial — nomes de comandos e de opções, mensagens, menus, atalhos e o
formato dos pacotes de máquina — e parte dos valores foi lida do binário dele. Separar o que é nosso do que é dele
linha a linha custaria mais do que escrever de novo. Por isso **todo o código deste repositório foi escrito do
zero**, sobre o QEMU/KVM, com nomes, textos, formatos e telas nossos.

## O que foi excluído (e por quê)

| Item da reconstrução | Por que ficou de fora |
|---|---|
| Uma cópia da linha de comando do app comercial: as 37 ações, as 151+ opções de configuração e as 39 mensagens, conferidas contra uma tabela tirada do binário dele | Interface, nomes e textos copiados do produto |
| A ficha de mecânica (`MECHANICS.md`, `mechanics.json`): endereços de funções, constantes e o mapa de atalhos lidos do binário por engenharia reversa | Dados extraídos do binário |
| Os textos da interface (menus, diálogos, estados), vindos do arquivo de tradução do app comercial | Textos copiados |
| Nomes de produto, de ferramentas auxiliares, extensão e formato do pacote de máquina e nomes dos arquivos de disco | Nomes e formato de arquivo copiados; usamos `machine.json` e `disk.qcow2` |
| O assistente de criação com os mesmos cenários, textos e ordem das telas | Layout e textos copiados; o nosso foi desenhado do zero no FigCraft |
| Telas de conta, licença e ativação, e qualquer referência às ferramentas que contornam a licença que vinham na imagem de disco de origem | Fora de escopo e indevido |
| Imagens de referência (capturas do app comercial, páginas da base de conhecimento dele) e as capturas da reconstrução (`shots/`) | Material de terceiros; usadas só para entender o comportamento, nunca importadas |
| Ferramentas auxiliares com os nomes das do produto (disco, conversão, empacotamento, arquivamento, desempenho) | Nomes copiados; as funções úteis foram refeitas com `qemu-img` e `/proc` |
| Criptografia própria dos pacotes de máquina (AES-GCM + Argon2id) | Não reimplementada nesta versão; quando vier, usará o formato `luks` do próprio qcow2 |

## O que foi verificado

1. Busca por nome do produto, do fabricante, das ferramentas auxiliares e por endereços `0x…` em todo o repositório:
   nenhuma ocorrência.
2. Ícone e logo: gerados do zero no estilo do KalangoOS (um monitor com uma tela dentro e cartões de snapshot), sem
   nenhum elemento da marca do produto.
3. Design: página "27 · Kalango VirtualDesk" do Design System do KalangoOS, feita com os tokens e componentes do
   sistema; nenhuma captura do produto foi importada para o FigCraft.
4. Licenças das dependências: só as da lista do KalangoOS (`deny.toml`).

Busca usada (os nomes de terceiros ficam fora deste repositório de propósito):

```sh
# PADRAO = nome do produto | nome do fabricante | prefixo das ferramentas dele | extensões do pacote dele | 0x[0-9a-f]{6,}
grep -rniE "$PADRAO" --exclude-dir=target --exclude-dir=.git .
```

## Marcas dos sistemas

As marcas dos sistemas (Ubuntu, Debian, Fedora, Alpine Linux, Arch Linux, openSUSE, Linux Mint, elementary, Kali
Linux e FreeBSD), em `assets/os/*.svg`, vêm do [Simple Icons](https://github.com/simple-icons/simple-icons)
(licença CC0-1.0), com as cores oficiais de cada uma. As marcas pertencem aos seus donos e aparecem só para dizer
qual sistema uma máquina roda (uso nominativo), sempre sobre um quadrado neutro do Design System. O Simple Icons não
traz mais a marca do Windows; um sistema sem marca (desconhecido, disco importado) mostra o símbolo do KalangoOS
(`assets/os/kalangoos.png`, do próprio KalangoOS).

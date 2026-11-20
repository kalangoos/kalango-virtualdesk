"""Invented machines for the screens (no real people, networks or files)."""

VMS = [
    # name, system, cpus, ram, disk, state, thumb, extra
    dict(name="Laboratório KalangoOS 0.3", logo="kalangoos", os="KalangoOS 0.3 (pré-lançamento)", cpus=4, ram="8 GB", disk="64 GB · usa 18,4 GB",
         state="Rodando", color="teal", thumb="convidado-desktop", since="há 42 min", snaps=4, cpu=23, mem="5,1 GB"),
    dict(name="Servidor de testes", logo="debian", os="Debian 13 · sem tela", cpus=2, ram="2 GB", disk="32 GB · usa 4,2 GB",
         state="Rodando sem janela", color="teal", thumb="console", since="há 2 h", snaps=2, cpu=4, mem="612 MB"),
    dict(name="Estúdio de design", logo="fedora", os="Fedora Workstation 43", cpus=6, ram="12 GB", disk="80 GB · usa 31 GB",
         state="Pausada", color="gold", thumb="convidado-claro", since="pausada às 14:02", snaps=6, cpu=0, mem="12 GB"),
    dict(name="Rede da oficina", logo="alpinelinux", os="Alpine 3.22", cpus=1, ram="512 MB", disk="8 GB · usa 210 MB",
         state="Desligada", color="dim", thumb="alpine", since="ligada ontem", snaps=1, cpu=0, mem="0"),
    dict(name="Escola Digital", logo="ubuntu", os="Ubuntu 26.04 LTS", cpus=2, ram="4 GB", disk="40 GB · usa 12 GB",
         state="Suspensa", color="blue", thumb="convidado-config", since="estado salvo seg 10:15", snaps=3, cpu=0, mem="4 GB"),
    dict(name="Arquivo 2019", logo="linuxmint", os="Linux Mint 22", cpus=2, ram="4 GB", disk="50 GB · usa 22 GB",
         state="Desligada", color="dim", thumb="convidado-arquivos", since="ligada há 3 semanas", snaps=0, cpu=0, mem="0"),
]

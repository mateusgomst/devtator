#!/bin/sh
# Instala a última versão do devtator.
#   curl -fsSL https://raw.githubusercontent.com/mateusgomst/devtator/main/install.sh | sh
#
# Debian, Ubuntu e derivados: instala o .deb (pede sudo).
# Outras distros, ou sem sudo: põe o binário em ~/.local/bin.
#
# Depois pergunta se você quer o editor (F8). DEVTATOR_COM_EDITOR=1 ou 0 responde sem perguntar.
# Só o editor, para quem já tem o devtator: ... | sh -s -- --editor
# O F9 do devtator diz em DEVTATOR_BIN onde ele está, para trocar essa cópia e não criar outra.
set -eu

url=${DEVTATOR_URL:-https://github.com/mateusgomst/devtator/releases/latest/download}

conf=${XDG_CONFIG_HOME:-$HOME/.config}
data=${XDG_DATA_HOME:-$HOME/.local/share}

# o que o editor usa, em versões fixas. Para mudar: docs/specs/09-publicacao.md
nvim=0.13.0
nvim_sum=c5729f72f4e1928b5a986237f6b9e0751471724734389c3d6110dab857a805a0
nvim_min=0.11.2 # o que o LazyVim pede
tree=0.27.3
tree_sum=7e2749220beb2aa6cfdde777b71539bd6dfbbcaf6ad5ecf5c2fe19eeeabb2c6e
font=3.5.1
font_sum=01172f37db8543edb102e5cb5c64101c9f4686630804d49b419aa07b23a69996
github=${DEVTATOR_GITHUB:-https://github.com}

fail() {
    stop "$red✗$off"
    echo "devtator: $1" >&2
    exit 1
}

# ---- as etapas na tela ----
# Num terminal, a etapa que está rodando tem uma barra ou uma contagem. Fora dele, só a linha de quando termina.
label=
spinner=
live=
green= red= dim= bold= off=
if [ -t 1 ] && [ "${TERM:-dumb}" != dumb ]; then
    live=1
    if [ -z "${NO_COLOR:-}" ]; then
        esc=$(printf '\033')
        green="$esc[32m" red="$esc[31m" dim="$esc[2m" bold="$esc[1m" off="$esc[0m"
    fi
fi

# começa a etapa $1. $2, se dito, é a função que escreve o andamento. Curto: a linha tem que caber num terminal dividido
step() {
    label=$1
    [ -n "$live" ] || return 0
    printf '\033[?25l'
    spin "$1" "${2:-:}" &
    spinner=$!
}

spin() {
    while :; do
        for mark in ⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏; do
            kill -0 $$ 2> /dev/null || exit 0
            printf '\r  %s %s  %s\033[K' "$mark" "$1" "$dim$($2 2> /dev/null)$off"
            sleep 0.1
        done
    done
}

# termina a etapa com a marca $1 e, se dito, o texto $2 no lugar do dela
stop() {
    if [ -n "$spinner" ]; then
        kill "$spinner" 2> /dev/null || true
        wait "$spinner" 2> /dev/null || true
        spinner=
        printf '\r\033[K\033[?25h'
    fi
    [ -z "$label" ] || echo "  $1 ${2:-$label}"
    label=
}

ok() {
    stop "$green✓$off" "${1:-}"
}

# o que não impede o resto
warn() {
    stop "$red!$off" "$1"
}

# o andamento do download em $tmp/part, pelo tamanho que o servidor disse
bar() {
    total=$(tr -d '\r' < "$tmp/head" | sed -n 's/^[Cc]ontent-[Ll]ength: *//p' | tail -n 1)
    [ "${total:-0}" -gt 0 ] || return 0
    pct=$(($(wc -c < "$tmp/part") * 100 / total))
    full=$((pct * 12 / 100)) line=
    while [ ${#line} -lt 12 ]; do
        if [ ${#line} -lt "$full" ]; then line=$line#; else line=$line-; fi
    done
    echo "$(echo "$line" | sed 's/#/█/g; s/-/░/g') $pct%"
}

# pede a senha antes das etapas, para não misturar com elas
ask_password() {
    [ -n "$root" ] || return 0
    sudo -n true 2> /dev/null && return 0
    echo "  $1"
    sudo -v
}

has() {
    command -v "$1" > /dev/null 2>&1
}

# baixa $1 em $2
fetch() {
    if has curl; then
        rm -f "$tmp/head" "$tmp/part"
        curl -fsSL -D "$tmp/head" -o "$tmp/part" "$1" 2> "$tmp/fetch.log" && mv "$tmp/part" "$2"
    elif has wget; then
        wget -qO "$2" "$1" 2> "$tmp/fetch.log"
    else
        fail "preciso do curl ou do wget"
    fi || fail "não consegui baixar $1
$(cat "$tmp/fetch.log")"
}

# baixa $1 em $2 e confere com o SHA-256 $3
fetch_sum() {
    fetch "$1" "$2"
    echo "$3  $2" | sha256sum -c > /dev/null 2>&1 || fail "$1 não confere com o SHA-256"
}

# baixa $1 em $tmp e confere com o SHA256SUMS da mesma versão
download() {
    for file in "$1" SHA256SUMS; do
        fetch "$url/$file" "$tmp/$file"
    done
    grep "  $1\$" "$tmp/SHA256SUMS" > "$tmp/sum" || fail "$1 não está no SHA256SUMS"
    (cd "$tmp" && sha256sum -c sum > /dev/null 2>&1) || fail "o arquivo baixado não confere com o SHA-256"
}

# ---- o editor ----
# Cada passo termina em `|| fail`: dentro de um `if`, o `set -e` não vale.

# O devtator instalado tem o editor? Perguntar a uma versão antiga abriria ela
has_editor() {
    grep -q -e --arquivos-do-editor "$(command -v "$devtator")" 2> /dev/null
}

# A pessoa quer o editor? O que ela já escolheu, no devtator ou aqui, vale sem perguntar de novo.
wants_editor() {
    case ${DEVTATOR_COM_EDITOR:-} in
        1) return 0 ;;
        0) turn_editor false; return 1 ;;
    esac
    case $(grep -s '^editor = ' "$conf/devtator/config.toml") in
        *true*) return 0 ;;
        *false*) return 1 ;;
    esac
    case $(cat "$conf/devtator/editor" 2> /dev/null) in
        true) return 0 ;;
        false) return 1 ;;
    esac
    # num `curl | sh`, a entrada é o próprio script: a resposta vem do terminal. Sem um, não instala
    (: < /dev/tty) 2> /dev/null || return 1
    cat << EOF

${bold}Editor de texto integrado$off
  Edite os arquivos do projeto sem sair do devtator, com a tecla F8.
  Inclui o Neovim, o LazyVim e os ícones: cerca de 200 MB.
  Se você já usa o Neovim, a sua configuração não é alterada.

EOF
    printf '  Deseja instalar o editor? [S/n] ' > /dev/tty
    answer=
    read -r answer < /dev/tty || return 1
    case $answer in
        [nN]*)
            turn_editor false
            printf '\n  Editor não instalado. Para instalar depois: F2, options, editor\n'
            return 1
            ;;
    esac
}

# Liga ou desliga a opção `editor`. Sem o config.toml, que só nasce na primeira vez, fica o recado para ele.
turn_editor() {
    mkdir -p "$conf/devtator" && echo "$1" > "$conf/devtator/editor" || fail "não consegui escrever em $conf/devtator"
    file=$conf/devtator/config.toml
    if grep -qs '^editor = ' "$file"; then
        # com cat, e não mv: o arquivo pode ser um link
        sed "s/^editor = .*/editor = $1/" "$file" > "$tmp/config" && cat "$tmp/config" > "$file" || fail "não consegui mudar $file"
    fi
}

# instala pelo apt os pacotes $@. Em outras distros, só diz quais são
packages() {
    [ $# -gt 0 ] || return 0
    if has apt-get && { [ -z "$root" ] || has sudo; }; then
        ask_password "Para instalar pacotes do sistema ($*), informe a sua senha:" || true
        step "Pacotes do sistema"
        { $root apt-get update && $root env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "$@"; } \
            < /dev/null > "$tmp/apt.log" 2>&1 && ok || { warn "Pacotes não instalados: $*"; tail -n 5 "$tmp/apt.log" >&2; }
    else
        # os outros nomes são só do Debian
        label=1 && warn "O editor usa estes pacotes, que faltam aqui: $(echo "$*" | sed 's/ ca-certificates//; s/ libc6-dev//; s/xz-utils/xz/')"
    fi
}

# o Neovim $1 existe, roda aqui e é novo o bastante?
nvim_ok() {
    version=$("$1" --version 2> /dev/null | sed -n '1s/^NVIM v\([0-9.]*\).*/\1/p')
    [ -n "$version" ] && [ "$(printf '%s\n' "$nvim_min" "$version" | sort -V | head -n 1)" = "$nvim_min" ]
}

install_editor() {
    printf '\n%s\n' "${bold}Instalando o editor$off"
    own=${NVIM_APPNAME:-nvim}
    if [ -e "$conf/$own/init.lua" ] || [ -e "$conf/$own/init.vim" ]; then lazy=; else lazy=1; fi
    # os símbolos numa fonte à parte: o terminal procura nela o que falta na sua. U+F024B é uma pasta
    if has fc-list && [ -n "$(fc-list ':charset=f024b' family)" ]; then icons=; else icons=1; fi

    set --
    has rg || set -- "$@" ripgrep
    [ -z "$icons" ] || has fc-cache || set -- "$@" fontconfig
    [ -z "$icons" ] || has xz || set -- "$@" xz-utils
    if [ -n "$lazy" ]; then
        has git || set -- "$@" git ca-certificates
        has cc || set -- "$@" gcc libc6-dev
    fi
    packages "$@"

    base=$data/devtator
    mkdir -p "$base" || fail "não consegui criar $base"
    if nvim_ok "$base/nvim/bin/nvim" && [ "$version" = "$nvim" ]; then
        bin=$base/nvim/bin/nvim
        label="Neovim $version" && ok
    elif [ ! -e "$base/nvim" ] && has nvim && nvim_ok nvim; then
        bin=nvim
        label="Neovim $version, já instalado" && ok
    else
        step "Neovim $nvim" bar
        fetch_sum "$github/neovim/neovim/releases/download/v$nvim/nvim-linux-x86_64.tar.gz" "$tmp/nvim.tar.gz" "$nvim_sum"
        rm -rf "$base/nvim.new"
        mkdir "$base/nvim.new" && tar -xzf "$tmp/nvim.tar.gz" -C "$base/nvim.new" --strip-components=1 || fail "não consegui abrir o pacote do Neovim"
        if ! nvim_ok "$base/nvim.new/bin/nvim"; then
            rm -rf "$base/nvim.new"
            fail "o Neovim oficial não roda neste sistema. Instale o $nvim_min ou mais novo pela sua distro e rode de novo"
        fi
        rm -rf "$base/nvim" && mv "$base/nvim.new" "$base/nvim" || fail "não consegui escrever em $base"
        bin=$base/nvim/bin/nvim
        ok
    fi

    if [ -n "$icons" ]; then
        if has xz && has fc-cache; then
            step "Ícones" bar
            fetch_sum "$github/ryanoasis/nerd-fonts/releases/download/v$font/NerdFontsSymbolsOnly.tar.xz" "$tmp/font.tar.xz" "$font_sum"
            fonts=$data/fonts/devtator
            mkdir -p "$fonts" && xz -dc "$tmp/font.tar.xz" | tar -xf - -C "$fonts" || fail "não consegui instalar a fonte dos ícones"
            fc-cache -f "$fonts" > /dev/null 2>&1 || true
            ok
        else
            icons=
            label=1 && warn "Ícones não instalados: precisam do xz e do fontconfig"
        fi
    fi

    if [ -n "$lazy" ]; then
        install_lazyvim
    else
        label="Configuração do Neovim: a sua, em $conf/$own" && ok
    fi
    printf '\n%s\n' "Editor instalado. No devtator, abra com F8."
    [ -z "$icons" ] || echo "Feche e abra o terminal para os ícones aparecerem."
}

# O LazyVim, nas pastas `devtator-nvim`. A marca `pronto` só existe com tudo no lugar: sem ela, o devtator não usa
# nada daqui, e a próxima vez começa do zero.
install_lazyvim() {
    has git || fail "os plugins do editor precisam do git. Instale e tente de novo"
    # os arquivos vêm dentro do devtator: as versões dos plugins são as que ele foi testado com
    "$devtator" --arquivos-do-editor "$tmp/editor" || fail "não consegui tirar os arquivos do editor do $devtator"
    sum=$(cat "$tmp"/editor/* | sha256sum | cut -d' ' -f1)
    app=devtator-nvim
    ready=$data/$app/pronto
    if [ "$(cat "$ready" 2> /dev/null)" = "$sum" ]; then
        label="LazyVim e plugins" && ok
        return 0
    fi
    step "LazyVim e plugins" plugins
    [ -e "$ready" ] || rm -rf "${data:?}/$app"
    rm -f "$ready"
    mkdir -p "$conf/$app" "$data/$app/lazy" "$tmp/bin" && cp "$tmp"/editor/* "$conf/$app/" || fail "não consegui escrever em $conf/$app"

    commit=$(sed -n 's/.*"lazy.nvim".*"commit": "\([0-9a-f]*\)".*/\1/p' "$conf/$app/lazy-lock.json")
    if [ ! -e "$data/$app/lazy/lazy.nvim" ]; then
        git clone -q --filter=blob:none "$github/folke/lazy.nvim.git" "$data/$app/lazy/lazy.nvim" < /dev/null 2> "$tmp/git.log" &&
            git -C "$data/$app/lazy/lazy.nvim" checkout -q "$commit" 2>> "$tmp/git.log" ||
            { cat "$tmp/git.log" >&2; fail "não consegui baixar o lazy.nvim"; }
    fi
    if has cc; then
        fetch_sum "$github/tree-sitter/tree-sitter/releases/download/v$tree/tree-sitter-linux-x64.gz" "$tmp/tree.gz" "$tree_sum"
        gzip -dc "$tmp/tree.gz" > "$tmp/bin/tree-sitter" && chmod 755 "$tmp/bin/tree-sitter" || fail "não consegui abrir o tree-sitter"
    fi
    PATH="$tmp/bin:$PATH" NVIM_APPNAME=$app "$bin" --headless -c "luafile $conf/$app/instalar.lua" < /dev/null > "$tmp/lazy.log" 2>&1 || {
        tail -n 15 "$tmp/lazy.log" >&2
        fail "os plugins do editor não instalaram inteiros"
    }
    echo "$sum" > "$ready" || fail "não consegui escrever em $data/$app"
    ok
}

# o andamento do LazyVim: os plugins que já chegaram e, depois deles, as linguagens
plugins() {
    all=$(grep -c '"commit"' "$conf/$app/lazy-lock.json")
    here=$(ls "$data/$app/lazy" | grep -cv '\.cloning$')
    if [ "$here" -lt "$all" ]; then
        echo "$here de $all"
    else
        echo "linguagens: $(ls "$data/$app/site/parser" | wc -l)"
    fi
}

# tudo numa função: se o download deste script cair no meio, nada roda pela metade
main() {
    [ "$(uname -s)" = Linux ] || fail "este script é só para o Linux. No Windows, veja no README o do PowerShell"
    case $(uname -m) in
        x86_64 | amd64) ;;
        *) fail "por enquanto, só há versão para x86_64. Dá para compilar do código" ;;
    esac

    path=
    root=
    [ "$(id -u)" = 0 ] || root=sudo
    tmp=$(mktemp -d)
    trap 'label=; stop; rm -rf "$tmp"; [ -z "$live" ] || printf "\033[?25h"' EXIT
    trap 'echo; exit 130' INT TERM

    if [ "${1:-}" = --editor ]; then
        devtator=${DEVTATOR_BIN:-devtator}
        has_editor || fail "esta versão do devtator não tem o editor. Atualize e tente de novo"
        turn_editor true
        install_editor
        return
    fi

    echo "${bold}Instalando o devtator$off"
    bin=$HOME/.local/bin
    if [ "${DEVTATOR_BIN:-}" != "$bin/devtator" ] && [ -f /etc/debian_version ] && has dpkg && { [ -z "$root" ] || has sudo; }; then
        ask_password "Para instalar o pacote, informe a sua senha:"
        step "Baixando o devtator" bar
        download devtator_amd64.deb
        $root dpkg -i "$tmp/devtator_amd64.deb" > "$tmp/dpkg.log" 2>&1 || fail "não consegui instalar o pacote
$(cat "$tmp/dpkg.log")"
        devtator=/usr/bin/devtator
    elif [ "${DEVTATOR_BIN:-}" = /usr/bin/devtator ]; then
        fail "para trocar o devtator de /usr/bin, preciso do sudo e do dpkg"
    else
        step "Baixando o devtator" bar
        download devtator-linux-x86_64.tar.gz
        mkdir -p "$bin"
        tar -xzf "$tmp/devtator-linux-x86_64.tar.gz" -C "$tmp" devtator
        chmod 755 "$tmp/devtator"
        mv -f "$tmp/devtator" "$bin/devtator"
        devtator=$bin/devtator
        # `dev` só se o nome estiver livre, ou já for nosso
        if [ ! -e "$bin/dev" ] && [ ! -L "$bin/dev" ]; then
            ln -s devtator "$bin/dev"
        fi
        case ":$PATH:" in
            *":$bin:"*) ;;
            *) path="Falta pôr $bin no PATH. Por exemplo, no ~/.profile: export PATH=\"\$HOME/.local/bin:\$PATH\"" ;;
        esac
    fi
    ok "$("$devtator" --version) instalado"
    [ -z "$path" ] || echo "  $path"
    if has_editor && wants_editor; then
        turn_editor true
        # num subshell: se o editor falhar, o devtator continua instalado
        (trap 'label=; stop; exit 130' INT TERM; install_editor) ||
            echo "O devtator está instalado, mas o editor não. Para tentar de novo, abra um projeto e aperte F8." >&2
    fi
    printf '\n%s\n' "${bold}Instalação concluída.$off Para abrir: ${bold}dev$off"
}

main "$@"

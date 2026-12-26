#!/usr/bin/env bash
# Os cartões de "Contribuidores" no README, com a foto e o nome de cada pessoa.
# Pessoa nova: scripts/contribuidores.sh <usuário do GitHub>. Sem nome, refaz os que já existem.
set -euo pipefail
cd "$(dirname "$0")/.."

dir=docs/img/pessoas
colors=(61afef e5c07b c678dd 98c379 e5946b 56c8c0 ef7fae)
font='font-family="DejaVu Sans Mono,Menlo,Consolas,monospace" text-anchor="middle"'
mkdir -p "$dir"

# $1 = nome, $2 = o que vai no círculo, $3 = cor do nome
card() {
    # nome comprido: só o primeiro e o último, e a letra diminui até caber (a largura dela é 0,6 do tamanho)
    local name=$1
    ((${#name} > 20)) && name="${name%% *} ${name##* }"
    local size=$((11600 / (${#name} * 6)))
    ((size > 130)) && size=130
    cat <<SVG
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 132 132" width="132" height="132">
<rect width="132" height="132" rx="12" fill="#1e1f22"/>
$2
<text x="66" y="115" $font font-size="$((size / 10)).$((size % 10))" font-weight="700" fill="$3">$(escape "$name")</text>
</svg>
SVG
}

escape() {
    sed 's/&/\&amp;/g; s/</\&lt;/g; s/>/\&gt;/g; s/"/\&quot;/g' <<< "$1"
}

logins=$(sed -n 's|.*pessoas/\([A-Za-z0-9-]*\)\.svg.*|\1|p' README.md)
for login in "$@"; do
    [[ $login =~ ^[A-Za-z0-9-]+$ ]] || { echo "usuário inválido: $login" >&2; exit 1; }
    grep -qixF -- "$login" <<< "$logins" || logins+=$'\n'$login
done

photo=$(mktemp)
trap 'rm -f "$photo"' EXIT
list='' n=0
for login in $logins; do
    name=$(gh api "users/$login" --jq '.name // .login')
    curl -fsSL "https://github.com/$login.png?size=160" -o "$photo"
    color=${colors[n++ % ${#colors[@]}]}
    card "$name" "<clipPath id=\"c\"><circle cx=\"66\" cy=\"54\" r=\"34\"/></clipPath>
<image x=\"32\" y=\"20\" width=\"68\" height=\"68\" clip-path=\"url(#c)\" href=\"data:$(file -b --mime-type "$photo");base64,$(base64 -w0 "$photo")\"/>
<circle cx=\"66\" cy=\"54\" r=\"37\" fill=\"none\" stroke=\"#$color\" stroke-width=\"3\"/>" '#f2f3f5' > "$dir/$login.svg"
    list+="  <a href=\"https://github.com/$login\"><img src=\"$dir/$login.svg\" width=\"132\" alt=\"$(escape "$name")\"></a>"$'\n'
    echo "$dir/$login.svg"
done
card 'Você?' "<circle cx=\"66\" cy=\"54\" r=\"37\" fill=\"none\" stroke=\"#74777e\" stroke-width=\"2\" stroke-dasharray=\"5 5\"/>
<path d=\"M66 42v24M54 54h24\" stroke=\"#a3a7ae\" stroke-width=\"3\"/>" '#a3a7ae' > "$dir/_voce.svg"
list+="  <a href=\"docs/guia.md#contribuir\"><img src=\"$dir/_voce.svg\" width=\"132\" alt=\"Você? Veja como contribuir\"></a>"

# troca o que está entre as duas marcas
readme=$(< README.md)
start='<!-- contribuidores: gerado por scripts/contribuidores.sh -->' end='<!-- fim -->'
[[ $readme == *"$start"*"$end"* ]] || { echo "não achei as marcas no README.md" >&2; exit 1; }
printf '%s\n' "${readme%%"$start"*}$start"$'\n<p align="center">\n'"$list"$'\n</p>\n'"$end${readme#*"$end"}" > README.md

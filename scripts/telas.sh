#!/usr/bin/env bash
# Gera as imagens do README (docs/img/*.png) a partir da prévia das telas, com o Firefox.
# Rode depois de mudar docs/ui/preview.html ou a versão no Cargo.toml, que aparece embaixo do logo.
set -euo pipefail
cd "$(dirname "$0")/.."

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p docs/img
width=1040
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

# $1 = nome da imagem, $2 = linhas do terminal, $3 = o que fazer na prévia antes da foto
shot() {
    local dir=$tmp/$1 page
    mkdir -p "$dir/profile"
    # sem o cursor piscando: a foto sai sempre igual
    echo 'user_pref("ui.prefersReducedMotion", 1);' > "$dir/profile/user.js"
    page=$(sed "s/'v[0-9][0-9.]*'/'v$version'/" docs/ui/preview.html)
    page=${page/<\/style>/'main{max-width:none;padding:0}main>:not(#win){display:none}'"#win{border:0;width:${width}px;transform:scale(2);transform-origin:0 0}</style><script>devicePixelRatio=2</script>"}
    page=${page/%$'}\n</script>\n</body>\n</html>'/"rows=$2;$3"$'\n}\n</script>\n</body>\n</html>'}
    printf '%s' "$page" > "$dir/page.html"
    # no dobro do tamanho, para ficar nítida. Altura: 33 px da barra de título e 17 por linha
    timeout 60 firefox --headless --no-remote --profile "$dir/profile" --window-size "$((width * 2)),$(((33 + $2 * 17) * 2))" \
        --screenshot "$PWD/docs/img/$1.png" "file://$dir/page.html" > /dev/null 2>&1
    echo "docs/img/$1.png"
}

shot busca 28 "go('lista')" &
shot sessao 38 "go('claude');demo();toggle();tterm();run('git status');splitT(1);run('npm run dev');tl.push(['','GET /frete 200 em 9 ms',MUTED]);focus='claude';hsp=.7;top=12" &
shot editor 36 "go('claude');f8();openFile(FILES.findIndex(f=>f.n==='api/main.go'));toggle();split=.58;focus='claude';top=12;const b=aberto();b.top=11;b.y=18;b.x=4;draw()" &
shot claro 30 "theme('brasa',1);go('claude');toggle();tterm();run('git status');hsp=.6;top=12" &
shot dividir 28 "go('claude');tterm();run('git status');splitT(1);run('npm run dev');tl.push(['','GET /frete 200 em 9 ms',MUTED]);splitT(0);key('F6')" &
shot gerente 33 "go('claude');flip();key('F5');key('ArrowDown')" &
wait

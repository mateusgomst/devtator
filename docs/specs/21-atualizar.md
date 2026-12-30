# Spec 21: Atualizar

Status: aprovada em 30/12/2026

## Objetivo

Quem usa o devtator fica na última versão sem ter que lembrar de rodar o instalador.

## Como fica

```
DEVTATOR  /var/www                        v0.12.0  f9 atualiza
```

- A cada abertura, ele procura a última versão no GitHub, em segundo plano. A busca não espera por isso.
- Se há uma mais nova, a primeira linha da busca avisa. `F9` fecha a tela e roda o instalador no terminal, que pede a senha se precisar.
- No fim, abra de novo com `dev`. Se algo falha, a versão de antes continua instalada.
- Sem internet ou sem o `curl`, nada aparece.
- O aviso não aparece no `+` das abas, porque atualizar dali fecharia as sessões, nem com `--abrir`, que pula a busca.

## Como funciona

- `src/update.rs` roda `curl` no endereço `releases/latest`, com limite de 5 s, e lê a versão no redirecionamento. A API do GitHub não serve: sem login, ela aceita 60 consultas por hora.
- Só vale o formato `v1.2.3`, lido como três números. Nenhum texto da rede chega à tela.
- A última versão vista fica em `~/.local/share/devtator/versao`. Quem escolhe o projeto antes da resposta vê o aviso na abertura seguinte.
- Só procura o devtator que está onde o instalador o põe: `/usr/bin`, `~/.local/bin` ou `%LOCALAPPDATA%\Programs\devtator`. O compilado do código não avisa.
- O `install.sh` e o `install.ps1` vão dentro do programa. O `install.sh` recebe em `DEVTATOR_BIN` qual cópia trocar: sem isso, no Debian, quem usa a de `~/.local/bin` ficaria com duas.
- As janelas que já estavam abertas continuam na versão antiga até fechar. No Linux, o caminho do programa trocado termina com ` (deleted)`, e `sys::exe` tira isso.

Para testar sem o GitHub, `DEVTATOR_GITHUB` troca o endereço da consulta e `DEVTATOR_URL`, o dos pacotes.

## Critérios de aceite

- [ ] Com versão nova, o aviso aparece. Sem ela, sem internet ou com uma resposta estranha, não.
- [ ] A busca abre na hora, mesmo com a rede lenta.
- [ ] `F9` atualiza no Debian com o `.deb`, no Debian com `~/.local/bin`, no Fedora e no Windows, e o aviso some.
- [ ] Pacote adulterado, senha errada e `Ctrl+C` no meio mantêm a versão antiga.
- [ ] Uma janela aberta antes da atualização continua mostrando o uso do Claude em abas novas.
- [ ] O compilado do código não procura nem avisa.

## Fora desta versão

Atualizar sozinho, reabrir depois de atualizar e uma opção para desligar a consulta.

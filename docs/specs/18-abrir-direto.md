# Spec 18: Abrir direto

Status: implementada em 23/12/2026

## Objetivo

Outro programa (ex.: um painel, um atalho do sistema) abre o devtator já na pasta e com o comando que ele escolheu.

## Como fica

```sh
devtator --abrir ~/projetos/loja --com 'codex --yolo'
```

- A busca e a primeira vez não aparecem: a sessão abre na hora. Dentro dela nada muda.
- O comando segue a regra da opção `harness`: roda com `sh -c`, e aliases não funcionam.
- Os dois argumentos andam juntos. Faltando um, ou com uma pasta que não existe, o devtator avisa e sai com erro.
- `~/.config/devtator/config.toml` vale para o resto (tema, diff) e não é alterado.
- O código de saída é o do comando, como na sessão aberta pela busca.

## Critérios de aceite

- [x] Abre na pasta pedida, com o comando pedido, sem passar pela busca (`cargo test --test abrir_direto`).
- [x] Pasta que não existe e argumento faltando saem com erro claro.
- [x] Sem os argumentos, tudo continua como era.
- [x] Fechar o terminal encerra sem quebrar: antes o processo abortava (SIGABRT) ao escrever num terminal que não existe mais, e o Ubuntu acusava um programa travado (`cargo test --test terminal_fechado`).

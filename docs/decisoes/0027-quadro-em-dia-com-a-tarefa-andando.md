# 0027 · O quadro da reunião em dia com a tarefa andando

**Decidido em 30/11/2026.**

## Contexto

Com a tarefa em andamento, o agente gravava a nota da daily e pedia o quadro ("montar_quadro_da_reuniao"), mas a lousa da daily continuava mostrando o quadro velho. Dois motivos: a montagem simples, refeita a cada mudança, não substituía a do montador com IA enquanto o montador estivesse ligado no perfil (a ideia era que a dele é melhor), e a nova montagem com IA só saía depois de três minutos quietos. O agente também não tinha como ver o quadro, e só podia influir nele pela nota: as seções eram sempre as que o núcleo ou o montador deduziam. A usuária pediu, com a daily a minutos: o quadro atualizado com a tarefa em andamento, fácil de o agente achar, e o agente livre para criar as seções e as subtarefas.

## Decisão

- **O quadro velho nunca fica.** Quando a tarefa muda, a montagem simples entra na hora, mesmo no lugar da do montador; a do montador só fica enquanto nada mudou (mesma base). O montador, se ligado, refina em seguida.
- **A nota é o gatilho rápido.** A mudança da nota pede a montagem com IA dez segundos depois (`EsperaNota`), só juntando gravações seguidas, em vez dos três minutos quietos dos outros eventos.
- **O pedido do agente é síncrono.** `POST /v1/agente/montagem` refaz a simples na hora, troque o que trocar, responde o quadro, e põe o montador para rodar. A ferramenta mostra ao agente como ficou.
- **O agente lê e escreve o quadro.** `ler_quadro_da_reuniao` (`GET /v1/agente/montagem`) mostra o tópico, a frase e as seções; `escrever_quadro_da_reuniao` (`PUT /v1/agente/montagem`) grava as seções do jeito dele (título, texto com subtarefas e passos uma por linha, imagens ligadas pelos ids dos anexos). Fica com a origem `agente`: o núcleo não a troca sozinho, como a escrita na tela; o agente escrevendo de novo, o montar pedido por ele ou o Remontar da tela voltam ao quadro feito da nota. A tela mostra "escrita pelo agente".
- **As instruções apontam o caminho.** As instruções gerais do servidor MCP e o formato da nota dizem que o quadro é feito da nota a cada mudança, também em andamento, e nomeiam as três ferramentas.

## Consequências

- Com o montador ligado, cada mudança troca o quadro da IA pelo simples por um minuto até a IA voltar. É o preço de nunca mostrar o quadro velho.
- O quadro escrito pelo agente é dele: se ele esquecer de atualizar, fica parado até alguém remontar. A descrição da ferramenta pede que ele o mantenha em dia.
- Banco na versão 19 (a origem `agente` no CHECK da tabela das montagens; a tabela é refeita como na versão 17).

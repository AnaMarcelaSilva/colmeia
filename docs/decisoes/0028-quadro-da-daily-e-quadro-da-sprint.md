# 0028 · Um quadro para a daily e outro para a sprint

**Decidido em 03/12/2026.**

## Contexto

Cada tarefa tinha uma montagem só, usada pela lousa da daily e pela da sprint, e ela saía da nota da daily do dia. A nota da sprint, que é a lista do que a tarefa fez na sprint inteira, nunca entrava. Numa tarefa com vinte itens na nota da sprint, a reunião de sprint mostrava só o que a daily de hoje dizia (o último ajuste), e remontar dava sempre o mesmo resultado. O agente da tarefa achou que o montador "dava mais peso ao que aconteceu por último", mas a causa era a entrada: a lista não chegava ao montador.

## Decisão

- **Uma montagem por tarefa e por reunião.** A tabela `montagens` passa a ter a reunião (`daily` ou `sprint`) e o período (o dia, ou `inicio..fim` da sprint), com a chave `(tarefa_id, reuniao)`. A montagem de outro período não vale: a daily de amanhã e a próxima sprint começam da nota delas.
- **Cada uma da sua nota.** A da daily sai da nota da daily do dia. A da sprint sai da nota da sprint; sem ela, da última nota de sprint da tarefa (como o slide faz), e então da daily de hoje. Na sprint, o "que aconteceu" e as imagens vêm desde o começo da sprint.
- **Seções da nota viram seções do quadro.** Na montagem simples, uma linha só em negrito (`**Tributação**`) ou um título em markdown abre uma seção; os itens embaixo vão juntos num cartão, um por linha, com o estado que a nota dá. Na sprint cabem 10 cartões e 1.200 caracteres por cartão (na daily, 6 e 500).
- **O montador com IA sabe a reunião.** Na sprint, o pedido diz que cada item da nota tem de aparecer, com o estado, e que cada seção é um cartão; nas duas, que a nota manda no conteúdo e o que aconteceu só completa.
- **Gatilhos.** A nota da daily remonta o quadro da daily; a da sprint, o da sprint. As outras mudanças da tarefa remontam os dois de agora.
- **Rotas.** As da tela (`GET`, `POST`, `PUT /v1/tarefas/{id}/montagem` e `/imagens`) aceitam `?reuniao=&periodo=`; sem elas, a daily de hoje. As do agente leem e refazem os dois quadros de agora quando ele não diz qual, e escrevem o de uma reunião.
- **O agente.** `ler_quadro_da_reuniao`, `montar_quadro_da_reuniao` e `escrever_quadro_da_reuniao` ganharam `reuniao` e `periodo`; a resposta diz de qual reunião é cada quadro e quem o fez. As instruções explicam os dois quadros, pedem a nota da sprint completa e com seções, e pedem para conferir o quadro depois de gravar a nota. A descrição de `complementar_nota` leva o formato da nota da sprint (`formato.NotaSprint`).

## Consequências

- Banco na versão 20. As montagens que havia ficam como da daily, sem período, e são refeitas na próxima vez que a tarefa ou a reunião pedir.
- O montador com IA roda até duas vezes por mudança da tarefa (uma por reunião), sempre uma por vez.
- O que foi escrito na tela ou pelo agente vale só no seu dia ou na sua sprint.

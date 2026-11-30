# 0026 · A imagem entra na seção sozinha

**Decidido em 30/11/2026.**

## Contexto

Desde 25/11 cada seção da daily e da sprint (um cartão da montagem) pode ter imagens ligadas: clicar na seção leva a galeria à imagem dela. A ligação, porém, dependia de você ("Ligar a uma seção" embaixo da galeria) ou do montador com IA, que ligava "pelo nome e pela legenda" e, na dúvida, não ligava. Na prática, com nove capturas numa tarefa, ninguém ligava nada: a usuária disse que ligar à mão a cada sessão "ficou uma bosta" e que o Claude, que tira a captura, sabe de qual mudança ela é e deve ligar sozinho.

## Decisão

- **Quem anexa diz a mudança.** As ferramentas `anexar_imagem` e `capturar_navegador` passam a pedir, na legenda, a mudança que a imagem mostra, com as mesmas palavras do item da nota ("Filtro por status na lista de pedidos"); o formato da nota e o pedido da daily dizem o mesmo. Sem campo novo, sem coluna nova: a legenda já existia e continua sendo o texto embaixo da imagem.
- **O núcleo liga pela legenda, sem IA.** `montagem.LigarImagens` casa as palavras da legenda (ou do nome do arquivo, sem legenda) com o título e o texto de cada cartão: minúsculas, sem acento, sem artigos e preposições, as cinco primeiras letras para o plural e a conjugação casarem. O cartão com mais palavras em comum leva a imagem, se tiver pelo menos metade delas e nunca menos de duas (uma palavra só tem de estar no título). O resumo (o primeiro cartão, quando há outros) e o "Falta" ficam de fora, porque o resumo fala de tudo. Cada imagem vai para um cartão só; na dúvida, fica solta na galeria.
- **Nas duas montagens.** A simples liga antes de fazer os cartões "Como ficou": as imagens ligadas não viram cartão, só as que sobram (as mais novas, até duas). No montador com IA, o pedido diz que a legenda nomeia a mudança e, o que ele deixar solto, o núcleo liga do mesmo jeito depois de herdar o que você ligou.
- **Ligar à mão continua**, para a exceção: o que você liga na tela é herdado pelo título quando a montagem é refeita (como antes). Na montagem simples, a ligação automática roda antes da herança, então um cartão que já ganhou a sua imagem pela legenda fica com ela.

## Alternativas

- **Um campo próprio no anexo ("mostra") e uma coluna no banco:** mais um campo para o agente preencher e para a tela mostrar; a legenda, escrita nas palavras do item, serve às duas coisas.
- **Só o montador com IA ligar, com instrução mais forte:** depende do montador estar ligado e de uma chamada ao Claude Code a cada mudança; a ligação por palavras resolve na hora e sem custo, e o montador fica para o que ela não pega.
- **Ligar pela ordem no tempo (a captura logo depois do item ser escrito):** o agente escreve a nota inteira de uma vez, no fim; a ordem não diz de qual item é a imagem.

## Consequências

- As capturas antigas, com a legenda "Navegador: endereço", continuam soltas: o endereço não diz a mudança (o teste cobre esse caso). As novas, com a legenda certa, entram na seção na próxima montagem.
- Uma legenda vaga ("Tela depois da mudança") não liga; o agente é instruído a escrever a mudança. Uma legenda que casa com dois cartões vai para o que tem mais palavras no título.
- Testes na montagem (legenda, nome de arquivo, resumo e Falta de fora, uma imagem por cartão, a simples sem repetir a imagem como cartão); o fluxo de ponta a ponta com um agente de verdade não foi rodado nesta sessão.

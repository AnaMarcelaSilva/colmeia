# 0025 · A transcrição no tamanho da fala, e o modelo para o português

**Decidido em 27/11/2026.**

## Contexto

A usuária achou o ditado burro: o Whisper base ([0014](0014-ditado-em-processo-a-parte.md)) erra palavras comuns e nomes estrangeiros na fala espontânea ("não equipédia" para "na Wikipédia", "estadounidense"), e o small ([0017](0017-voz-paciente-e-precisa.md)) ficou como opção pouco visível e cara: uns 10 s para 25 s de fala. A pergunta era se dava para deixar a transcrição mais inteligente sem a espera.

Medido num i5-1135G7 (4 núcleos, 4 fios), com falas lidas da Wikipédia falada em português (voz de gente, áudio limpo), busca em feixe de 5 e o vocabulário no prompt:

| fala | base | small | large-v3-turbo q5_0 |
|---|---|---|---|
| 3 s | 1,3 s | 4,6 s | — |
| 10 s | 2,4 s | 4,9 s | 36,8 s |
| 25 s | 2,3 s | 9,1 s | 37,8 s |
| memória de pico | 0,4 GB | 0,9 GB | 1,1 GB |

O turbo (574 MB quantizado, do mesmo repositório e revisão, `394221709cd5…a7e2`) escreve o melhor texto (pontuação, maiúsculas, "Wikipédia", "CFA" soletrado) mas leva mais que o próprio áudio. Mais fios (8) não ajudam (são 4 núcleos), e a flash attention na CPU piora (45 s). O small escreve quase o mesmo que o turbo nessas falas.

O Whisper olha sempre uma janela de 30 s: a fala curta é completada com silêncio e o encoder calcula as 1500 posições inteiras. O whisper.cpp deixa dizer quantas posições valem (`audio_ctx`); com a fala de 10 s e 640 posições (12 s), o texto é o mesmo e o tempo cai para um terço.

## Decisão

- **O encoder no tamanho da fala.** `transcrever::contexto_de_audio`: a fala mais 2 s de folga, em posições de 1500 por 30 s, arredondado para cima em múltiplos de 64, entre 384 e 1500; a fala de 30 s ou mais fica com o padrão. Vale para o ditado e para os comandos, em qualquer modelo. Medido depois: 3 s em 0,35 s (base) e 1,7 s (small); 10 s em 0,8 s e 3,3 s; 25 s em 2,5 s e 8,6 s.
- **O small continua opcional, mas é o conselho.** Com o corte, uma frase de 10 s leva 3 s no small; para quem dita pedidos longos, é o que acerta os nomes e as palavras raras. O texto em Ajustes diz isso.
- **O turbo fica de fora.** Com 13 s para 10 s de fala mesmo com o corte, não serve num notebook sem GPU. Fica anotado o tamanho e o hash, para quando houver GPU ou um processador bem mais forte.

## Alternativas

- **Trocar o padrão para o small:** 488 MB para quem só quer testar o ditado; o base continua o primeiro download, com o small a um clique.
- **Medium quantizado (539 MB):** o decoder de 24 camadas é mais lento que o do turbo (4); não foi medido por isso.
- **Menos de 384 posições para comandos curtos:** abaixo disso o Whisper começa a inventar texto; 384 já custa 0,3 s no base.

## Consequências

- Sem mudança de protocolo nem de modelo: só o colmeia-voz muda; o núcleo e a tela ficam iguais.
- Numa fala de 10 s cortada no meio do silêncio, o feixe com o vocabulário às vezes para antes da última frase (também sem o corte); o ditado de verdade fecha no clique, depois do fim da fala.
- As medidas usaram WAVs de fala pública; nenhum microfone foi aberto.

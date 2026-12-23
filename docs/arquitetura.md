# Arquitetura

## Hierarquia

Tudo se organiza em Perfil › Workspace › Projeto › Branch. A branch é a unidade isolada, onde os agentes trabalham.

| Conceito | O que é | Exemplo |
| --- | --- | --- |
| Perfil | Contexto de vida, com credenciais, contas, provedor de IA e registros próprios | Profissional, Estudo, Pessoal |
| Workspace | Agrupador de projetos que andam juntos | Empresa X, Curso de Rust |
| Projeto | Um repositório git ou uma pasta de trabalho sem git (sem branches) | loja-web, clientes |
| Branch | Filtro do quadro; a tarefa pode ter uma cópia isolada (git worktree) na branch dela | dev, main |
| Tarefa | Unidade de trabalho do quadro, de um projeto; os agentes trabalham na pasta do projeto ou na cópia isolada | Nova tela de pedidos |
| Agente | Uma ferramenta de IA (ou um terminal comum) com papel definido, rodando na pasta da tarefa | líder, dev, revisor, testador |
| Evento | Tudo que acontece: commit, PR, pergunta do agente, teste, print, aprovação | agente abriu PR na dev |

Perfis não se enxergam. Os eventos são a fonte de verdade: quadro, daily, sprint e busca são visões calculadas sobre eles.

## Peças

| Peça | Tecnologia | Papel |
| --- | --- | --- |
| Núcleo | Go | Dono de todo o estado: terminais, eventos, integrações |
| Tela | Rust + egui (wgpu) | Mostra e pede; nenhuma regra de negócio |
| Terminal | alacritty_terminal | Interpreta a saída dos agentes na tela |
| Canal | socket Unix + token | Liga tela e núcleo sem porta de rede |
| Armazenamento | SQLite em modo WAL | Estado e eventos só acrescentados, encadeados por hash |
| Eventos | WebSocket por perfil | Leva à tela, na hora, cada mudança e o estado dos agentes |
| MCP dos agentes | `colmeia-nucleo mcp` (stdio) | O próprio núcleo como servidor MCP para os agentes do Claude Code que a Colmeia abre, restrito à tarefa de cada um |
| Uso dos agentes | `colmeia-nucleo uso` (statusLine) | Os settings da sessão (`--settings`) põem uma statusLine que manda ao núcleo o contexto e os limites da conta; o `~/.claude` não é tocado |
| Navegador | Chrome ou Chromium por `--remote-debugging-pipe` | Uma janela por tarefa, ao lado da Colmeia, para abrir e capturar o que o agente criou |
| Bancos de dados | `database/sql` com pgx, go-sql-driver/mysql, go-mssqldb e o SQLite do modernc | Conexões do perfil só como cliente: árvore, console e consultas dos agentes com aprovação |
| Chaveiro | Secret Service pelo D-Bus (go-keyring) | Onde ficam as senhas das conexões; sem ele, só na memória do núcleo |
| Extensões (planejado) | servidores MCP | Integrações (GitHub, Docker) |

## Protocolo `/v1`

| Rota | Para quê |
| --- | --- |
| `GET /v1/versao` | Versão do protocolo e do núcleo, se o modo demonstração está ligado |
| `GET /v1/estatisticas` | Bytes lidos dos terminais |
| `GET /v1/terminais/{id}` | Só com `--demo`: WebSocket de um terminal de teste |
| `GET /v1/ferramentas` | Ferramentas de agente instaladas e se permitem conta separada |
| `GET` / `POST /v1/perfis` | Listar e criar perfis |
| `PATCH /v1/perfis/{id}` | Mudar o tema do perfil (`tema`), o aviso antes de capturar (`aviso_captura`) ou a exibição do tempo dos agentes no registro (`tempo_agentes`, desligada por padrão; gera o evento `perfil.tempo_agentes`, levado às telas só com o booleano), o montador da reunião com IA (`montador`, ligado por padrão; evento `perfil.montador`), a abelha (`mascote_modelo`, um de `identidade`, `antiga`, `meio-termo`, `favo` e `zangao`, e `mascote_nome`, até 24 caracteres numa linha; padrão `identidade` e `Colmeia`; evento `perfil.mascote`) ou a abelha fixa (`abelha_fixa`, desligada por padrão; evento `perfil.abelha_fixa`) |
| `POST /v1/perfis/{id}/abrir` | `{tarefa_id?, agente_id?}`: pede às janelas abertas do perfil que mostrem a tarefa (o evento `tela.abrir`, fora da corrente); responde `{janelas}`, sem contar a abelha fixa. Com 0, quem pediu abre o app (`colmeia --perfil N --tarefa M`). A tarefa e o agente têm de ser do perfil |
| `GET /v1/perfis/{id}/quadro` | Retrato do perfil numa resposta só: `{seq, projetos, tarefas, agentes, pedidos, navegadores, aprovacoes, uso, frases}`, com o estado e o último fim de cada agente e os pedidos de consulta ao banco esperando você |
| `GET /v1/perfis/{id}/eventos` | WebSocket de eventos do perfil (só do núcleo para a tela; veja abaixo) |
| `POST /v1/perfis/{id}/janela` | `{janela, minimizada}`: a janela (o nome que ela deu em `eventos?janela=`) saiu de vista (minimizou, foi para outra área de trabalho ou perdeu o foco) ou voltou; a abelha fixa (`eventos?quem=abelha`) recebe `tela.janelas` com quantas estão à vista e se esconde com alguma |
| `GET /v1/perfis/{id}/voz/contexto` | O que vai com o pedido de ouvir: `{modelo, nome_modelo, prompt, pausa_ms}` (o Whisper do perfil, o vocabulário dele e a pausa que encerra um comando); 400 sem Whisper no disco |
| `GET /v1/voz/small` · `POST /v1/perfis/{id}/voz/small/baixar` · `POST /v1/voz/small/cancelar` · `DELETE /v1/voz/small` | O Whisper small, como o base: baixado e conferido; pronto, vira o preferido do perfil que pediu |

O colmeia-voz transcreve com a busca em feixe de 5 e o vocabulário do perfil no prompt, e diz ao encoder quanto da janela de 30 s vale (`transcrever::contexto_de_audio`: a fala mais 2 s), o que deixa as falas curtas 3 vezes mais rápidas ([decisão 0025](decisoes/0025-transcricao-no-tamanho-da-fala.md), com a medida do base, do small e do large-v3-turbo).
| `GET /v1/perfis/{id}/linha-do-tempo` | Dias do perfil, do mais novo ao mais antigo; `projeto=` ou `workspace=` (nunca os dois: 400; de outro perfil: 404) ou `tarefa=` (só os eventos dela, a aba Linha do tempo), `de=`/`ate=` (AAAA-MM-DD), `antes=` (paginação) e `limite=` (1 a 500, padrão 200) |
| `GET /v1/perfis/{id}/resumo?tipo=daily` | Daily: `{periodo, ontem, hoje, texto, tempo_agentes}`; aceita `projeto=` ou `workspace=`. Com mais de um projeto no recorte, os blocos citam o projeto e o texto sai separado por projeto |
| `GET /v1/perfis/{id}/resumo?tipo=sprint` | Sprint de `de` a `ate` (até 92 dias), ou `ultimos=N`, ou `mes=atual`; `formato=markdown` devolve `text/markdown` |
| `GET /v1/perfis/{id}/apresentacao?tipo=daily\|sprint` | O deck da apresentação: capa (números com os nomes dos grupos: `concluidas`, `revisao`, `aguardando`, `trabalhando`, `erros` de sessão e `novas`; destaques; partes; tarefas novas) e um slide por tarefa (o que foi feito, números, anexos e a nota), que a tela agrupa em blocos por seção (um slide por bloco; a tarefa com anexos ou lousa ganha o seu); aceita os mesmos parâmetros do resumo (`projeto=` ou `workspace=`, `de=`/`ate=`, `ultimos=`, `mes=`). Cada slide leva a seção (`secao`, `secao_id` e, com mais de um workspace, `workspace`), na ordem da barra lateral. Até 60 slides; o resto vira `mais`. Sem nota no período, o slide traz `nota_anterior` (`texto`, `periodo`): na sprint, a da sprint anterior; na daily, a frase de outro dia (a de ontem). Cada slide leva `montagem` (`topico`, `frase`, `cartoes`, `origem` simples ou montador, `montada_em`): a tarefa que ainda não tem ganha a simples na hora |
| `POST /v1/tarefas/{id}/anexos` | Anexa uma imagem à tarefa (corpo `image/png` ou `image/jpeg`, até 8 MB; a foto vira PNG, sem EXIF, e é reduzida acima de 3840 px); `origem=captura\|colagem\|mensagem\|arquivo`, `agente=`, `legenda=` e `nome=` opcionais; devolve `{id, caminho, largura, altura}` |
| `POST /v1/tarefas/{id}/videos` | Anexa um vídeo (`video/mp4`, `video/webm`, `video/x-matroska` ou `video/quicktime`, até 512 MB), copiado em fluxo para o disco; os primeiros bytes precisam bater com o tipo; `nome=` opcional |
| `POST /v1/perfis/{id}/anexos` | O mesmo que o das imagens, sem tarefa; `lousa=1` marca o anexo de uma lousa (fora da linha do tempo e dos slides) |
| `POST /v1/perfis/{id}/videos` | O mesmo que o dos vídeos, sem tarefa; `lousa=1` como acima |
| `POST /v1/workspaces/{id}/lousa` · `POST /v1/tarefas/{id}/lousa` | Abre a lousa do workspace ou da tarefa, criando-a se ainda não existe (sem evento): `{lousa: {id, dono}, elementos, seq}`, com o `seq` lido antes da consulta |
| `POST /v1/perfis/{id}/daily/lousa` · `POST /v1/sprints/{id}/lousa` | A lousa da reunião: a da daily de um dia do perfil (`{dia}`, AAAA-MM-DD; sem corpo, hoje) ou a de uma sprint fixa, com a mesma resposta. Ao abrir a de hoje ou a de uma sprint, o núcleo redesenha o que é do montador se alguma montagem mudou ou as tarefas do deck mudaram (ver Montagem); a de outro dia fica como ficou. O `dono` leva `dia` (com `perfil_id`) ou `sprint_id` |
| `GET /v1/tarefas/{id}/montagem` · `POST /v1/tarefas/{id}/montagem` | A montagem da tarefa para a reunião (a guardada ou a simples montada agora), uma por reunião: `?reuniao=sprint&periodo=` pede a da sprint, sem nada vale a daily de hoje (decisão 0028). O `POST` refaz a simples na hora e responde com ela; com `{"com_agente": true}`, o montador com IA roda em seguida (a tela recebe `montagem.mudou`) |
| `PUT /v1/perfis/{id}/pauta` · `PUT /v1/perfis/{id}/pauta/{tarefa}` · `POST /v1/perfis/{id}/daily/apresentada` | A pauta da reunião: a ordem das tarefas (`{tipo, chave, ordem:[ids]}`, a chave é a `chave_nota` do deck), o visto de apresentada (`{tipo, chave, apresentada}`) e "Daily apresentada" (`{dia}`; sem corpo, hoje), que fecha a daily do dia e responde `{em}`. O deck já vem na ordem da pauta, com `apresentada` em cada slide e `apresentadas` e `fechada_em` no todo. |
| `GET /v1/lousas/{id}` | A mesma resposta, para recarregar |
| `POST /v1/lousas/{id}/operacoes` | Um lote de até 500 operações, tudo ou nada (corpo até 1 MB, estrito): `criar` (`ref` opcional; `de`/`para` aceitam um id ou o `ref` de um item criado antes no lote), `alterar` (`id`, `versao` e só os campos que mudam; `tipo` só entre nota, texto e código) e `remover` (`id`, `versao`). Responde `{elementos, removidos, refs}` (os removidos incluem as ligações levadas junto); 409 `{erro, elementos, removidos}` se alguma versão não bate, sem gravar nada |
| `GET` / `DELETE /v1/anexos/{id}` | A imagem (PNG imutável, `nosniff`; um vídeo responde 400) ou remover (o arquivo sai, o evento fica) |
| `GET /v1/anexos/{id}/info` | `{tipo, formato, nome, bytes, largura, altura, caminho}`: a tela abre um vídeo no reprodutor do sistema pelo caminho, sempre montado pelo núcleo |
| `PUT /v1/tarefas/{id}/notas` | Nota da tarefa numa daily (`{"tipo":"daily","periodo":"AAAA-MM-DD"}`) ou numa sprint (`"periodo":"AAAA-MM-DD..AAAA-MM-DD"`), até 4.000 caracteres; texto vazio apaga; a que parece ter senha ou chave é recusada (400). Com `versao` (o `atualizada_em` lido, `""` se não havia nota), responde 409 `{erro, texto, versao}` se a nota mudou desde então |
| `GET /v1/perfis/{id}/sprints` | As sprints do perfil (`{sprints:[{id, inicio, fim}], atual}`); a atual, a que tem hoje, é criada se faltar: começa no dia seguinte ao fim da última, com a mesma duração, ou, na primeira, vai de sexta a quinta |
| `POST /v1/perfis/{id}/sprints`, `PATCH/DELETE /v1/sprints/{id}` | Cria, muda as datas (`{inicio, fim}`, AAAA-MM-DD, até 92 dias; pode cruzar outra sprint, mas não repetir as datas de uma; as notas da sprint vão para o período novo) ou apaga |
| `POST /v1/sprints/{id}/assuntos` · `PATCH`/`DELETE /v1/assuntos/{id}` | Os assuntos da sprint (`{nome}`, até 80 caracteres e 30 por sprint). Apagar um assunto devolve as tarefas dele aos projetos |
| `PUT /v1/sprints/{id}/assuntos/tarefas` | Põe tarefas num assunto (`{tarefas, assunto}`; `assunto` 0 tira). Uma tarefa tem no máximo um assunto por sprint, e tarefa e assunto precisam ser do perfil da sprint. Com `sprint={id}`, o deck traz `assuntos` e, na tarefa com assunto, `assunto_id`, `secao` com o nome dele e `secao_id` negativo; o texto do resumo agrupa igual |
| `PUT /v1/assuntos/{id}/texto` · `POST /v1/assuntos/{id}/texto/gerar` | A fala do assunto na reunião: grava a escrita por você (`{texto}`, até 4.000 caracteres, vazio apaga; `texto_origem` `voce`) ou pede ao Claude Code, sem terminal, com as tarefas do assunto que ficaram na sprint no recorte do pedido (`projeto=` ou `workspace=`; `{pedido}` opcional; `texto_origem` `ia` e `texto_tarefas`). Responde o assunto. Evento `assunto.texto` |
| `PUT /v1/sprints/{id}/fora/{tarefa}` | Tira a tarefa da sprint fixa (`{"fora": true}`) ou traz de volta, 204. Ela sai do resumo, do texto, do deck e da geração dessa sprint (o deck lista as tiradas em `fora`); a daily, o quadro e a linha do tempo continuam com ela. Uma tarefa removida também sai. Evento `sprint.fora` |
| `POST /v1/sprints/{id}/assuntos/repetir` | Traz os assuntos da sprint anterior com assuntos (os nomes que faltam e o assunto das tarefas ainda sem um); responde `{assuntos}`, quantos vieram |
| `POST /v1/perfis/{id}/sprints/gerar?sprint={id}` | "Gerar com IA": `{pedido}` (até 500 caracteres) e o recorte do deck (`projeto=` ou `workspace=`). Pede ao Claude Code, sem terminal, títulos, descrições e assuntos para a sprint e responde `{id, itens}`, com `tarefa_id`, `titulo`, `descricao`, `assunto`, `projeto` e `antes` (como está). Nada é gravado; 400 sem o Claude Code instalado, com a proposta recusada ou com outra geração em andamento (veja a decisão 0012) |
| `POST /v1/propostas/{id}/aceitar` · `DELETE /v1/propostas/{id}` | Grava a proposta guardada (o título da sprint, a nota da sprint e o assunto de cada tarefa, criando os assuntos pelo nome) ou joga fora. A proposta vale por 1 hora |
| `PUT /v1/sprints/{id}/titulos/{tarefa}` | O título da tarefa só nesta sprint (`{titulo}`, até 200 caracteres; vazio volta ao da tarefa). O resumo e o deck com `sprint={id}` usam esse título (o slide traz o da tarefa em `titulo_original`); a daily não muda |
| `GET/POST /v1/projetos/{id}/comandos` | Configurações de execução do projeto (o Play): `{nome, comando, pasta, ambiente:[{nome,valor}]}`, com o estado da última execução (`rodando`, `desde`, `onde`, `tarefa_id`, `fim:{codigo, parada, hora}`). Só a tela; os agentes não têm acesso |
| `GET /v1/projetos/{id}/comandos/sugestoes` | O que o IntelliJ (`.idea/workspace.xml`, `.run/*.run.xml`) e os arquivos do projeto (`package.json`, `Makefile`, `Cargo.toml`, `go.mod`, `pubspec.yaml`) sugerem, sem as já gravadas; `nao_suportadas` lista as do IntelliJ de outros tipos |
| `GET /v1/workspaces/{id}/comandos` | As configurações de todos os projetos do workspace, com `projeto_nome` (o menu do Rodar traz as dos outros projetos) |
| `PATCH/DELETE /v1/comandos/{id}` | Edita ou remove (remover para a execução; remover uma proposta é descartá-la) |
| `POST /v1/comandos/{id}/aceitar` | Faz valer uma proposta de agente (`proposta` vira falso; evento `comando.aceito`). Uma proposta não roda antes disso |
| `POST /v1/comandos/{id}/rodar`, `POST /v1/comandos/{id}/parar` | Roda pelo shell de login (`$SHELL -lc`; no Windows, PowerShell) na subpasta da pasta do projeto ou da tarefa (`tarefa_id`), conferida com os links resolvidos; rodar de novo para a anterior. Fora da corrente: avisos `comando.iniciou` e `comando.terminou` |
| `GET /v1/comandos/{id}/terminal` | WebSocket do terminal da última execução, que continua aberto (com a saída) depois de terminar |
| `PUT /v1/tarefas/{id}/daily` | Tira a tarefa da daily de um dia (`{"dia":"AAAA-MM-DD","fora":true}`) ou traz de volta (`"fora":false`), 204. Só a daily daquele dia muda: o deck e o texto deixam a tarefa de fora (o deck lista as tiradas em `fora`), sem mudar o dia anterior que a daily olha; a sprint e a linha do tempo continuam com ela. Evento `daily.fora` |
| `GET /v1/tarefas/{id}/pedidos/destino` | Para quem um pedido ao agente iria agora: `{acao: "ativo"\|"reiniciar"\|"novo"\|"bloqueado", agente?, conversa?, outros?, motivo?}` |
| `GET` / `POST /v1/tarefas/{id}/pedidos` | Pedidos da tarefa (`tipo=` e `periodo=` filtram); criar um (`{texto, tipo, periodo, cols?, rows?}`, até 2.000 caracteres, sem controle nem segredo): o núcleo escolhe o agente, inicia ou cria o Claude Code e põe na fila; 409 se o Claude Code está aberto na pasta fora da Colmeia |
| `DELETE /v1/pedidos/{id}` | Cancela um pedido que ainda está na fila |
| `GET /v1/perfis/{id}/pedidos` | Pedidos abertos de todas as tarefas do perfil |
| `GET /v1/navegador` | `{instalado, nome}`: há Chrome ou Chromium para a Colmeia controlar |
| `GET` / `POST` / `DELETE /v1/tarefas/{id}/navegador` | A janela da tarefa: `{aberto, descricao}`; abrir ou trazer para frente (`{url?, x, y, largura, altura}`, geometria em pixels da tela, 0 < lado ≤ 8192; se o endereço não abre, uma janela nova é fechada e a que já existia fica, sem vir para frente); fechar |
| `POST /v1/tarefas/{id}/navegador/captura` | Captura a janela da tarefa e anexa (`origem=captura`, legenda "Navegador: endereço"); devolve `{id}` |
| `PUT /v1/perfis/{id}/apresentando` | `{ativo, geometria?}`: a tela passou a mostrar (ou deixou de mostrar) algo que pode estar compartilhado, a apresentação, a Daily ou a Sprint; o navegador que o agente abre fica fora da tela enquanto isso. `geometria` (`{x, y, largura, altura}`) é onde a janela abre ao lado da Colmeia; menor que 360x300 é ignorada |
| `GET /v1/tarefas/{id}/arquivos?caminho=` | Um nível da pasta da tarefa (só leitura): `{pasta, entradas: [{nome, pasta, link, ignorada, bytes, alterado, sensivel}], mais}`, pastas primeiro, até 2.000 |
| `GET /v1/tarefas/{id}/arquivo?caminho=&mostrar=` | Pré-visualização: texto (até 256 KB, `cortado`), imagem (dimensões e formato), `binario` ou `sensivel` (o conteúdo só vem com `mostrar=1`); sempre com `caminho_absoluto` |
| `GET /v1/tarefas/{id}/arquivo/imagem?caminho=` | A imagem (PNG, JPEG ou GIF) como PNG reduzido a 2048 px |
| `GET /v1/tarefas/{id}/arquivos/busca?termo=` | Busca por nome: os arquivos que o git conhece e os novos não ignorados (sem git, a pasta percorrida), até 50, `{arquivos: [{caminho}], mais}` |
| `GET /v1/tarefas/{id}/arquivos/texto?termo=&maiusculas=` | Busca por texto fixo (`git grep`, sem shell), até 200 linhas com o trecho cortado; arquivos sensíveis e pastas pesadas ficam de fora |
| `GET /v1/tarefas/{id}/mudancas` | O que mudou contra a branch base (origin/HEAD, main ou master), com o que não está em commit: `{base, arquivos: [{caminho, estado A/M/D, mais, menos, binario}], mais}`, até 500 |
| `GET /v1/tarefas/{id}/mudancas/arquivo?caminho=&mostrar=` | O diff de um arquivo contra a base, em linhas numeradas (`trecho`, `igual`, `mais`, `menos`), até 256 KB; `sensivel` só com `mostrar=1` |
| `GET /v1/tarefas/{id}/github` | A branch da tarefa e o origin: `{branch, base, origin, repositorio "dono/repo" (só no GitHub), enviada, a_enviar, comparar, pulls, gh, pr: {numero, url, titulo, estado aberto/rascunho/incorporado/fechado, checks: {resumo ok/falhou/rodando, ok, falhou, rodando, total}} ou null, aviso}`. O PR e os checks vêm do `gh pr view`, só com o gh instalado e a branch enviada |
| `POST /v1/tarefas/{id}/github/enviar` | `git push -u origin` da branch (sem shell, sem pedir senha, até 90 s) e a mesma situação de volta; 400 sem origin ou com a tarefa na branch base |
| `GET /v1/tarefas/{id}/descricao` | A nota mais recente da tarefa (daily ou sprint), com o autor da última gravação e `quando` no fuso local |
| `GET` / `POST` / `DELETE /v1/agentes/{id}/mensagens` | Histórico do que você mandou ao agente (da mais nova à mais antiga, até 200), guardar uma mensagem (`{"texto"}`, responde `{"guardada": bool}`: não guarda o que parece senha ou chave) e apagar tudo |
| `GET` / `POST /v1/perfis/{id}/conexoes` | Conexões de banco do perfil (`{conexoes, chaveiro_disponivel}`; cada uma com `senha: "chaveiro"\|"memoria"\|"nenhuma"` e `senha_disponivel`, nunca a senha) e criar uma (`{pasta, nome, tipo, host, porta, usuario, banco, arquivo, ssl, ssl_ca, escrita, agentes, senha?, guardar}`) |
| `GET` / `PATCH` / `DELETE /v1/conexoes/{id}` | Ler; editar (todos os campos, como no criar; a senha vazia ou ausente fica como estava; o tipo não muda) e fechar os pools; remover (a senha sai do chaveiro, o histórico de consultas vai junto, a linha do tempo fica) |
| `PUT` / `DELETE /v1/conexoes/{id}/senha` | `{senha, guardar}`: guarda no chaveiro (se pedido e se houver) ou só na memória e responde `{senha: "chaveiro"\|"memoria"\|"nenhuma"}`. Sem chaveiro agora, uma conexão do chaveiro continua `chaveiro` (a senha fica na memória só nesta sessão). Apagar tira do chaveiro e da memória (a próxima conexão pergunta) |
| `POST /v1/perfis/{id}/conexoes/testar` · `POST /v1/conexoes/{id}/testar` | Testa um rascunho (senha no corpo; vazia com `conexao_id`, vale a salva) ou a conexão salva, numa conexão avulsa: `{ok, ms, servidor, tls}` ou `{ok: false, erro, detalhe}` (a frase simples e a mensagem do driver sem a senha) |
| `POST /v1/conexoes/{id}/desconectar` | Fecha os pools e as execuções da conexão |
| `GET /v1/conexoes/{id}/arvore?nivel=bancos\|esquemas\|objetos\|colunas&banco=&esquema=&objeto=` | Um nível da árvore: `{nomes, padrao}`, `{nomes}`, `{tabelas, views, total, cortado}` (até 20.000 nomes) ou `{colunas: [{nome, tipo, pk, fk}]}` |
| `POST /v1/conexoes/{id}/previa` | `{banco, esquema, objeto}`: confere no catálogo que o objeto existe, cita o nome e roda o `SELECT` das 100 primeiras linhas em leitura: `{resultado, sql}` |
| `POST /v1/conexoes/{id}/execucoes` | `{ficha (16 a 64 letras, algarismos, - ou _), sql, banco?, limite (1 a 5000, padrão 500), tempo_s (1 a 600, padrão 30), confirmar?}`; espera terminar e responde `{colunas: [{nome, tipo, numero}], linhas, mais, ms, afetadas?, verbo, altera}` (cada célula é texto ou null, cortada em 4 KB; binário, inclusive bytes com caracteres de controle numa coluna que não é de texto, vira `<binário 12 KB>`). Uma alteração numa conexão só leitura: 403 `{somente_leitura}`; com escrita ligada e sem `confirmar`: 409 `{precisa_confirmar, verbo, sql, banco, sem_where, confirmacao}` (o nonce vale uma vez, por 2 min, preso a conexão, banco e SQL). Sem a senha: 428 `{precisa_senha}`; tempo esgotado ou cancelada: 422 `{tempo_esgotado}` / `{cancelada}`; erro do banco: 422 `{erro, linha?, do_servidor}`; usuário ou senha recusados pelo servidor: 422 `{erro, detalhe, senha_recusada}` (o 1044 do MySQL, senha aceita sem acesso ao banco, não leva `senha_recusada`). No histórico, a cancelada fica com `resultado: "cancelada"` |
| `GET /v1/execucoes/{ficha}/mais?limite=` · `DELETE /v1/execucoes/{ficha}` | A próxima página da execução aberta (410 se ela já fechou: fica aberta até 2 min parada, uma por conexão); cancelar a que roda ou fechar a aberta |
| `GET` / `DELETE /v1/conexoes/{id}/historico` | As últimas 200 consultas da conexão (com `hora` local) / apagar |
| `GET /v1/perfis/{id}/aprovacoes` · `POST /v1/aprovacoes/{id}` | Os pedidos de consulta dos agentes esperando você; aprovar ou recusar (`{aprovar, motivo?, senha?, guardar?}`: o motivo, até 500 caracteres, vai só para o agente; a senha, quando falta, só para o chaveiro ou a memória). Uma senha recusada pelo servidor responde 422 `{erro, senha_recusada: true}` e o pedido continua pendente, com o mesmo prazo |
| `POST /v1/encerrar` | Desliga o núcleo (responde 202 antes); é o que `colmeia-nucleo --encerrar` chama |
| `GET` / `PUT /v1/perfis/{id}/contas` | Contas de IA do perfil (`sistema` ou `separada`) |
| `GET` / `POST /v1/perfis/{id}/workspaces` | Listar e criar workspaces |
| `GET /v1/perfis/{id}/projetos` | Projetos do perfil, com o workspace |
| `PATCH /v1/workspaces/{id}` | Recolher ou abrir o workspace na barra lateral (`recolhido`; a lista de projetos traz `workspace_recolhido` e as telas do perfil recebem o evento `workspace.recolhido`), trocar o nome (`nome`) ou ligar a aprovação automática da base de conhecimento (`conhecimento_auto`), com o evento `workspace.mudou` levando o workspace inteiro |
| `GET` / `PUT` / `DELETE /v1/workspaces/{id}/icone` · `POST /v1/icone/previa` | A imagem do workspace: o `PUT` recebe PNG, JPEG, GIF ou WebP (até 20 MB e 40 megapixels), o núcleo corta o quadrado do meio e grava só o PNG de 128 px; a prévia devolve o mesmo corte sem gravar. A lista de projetos traz `workspace_icone`, que muda com a imagem ([decisão 0020](decisoes/0020-base-de-conhecimento-e-workspace-editavel.md)) |
| `GET` / `POST /v1/workspaces/{id}/conhecimento` · `PATCH` / `DELETE /v1/conhecimento/{id}` · `POST /v1/conhecimento/{id}/aprovar` · `POST /v1/conhecimento/{id}/arquivos` · `DELETE /v1/conhecimento/arquivos/{id}` | A base de conhecimento: as notas do workspace e dos projetos dele, as sugeridas também, cada uma com os `arquivos` (nome, tamanho e caminho; o `POST` recebe o arquivo no corpo com `?nome=`, até 25 MB e 10 por nota). Os eventos `conhecimento.*` levam só os números; a tela recebe `conhecimento.mudou` com o selo das sugestões do workspace e o quadro traz `sugestoes` por workspace |
| `POST /v1/workspaces/{id}/projetos` | Adicionar projeto: um repositório entra pela raiz, com a branch atual; outra pasta entra como pasta de trabalho |
| `DELETE /v1/projetos/{id}` | Tirar o projeto da Colmeia: para os agentes e tira as cópias isoladas (a pasta não é tocada) |
| `GET /v1/projetos/{id}/branches` | Branches locais do repositório (vazio numa pasta sem git) |
| `GET` / `POST /v1/projetos/{id}/tarefas` | Listar e criar tarefas; `local: "copia"` cria a cópia isolada (branch nova a partir de `base`, ou existente) |
| `PATCH` / `DELETE /v1/tarefas/{id}` | Mudar título, coluna ou branch; remover (recusa se a cópia tiver mudanças sem commit) |
| `PUT /v1/tarefas/{id}/projeto` | `{projeto}`: a tarefa muda para outro projeto do mesmo perfil, na mesma coluna, no fim dela; notas, lousa, anexos, pedidos e eventos são da tarefa e vão junto; a branch só segue se existir no repositório de destino (pasta sem git: vazia); com agentes (eles trabalham na pasta de antes) ou com cópia isolada: 400; grava `tarefa.transferida` no escopo do projeto novo, que a tela recebe como `tarefa.atualizada` com o `projeto_id` novo, e a linha do tempo de uma tarefa deixou de filtrar por projeto para a história de antes aparecer |
| `GET /v1/projetos/{id}/agentes` | Agentes de todas as tarefas do projeto, com `ativo` |
| `GET` / `POST /v1/tarefas/{id}/agentes` | Listar agentes da tarefa; criar um (ferramenta, papel e, no Claude Code, a conversa a retomar) e já abrir o terminal |
| `GET /v1/tarefas/{id}/sessoes` | Conversas do Claude Code guardadas para a pasta da tarefa, e se ele está aberto nela fora da Colmeia |
| `POST /v1/agentes/{id}/iniciar` | Abrir de novo o terminal de um agente parado |
| `DELETE /v1/agentes/{id}` | Encerrar e remover o agente |
| `GET /v1/agentes/{id}/plano` | O último plano que o Claude Code do agente escreveu (`{"tem", "texto", "quando", "cortado", "vez"}`, até 256 KB de markdown). A conversa guardada diz qual é o arquivo: `plan-for-review*.md` (o painel do `/plan`) ou um `.md` da pasta `plans` da conta (o modo de planejamento), e só esses são abertos. Sem o arquivo, vale o texto que está na conversa |
| `GET /v1/agentes/{id}/subagentes` | `{subagentes: [{id, tipo, descricao, estado, inicio, ultima, passo, ferramentas}]}`: os agentes que o Claude Code abriu na conversa, os que rodam primeiro (até 100). `estado`: `rodando`, `terminou`, `parou` ou `erro`; `inicio` e `ultima` (a última linha da conversa dele) em segundos Unix; `passo` é a última mensagem ou chamada |
| `GET /v1/agentes/{id}/subagentes/{sub}?max=400` | `{mensagens}`: a conversa de um subagente, no formato de `/conversa`; a primeira é o pedido do agente principal |
| `GET /v1/agentes/{id}/terminal` | WebSocket do terminal do agente: binário é digitação e saída; texto é controle |
| `POST /v1/demo/carga?modo=` | Só com `--demo`: cargas de teste nos terminais |

Rotas dos agentes (`/v1/agente/*`): só aceitam o token de um agente, e o token da tela recebe 401 nelas (o token de um agente recebe 401 em todas as outras). Nenhuma leva id na URL: a tarefa sai do token.

| Rota | Para quê |
| --- | --- |
| `GET /v1/agente/tarefa` | A tarefa (título, projeto, branch, pasta, coluna), a descrição (a nota mais recente de qualquer dia, com o autor; some quando não há nota), a nota da daily de hoje, a última de sprint, os pedidos abertos e o navegador |
| `GET` / `PUT /v1/agente/nota` | Ler (`tipo=`, `periodo=`) e gravar (`{texto, tipo?, periodo?, modo: "complementar"\|"substituir", pedido?}`); sem tipo e período, vale o do pedido aberto mais recente ou a daily de hoje. Complementar acrescenta depois de uma linha em branco; acima de 4.000 caracteres: 400 "resuma". Com `pedido`, a nota responde o pedido, mas ele só fecha com `concluir` (ou, se o agente esquecer, quando ele terminar a vez e voltar a esperar você) |
| `POST /v1/agente/anexos` | `{caminho, legenda?}`: PNG ou JPEG de dentro da pasta da tarefa, aberto por `os.Root`. A legenda diz a mudança que a imagem mostra, nas palavras do item da nota: é por ela que `montagem.LigarImagens` põe a imagem na seção certa da reunião ([decisão 0026](decisoes/0026-imagem-na-secao-sozinha.md)) |
| `POST /v1/agente/navegador` | `{url}`: http, https ou `file://` de dentro da pasta (sem os arquivos sensíveis); abre sem tomar o foco |
| `POST /v1/agente/navegador/captura` | `{anexar?, legenda?}`: o PNG reduzido a 1568 px (base64) e o id do anexo |
| `POST /v1/agente/coluna` | `{coluna, tarefa?}`: a tarefa do token (ou outra do mesmo projeto, por `tarefa`) vai para uma coluna do quadro (a ferramenta `mover_tarefa`, só a pedido do usuário); vale como movimento seu e entra no histórico como "movida pelo agente a pedido"; ao Concluído, os agentes da tarefa saem depois da frase da reunião, como quando você conclui; coluna inválida ou tarefa de outro projeto: 400 |
| `GET /v1/agente/tarefas` | `{projeto, tarefas: [{id, titulo, coluna, branch, sua}]}`: as tarefas do projeto do token (`listar_tarefas`) |
| `POST /v1/agente/tarefas` | `{titulo, descricao?, coluna?, branch?, projeto?}`: cria a tarefa no projeto do token, ou em outro do perfil por `projeto` (nome, ou `workspace/nome`, sem diferença de maiúsculas; nome que não existe volta 400 com a lista), na pasta do projeto (`criar_tarefa`, só a pedido do usuário); a descrição vai para a daily de hoje da tarefa nova, que é o que a aba Descrição mostra; devolve `{id, titulo, coluna, projeto, workspace}` |
| `GET /v1/agente/projetos` | `{projetos: [{workspace, nome, pasta, git, seu}]}`: os projetos do perfil, na ordem da barra lateral (`listar_projetos`) |
| `POST /v1/agente/transferir` | `{tarefa, projeto}`: leva outra tarefa do projeto do token (nunca a própria: ele roda nela) para o projeto de nome `projeto`, pelas mesmas regras de `PUT /v1/tarefas/{id}/projeto` (`transferir_tarefa`, só a pedido do usuário); devolve `{tarefa, titulo, projeto, workspace, branch}` |
| `POST /v1/agente/pedidos/{id}/concluir` | `{resumo?}`: só um pedido da tarefa do token; o resumo, se houver, complementa a nota |
| `GET /v1/agente/lousa` | A lousa da tarefa do token: cada item com id, tipo, posição, tamanho, cor, título, texto, pontas e autor |
| `GET /v1/agente/montagem` | `?reuniao=&periodo=`: `{quadros}`, o quadro da reunião da tarefa do token (tópico, frase, cartões, origem, reunião, período); sem reunião, o da daily de hoje e o da sprint atual |
| `POST /v1/agente/montagem` | `{reuniao?, periodo?}`: refaz agora a montagem simples da reunião pedida (sem ela, das duas de agora), troque o que trocar, e responde `{quadros, montando}`; o montador com IA roda em seguida se o perfil o quer (decisões 0027 e 0028) |
| `PUT /v1/agente/montagem` | `{reuniao?, periodo?, topico?, frase?, cartoes}`: o quadro de uma reunião (sem ela, a daily de hoje) escrito pelo agente, com as mesmas regras do `PUT /v1/tarefas/{id}/montagem`; fica com origem `agente`, que o núcleo não troca sozinho |
| `GET /v1/agente/bancos` | As conexões do perfil com "Agentes podem consultar": `{conexoes: [{id, nome, tipo, banco, sem_pedir, escrita}]}`, sem host nem usuário |
| `POST /v1/agente/bancos/{id}/consultas` | `{sql, banco?, limite? (até 200)}`: só leitura, salvo na conexão com `agentes_escrita` (que exige `escrita`), onde entram INSERT, UPDATE e DELETE com WHERE (sem WHERE e DDL: 400); sem as funções que leem arquivos do servidor ou derrubam sessões. Cria o pedido, segura o agente em `aguardando · aprovar consulta` e espera a sua resposta por até 5 min (sem resposta, conta como recusa); na conexão com `agentes_livre`, não pede: roda na hora e avisa a tela com `resolvida` e `sem_pedir: true`. Aprovada: `{texto, linhas, mais}`, com até 64 KB em colunas separadas por `\|`; recusada, expirada ou cancelada: 409 `{erro, resultado}` |
| `GET` / `PUT` / `PATCH /v1/agente/plano` | Ler o plano que está na tela (`{texto, cortado}`), mostrar um (`{texto}` ou `{caminho}` de um arquivo da pasta) e trocar um trecho (`{de, para}`, que tem de aparecer uma vez só) |
| `GET /v1/agente/subagentes` e `/v1/agente/subagentes/{sub}` | `?agente=`: o mesmo das rotas da tela, para o agente do token ou outro do mesmo projeto (`listar_subagentes` e `ler_subagente`, que recebe também `max`) |
| `POST /v1/agente/uso` | `{contexto?: {usado, tamanho, porcentagem}, cinco_horas?: {porcentagem, volta}, semana?: {porcentagem, volta}}` (`volta` em segundos Unix): o que a statusLine leu; até 4 KB, guardado só em memória, 204. Vale só para um agente rodando |
| `POST /v1/agente/lousa/elementos` | `{elementos: [...]}`: até 50 itens (nota, texto, código, ligação e imagem de um anexo da própria tarefa), com `ref` local para as ligações; sem `x`/`y`, o núcleo põe numa grade à direita do que existe, e sem tamanho estima pelo texto. Só acrescenta; grava `lousa.agente` |
| `GET /v1/agente/comandos` | O Play de todos os projetos do workspace da tarefa: id, projeto, nome, comando, pasta, os nomes das variáveis (sem os valores), `proposta` e `rodando` |
| `POST /v1/agente/comandos` | `{nome, comando, pasta?, ambiente?: [{nome, valor}], projeto?}`: propõe uma configuração de execução no projeto da tarefa ou em outro do mesmo workspace (pelo nome); nasce com `proposta` e só roda depois que a tela aceita. Comando ou valor com cara de segredo é recusado |

Erros voltam como `{"erro": "mensagem"}` em português, com 400 (pedido inválido), 404 ou 409 (nome repetido); a tela mostra a mensagem como veio.

### Eventos

O WebSocket `GET /v1/perfis/{id}/eventos` usa o mesmo token e recusa `Origin` de outro site. A tela não manda nada por ele: o que chegar é descartado. A abelha fixa, um programa à parte com o mesmo token, se liga com `?quem=abelha`: recebe o mesmo, mas não conta como janela aberta no `/abrir`. Cada mensagem é um JSON com `tipo` e `seq`, e as que vêm do histórico trazem também `evento` (o id gravado):

| Tipo | Campos |
| --- | --- |
| `ola` | `seq` atual, `nucleo` (versão) e `aviso` se o histórico foi alterado por fora |
| `recarregar` | A tela ficou para trás e perdeu mensagens: deve pedir o retrato de novo |
| `projeto.criado` / `projeto.removido` | `projeto` (o objeto) / `projeto_id` |
| `tarefa.criada` / `tarefa.atualizada` | `tarefa` (o objeto inteiro) e `origem` (`voce` ou `automatico`) |
| `tarefa.removida` | `tarefa_id`, `projeto_id` |
| `agente.criado` / `agente.removido` | `agente` / `agente_id`, `tarefa_id` |
| `agente.iniciou` | `agente_id`, `tarefa_id`, `desde`, `desde_hora` |
| `agente.estado` | `agente_id`, `tarefa_id`, `estado` (`trabalhando`, `aguardando`, `ocioso`), `motivo` (`pede aprovação`, `esperando resposta` ou `aprovar consulta`), `desde`, `desde_hora` |
| `agente.uso` | `agente_id`, `tarefa_id`, `contexto?` (`usado`, `tamanho`, `porcentagem`), `cinco_horas?` e `semana?` (`porcentagem`, `volta`, `volta_texto`, "volta às 14:30"); só quando muda. Os limites são da conta do perfil; sem `contexto`, o agente ainda não tem |
| `tarefa.frase` | `tarefa_id`, `escrevendo`: o núcleo pediu ao agente a frase da reunião (`true`) ou parou de esperar (`false`); fora da corrente, como o estado dos agentes |
| `agente.terminou` | `agente_id`, `tarefa_id`, `fim` (`codigo`, `erro`, `motivo`, `em` (momento completo, RFC 3339), `data` (dia local, `AAAA-MM-DD`), `hora`, `texto`) |
| `anexo.adicionado` / `anexo.removido` | `anexo_id`, `tarefa_id` (e `agente_id`, se veio de um agente) |
| `nota.atualizada` | `tarefa_id`, `nota_tipo` (`daily` ou `sprint`), `periodo` (o texto da nota não vai no evento); `agente_id` e `modo` quando foi um agente |
| `pedido.criado` / `pedido.entregue` / `pedido.respondido` / `pedido.cancelado` / `pedido.falhou` | `pedido_id`, `tarefa_id`, `agente_id` e `pedido` (o objeto, lido na hora; no histórico só fica o tamanho do texto) |
| `navegador.aberto` / `navegador.fechado` / `navegador.captura` / `navegador.recusado` | `tarefa_id`, `agente_id` (0 é você), `descricao` (esquema, host e caminho, nunca a query) |
| `conexao.mudou` | `acao` (`criada`, `alterada`, `removida`) e `conexao_id`: a tela relê a lista de conexões |
| `banco.consulta` | `conexao_id`, `tarefa_id`, `agente_id`: houve consulta ou alteração (sem SQL nem resultado); a tela relê o histórico se estiver nele |
| `banco.aprovacao` | Fora da corrente (leva o SQL, que só vai para a tela): `acao: "pedida"` com `aprovacao` (`id, conexao_id, conexao, tipo, agente_id, tarefa_id, agente, tarefa, sql, banco, limite, criada_hora, expira, expira_hora, precisa_senha`) ou `acao: "resolvida"` com `aprovacao_id`, `resultado` (`aprovada`, `recusada`, `expirou`, `cancelada`), `linhas`, `ms`, `hora` e `erro` |
| `workspace.recolhido` | `workspace_id`, `recolhido`: o workspace foi recolhido ou aberto na barra lateral |
| `perfil.mascote` | `perfil_id`, `modelo`, `nome`: a abelha do perfil mudou; a tela e a abelha fixa redesenham |
| `perfil.abelha_fixa` | `perfil_id`, `ligada`: desligada, o programa da abelha fixa sai ([decisão 0013](decisoes/0013-abelha-fixa-em-programa-a-parte.md)) |
| `tela.abrir` | `tarefa_id`, `agente_id` (0 é só a janela): fora da corrente; a janela aberta mostra a tarefa e vem para a frente |
| `perfil.tempo_agentes` | `perfil_id`, `mostrar`: a opção "Mostrar tempo dos agentes" mudou; as telas do perfil escondem na hora ou buscam de novo ([decisão 0010](decisoes/0010-tempo-dos-agentes-opcional.md)) |
| `montagem.mudou` | `tarefa_id`, `montagem` (o objeto): a montagem da tarefa para a reunião mudou (a simples ou a com IA); a página busca o deck de novo e a apresentação se atualiza no mesmo slide. Fora da corrente |
| `montagem.montando` | `tarefa_id`, `montando`: o montador com IA começou ou terminou a tarefa. Fora da corrente |
| `pauta.mudou` · `daily.apresentada` | `tarefa_id` (no visto), `reuniao` (daily ou sprint), `chave`, `apresentada`, `dia`: a ordem ou um visto da pauta mudou, ou a daily do dia foi apresentada; a página busca o deck de novo. Na corrente |
| `perfil.montador` | `perfil_id`, `ligado`: a opção "Montar a reunião com IA" mudou |
| `lousa.mudou` | `lousa_id`, `dono` (`workspace_id`, `tarefa_id`, `dia` com `perfil_id`, ou `sprint_id`), `elementos` (os itens inteiros, com o texto) e `removidos`; com `agente_id` e `evento` quando foi o agente (o evento `lousa.agente` no histórico não tem texto). Mudanças da tela não ficam no histórico ([decisão 0008](decisoes/0008-lousa-fora-da-corrente.md)) |

Aplicar a mesma mensagem duas vezes não muda nada (cria ou atualiza pelo id). Para não perder nada: a tela abre o WebSocket, pede o `/quadro` (que traz o `seq` já incluído nele) e aplica só as mensagens com `seq` maior. Quem publica nunca espera: cada tela tem uma fila de 256 mensagens e, se ela encher, recebe um único `recarregar`. Tipos desconhecidos são ignorados pela tela.

### Terminais

O terminal de um agente nasce no tamanho que a tela informa ao criar ou iniciar o agente (`cols` e `rows` no corpo; sem eles, no último tamanho que uma tela informou pelo WebSocket, para um agente aberto pela abelha fixa não nascer numa largura que embaralhe na Colmeia), e a tela repete o tamanho ao conectar e sempre que o terminal ganha o foco (`?cols=&rows=`), antes do histórico: um programa como o Claude Code desenha logo ao abrir, e um desenho feito em outra largura fica embaralhado. Só o terminal em foco muda o tamanho; as miniaturas mostram a mesma grade com letra menor.

O Ctrl+Z (0x1a) é descartado da digitação (o programa se suspenderia e não há shell para trazê-lo de volta). Mensagens de controle da tela para o núcleo no WebSocket (JSON): `{"cols":120,"rows":40}` redimensiona, `{"ack":65536}` confirma o que foi desenhado e `{"intervalo":250}` muda o ritmo de envio em milissegundos. Do núcleo para a tela, `{"fim":true}` avisa que o programa do terminal terminou.

## Agentes

O núcleo é dono dos terminais: fechar a tela não encerra os agentes, e a tela, ao abrir, se liga de novo aos que estão rodando. Cada agente roda a ferramenta (ou o shell do usuário) num pseudo-terminal próprio, na pasta da tarefa, em sessão e grupo de processos próprios. Ao encerrar, o grupo recebe SIGHUP, como ao fechar uma janela de terminal, e só é forçado se não terminar em 3 segundos; assim o Claude Code salva a conversa.

### Estado do agente

O núcleo acompanha a saída de cada terminal sem varredura periódica: cada leitura grava só o momento, e um único timer por agente decide quando dispara.

| Estado | Quando |
| --- | --- |
| `trabalhando` | Saída nova no terminal (que não seja o eco da digitação ou o redesenho até 500 ms depois de um redimensionamento) |
| `aguardando` · `pede aprovação` | 5 s sem saída e o que a ferramenta escreveu depois da sua última digitação termina com um pedido de aprovação conhecido |
| `aguardando` · `esperando resposta` | 5 s sem saída numa ferramenta de IA, ou um BEL fora de OSC num terminal comum |
| `ocioso` | Terminal comum 60 s sem saída |
| `aguardando` · `aprovar consulta` | Um pedido de consulta ao banco do agente espera a sua aprovação. O núcleo segura o estado (`Segurar`/`Soltar`): a saída do spinner e o silêncio não mudam nada até você responder |

O fim do processo vira `agente.terminou` com o motivo: `terminou` (código 0 ou 130, ou terminal comum), `interrompido` (sinal que não veio da Colmeia), `erro` (outro código numa ferramenta de IA), `removido` ou `nucleo_encerrado`.

**Coluna automática.** Um agente de IA que começa numa tarefa do Backlog põe a tarefa em "Agente trabalhando" (um terminal comum não). Quando a Colmeia fecha um terminal, o estado do agente fica congelado até o fim ser gravado. Quando um agente passa a esperar você, a tarefa vai de "Agente trabalhando" para "Aguardando você"; quando ele volta a trabalhar (e ninguém mais da tarefa espera), ela volta, desde que a última mudança tenha sido do núcleo (`tarefas.coluna_auto`). Uma mudança sua zera a marca e o núcleo nunca a desfaz. Quando um agente termina bem (sem erro e sem ser parado pela Colmeia) e nenhum agente de IA da tarefa roda nem terminou mal, a tarefa vai de "Agente trabalhando" (ou de um "Aguardando você" posto pelo núcleo) para Revisão; em Revisão, um agente com papel `revisor` que termina bem a leva para Concluído. Sem revisor, ela fica em Revisão. Backlog, Concluído e um Aguardando seu não andam sozinhos. Parar um agente pela tela não move nada: a tela pergunta se move a tarefa ou a exclui.

**Frase da reunião.** Quando a tarefa entra em Revisão ou Concluído (sozinha ou por você) e a nota da daily de hoje dela está vazia, o núcleo põe na fila do Claude Code que roda na tarefa um pedido da daily pedindo a nota no formato da reunião (`internal/formato`: a primeira linha diz o que mudou para quem usa, um item por mudança quando houve mais de uma, o que falta por último, sem nomes de arquivo, função, commit, tabela ou SQL, até 600 caracteres, imagem só quando há uma tela para mostrar; o mesmo texto vai na descrição de `complementar_nota` e nas instruções do servidor MCP) (o mesmo caminho dos pedidos: entra no terminal quando ele espera você, e ele responde pela nota). Respondido o pedido, a frase vai também para a nota da sprint atual, se ela estiver vazia. Sem Claude Code rodando, ou sem resposta em 3 minutos (o pedido é cancelado ou falha), entra uma frase montada com o título e a sua última mensagem a um agente da tarefa (sem ela, se parecer ter um segredo). A frase só é gravada numa nota que ainda não existe, conferida na própria gravação: o que você escreveu nunca é trocado. As instruções do servidor MCP já pedem ao agente essa frase ao terminar o trabalho; se a última gravação da daily de hoje veio de um agente, o pedido não sai e a frase só é copiada para a sprint (vazia).

### Pedidos ao agente

Pela apresentação (o "Pedir ao agente" do slide), você pede algo a mais ao agente de uma tarefa. O núcleo escolhe quem recebe: um Claude Code ativo da tarefa (de preferência um que espera você), senão um parado (iniciado de novo, retomando a conversa), senão um novo, retomando a última conversa da pasta. O pedido fica na fila e entra no terminal por evento, quando o agente passa a `aguardando · esperando resposta` (ou já está assim na criação), nunca durante um `pede aprovação` e nunca com digitação sua nos últimos 5 s. Entra como colagem, com o número do pedido e a instrução de responder pelas ferramentas da Colmeia em até 5 linhas. Um pedido entregue que fica sem resposta continua `entregue` (a tela mostra "parou sem responder"); vira `falhou` só quando o agente termina ou é removido.

### Ferramentas da Colmeia (MCP)

Cada agente do Claude Code que a Colmeia abre ganha um token próprio (32 bytes aleatórios, guardado só em memória pelo sha256) e um `--mcp-config` com o servidor `colmeia`: o próprio `colmeia-nucleo mcp --socket … --token-arquivo …`, por stdio. O token fica num arquivo `0600` em `<canal>/agentes/` (tmpfs), nunca em argumento ou variável de ambiente, e é revogado quando o agente termina, é removido ou o núcleo encerra. A Colmeia passa também `--allowedTools mcp__colmeia`: tudo nelas já está confinado à tarefa. Os outros servidores MCP do usuário continuam valendo (sem `--strict-mcp-config`). Agentes que já rodavam antes desta versão ganham o MCP quando forem iniciados de novo.

Ferramentas: `ler_tarefa`, `ler_nota`, `complementar_nota`, `escrever_nota`, `mover_tarefa`, `criar_tarefa` (com `projeto`, cria em outro quadro do perfil), `listar_projetos`, `transferir_tarefa` (outra tarefa do projeto dele para outro projeto; a própria não, ele roda nela), `listar_tarefas`, `anexar_imagem`, `publicar_pagina` (um HTML que o agente gerou, pelo texto ou por um arquivo da pasta, guardado em `paginas/<perfil>/<sha256>.html` fora do repositório; a aba Arquivos mostra em Páginas, desenhado pelo Chrome sem janela com a rede liberada e `file:`/localhost bloqueados, e "Levar para a daily" vira um anexo-imagem com o título de legenda), `mostrar_plano`, `ler_plano` e `atualizar_plano` (o plano na visualização de leitura; veja abaixo), `listar_subagentes` e `ler_subagente` (os agentes que o Claude Code abriu na conversa; veja abaixo), `abrir_navegador`, `capturar_navegador`, `concluir_pedido`, `ler_lousa`, `acrescentar_a_lousa`, `apagar_da_lousa`, `ler_quadro_da_reuniao`, `montar_quadro_da_reuniao` (refaz da nota agora e responde o quadro) e `escrever_quadro_da_reuniao` (as seções do jeito do agente, origem `agente`), `ler_conhecimento`, `anotar_conhecimento` (grava como sugestão), `listar_plays` e `propor_play` (o Play do workspace; a proposta só roda depois de aceita na tela), `listar_bancos` e `consultar_banco`. As notas aprovadas da base de conhecimento do workspace e do projeto vão ao Claude Code ao começar por `--append-system-prompt-file`, num arquivo 0600 ao lado do token, até 8.000 caracteres; sem notas, o argumento não vai. Os argumentos são estritos (campo desconhecido é erro) e cada linha tem até 1 MB. Cada chamada roda na sua goroutine, com o próprio prazo (60 s; 6 min em `consultar_banco`, que espera a sua aprovação), e `notifications/cancelled` cancela a chamada (o pedido de consulta some da tela). A configuração MCP passa `"timeout": 420000` ao Claude Code para ele esperar a aprovação.

**O plano.** `mostrar_plano` grava o markdown (ou uma cópia de um `.md` da pasta) na tabela `planos`, um por agente, até 256 KB, fora dos eventos; ele some com o agente. `atualizar_plano` troca um trecho que apareça uma vez só. `GET /v1/agentes/{id}/plano` devolve o mais novo entre esse e o que o Claude Code escreveu na conversa. O aviso `agente.plano` faz a tela pedir o texto na hora; com `abrir`, e só o terminal à vista, ela passa para Dividida sem tirar o teclado do terminal. O campo `vez` faz o mesmo para o plano do modo de planejamento: anda quando a conversa apresenta um plano. O `--settings` da sessão desliga o `cc-plugin-plan@builtin`, o painel que abriria o plano dentro do terminal.

**Os subagentes.** O Claude Code guarda cada um em `<conversa>/subagents/agent-<id>.jsonl`, com o tipo e a descrição em `agent-<id>.meta.json` (formato visto na 2.1.357, não documentado por inteiro). O núcleo lê só esses nomes, sem seguir link, e continua de onde a leitura anterior parou. O estado sai da última fala: uma resposta com o motivo da parada é fim, um erro da API é erro, uma interrupção é parada, e o resto está rodando, se o programa do agente estiver aberto desde antes dela. O tempo sem novidade é o da última fala, e não prova que travou: um comando pode demorar. O arquivo cresce sem aviso, então o painel aberto com alguém rodando pede a lista a cada 2 s, como a tela Conversas; fechado, só quando o agente muda.

O Claude Code corta as instruções do servidor e a descrição de cada ferramenta em 4.096 letras; um teste garante que cabem.

### Lousa

O quadro livre de cada workspace e de cada tarefa. A tela desenha só o que aparece, com o layout dos textos em cache por item e zoom; abaixo de 6 px na tela, o texto vira barra. O zoom anda em níveis fixos (10% a 400%). As mudanças vão ao núcleo em lotes, um por vez: mover, redimensionar e cor ao soltar o mouse; o texto 800 ms depois da última tecla, com um único pedido de redesenho. Trocar de tela grava na hora e fechar a janela grava esperando a resposta. Itens criados têm um id negativo até o núcleo responder. O desfazer fica na tela, um comando por gesto (um arrasto, uma sessão de edição). A lousa da tarefa cobre o corpo do terminal em foco, sem mudar o tamanho dele; enquanto isso, o terminal não é desenhado nem recebe o teclado e cai para o ritmo de fundo. No slide da daily, a lousa da tarefa aparece só leitura, ajustada para caber, e o clique abre o palco (tela cheia, de cartão em cartão, na ordem de leitura).

### Navegador da tarefa

Um Chrome ou Chromium por perfil (`COLMEIA_NAVEGADOR`, ou o primeiro de `chromium`, `chromium-browser`, `google-chrome-stable`, `google-chrome` no PATH), com a pasta de perfil `<dados>/navegador/<perfil>/` (0700), nunca a do usuário, e controle só por `--remote-debugging-pipe` (descritores 3 e 4, mensagens separadas por `\0`): nenhuma porta. O balão "Não é possível atualizar o Chrome" fica escondido nesse perfil (`--simulate-outdated-no-au` com uma data distante), porque cobria a página ao lado do agente. Cada tarefa tem a sua janela, posicionada ao lado da Colmeia (ou na metade direita do monitor); no Wayland o compositor pode ignorar a posição. Endereços aceitos: http, https e `file://` de dentro da pasta da tarefa, menos os arquivos sensíveis (os mesmos que a gaveta esconde: `.env*`, `*.pem`, `*.key`, `id_rsa*`…) e o `.git`. A conferência não vale só para o endereço aberto: todo `file://` que a página pede depois (redirecionamento, iframe, imagem, script) passa pela mesma regra pelo domínio `Fetch` do protocolo, e a captura confere o endereço atual da página antes de tirar o print; se a página saiu da pasta, a captura é recusada e vira `navegador.recusado` na linha do tempo. Enquanto a tela mostra algo que pode estar compartilhado (a apresentação, a Daily ou a Sprint), a janela que o agente abre fica fora da área visível (a captura continua funcionando) e vem para o lado quando você clica em "Navegador". Uma página aberta pode tentar instruir o agente (o mesmo risco do WebFetch); as ferramentas da Colmeia só agem dentro da tarefa.

Um agente do Claude Code sempre tem um id de conversa: o de uma conversa retomada ou um novo, passado com `--session-id`. Ao iniciar de novo, a conversa que já existe é aberta com `--resume`. As conversas ficam onde o Claude Code guarda: `<configuração>/projects/<pasta com tudo que não é letra ou número trocado por "-">/<id>.jsonl`; a Colmeia lê só o fim de cada arquivo para achar o título.

## Bancos de dados

O núcleo conecta como cliente aos bancos das conexões do perfil, por `database/sql`: pgx (PostgreSQL), go-sql-driver/mysql (MySQL e MariaDB), go-mssqldb (SQL Server, experimental: só testado por unidade) e o SQLite do modernc, já usado pela Colmeia. Nada escuta porta.

- **Configuração explícita.** O Postgres não deixa o ambiente do usuário entrar: o texto de conexão aceita só as chaves que a Colmeia monta, e depois de lido host, porta, banco, usuário, senha, TLS e parâmetros de sessão são fixados à mão (as `PG*`, o `~/.pgpass` e os certificados de cliente do ambiente não valem). O MySQL é montado por `mysql.Config`, sem DSN em texto, com `LOAD DATA LOCAL INFILE` desligado e sem várias instruções por chamada.
- **TLS:** Desligado, Preferir (tenta com TLS e cai para texto puro; o "Testar" diz qual usou), Exigir (cifra sem conferir o certificado) e Verificar (confere com a CA indicada ou as do sistema e o nome do servidor).
- **Pools** por (conexão, banco), com até 3 conexões, no máximo 4 bancos abertos por conexão; cada um fecha sozinho depois de 10 min sem uso (um timer rearmado a cada uso, sem varredura) e ao editar, remover, desconectar ou trocar a senha.
- **Uma instrução por vez.** O leitor léxico de cada dialeto (aspas, crase, colchetes, `$tag$`, comentários `--`, `#` e `/* */`, inclusive o `/*!…*/` executável do MySQL) divide o texto, acha a instrução sob o cursor e classifica: lê quem começa por `SELECT`, `WITH`, `SHOW`, `DESCRIBE`, `EXPLAIN` (sem `ANALYZE`), `VALUES`, `TABLE` ou um `PRAGMA` só de leitura e não tem, fora de texto, nenhuma palavra que altera (`INSERT`, `UPDATE`, `DELETE`, `INTO`, `SET`, `FOR UPDATE/SHARE`, `CALL`, `EXEC`…); o resto altera. Na dúvida, altera: o erro só faz aparecer uma confirmação a mais. A tela tem o mesmo leitor só para escolher o trecho e colorir.
- **Leitura** roda numa transação só de leitura sempre desfeita no fim: `BEGIN READ ONLY` com `statement_timeout` no Postgres (e `default_transaction_read_only` na sessão de uma conexão sem escrita), `START TRANSACTION READ ONLY` com `max_execution_time` no MySQL, `BEGIN TRAN … ROLLBACK` no SQL Server e o arquivo aberto com `mode=ro` e `query_only` no SQLite. **Alteração** exige escrita ligada na conexão e a sua confirmação, e roda como instrução avulsa (assim `CREATE DATABASE` e `VACUUM` também rodam).
- **Cancelar** cancela o contexto: o pgx manda o CancelRequest, o go-mssqldb o pacote de atenção e o SQLite interrompe; no MySQL, o núcleo roda `KILL QUERY` por outra conexão do pool, senão o servidor continuaria executando. O tempo-limite vale para cada página.
- **Resultado** em páginas de até 5.000 linhas e 8 MB, cada célula como texto (até 4 KB) ou null; uma linha lida a mais diz se há mais sem errar no fim exato. A execução fica aberta para "carregar mais" até 2 min parada, uma por conexão.
- **Erros** passam por um redator que troca a senha (se aparecer) por `***`; a tela recebe a frase simples ("Usuário ou senha recusados.", "Não achou o servidor host:porta.") e o detalhe do driver, e a posição do erro de SQL quando o servidor dá.

**Senhas.** Ficam no chaveiro do sistema (Secret Service pelo D-Bus, serviço `Colmeia` ou `COLMEIA_CHAVEIRO_SERVICO`, conta `conexao:<uuid aleatório>`), com prazo de 30 s por chamada, porque o desbloqueio pode abrir uma janela e esperar. Sem chaveiro (ou com `COLMEIA_CHAVEIRO=memoria`), só na memória do núcleo, até ele encerrar. A coluna `senha` da conexão diz só onde ela está; remover a conexão apaga a entrada do chaveiro.

**Consultas dos agentes.** O pedido fica em memória no núcleo (não na corrente, porque leva o SQL), aparece na tela pelo aviso `banco.aprovacao` (e no `/quadro`, para a tela que reconecta) e segura o agente em `aguardando · aprovar consulta`, que move o cartão para "Aguardando você". Aprovado, roda em leitura (30 s, até 200 linhas, resposta até 64 KB) mesmo que a conexão tenha escrita ligada. Sem aprovação automática nem escrita pelo agente. Veja a [decisão 0009](decisoes/0009-bancos-chaveiro-e-somente-leitura.md).

## Dados

SQLite em `~/.local/share/colmeia/colmeia.db` (modo WAL, diretório 0700). Tabelas de estado (perfis, contas, workspaces, projetos, tarefas, agentes, anexos) e uma tabela `eventos` só de acréscimo: cada mudança grava um evento com o hash do anterior, e o núcleo confere a corrente ao iniciar.

```sql
eventos (id, momento, tipo, dados, hash_anterior, hash,
         perfil_id, projeto_id, tarefa_id, agente_id)   -- colunas derivadas, fora do hash
anexos  (id, perfil_id, tarefa_id, sha256, largura, altura, bytes,
         origem, legenda, criado_em, removido,
         tipo, formato, nome, na_lousa)                -- imagem ou vídeo; png, mp4, webm, mkv, mov
mensagens (id, agente_id, texto, enviada_em)           -- histórico da caixa de mensagem, até 200 por agente
notas   (tarefa_id, tipo, periodo, texto, atualizada_em)   -- daily ou sprint, por período
sprints (id, perfil_id, inicio, fim, criada_em)            -- períodos fixos da sprint
titulos_sprint (sprint_id, tarefa_id, titulo)              -- o título da tarefa numa sprint
assuntos_sprint (id, sprint_id, nome, posicao,
                 texto, texto_origem, texto_tarefas)       -- os assuntos de uma sprint e a fala de cada um
tarefas_assunto (sprint_id, tarefa_id, assunto_id)         -- o assunto da tarefa na sprint
fora_da_sprint  (sprint_id, tarefa_id)                     -- tarefas tiradas de uma sprint
fora_da_daily (tarefa_id, dia)   -- tarefas tiradas da daily de um dia
comandos (id, projeto_id, nome, comando, pasta, ambiente,
          origem, criado_em,    -- configurações de execução (Play); nome único no projeto
          proposta, proposta_por, proposta_tarefa) -- origem 'agente': proposta até você aceitar (versão 14)
pedidos (id, tarefa_id, agente_id, tipo, periodo, texto,
         estado, motivo, criado_em, entregue_em, respondido_em)  -- fila, entregue, respondido, cancelado, falhou
lousas  (id, perfil_id, workspace_id, tarefa_id, dia, sprint_id, criada_em)
         -- um dono só (CHECK): workspace, tarefa, a daily de um dia do perfil ou uma sprint (versão 15)
lousa_elementos (id, lousa_id, tipo, x, y, largura, altura, z, cor, titulo, texto,
         anexo_id, tarefa_ref, de_id, para_id, autor, agente_id, montagem_de, versao, atualizado_em)
         -- nota, texto, codigo, imagem, video, tarefa, ligacao; em unidades do quadro;
         -- autor voce, agente ou montador (montagem_de é a tarefa da peça montada)
montagens (tarefa_id, topico, frase, cartoes, origem, base, montada_em)
         -- o que a reunião mostra da tarefa; cartoes em JSON; origem simples ou montador
conexoes_banco (id, perfil_id, pasta, nome, tipo, host, porta, usuario, banco, arquivo,
         ssl, ssl_ca, escrita, agentes, chave_segredo, senha, criada_em, atualizada_em)
         -- senha diz onde ela está: chaveiro, memoria ou nenhuma (nunca a senha)
consultas_banco (id, conexao_id, sql, banco, origem, agente_id, momento,
         duracao_ms, linhas, erro, altera, resultado)   -- até 500 por conexão, apagável
```

O hash cobre `anterior|momento|tipo|dados`. Os dados de cada evento começam com `"_escopo":{perfil, projeto, tarefa, agente}`, coberto pelo hash; as colunas derivadas repetem esse escopo para a linha do tempo de um perfil não ler o histórico inteiro, e a verificação confere que batem. Os eventos gravados antes delas foram ligados aos perfis uma única vez (`PRAGMA user_version = 2`), seguindo o próprio histórico: é a única exceção ao "só acréscimo", mexe só nas colunas derivadas e o que não dá para ligar fica sem perfil. As mudanças de tarefa guardam a tarefa inteira (com o título) e o nome do projeto: a linha do tempo não depende de a tarefa ainda existir.

Os anexos ficam em `anexos/<perfil>/<sha256>.<formato>` (`0600`, pasta `0700`); a linha da tabela sobrevive à tarefa, como o evento. A versão 3 do banco (`PRAGMA user_version = 3`) refez a tabela `anexos` numa transação, com as chaves estrangeiras desligadas só durante a troca e conferidas antes do commit, para aceitar a origem `arquivo` e ganhar `tipo`, `formato` e `nome`; os ids e as linhas ficam iguais. As mensagens, as notas e os pedidos ficam fora da corrente de eventos, em tabelas que podem ser apagadas ([decisão 0006](decisoes/0006-apresentacao-e-historico.md)); a nota grava só um evento com o tamanho do texto. A lousa também fica fora ([decisão 0008](decisoes/0008-lousa-fora-da-corrente.md)): até 2.000 itens por lousa, texto de até 8.000 caracteres (título e rótulo até 120), sem caracteres de controle nem nada que pareça senha ou chave; apagar um item leva as ligações dele, e o cartão de uma tarefa apagada fica sem a tarefa ("Tarefa removida"). A versão 4 do banco (`PRAGMA user_version = 4`) criou as tabelas da lousa e a coluna `anexos.na_lousa`. A versão 5 criou `conexoes_banco` e `consultas_banco`; a 6, `fora_da_daily`; a 7, `comandos`; a 8, `sprints`, `titulos_sprint`, `assuntos_sprint` e `tarefas_assunto`; a 9 liberou o tema fosco; a 10 criou `conhecimento` (e `conhecimento_arquivos`, que entrou depois sem mudar a versão) e as colunas `icone`, `icone_versao` e `conhecimento_auto` de `workspaces`; a 15 refez `lousas` e `lousa_elementos` numa transação, como a 9 e a 14, para a lousa da reunião (donos `dia` e `sprint_id`, autor `montador` e `montagem_de`) e criou `montagens` (tabela do esquema) e a coluna `perfis.montador`. O histórico de consultas fica fora da corrente (texto até 20.000 caracteres; o SQL que parece levar uma senha, como `CREATE USER … PASSWORD '…'`, roda mas não fica guardado); na corrente vão só `banco.conexao` (`{acao, conexao_id, nome, tipo}`), `banco.consulta` (`{conexao_id, conexao, tipo, verbo, linhas, ms, erro, origem}` e, de um agente, `resultado`) e `banco.alteracao` (`{…, linhas_afetadas}`), sem SQL nem resultado. A conta separada de uma ferramenta num perfil fica em `perfis/<id>/contas/<ferramenta>/`, apontada pela variável da própria ferramenta (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`). As cópias isoladas ficam em `copias/<tarefa>-<branch>/`. Colunas novas entram por migração ao abrir o banco, sem perder o que já está gravado.

O núcleo escreve o que registra no stderr e também em `nucleo.log` na mesma pasta (`0600`; passando de 2 MB o anterior vira `nucleo.log.1`), porque aberto pela tela o stderr dele não vai a lugar nenhum. Entram ali os avisos de sempre e cada pedido `/v1` que passou de 3 segundos (método, caminho e duração), fora os que ficam abertos de propósito: terminais, eventos e as esperas do agente. A abelha fixa guarda ao lado a posição (`abelha-N.posicao`), o tamanho da conversa (`abelha-N.tamanho`) e a escala da letra dela (`abelha-N.letra`).

### Pauta da reunião

A ordem em que as tarefas são faladas e quais já foram apresentadas ficam na `pauta` (perfil, tipo daily ou sprint, a chave do período das notas, tarefa, ordem e apresentada_em): o deck sai do núcleo já nessa ordem (`Deck.CompletarPauta`: dentro de cada seção, as tarefas com ordem primeiro, as outras depois como vieram), com `apresentada` por slide. "Daily apresentada" guarda a hora em `daily_apresentada` e zera os vistos do dia; a partir dela (`Contexto.DesdeDaily`), a daily só traz a tarefa com atividade mais nova ou que ainda não concluiu, e o que já foi falado e concluiu sai ([decisão 0024](decisoes/0024-reuniao-como-leitor.md)). A tela mostra a pauta à esquerda e a tarefa à direita (`app/src/registro/leitor.rs`), na página e em tela cheia.

### Montagem da reunião

O que a reunião mostra de cada tarefa sai de uma montagem (`internal/montagem`): um tópico de duas a quatro palavras e uma frase para quem não é técnico, que fazem a tabela "tópico | frase" do slide do bloco, e de um a seis cartões (o resumo, uma mudança por cartão, o fluxo numerado num cartão só, as imagens com legenda, o que falta por último), que são a coluna da tarefa na lousa da reunião e o slide dela. A montagem simples sai do que a tarefa já tem (a nota da daily, no formato da reunião, os anexos de imagem dos últimos 14 dias, o que aconteceu), sem IA e sem gastar token, e nunca deixa a coluna vazia. O montador pede ao Claude Code, sem terminal e sem ferramentas (como a proposta da sprint, [decisão 0012](decisoes/0012-sprint-gerada-pelo-claude-code.md)), os mesmos campos escritos no estilo da reunião (`internal/formato`, o jeito que a pessoa escreve à mão: itens começando pelo substantivo, sintoma e causa de um erro, o que é novo com o nome técnico e a tecnologia, o fluxo numerado, o estado e o que falta por último), e a resposta é conferida campo a campo (JSON estrito, limites, imagens só da tarefa, nada com cara de senha). O estilo é o mesmo que vai ao agente da tarefa (a nota da daily) e à proposta da sprint.

A cada mudança da tarefa (nota, anexo, coluna, lousa do agente, o agente terminou a vez ou um pedido), o núcleo refaz a montagem simples em 1,5 s e, com o montador ligado no perfil, pede a montagem com IA depois de 3 minutos quietos, uma por vez, só se algo que entra na montagem mudou (a `base`). A simples não passa por cima de uma montagem com IA enquanto o montador está ligado (ela fica até a próxima montagem com IA); desligado, a simples volta a valer. Guardada em `montagens` (fora da corrente, como as notas), ela vai nos slides do deck e redesenha as lousas da daily de hoje e da sprint atual quando elas existem ([decisão 0023](decisoes/0023-montagem-da-reuniao.md)). A tarefa que ainda não tem montagem ganha a simples dentro do pedido que precisou dela (o deck, a lousa da reunião, `GET …/montagem`), uma de cada vez, e essa não avisa a tela: ela vai na própria resposta, e cada aviso faria a tela pedir a página de novo (na primeira abertura com 21 tarefas isso virou centenas de pedidos em fila).

A lousa da reunião é desenhada pelo núcleo (`montagem.Desenhar`): uma coluna de 480 por tarefa, na ordem do deck (projetos na ordem da lateral; na sprint fixa, os assuntos), com o cartão da tarefa no alto, os cartões ligados por setas para baixo e o último ligado ao cartão da tarefa seguinte, para o palco passar de uma tarefa à outra sozinho; acima de cada grupo, o nome da seção num texto solto. As peças levam `autor = montador` e `montagem_de`; redesenhar apaga só essas (e as ligações que apontavam para elas) e cria as novas num lote só. Uma peça do montador que você move ou edita vira sua (`autor = voce`) e fica onde está.

## Regras de desempenho

1. Tudo por evento, nada de varredura periódica.
2. A tela recebe só o que mudou.
3. Terminal só é desenhado quando está visível.
4. Só o terminal em foco é tempo real: cerca de 60 envios por segundo para ele, 4 para as miniaturas e 1 para quem aparece só no cartão.
5. Controle de fluxo: a tela confirma o que desenhou; acima de 1 MB sem confirmação, o núcleo para de ler o terminal.
6. Listas e quadro virtualizados.
7. Carregamento preguiçoso: integração só inicia quando a branch usa; miniaturas só quando aparecem, num cache limitado.
8. Nenhuma thread acorda por tempo: o terminal da tela dorme no `poll(2)` e os eventos numa leitura sem tempo limite; o estado dos agentes usa um timer por agente, só enquanto há o que decidir.

## Fases

1. **Fundação:** núcleo e canal, perfis, projetos, branches por worktree, terminais com agentes, eventos em tempo real, linha do tempo em SQLite, quadro por projeto, daily e sprint com modo apresentação, histórico de mensagens por agente, núcleo como servidor MCP para o Claude Code (pedidos pela daily, nota, anexos e navegador da tarefa), arquivos da tarefa, lousa do workspace e da tarefa, conexões de banco por perfil com consultas dos agentes aprovadas por você (Linux e Windows 10/11; no Windows, veja a [decisão 0011](decisoes/0011-windows-com-socket-unix.md)).
2. **Orquestração:** MCP para Codex, Gemini e OpenCode, aprovações em três opções e modo autônomo, receitas como skills, comunicação entre agentes com limite contra loops, notificações e mascote.
3. **Integrações:** servidores MCP de GitHub e Docker por branch, tarefa a partir de link, tela de provedores.
4. **Expansão:** servidores de terceiros, "entender projeto", busca e replay, custos, acesso remoto e celular.

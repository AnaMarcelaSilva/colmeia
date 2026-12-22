# Colmeia

**Um quadro de tarefas para os seus agentes de IA de código.**

Com um agente escrevendo testes, outro ajustando uma tela e outro investigando um bug, o difícil deixa de ser o código e passa a ser acompanhar todos eles: vários terminais abertos, contexto copiado de um lado para o outro e nenhuma pista de qual agente parou esperando você.

A Colmeia junta isso numa janela só. Cada projeto tem um quadro, cada tarefa tem os seus agentes, cada um no seu terminal, e uma abelha avisa quando é a sua vez. O que acontece ao longo do dia fica registrado e pronto para a daily e para a sprint.

- Funciona com **Claude Code**, **Codex**, **Gemini CLI** e **OpenCode**, na conta que você já tem em cada um.
- De graça e de código aberto, para **Linux** e **Windows**.
- Não abre porta de rede, e os seus dados ficam no seu computador.

![A Visão geral de um workspace: quem espera você, os agentes rodando, o quadro resumido em barras e a daily](docs/imagens/visao.webp)

## Instalação

Cada versão publicada tem os binários para Linux e Windows (x86_64) na página de releases, com o `SHA256SUMS` ao lado.

No Linux:

```bash
sha256sum -c SHA256SUMS
mkdir colmeia && tar -xzf colmeia-linux-x86_64.tar.gz -C colmeia
./colmeia/instalar.sh   # instala em ~/.local/bin, com atalho e ícone, sem sudo
```

No Windows 10 (1803 ou mais novo) ou 11, extraia o `colmeia-windows-x86_64.zip` e rode, no PowerShell, de dentro da pasta extraída:

```powershell
powershell -ExecutionPolicy Bypass -File .\instalar.ps1   # instala em %LOCALAPPDATA%\Programs\Colmeia, com atalho no menu Iniciar
```

Se preferir compilar, os passos estão em [Desenvolvimento](#desenvolvimento).

A Colmeia tem duas partes. A janela é apenas a interface. Quem cuida dos terminais é o núcleo, um processo em segundo plano que a janela inicia sozinha. Por isso, fechar a janela não interrompe os agentes, que continuam trabalhando (e consumindo a sua conta de IA). Se houver agente rodando, a Colmeia pergunta se é para fechar só a janela ou parar tudo. Para encerrar o núcleo de vez, use `colmeia-nucleo --encerrar`.

Os dados ficam em `~/.local/share/colmeia/` no Linux e em `%LOCALAPPDATA%\Colmeia\dados` no Windows, acessíveis apenas pelo seu usuário.

## Primeiros passos

1. **Crie um perfil.** Perfis separam contextos, como trabalho e estudo, cada um com os seus workspaces, projetos, bancos, contas de IA e tema. A Colmeia encontra as ferramentas de IA instaladas, e cada uma pode usar a conta do sistema ou uma conta só do perfil.
2. **Adicione um projeto.** Pode ser um repositório git ou qualquer pasta, que não é alterada. Os projetos ficam agrupados por workspace na barra lateral.
3. **Crie uma tarefa e chame um agente.** Em "+ Nova tarefa", abra a tarefa e clique em **+ Agente**. O terminal abre dentro da tarefa: dá para digitar direto nele ou usar a caixa de mensagem embaixo, que aceita imagens coladas e lembra das mensagens anteriores com a seta para cima.

Daí em diante o cartão anda sozinho pelo quadro, e a abelha avisa quando algum agente precisa de você.

## O que dá para fazer

### Visão geral e quadro

![O quadro de um projeto com as colunas Backlog, Agente trabalhando, Aguardando você, Revisão e Concluído](docs/imagens/quadro.webp)

A **Visão geral** do workspace mostra, num olhar, quem espera a sua resposta, o que está rodando, o quadro em barras e a daily. O logo da Colmeia leva à visão de todos os projetos juntos.

Cada projeto tem um **quadro** com as colunas Backlog, Agente trabalhando, Aguardando você, Revisão e Concluído. O cartão muda de coluna sozinho conforme o estado dos agentes e mostra a última linha de cada um; se você mover o cartão, ele fica onde você pôs. A etiqueta sai do começo da branch (funcionalidade, correção, docs), sem nada para configurar.

| Estado do agente | Como aparece |
| --- | --- |
| Trabalhando | ponto verde e a última linha do terminal |
| Pede aprovação | "Parece pedir aprovação · desde 14:32" |
| Sua vez | "Sua vez · desde 14:32" |
| Quer consultar o banco | um pedido esperando a sua aprovação |
| Parado | "Parado desde 14:10" |
| Terminou ou deu erro | "Terminou às 14:40", "Parou com erro (código 1) às 14:40" |

O "Sua vez" é uma estimativa feita pela saída do terminal, por isso a tela diz "parece" ([decisão 0005](docs/decisoes/0005-estado-do-agente-por-heuristica.md)). Ctrl+Shift+P leva direto ao próximo agente que espera você.

### A tarefa e os agentes

![Uma tarefa com três agentes: Claude Code, Codex e Gemini CLI, cada um no seu terminal, e a caixa de mensagem embaixo](docs/imagens/tarefa.webp)

Uma tarefa pode ter vários agentes, de ferramentas diferentes, lado a lado no mosaico. Numa tarefa de repositório git, cada agente pode trabalhar numa cópia isolada (um git worktree na branch da tarefa), para um não atrapalhar o outro. Se você começou uma conversa com o Claude Code fora da Colmeia, **Retomar conversa** continua de onde parou.

A tarefa abre em abas:

- **Terminal**: os agentes em fichas, com o contexto usado de cada um, e o mosaico a um clique. Nas respostas do Claude Code, o código e os textos citados aparecem destacados, com o ícone de copiar.
- **Arquivos**: a pasta da tarefa em modo somente leitura, com busca por nome e por texto e o que o agente mudou contra a branch base. Daí dá para enviar a branch e abrir o PR.
- **Lousa**, **Navegador e Play**, **Descrição** (o que o agente escreveu ao terminar) e **Linha do tempo**.

Todo Claude Code aberto pela Colmeia recebe ferramentas próprias via MCP, restritas à tarefa dele: lê e complementa a nota, anexa imagens, usa o navegador da tarefa, escreve na lousa e pede consultas ao banco. Codex, Gemini e OpenCode ainda não recebem essas ferramentas.

### Conversas

![A tela Conversas: as tarefas que esperam você em cima e a conversa do agente ao lado](docs/imagens/conversas.webp)

Todas as tarefas numa lista, as que esperam você em cima, com a conversa do agente ao lado: as frases dele e as suas, as ferramentas que ele usou e os pedidos de aprovação com os botões. **+ Nova conversa** abre um agente num projeto sem criar tarefa no quadro; se a conversa crescer, **Virar tarefa** a leva para lá.

### A abelha

![A abelha-robô da Colmeia nos cinco estados: dormindo, trabalhando, aguardando você, bugado e comemorando](docs/imagens/abelha.gif)

A abelha no pé da barra lateral resume o perfil: dorme, trabalha, espera você, dá erro ou comemora. Embaixo dela fica o uso do plano (contexto, 5 horas e semana), e o clique mostra o que está acontecendo, tarefa por tarefa. Em Ajustes dá para escolher entre cinco acabamentos (Colmeia, Clássica, Redonda, Favo e Zangão) e o nome dela.

![A abelha fixa na área de trabalho, com o resumo aberto por cima de outra janela](docs/imagens/abelha-fixa.webp)

**Fixar a abelha na área de trabalho** abre a abelha num programa à parte, pequeno e sempre por cima, que continua lá mesmo com a janela da Colmeia fechada. Quando um agente espera você, dá erro ou termina, sai um balão dela. O clique abre o resumo e, ali mesmo, a conversa com o agente ([decisão 0013](docs/decisoes/0013-abelha-fixa-em-programa-a-parte.md)). No Wayland ela fica por cima só onde o compositor deixa.

### Daily, sprint e apresentação

![A daily: a pauta por projeto à esquerda e a tarefa escolhida à direita, com a frase e o andamento](docs/imagens/daily.webp)

Ao terminar, o agente deixa a **nota** da tarefa: o que mudou, como testou e o que falta. A **daily** é a pauta da reunião, um bloco por projeto na ordem em que você fala, com a tarefa inteira ao lado. A **sprint** agrupa as tarefas por assunto, com datas fixas e títulos que você reescreve para quem não é técnico. **Gerar com IA** propõe títulos e assuntos e só muda algo se você aceitar.

O **modo apresentação** (F5) mostra a daily ou a sprint em tela cheia, com um slide por bloco e as fotos, vídeos e lousa de cada tarefa. Enquanto você apresenta, nenhum aviso aparece na tela. O **Histórico** guarda tudo o que foi concluído, dia a dia, com busca.

O tempo que cada agente trabalhou fica escondido por padrão e aparece só se você ligar "Mostrar tempo dos agentes" ([decisão 0010](docs/decisoes/0010-tempo-dos-agentes-opcional.md)).

### Lousa, conhecimento e rotinas

![A lousa do workspace: notas, uma tabela, cartões de tarefa ao vivo e as setas entre eles](docs/imagens/lousa.webp)

Cada workspace tem uma **lousa**, e cada tarefa também: um quadro livre para notas em markdown, código, tabelas, imagens e cartões de tarefa ao vivo, ligados por setas. O agente também escreve nela, e o que ele acrescenta aparece na hora. Com F5, a lousa vira apresentação seguindo as setas.

A **base de conhecimento** do workspace guarda notas que todo agente que começa ali recebe; os agentes podem sugerir notas, que só valem depois que você aprova. As **rotinas** são pedidos aos agentes que rodam sozinhos no horário marcado.

### Bancos de dados

![A tela de bancos: a árvore da conexão aberta até as tabelas, o console e a prévia de uma tabela](docs/imagens/bancos.webp)

Cada perfil guarda as suas conexões de PostgreSQL, MySQL/MariaDB, SQLite e SQL Server (experimental). A árvore vai da conexão até as colunas, e clicar num banco já o escolhe para o console. O console roda a instrução sob o cursor com Ctrl+Enter e sugere palavras do SQL e nomes de tabelas, tudo local e sem IA.

Toda conexão começa **somente leitura**. Para alterar dados é preciso ligar "Permitir alterações", e cada alteração pede confirmação com a instrução completa na tela. O agente pode pedir uma consulta de leitura: o pedido abre com a instrução travada, você pode rodar antes no seu console e só então aprova. As senhas ficam no chaveiro do sistema, nunca no banco da Colmeia nem nos logs ([decisão 0009](docs/decisoes/0009-bancos-chaveiro-e-somente-leitura.md)).

### Rodar o projeto (Play)

Como no IntelliJ, cada projeto tem configurações de execução: o comando, a pasta e as variáveis de ambiente. A Colmeia traz as configurações do IntelliJ e sugere as do `package.json`, do `Makefile`, do Cargo e do Go. A saída aparece num painel embaixo, com Parar e Rodar de novo. Shift+F10 roda e Ctrl+F2 para.

### Ditado por voz

Em Ajustes, **Ditado por voz** (desligado por padrão) baixa uma vez o Whisper, conferido pelo SHA-256, e põe um microfone na caixa de mensagem. A transcrição roda no seu computador, em português, sem internet e sem tokens, e o texto entra na caixa para você revisar antes de enviar. O áudio fica só na memória e nunca é gravado ([decisão 0014](docs/decisoes/0014-ditado-em-processo-a-parte.md)).

### Temas

![O quadro no tema claro](docs/imagens/tema-claro.webp)

Quatro temas: **Escuro** (o padrão), **Fosco**, **Claro** e **Leitura**. Em Aparência dá para escolher também a força do favo no fundo e deixar os cartões sólidos.

### Onde a Colmeia usa IA por conta própria

Além dos agentes que você abre, a Colmeia só usa IA quando você pede ou deixa ligado, sempre com a sua conta do Claude Code: a montagem da reunião de cada tarefa (desliga no "⋯" da daily), **Gerar com IA** na sprint e a **pergunta livre** à abelha, que é desligada por padrão ([decisão 0016](docs/decisoes/0016-pergunta-livre-com-ia.md)).

## Atalhos

Os atalhos próprios da Colmeia usam **Ctrl+Shift+letra** (mais o F11 e as setas com Alt, na tarefa) e não são repassados ao terminal.

| Atalho | Ação |
| --- | --- |
| Ctrl+Shift+P | Próximo agente que precisa de você |
| Ctrl+Shift+L / Ctrl+Shift+D | Histórico / Daily |
| Ctrl+Shift+K | Bancos de dados |
| Ctrl+Shift+S / Ctrl+Shift+B | Captura o terminal / o navegador da tarefa |
| Ctrl+Shift+E / Ctrl+Shift+Q | Arquivos / lousa da tarefa |
| Ctrl+Shift+M (segurar) | Com o ditado ligado, ouve enquanto você segura e põe o texto na caixa de mensagem |
| Ctrl+Shift+R | Na aba Terminal, com um plano do agente: o terminal, o plano ou a tela dividida |
| Ctrl+1 … Ctrl+6 | Abas da tarefa |
| Alt+↓ / Alt+↑ | Na tarefa, o próximo / o anterior terminal dela (com ou sem foco no terminal) |
| Alt+→ / Alt+← | A próxima / a anterior tarefa com agente, na ordem da barra lateral |
| F11 | Na aba Terminal, põe o terminal em tela cheia e sai dela; Alt+→ e Alt+← continuam passando entre as tarefas |
| Ctrl+P / Ctrl+Shift+F | Na aba Arquivos, busca pelo nome / pelo texto |
| Ctrl+Esc | Sai da tela cheia do terminal; fora dela, sai da tarefa e volta para onde você estava |
| Enter, Shift+Enter ou Ctrl+Enter, ↑ ↓ | Na caixa de mensagem, envia, quebra a linha e navega pelas mensagens anteriores |
| Ctrl+Enter, Esc | No console de banco, executa e cancela |
| F5 / Shift+F5 | Apresenta / retoma do último slide |
| Arrastar, dois ou três cliques, Ctrl+C | No terminal, seleciona o trecho, a palavra ou a linha e copia (sem seleção, o Ctrl+C interrompe o programa) |
| Clique, arrastar, Shift+setas, Shift+Home/End | Na caixa de texto do Claude Code, leva o cursor e seleciona; digitar, colar, Backspace, Delete e Ctrl+X trocam, apagam ou recortam o trecho, e Ctrl+Z desfaz |
| Ctrl+Shift+A | Seleciona todo o texto da caixa do Claude Code (o Ctrl+A dele continua indo para o começo da linha) |
| Shift+F10 / Ctrl+F2 | Roda / para a configuração de execução escolhida (Play) |

Na apresentação, as setas, PgUp/PgDn e Espaço passam os slides, N edita a nota, A adiciona foto ou vídeo, P pede ao agente, L alterna entre anexos e lousa, H esconde o slide e ? lista os demais atalhos.

## Por dentro

```
┌─────────────────────────────┐        ┌────────────────────────────┐
│ app/ (Rust + egui)          │        │ nucleo/ (Go)               │
│ a tela: só mostra e pede    │ ─────▶ │ estado, terminais, agentes │
│                             │  /v1   │ eventos e bancos           │
└─────────────────────────────┘        └────────────────────────────┘
        socket Unix (diretório 0700) + token
```

O núcleo, em Go, guarda tudo num SQLite com um histórico de eventos encadeado por hash, cuida dos terminais e valida cada pedido. A tela, em Rust com egui, só mostra e pede. As mudanças chegam por WebSocket, então a tela em repouso não faz consultas nem redesenhos desnecessários, e só o terminal em foco roda em tempo real. O mesmo núcleo serve as ferramentas MCP dos agentes e controla o navegador por pipe.

A Colmeia não abre nenhuma porta de rede. O núcleo escuta num socket Unix dentro de uma pasta acessível apenas ao seu usuário, com um token novo a cada início, e cada agente tem um token que só vale para a tarefa dele. Nada passa por shell, os dados têm permissão restrita ao usuário, e mensagens, notas e itens da lousa que parecem conter senha ou chave não são guardados.

Mais detalhes estão na [arquitetura](docs/arquitetura.md), as [decisões registradas](docs/decisoes/), as [dependências](docs/dependencias.md) e o [modelo de segurança](SECURITY.md).

## Desenvolvimento

Para compilar, são necessários Go 1.26+, Rust 1.88+ e as bibliotecas de sistema do `eframe` (no Ubuntu, `libxkbcommon-dev`, `libgtk-3-dev` e os drivers de vídeo). O `colmeia-voz` (o ditado) compila o whisper.cpp junto e pede também CMake, um compilador C++, o Clang (a libclang, para o bindgen) e, no Linux, `libasound2-dev` (no Ubuntu: `sudo apt install cmake g++ clang libasound2-dev`). No Windows, CMake e LLVM, que já vêm nas máquinas do GitHub Actions.

```bash
# Núcleo
go -C nucleo build -o ../bin/colmeia-nucleo ./cmd/colmeia-nucleo

# Tela (inicia o núcleo sozinha)
COLMEIA_NUCLEO=$PWD/bin/colmeia-nucleo cargo run --release -p colmeia

# Modo demonstração, com cargas de teste e cenários para a abelha
COLMEIA_DEMO=1 COLMEIA_NUCLEO=$PWD/bin/colmeia-nucleo cargo run --release -p colmeia

# Instalar o que foi compilado
./scripts/instalar.sh
```

Os testes abaixo são os mesmos do CI, que também executa `govulncheck`, `cargo audit` e o gitleaks.

```bash
go -C nucleo test -race ./...
go -C nucleo vet ./... && gofmt -l nucleo
cargo test --workspace
cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings
```

Os testes de integração com MySQL e PostgreSQL de verdade usam contêineres descartáveis.

```bash
docker run -d --name colmeia-teste-mysql -p 127.0.0.1:33061:3306 -e MYSQL_ROOT_PASSWORD=teste-raiz -e MYSQL_DATABASE=loja mysql:8
docker run -d --name colmeia-teste-pg -p 127.0.0.1:54321:5432 -e POSTGRES_PASSWORD=teste-raiz -e POSTGRES_DB=loja postgres:16-alpine
COLMEIA_TESTE_MYSQL=127.0.0.1:33061 COLMEIA_TESTE_PG=127.0.0.1:54321 go -C nucleo test -tags integracao ./internal/bancos/
docker rm -f colmeia-teste-mysql colmeia-teste-pg
```

Para testar sem afetar os dados reais, aponte `COLMEIA_DIR` e `COLMEIA_DADOS` para pastas de teste, como explica o [CONTRIBUTING.md](CONTRIBUTING.md). O que mudou em cada versão está no [CHANGELOG.md](CHANGELOG.md).

<details>
<summary>Variáveis de ambiente</summary>

| Variável | Para quê |
| --- | --- |
| `COLMEIA_DIR` | Pasta do socket e do token (padrão `$XDG_RUNTIME_DIR/colmeia`) |
| `COLMEIA_DADOS` | Pasta dos dados (padrão `~/.local/share/colmeia`) |
| `COLMEIA_NUCLEO` | Caminho do `colmeia-nucleo`, se ele não estiver ao lado da tela nem no PATH |
| `COLMEIA_DEMO=1` | Inicia o núcleo em modo demonstração |
| `COLMEIA_EDITOR` | Editor usado em "Abrir no…" |
| `COLMEIA_NAVEGADOR` | Chrome ou Chromium do navegador da tarefa |
| `COLMEIA_CHAVEIRO=memoria` | Ignora o chaveiro e guarda as senhas só na memória |
| `COLMEIA_CHAVEIRO_SERVICO` | Nome do serviço no chaveiro (padrão `Colmeia`) |
| `COLMEIA_TEMA` | `escuro`, `fosco`, `claro` ou `leitura`, antes de escolher um perfil |
| `COLMEIA_SEM_ABELHA=1` | Desliga a abelha |
| `COLMEIA_ABELHA` | Caminho do `colmeia-abelha` (a abelha fixa), se ele não estiver ao lado da tela nem no PATH |
| `COLMEIA_APP` | Caminho do `colmeia`, para a abelha fixa abrir a janela |
| `COLMEIA_VOZ` | Caminho do `colmeia-voz` (o ditado e os comandos falados), se ele não estiver ao lado da tela nem no PATH |
| `PULSE_SOURCE` / `PULSE_SINK` | No Linux, a fonte de som do PulseAudio que a voz ouve e a saída onde a abelha fala, no lugar das padrão |
| `COLMEIA_TAMANHO` | Tamanho inicial da janela, como `1280x720` |
| `COLMEIA_FPS=1` | Mostra o contador de quadros, para medir desempenho |

</details>

O código está dividido em `nucleo/` (Go), `app/` (a tela), `mascote/` (a abelha nos cinco acabamentos, com uma vitrine em `cargo run --release -p mascote --example vitrine`; `MASCOTE_GALERIA=1` mostra todos), `abelha-fixa/` (o programa `colmeia-abelha`, a abelha fixa na área de trabalho), `canal/` (o socket e o token do núcleo, usados pela tela e pela abelha fixa), `voz/` (o programa `colmeia-voz`: o ditado, os comandos falados, a voz da abelha e o ouvir o nome; `--example medir` mede o Whisper com um WAV de teste, `--example falar` grava a voz da abelha num WAV, `--example nome_padrao` refaz as referências do nome padrão e `--example avaliar_nome` mede o reconhecimento do nome com vozes sintéticas), `docs/`, `scripts/` e `packaging/`. Em `arquivo/` estão os protótipos avaliados antes da escolha de Rust e egui para a interface.

## Plataformas

O Linux é a plataforma principal. O Windows 10 (1803 ou mais novo) e o 11 são suportados a partir da 0.4.0, com o mesmo canal local, terminais pelo ConPTY e o Chrome ou o Edge como navegador da tarefa ([decisão 0011](docs/decisoes/0011-windows-com-socket-unix.md)); o suporte é recente, e problemas podem ser relatados nas issues. O macOS deve funcionar, mas ainda não foi testado.

## Licença

À sua escolha, [MIT](LICENSE-MIT) ou [Apache 2.0](LICENSE-APACHE). As fontes em `app/fontes/` seguem a SIL Open Font License 1.1.

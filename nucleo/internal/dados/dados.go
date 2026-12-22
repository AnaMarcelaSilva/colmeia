// Package dados guarda perfis, contas de IA, workspaces, projetos e tarefas
// num SQLite local. Toda mudança também entra no histórico de eventos, onde
// cada evento carrega o hash do anterior: uma alteração posterior no histórico
// fica visível.
package dados

import (
	"context"
	"crypto/sha256"
	"database/sql"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"runtime"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	_ "modernc.org/sqlite"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/protecao"
)

var (
	ErrNaoEncontrado = errors.New("não encontrado")
	ErrJaExiste      = errors.New("já existe")
)

// ErrInvalido explica ao usuário o que está errado no pedido.
type ErrInvalido struct{ Motivo string }

func (e ErrInvalido) Error() string { return e.Motivo }

// As colunas da tabela comandos (o Play), também usadas para refazê-la na
// migração 14. Uma proposta de agente (origem 'agente', proposta 1) só roda
// depois de aceita na tela; proposta_por e proposta_tarefa dizem de onde veio.
const colunasTabelaComandos = `
	id INTEGER PRIMARY KEY,
	projeto_id INTEGER NOT NULL REFERENCES projetos(id) ON DELETE CASCADE,
	nome TEXT NOT NULL,
	comando TEXT NOT NULL,
	pasta TEXT NOT NULL DEFAULT '',
	ambiente TEXT NOT NULL DEFAULT '[]',
	origem TEXT NOT NULL CHECK (origem IN ('voce', 'intellij', 'projeto', 'agente')),
	criado_em TEXT NOT NULL,
	proposta INTEGER NOT NULL DEFAULT 0,
	proposta_por TEXT NOT NULL DEFAULT '',
	proposta_tarefa INTEGER NOT NULL DEFAULT 0,
	UNIQUE (projeto_id, nome)
`

const esquema = `
CREATE TABLE IF NOT EXISTS perfis (` + colunasPerfis + `);
CREATE TABLE IF NOT EXISTS contas_ia (
	perfil_id INTEGER NOT NULL REFERENCES perfis(id) ON DELETE CASCADE,
	ferramenta TEXT NOT NULL,
	modo TEXT NOT NULL CHECK (modo IN ('sistema', 'separada')),
	PRIMARY KEY (perfil_id, ferramenta)
);
CREATE TABLE IF NOT EXISTS workspaces (
	id INTEGER PRIMARY KEY,
	perfil_id INTEGER NOT NULL REFERENCES perfis(id) ON DELETE CASCADE,
	nome TEXT NOT NULL,
	UNIQUE (perfil_id, nome)
);
CREATE TABLE IF NOT EXISTS projetos (
	id INTEGER PRIMARY KEY,
	workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
	nome TEXT NOT NULL,
	caminho TEXT NOT NULL,
	branch_padrao TEXT NOT NULL,
	UNIQUE (workspace_id, nome)
);
CREATE TABLE IF NOT EXISTS tarefas (
	id INTEGER PRIMARY KEY,
	projeto_id INTEGER NOT NULL REFERENCES projetos(id) ON DELETE CASCADE,
	titulo TEXT NOT NULL,
	coluna TEXT NOT NULL CHECK (coluna IN ('backlog', 'trabalhando', 'aguardando', 'revisao', 'concluido')),
	branch TEXT NOT NULL,
	ordem REAL NOT NULL,
	criado_em TEXT NOT NULL,
	atualizado_em TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS tarefas_por_projeto ON tarefas (projeto_id, coluna, ordem);
CREATE TABLE IF NOT EXISTS agentes (
	id INTEGER PRIMARY KEY,
	tarefa_id INTEGER NOT NULL REFERENCES tarefas(id) ON DELETE CASCADE,
	ferramenta TEXT NOT NULL,
	papel TEXT NOT NULL,
	sessao TEXT NOT NULL DEFAULT '',
	criado_em TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS eventos (
	id INTEGER PRIMARY KEY,
	momento TEXT NOT NULL,
	tipo TEXT NOT NULL,
	dados TEXT NOT NULL,
	hash_anterior TEXT NOT NULL,
	hash TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS anexos (` + colunasAnexos + `);
-- Páginas HTML que os agentes publicam na tarefa (o HTML fica fora do banco).
CREATE TABLE IF NOT EXISTS paginas (` + colunasPaginas + `);
CREATE INDEX IF NOT EXISTS paginas_por_tarefa ON paginas (tarefa_id, removida);
-- Histórico do que você mandou a cada agente (seta para cima na caixa de
-- mensagem). Fica fora dos eventos: um segredo colado por engano pode ser
-- apagado (decisão 0006).
CREATE TABLE IF NOT EXISTS mensagens (
	id INTEGER PRIMARY KEY,
	agente_id INTEGER NOT NULL REFERENCES agentes(id) ON DELETE CASCADE,
	texto TEXT NOT NULL,
	enviada_em TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS mensagens_por_agente ON mensagens (agente_id, id);
-- O plano que o agente mostrou na tela (um por agente, o de agora). Fora dos
-- eventos, como as mensagens: é texto livre e some com o agente.
CREATE TABLE IF NOT EXISTS planos (
	agente_id INTEGER PRIMARY KEY REFERENCES agentes(id) ON DELETE CASCADE,
	texto TEXT NOT NULL,
	atualizado_em TEXT NOT NULL
);
-- Notas da daily e da sprint, por tarefa e período.
CREATE TABLE IF NOT EXISTS notas (
	tarefa_id INTEGER NOT NULL REFERENCES tarefas(id) ON DELETE CASCADE,
	tipo TEXT NOT NULL CHECK (tipo IN ('daily', 'sprint')),
	periodo TEXT NOT NULL,
	texto TEXT NOT NULL,
	atualizada_em TEXT NOT NULL,
	PRIMARY KEY (tarefa_id, tipo, periodo)
);
-- Tarefas tiradas da daily de um dia (já apresentadas): a sprint e a linha
-- do tempo continuam com elas.
-- Sem chave para tarefas: uma tarefa removida ainda aparece na daily pelo
-- histórico, e também pode sair dela (o perfil fica aqui por isso).
CREATE TABLE IF NOT EXISTS fora_da_daily (
	tarefa_id INTEGER NOT NULL,
	dia TEXT NOT NULL,
	perfil_id INTEGER NOT NULL REFERENCES perfis(id) ON DELETE CASCADE,
	PRIMARY KEY (tarefa_id, dia)
);
-- Sprints: períodos fixos do perfil, para o que se escreve para a reunião
-- (as notas da sprint ficam pelo período; os títulos, pela sprint).
CREATE TABLE IF NOT EXISTS sprints (
	id INTEGER PRIMARY KEY,
	perfil_id INTEGER NOT NULL REFERENCES perfis(id) ON DELETE CASCADE,
	inicio TEXT NOT NULL,
	fim TEXT NOT NULL,
	criada_em TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS sprints_por_perfil ON sprints (perfil_id, inicio);
-- O título que a tarefa ganha numa sprint; a tarefa e a daily não mudam.
CREATE TABLE IF NOT EXISTS titulos_sprint (
	sprint_id INTEGER NOT NULL REFERENCES sprints(id) ON DELETE CASCADE,
	tarefa_id INTEGER NOT NULL REFERENCES tarefas(id) ON DELETE CASCADE,
	titulo TEXT NOT NULL,
	PRIMARY KEY (sprint_id, tarefa_id)
);
-- Assuntos da sprint: juntam tarefas de projetos diferentes na reunião, sem
-- mudar o projeto delas. Uma tarefa tem no máximo um assunto por sprint.
CREATE TABLE IF NOT EXISTS assuntos_sprint (
	id INTEGER PRIMARY KEY,
	sprint_id INTEGER NOT NULL REFERENCES sprints(id) ON DELETE CASCADE,
	nome TEXT NOT NULL,
	posicao INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS tarefas_assunto (
	sprint_id INTEGER NOT NULL REFERENCES sprints(id) ON DELETE CASCADE,
	tarefa_id INTEGER NOT NULL REFERENCES tarefas(id) ON DELETE CASCADE,
	assunto_id INTEGER NOT NULL REFERENCES assuntos_sprint(id) ON DELETE CASCADE,
	PRIMARY KEY (sprint_id, tarefa_id)
);
-- Tarefas tiradas de uma sprint (não vão à reunião): a daily, o quadro e a
-- linha do tempo continuam com elas. Sem chave para tarefas: uma removida
-- também sai (ela segue na sprint pelo histórico).
CREATE TABLE IF NOT EXISTS fora_da_sprint (
	sprint_id INTEGER NOT NULL REFERENCES sprints(id) ON DELETE CASCADE,
	tarefa_id INTEGER NOT NULL,
	PRIMARY KEY (sprint_id, tarefa_id)
);
-- Configurações de execução de um projeto (o "Play"): um comando do shell,
-- rodado numa subpasta do projeto (ou da tarefa) com variáveis de ambiente.
CREATE TABLE IF NOT EXISTS comandos (` + colunasTabelaComandos + `);
-- Base de conhecimento: notas que todo agente do workspace (projeto_id nulo)
-- ou do projeto (workspace_id nulo) recebe ao começar. A de um agente nasce
-- sugerida; substitui aponta a nota que a sugestão quer mudar.
CREATE TABLE IF NOT EXISTS conhecimento (
	id INTEGER PRIMARY KEY,
	workspace_id INTEGER REFERENCES workspaces(id) ON DELETE CASCADE,
	projeto_id INTEGER REFERENCES projetos(id) ON DELETE CASCADE,
	titulo TEXT NOT NULL,
	texto TEXT NOT NULL,
	origem TEXT NOT NULL CHECK (origem IN ('voce', 'agente')),
	estado TEXT NOT NULL CHECK (estado IN ('aprovada', 'sugerida')),
	substitui INTEGER REFERENCES conhecimento(id) ON DELETE CASCADE,
	agente_id INTEGER NOT NULL DEFAULT 0,
	criada_em TEXT NOT NULL,
	atualizada_em TEXT NOT NULL,
	CHECK ((workspace_id IS NULL) <> (projeto_id IS NULL))
);
CREATE INDEX IF NOT EXISTS conhecimento_por_workspace ON conhecimento (workspace_id);
CREATE INDEX IF NOT EXISTS conhecimento_por_projeto ON conhecimento (projeto_id);
-- Os arquivos de uma nota (um PDF, um modelo): ficam na pasta de dados e o
-- agente recebe o caminho, para ler quando precisar.
CREATE TABLE IF NOT EXISTS rotinas (
	id INTEGER PRIMARY KEY,
	workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
	nome TEXT NOT NULL,
	pedido TEXT NOT NULL,
	do_quadro INTEGER NOT NULL DEFAULT 1,
	do_codigo INTEGER NOT NULL DEFAULT 0,
	dias INTEGER NOT NULL DEFAULT 7,
	agenda_dias TEXT NOT NULL DEFAULT '',
	agenda_hora TEXT NOT NULL DEFAULT '',
	ativa INTEGER NOT NULL DEFAULT 1,
	criado_em TEXT NOT NULL,
	atualizado_em TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS rodadas (
	id INTEGER PRIMARY KEY,
	rotina_id INTEGER NOT NULL REFERENCES rotinas(id) ON DELETE CASCADE,
	momento TEXT NOT NULL,
	origem TEXT NOT NULL CHECK (origem IN ('voce', 'agenda')),
	estado TEXT NOT NULL CHECK (estado IN ('rodando', 'ok', 'erro')),
	de TEXT NOT NULL DEFAULT '',
	ate TEXT NOT NULL DEFAULT '',
	texto TEXT NOT NULL DEFAULT '',
	resumo TEXT NOT NULL DEFAULT '',
	erro TEXT NOT NULL DEFAULT '',
	terminou_em TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS rodadas_por_rotina ON rodadas (rotina_id, id);
CREATE TABLE IF NOT EXISTS conhecimento_arquivos (
	id INTEGER PRIMARY KEY,
	conhecimento_id INTEGER NOT NULL REFERENCES conhecimento(id) ON DELETE CASCADE,
	nome TEXT NOT NULL,
	bytes INTEGER NOT NULL,
	criado_em TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS arquivos_por_conhecimento ON conhecimento_arquivos (conhecimento_id);
`

// colunasPerfis é a definição da tabela perfis desde a versão 9 do banco
// (com o tema fosco). A migração para ela está em migrarPerfis. As colunas
// aviso_captura, tempo_agentes, autocompletar_sql, mascote_modelo,
// mascote_nome, abelha_fixa, ditado, as voz_* e leitura nasceram em migrar e ficam lá.
const colunasPerfis = `
	id INTEGER PRIMARY KEY,
	nome TEXT NOT NULL UNIQUE,
	tema TEXT NOT NULL DEFAULT 'escuro' CHECK (tema IN ('escuro', 'claro', 'leitura', 'fosco')),
	criado_em TEXT NOT NULL
`

// colunasAnexos é a definição da tabela anexos desde a versão 3 do banco
// (fotos e vídeos), com na_lousa da versão 4: uma imagem ou um vídeo posto
// numa lousa, que não aparece na linha do tempo nem nos slides. A migração
// para ela está em migrarAnexos (e na lista de colunas de migrar).
const colunasAnexos = `
	id INTEGER PRIMARY KEY,
	perfil_id INTEGER NOT NULL REFERENCES perfis(id) ON DELETE CASCADE,
	tarefa_id INTEGER,
	sha256 TEXT NOT NULL,
	largura INTEGER NOT NULL,
	altura INTEGER NOT NULL,
	bytes INTEGER NOT NULL,
	origem TEXT NOT NULL CHECK (origem IN ('captura', 'colagem', 'mensagem', 'arquivo')),
	legenda TEXT NOT NULL DEFAULT '',
	criado_em TEXT NOT NULL,
	removido INTEGER NOT NULL DEFAULT 0,
	tipo TEXT NOT NULL DEFAULT 'imagem' CHECK (tipo IN ('imagem', 'video')),
	formato TEXT NOT NULL DEFAULT 'png',
	nome TEXT NOT NULL DEFAULT '',
	na_lousa INTEGER NOT NULL DEFAULT 0
`

type Banco struct {
	db *sql.DB
	// aoGravar recebe os eventos de cada transação, só depois do commit.
	aoGravar func([]Evento)
}

// Escopo diz a quem um evento pertence. Vai dentro dos dados (coberto pelo
// hash) e também em colunas indexadas, para a linha do tempo de um perfil ou
// projeto não precisar ler o histórico inteiro.
type Escopo struct {
	Perfil  int64 `json:"perfil,omitempty"`
	Projeto int64 `json:"projeto,omitempty"`
	Tarefa  int64 `json:"tarefa,omitempty"`
	Agente  int64 `json:"agente,omitempty"`
}

// Evento é uma linha do histórico.
type Evento struct {
	ID      int64           `json:"id"`
	Momento string          `json:"momento"`
	Tipo    string          `json:"tipo"`
	Dados   json.RawMessage `json:"dados"`
	Escopo  Escopo          `json:"escopo"`
}

// AoGravar liga um ouvinte aos eventos gravados. Ele é chamado depois do
// commit, na goroutine de quem gravou: uma transação desfeita não avisa nada.
func (b *Banco) AoGravar(f func([]Evento)) { b.aoGravar = f }

// Diretorio é onde ficam os dados: COLMEIA_DADOS, ou $XDG_DATA_HOME/colmeia,
// ou ~/.local/share/colmeia.
func Diretorio() (string, error) {
	if d := os.Getenv("COLMEIA_DADOS"); d != "" {
		return d, nil
	}
	// No Windows: %LOCALAPPDATA%\Colmeia\dados.
	if runtime.GOOS == "windows" {
		local, err := os.UserCacheDir()
		if err != nil {
			return "", err
		}
		return filepath.Join(local, "Colmeia", "dados"), nil
	}
	if d := os.Getenv("XDG_DATA_HOME"); d != "" {
		return filepath.Join(d, "colmeia"), nil
	}
	casa, err := os.UserHomeDir()
	if err != nil {
		return "", err
	}
	return filepath.Join(casa, ".local", "share", "colmeia"), nil
}

// Abrir cria o diretório (0700) e o banco, e aplica o esquema.
func Abrir(dir string) (*Banco, error) {
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return nil, err
	}
	if err := protecao.Diretorio(dir); err != nil {
		return nil, err
	}
	caminho := filepath.Join(dir, "colmeia.db")
	db, err := sql.Open("sqlite", "file:"+caminho+"?_pragma=foreign_keys(1)&_pragma=journal_mode(WAL)&_pragma=busy_timeout(5000)")
	if err != nil {
		return nil, err
	}
	// Uma conexão só: o SQLite serializa as escritas de qualquer forma, e assim
	// o encadeamento dos eventos nunca disputa com outra transação.
	db.SetMaxOpenConns(1)
	if _, err := db.Exec(esquema + esquemaPedidos + esquemaLousas + esquemaBancos + esquemaMontagens + esquemaPauta); err != nil {
		db.Close()
		return nil, fmt.Errorf("aplicando o esquema: %w", err)
	}
	if err := migrar(db); err != nil {
		db.Close()
		return nil, fmt.Errorf("atualizando o banco: %w", err)
	}
	for _, sufixo := range []string{"", "-wal", "-shm"} {
		os.Chmod(caminho+sufixo, 0o600)
	}
	return &Banco{db: db}, nil
}

func (b *Banco) Fechar() error { return b.db.Close() }

// CopiarPara grava uma cópia consistente do banco em destino (que não pode
// existir), sem parar quem está usando.
func (b *Banco) CopiarPara(ctx context.Context, destino string) error {
	if _, err := b.db.ExecContext(ctx, `VACUUM INTO ?`, destino); err != nil {
		return err
	}
	return os.Chmod(destino, 0o600)
}

// migrar acrescenta as colunas que surgiram depois da primeira versão, sem
// perder o que já está gravado.
func migrar(db *sql.DB) error {
	colunas := []struct{ tabela, coluna, definicao string }{
		// "git" (repositório) ou "pasta" (pasta de trabalho sem git).
		{"projetos", "tipo", "TEXT NOT NULL DEFAULT 'git'"},
		// Onde os agentes da tarefa trabalham: "pasta" (a do projeto) ou "copia" (worktree).
		{"tarefas", "local", "TEXT NOT NULL DEFAULT 'pasta'"},
		{"tarefas", "copia", "TEXT NOT NULL DEFAULT ''"},
		// 1 quando a última mudança de coluna foi do núcleo (agente esperando
		// ou voltando a trabalhar); uma mudança sua zera e nunca é desfeita.
		{"tarefas", "coluna_auto", "INTEGER NOT NULL DEFAULT 0"},
		// Quando a tarefa entrou no Concluído (vazio fora dele): o quadro mostra
		// só o concluído de hoje, e o dia é o da tarefa, não o do agente.
		{"tarefas", "concluida_em", "TEXT NOT NULL DEFAULT ''"},
		// "tarefa" (no quadro) ou "conversa" (conversa solta num projeto,
		// fora do quadro e da reunião, que pode virar tarefa depois). Versão 18.
		{"tarefas", "tipo", "TEXT NOT NULL DEFAULT 'tarefa' CHECK (tipo IN ('tarefa', 'conversa'))"},
		// Mostrar o aviso de segredos antes de capturar um terminal.
		{"perfis", "aviso_captura", "INTEGER NOT NULL DEFAULT 1"},
		// Mostrar o tempo dos agentes no registro (desligado por padrão).
		{"perfis", "tempo_agentes", "INTEGER NOT NULL DEFAULT 0"},
		// O montador da reunião com IA (ligado por padrão; a montagem simples
		// não depende dele).
		{"perfis", "montador", "INTEGER NOT NULL DEFAULT 1"},
		// A fala do assunto na sprint: o texto, quem escreveu ("voce" ou "ia")
		// e, gerado, com quantas tarefas.
		{"assuntos_sprint", "texto", "TEXT NOT NULL DEFAULT ''"},
		{"assuntos_sprint", "texto_origem", "TEXT NOT NULL DEFAULT ''"},
		{"assuntos_sprint", "texto_tarefas", "INTEGER NOT NULL DEFAULT 0"},
		// Sobra de quando o autocompletar do console era uma opção: hoje ele
		// vem sempre, e a coluna fica sem uso (tirar exigiria refazer a tabela).
		{"perfis", "autocompletar_sql", "INTEGER NOT NULL DEFAULT 0"},
		// O acabamento e o nome da abelha (a lista fica em ModelosMascote).
		{"perfis", "mascote_modelo", "TEXT NOT NULL DEFAULT 'identidade'"},
		{"perfis", "mascote_nome", "TEXT NOT NULL DEFAULT 'Colmeia'"},
		// A abelha fixa na área de trabalho, num programa à parte (desligada por padrão).
		{"perfis", "abelha_fixa", "INTEGER NOT NULL DEFAULT 0"},
		// O ditado por voz na caixa de mensagem (desligado por padrão).
		{"perfis", "ditado", "INTEGER NOT NULL DEFAULT 0"},
		// Os comandos falados à abelha, cada item desligado por padrão.
		{"perfis", "voz_comandos", "INTEGER NOT NULL DEFAULT 0"},
		{"perfis", "voz_abelha", "INTEGER NOT NULL DEFAULT 0"},
		{"perfis", "voz_efeito", "INTEGER NOT NULL DEFAULT 0"},
		{"perfis", "voz_nome", "INTEGER NOT NULL DEFAULT 0"},
		{"perfis", "voz_sensibilidade", "INTEGER NOT NULL DEFAULT 5"},
		// A pergunta livre com IA (usa tokens): desligada por padrão.
		{"perfis", "voz_ia", "INTEGER NOT NULL DEFAULT 0"},
		// O modelo do Whisper preferido (base ou small) e a pausa que encerra um comando falado.
		{"perfis", "voz_modelo", "TEXT NOT NULL DEFAULT 'base'"},
		{"perfis", "voz_pausa", "INTEGER NOT NULL DEFAULT 1200"},
		// Como a aba Arquivos mostra o texto lido (tema, letra, largura).
		{"perfis", "leitura", "TEXT NOT NULL DEFAULT ''"},
		// Workspace recolhido na barra lateral.
		{"workspaces", "recolhido", "INTEGER NOT NULL DEFAULT 0"},
		// A imagem do workspace (PNG quadrado, já reduzido) e um resumo dela,
		// que muda com a imagem e diz à tela quando buscar de novo.
		{"workspaces", "icone", "BLOB"},
		{"workspaces", "icone_versao", "TEXT NOT NULL DEFAULT ''"},
		// Aprovar sem perguntar o que os agentes anotam na base de conhecimento.
		{"workspaces", "conhecimento_auto", "INTEGER NOT NULL DEFAULT 0"},
		// Colunas derivadas do _escopo, fora do hash (veja preencherEscopo).
		{"eventos", "perfil_id", "INTEGER"},
		{"eventos", "projeto_id", "INTEGER"},
		{"eventos", "tarefa_id", "INTEGER"},
		{"eventos", "agente_id", "INTEGER"},
		// Imagem ou vídeo de uma lousa (versão 4): fora da linha do tempo e dos slides.
		{"anexos", "na_lousa", "INTEGER NOT NULL DEFAULT 0"},
		// Consultas dos agentes sem pedir e com escrita, por conexão.
		{"conexoes_banco", "agentes_livre", "INTEGER NOT NULL DEFAULT 0"},
		{"conexoes_banco", "agentes_escrita", "INTEGER NOT NULL DEFAULT 0"},
	}
	preencherConcluidaEm := false
	for _, c := range colunas {
		existe := false
		linhas, err := db.Query(`SELECT name FROM pragma_table_info(?)`, c.tabela)
		if err != nil {
			return err
		}
		for linhas.Next() {
			var nome string
			if err := linhas.Scan(&nome); err != nil {
				linhas.Close()
				return err
			}
			existe = existe || nome == c.coluna
		}
		linhas.Close()
		if !existe {
			// Nomes fixos daqui, nunca vindos de fora: seguro montar o comando.
			if _, err := db.Exec(fmt.Sprintf("ALTER TABLE %s ADD COLUMN %s %s", c.tabela, c.coluna, c.definicao)); err != nil {
				return err
			}
			preencherConcluidaEm = preencherConcluidaEm || c.coluna == "concluida_em"
		}
	}
	if preencherConcluidaEm {
		// As já concluídas ganham a data da última entrada no Concluído (pelos
		// eventos) ou, sem evento, a da última atualização.
		if _, err := db.Exec(`UPDATE tarefas SET concluida_em = COALESCE(
			(SELECT momento FROM eventos WHERE tarefa_id = tarefas.id AND tipo = 'tarefa.atualizada'
				AND json_extract(dados, '$.mudanca.coluna') = 'concluido' ORDER BY id DESC LIMIT 1),
			atualizado_em) WHERE coluna = 'concluido' AND concluida_em = ''`); err != nil {
			return fmt.Errorf("preenchendo a data de conclusão das tarefas: %w", err)
		}
	}
	for _, indice := range []string{
		`CREATE INDEX IF NOT EXISTS eventos_por_perfil ON eventos (perfil_id, id)`,
		`CREATE INDEX IF NOT EXISTS eventos_por_tarefa ON eventos (tarefa_id)`,
		`CREATE INDEX IF NOT EXISTS anexos_por_tarefa ON anexos (tarefa_id)`,
	} {
		if _, err := db.Exec(indice); err != nil {
			return err
		}
	}
	var versao int
	if err := db.QueryRow(`PRAGMA user_version`).Scan(&versao); err != nil {
		return err
	}
	if versao < 2 {
		if err := preencherEscopo(db); err != nil {
			return fmt.Errorf("ligando eventos antigos aos perfis: %w", err)
		}
	}
	if versao < 3 {
		if err := migrarAnexos(db); err != nil {
			return fmt.Errorf("preparando os anexos para fotos e vídeos: %w", err)
		}
	}
	// Versão 4: as lousas (tabelas criadas pelo esquema) e anexos.na_lousa.
	if versao < 4 {
		if _, err := db.Exec(`PRAGMA user_version = 4`); err != nil {
			return err
		}
	}
	// Versão 5: conexões de banco por perfil e o histórico de consultas
	// (tabelas novas, criadas pelo esquema).
	if versao < 5 {
		if _, err := db.Exec(`PRAGMA user_version = 5`); err != nil {
			return err
		}
	}
	// Versão 6: tarefas tiradas da daily de um dia (tabela criada pelo esquema).
	if versao < 6 {
		if _, err := db.Exec(`PRAGMA user_version = 6`); err != nil {
			return err
		}
	}
	// Versão 7: configurações de execução dos projetos (tabela criada pelo esquema).
	if versao < 7 {
		if _, err := db.Exec(`PRAGMA user_version = 7`); err != nil {
			return err
		}
	}
	// Versão 8: sprints com datas fixas, títulos e assuntos da sprint (tabelas do esquema).
	if versao < 8 {
		if _, err := db.Exec(`PRAGMA user_version = 8`); err != nil {
			return err
		}
	}
	// Versão 9: o tema fosco entra no CHECK da tabela de perfis.
	if versao < 9 {
		if err := migrarPerfis(db); err != nil {
			return fmt.Errorf("liberando o tema fosco nos perfis: %w", err)
		}
	}
	// Versão 10: a base de conhecimento (tabela do esquema) e a imagem do workspace.
	if versao < 10 {
		if _, err := db.Exec(`PRAGMA user_version = 10`); err != nil {
			return err
		}
	}
	// Versão 11: fora_da_daily guarda o perfil e deixa de apontar para a
	// tarefa, para uma tarefa removida também poder sair da daily.
	if versao < 11 {
		if err := migrarForaDaDaily(db); err != nil {
			return fmt.Errorf("preparando a daily para tarefas removidas: %w", err)
		}
	}
	// Versão 12: as rotinas do workspace e as rodadas delas (tabelas do esquema).
	// Versão 13: as tarefas fora da sprint (tabela do esquema) e o texto do
	// assunto (colunas de migrar).
	if versao < 13 {
		if _, err := db.Exec(`PRAGMA user_version = 13`); err != nil {
			return err
		}
	}
	// Versão 14: o Play aceita propostas dos agentes (origem 'agente' no
	// CHECK e as colunas da proposta).
	if versao < 14 {
		if err := migrarComandos(db); err != nil {
			return fmt.Errorf("preparando o Play para propostas dos agentes: %w", err)
		}
	}
	// Versão 15: a lousa da reunião (donos dia e sprint, autor montador e a
	// tarefa de cada peça montada) e as montagens (tabela do esquema).
	if versao < 15 {
		if err := migrarLousasDaReuniao(db); err != nil {
			return fmt.Errorf("preparando a lousa da reunião: %w", err)
		}
	}
	// O índice das peças montadas só depois da versão 15: num banco antigo a
	// coluna só existe depois da troca das tabelas.
	if _, err := db.Exec(`CREATE INDEX IF NOT EXISTS lousa_pecas_montadas ON lousa_elementos (lousa_id, montagem_de)`); err != nil {
		return err
	}
	// Versão 16: a pauta da reunião e a daily apresentada (tabelas do esquema).
	if versao < 16 {
		if _, err := db.Exec(`PRAGMA user_version = 16`); err != nil {
			return err
		}
	}
	// Versão 17: a montagem editada na tela (origem 'sua' no CHECK).
	if versao < 17 {
		if err := migrarMontagens(db, 17); err != nil {
			return fmt.Errorf("preparando as montagens editadas na tela: %w", err)
		}
	}
	// Versão 18: as conversas soltas (tarefas.tipo, coluna de migrar).
	if versao < 18 {
		if _, err := db.Exec(`PRAGMA user_version = 18`); err != nil {
			return err
		}
	}
	// Versão 19: a montagem escrita pelo agente (origem 'agente' no CHECK).
	if versao < 19 {
		if err := migrarMontagens(db, 19); err != nil {
			return fmt.Errorf("preparando as montagens escritas pelo agente: %w", err)
		}
	}
	// Versão 20: uma montagem por tarefa e por reunião (daily e sprint), com
	// o período; as que havia ficam como da daily, sem período, e são
	// refeitas na próxima vez.
	if versao < 20 {
		if err := migrarMontagens(db, 20); err != nil {
			return fmt.Errorf("separando as montagens da daily e da sprint: %w", err)
		}
	}
	return nil
}

// migrarMontagens leva a tabela montagens à `versao` (17: a origem 'sua'
// entra no CHECK; 19: a 'agente'; 20: a reunião e o período na chave). A
// tabela é sempre refeita com as colunas de hoje. Como em migrarComandos, a tabela é refeita numa transação com as
// chaves estrangeiras desligadas só durante a troca; o que já estava gravado
// continua.
func migrarMontagens(db *sql.DB, versao int) error {
	ctx := context.Background()
	conn, err := db.Conn(ctx)
	if err != nil {
		return err
	}
	defer conn.Close()
	var definicao string
	if err := conn.QueryRowContext(ctx, `SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'montagens'`).Scan(&definicao); err != nil {
		return err
	}
	if strings.Contains(definicao, "reuniao") {
		// Banco novo: a tabela já nasceu assim.
		_, err := conn.ExecContext(ctx, `PRAGMA user_version = `+strconv.Itoa(versao))
		return err
	}
	if _, err := conn.ExecContext(ctx, `PRAGMA foreign_keys = OFF`); err != nil {
		return err
	}
	defer conn.ExecContext(ctx, `PRAGMA foreign_keys = ON`)
	tx, err := conn.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	for _, comando := range []string{
		`CREATE TABLE montagens_nova (` + colunasTabelaMontagens + `)`,
		`INSERT INTO montagens_nova (tarefa_id, topico, frase, cartoes, origem, base, montada_em)
			SELECT tarefa_id, topico, frase, cartoes, origem, base, montada_em FROM montagens`,
		`DROP TABLE montagens`,
		`ALTER TABLE montagens_nova RENAME TO montagens`,
	} {
		if _, err := tx.ExecContext(ctx, comando); err != nil {
			return err
		}
	}
	linhas, err := tx.QueryContext(ctx, `PRAGMA foreign_key_check`)
	if err != nil {
		return err
	}
	problema := linhas.Next()
	linhas.Close()
	if problema {
		return errors.New("a troca da tabela das montagens quebraria referências")
	}
	if _, err := tx.ExecContext(ctx, `PRAGMA user_version = `+strconv.Itoa(versao)); err != nil {
		return err
	}
	return tx.Commit()
}

// migrarLousasDaReuniao leva as tabelas lousas e lousa_elementos à versão 15.
// Como em migrarPerfis, as duas são refeitas numa transação com as chaves
// estrangeiras desligadas só durante a troca; o que já estava gravado
// continua, com os mesmos ids.
func migrarLousasDaReuniao(db *sql.DB) error {
	ctx := context.Background()
	conn, err := db.Conn(ctx)
	if err != nil {
		return err
	}
	defer conn.Close()
	var definicao string
	if err := conn.QueryRowContext(ctx, `SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'lousa_elementos'`).Scan(&definicao); err != nil {
		return err
	}
	if strings.Contains(definicao, "'montador'") {
		// Banco novo: as tabelas já nasceram assim.
		_, err := conn.ExecContext(ctx, `PRAGMA user_version = 15`)
		return err
	}
	if _, err := conn.ExecContext(ctx, `PRAGMA foreign_keys = OFF`); err != nil {
		return err
	}
	defer conn.ExecContext(ctx, `PRAGMA foreign_keys = ON`)
	tx, err := conn.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	for _, comando := range []string{
		`CREATE TABLE lousas_nova (` + colunasTabelaLousas + `)`,
		`INSERT INTO lousas_nova (id, perfil_id, workspace_id, tarefa_id, criada_em) SELECT id, perfil_id, workspace_id, tarefa_id, criada_em FROM lousas`,
		`CREATE TABLE lousa_elementos_nova (` + colunasTabelaElementos + `)`,
		`INSERT INTO lousa_elementos_nova (id, lousa_id, tipo, x, y, largura, altura, z, cor, titulo, texto, anexo_id, tarefa_ref, de_id, para_id, autor, agente_id, versao, atualizado_em)
			SELECT id, lousa_id, tipo, x, y, largura, altura, z, cor, titulo, texto, anexo_id, tarefa_ref, de_id, para_id, autor, agente_id, versao, atualizado_em FROM lousa_elementos`,
		`DROP TABLE lousa_elementos`,
		`DROP TABLE lousas`,
		`ALTER TABLE lousas_nova RENAME TO lousas`,
		`ALTER TABLE lousa_elementos_nova RENAME TO lousa_elementos`,
		`CREATE INDEX IF NOT EXISTS lousa_elementos_por_lousa ON lousa_elementos (lousa_id, z)`,
		`CREATE INDEX IF NOT EXISTS lousa_ligacoes_de ON lousa_elementos (de_id)`,
		`CREATE INDEX IF NOT EXISTS lousa_ligacoes_para ON lousa_elementos (para_id)`,
		`CREATE INDEX IF NOT EXISTS lousa_cartoes_de_tarefa ON lousa_elementos (tarefa_ref)`,
		`CREATE INDEX IF NOT EXISTS lousa_pecas_montadas ON lousa_elementos (lousa_id, montagem_de)`,
	} {
		if _, err := tx.ExecContext(ctx, comando); err != nil {
			return err
		}
	}
	linhas, err := tx.QueryContext(ctx, `PRAGMA foreign_key_check`)
	if err != nil {
		return err
	}
	problema := linhas.Next()
	linhas.Close()
	if problema {
		return errors.New("a troca das tabelas da lousa quebraria referências")
	}
	if _, err := tx.ExecContext(ctx, `PRAGMA user_version = 15`); err != nil {
		return err
	}
	return tx.Commit()
}

// migrarComandos leva a tabela comandos à versão 14: a origem 'agente' entra
// no CHECK e a proposta ganha as colunas dela. Como em migrarPerfis, a tabela
// é refeita numa transação com as chaves estrangeiras desligadas só durante
// a troca; o que já estava gravado continua, com proposta 0.
func migrarComandos(db *sql.DB) error {
	ctx := context.Background()
	conn, err := db.Conn(ctx)
	if err != nil {
		return err
	}
	defer conn.Close()
	var definicao string
	if err := conn.QueryRowContext(ctx, `SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'comandos'`).Scan(&definicao); err != nil {
		return err
	}
	if strings.Contains(definicao, "reuniao") {
		// Banco novo: a tabela já nasceu assim.
		_, err := conn.ExecContext(ctx, `PRAGMA user_version = 14`)
		return err
	}
	if _, err := conn.ExecContext(ctx, `PRAGMA foreign_keys = OFF`); err != nil {
		return err
	}
	defer conn.ExecContext(ctx, `PRAGMA foreign_keys = ON`)
	tx, err := conn.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	for _, comando := range []string{
		`CREATE TABLE comandos_nova (` + colunasTabelaComandos + `)`,
		`INSERT INTO comandos_nova (id, projeto_id, nome, comando, pasta, ambiente, origem, criado_em)
			SELECT id, projeto_id, nome, comando, pasta, ambiente, origem, criado_em FROM comandos`,
		`DROP TABLE comandos`,
		`ALTER TABLE comandos_nova RENAME TO comandos`,
	} {
		if _, err := tx.ExecContext(ctx, comando); err != nil {
			return err
		}
	}
	linhas, err := tx.QueryContext(ctx, `PRAGMA foreign_key_check`)
	if err != nil {
		return err
	}
	problema := linhas.Next()
	linhas.Close()
	if problema {
		return errors.New("a troca da tabela do Play quebraria referências")
	}
	if _, err := tx.ExecContext(ctx, `PRAGMA user_version = 14`); err != nil {
		return err
	}
	return tx.Commit()
}

// migrarForaDaDaily leva a tabela fora_da_daily à versão 11: ganha perfil_id
// e perde a chave para tarefas. Como em migrarPerfis, a tabela é refeita
// numa transação com as chaves estrangeiras desligadas só durante a troca.
// As linhas de hoje continuam; o perfil vem da tarefa.
func migrarForaDaDaily(db *sql.DB) error {
	ctx := context.Background()
	conn, err := db.Conn(ctx)
	if err != nil {
		return err
	}
	defer conn.Close()
	var definicao string
	if err := conn.QueryRowContext(ctx, `SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'fora_da_daily'`).Scan(&definicao); err != nil {
		return err
	}
	if strings.Contains(definicao, "perfil_id") {
		// Banco novo: a tabela já nasceu na versão 11.
		_, err := conn.ExecContext(ctx, `PRAGMA user_version = 11`)
		return err
	}
	if _, err := conn.ExecContext(ctx, `PRAGMA foreign_keys = OFF`); err != nil {
		return err
	}
	defer conn.ExecContext(ctx, `PRAGMA foreign_keys = ON`)
	tx, err := conn.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	for _, comando := range []string{
		`CREATE TABLE fora_da_daily_nova (
			tarefa_id INTEGER NOT NULL,
			dia TEXT NOT NULL,
			perfil_id INTEGER NOT NULL REFERENCES perfis(id) ON DELETE CASCADE,
			PRIMARY KEY (tarefa_id, dia))`,
		`INSERT INTO fora_da_daily_nova (tarefa_id, dia, perfil_id)
			SELECT f.tarefa_id, f.dia, w.perfil_id FROM fora_da_daily f
			JOIN tarefas t ON t.id = f.tarefa_id
			JOIN projetos p ON p.id = t.projeto_id
			JOIN workspaces w ON w.id = p.workspace_id`,
		`DROP TABLE fora_da_daily`,
		`ALTER TABLE fora_da_daily_nova RENAME TO fora_da_daily`,
	} {
		if _, err := tx.ExecContext(ctx, comando); err != nil {
			return err
		}
	}
	linhas, err := tx.QueryContext(ctx, `PRAGMA foreign_key_check`)
	if err != nil {
		return err
	}
	problema := linhas.Next()
	linhas.Close()
	if problema {
		return errors.New("a troca da tabela fora_da_daily quebraria referências")
	}
	if _, err := tx.ExecContext(ctx, `PRAGMA user_version = 11`); err != nil {
		return err
	}
	return tx.Commit()
}

// migrarPerfis leva a tabela perfis à versão 9: o CHECK do tema aceita
// "fosco". Como em migrarAnexos, o SQLite não muda um CHECK com ALTER, então
// a tabela é refeita numa transação com as chaves estrangeiras desligadas só
// durante a troca; as outras tabelas continuam apontando para "perfis" pelo
// nome. Os ids e as linhas ficam iguais.
func migrarPerfis(db *sql.DB) error {
	ctx := context.Background()
	conn, err := db.Conn(ctx)
	if err != nil {
		return err
	}
	defer conn.Close()
	var definicao string
	if err := conn.QueryRowContext(ctx, `SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'perfis'`).Scan(&definicao); err != nil {
		return err
	}
	if strings.Contains(definicao, "'fosco'") {
		// Banco novo: a tabela já nasceu na versão 9.
		_, err := conn.ExecContext(ctx, `PRAGMA user_version = 9`)
		return err
	}
	if _, err := conn.ExecContext(ctx, `PRAGMA foreign_keys = OFF`); err != nil {
		return err
	}
	defer conn.ExecContext(ctx, `PRAGMA foreign_keys = ON`)
	tx, err := conn.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	for _, comando := range []string{
		`CREATE TABLE perfis_nova (` + colunasPerfis + `,
			aviso_captura INTEGER NOT NULL DEFAULT 1,
			tempo_agentes INTEGER NOT NULL DEFAULT 0,
			montador INTEGER NOT NULL DEFAULT 1,
			autocompletar_sql INTEGER NOT NULL DEFAULT 0,
			mascote_modelo TEXT NOT NULL DEFAULT 'identidade',
			mascote_nome TEXT NOT NULL DEFAULT 'Colmeia',
			abelha_fixa INTEGER NOT NULL DEFAULT 0,
			ditado INTEGER NOT NULL DEFAULT 0,
			voz_comandos INTEGER NOT NULL DEFAULT 0,
			voz_abelha INTEGER NOT NULL DEFAULT 0,
			voz_efeito INTEGER NOT NULL DEFAULT 0,
			voz_nome INTEGER NOT NULL DEFAULT 0,
			voz_sensibilidade INTEGER NOT NULL DEFAULT 5,
			voz_ia INTEGER NOT NULL DEFAULT 0,
			voz_modelo TEXT NOT NULL DEFAULT 'base',
			voz_pausa INTEGER NOT NULL DEFAULT 1200,
			leitura TEXT NOT NULL DEFAULT '')`,
		`INSERT INTO perfis_nova (id, nome, tema, criado_em, aviso_captura, tempo_agentes, autocompletar_sql, mascote_modelo, mascote_nome, abelha_fixa, ditado,
				voz_comandos, voz_abelha, voz_efeito, voz_nome, voz_sensibilidade, voz_ia, voz_modelo, voz_pausa)
			SELECT id, nome, tema, criado_em, aviso_captura, tempo_agentes, autocompletar_sql, mascote_modelo, mascote_nome, abelha_fixa, ditado,
				voz_comandos, voz_abelha, voz_efeito, voz_nome, voz_sensibilidade, voz_ia, voz_modelo, voz_pausa FROM perfis`,
		`DROP TABLE perfis`,
		`ALTER TABLE perfis_nova RENAME TO perfis`,
	} {
		if _, err := tx.ExecContext(ctx, comando); err != nil {
			return err
		}
	}
	linhas, err := tx.QueryContext(ctx, `PRAGMA foreign_key_check`)
	if err != nil {
		return err
	}
	problema := linhas.Next()
	linhas.Close()
	if problema {
		return errors.New("a troca da tabela de perfis quebraria referências")
	}
	if _, err := tx.ExecContext(ctx, `PRAGMA user_version = 9`); err != nil {
		return err
	}
	return tx.Commit()
}

// migrarAnexos leva a tabela anexos à versão 3: aceita a origem "arquivo" e
// ganha tipo (imagem ou vídeo), formato e nome. O SQLite não muda um CHECK
// com ALTER, então a tabela é refeita numa transação, como a documentação
// dele recomenda (chaves estrangeiras desligadas só durante a troca e
// conferidas antes do commit). Os ids e as linhas ficam iguais.
func migrarAnexos(db *sql.DB) error {
	ctx := context.Background()
	// Uma conexão fixa: o PRAGMA vale por conexão.
	conn, err := db.Conn(ctx)
	if err != nil {
		return err
	}
	defer conn.Close()
	var temTipo int
	if err := conn.QueryRowContext(ctx, `SELECT COUNT(*) FROM pragma_table_info('anexos') WHERE name = 'tipo'`).Scan(&temTipo); err != nil {
		return err
	}
	if temTipo > 0 {
		// Banco novo: a tabela já nasceu na versão 3.
		_, err := conn.ExecContext(ctx, `PRAGMA user_version = 3`)
		return err
	}
	if _, err := conn.ExecContext(ctx, `PRAGMA foreign_keys = OFF`); err != nil {
		return err
	}
	defer conn.ExecContext(ctx, `PRAGMA foreign_keys = ON`)
	tx, err := conn.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	for _, comando := range []string{
		`CREATE TABLE anexos_nova (` + colunasAnexos + `)`,
		`INSERT INTO anexos_nova (id, perfil_id, tarefa_id, sha256, largura, altura, bytes, origem, legenda, criado_em, removido)
			SELECT id, perfil_id, tarefa_id, sha256, largura, altura, bytes, origem, legenda, criado_em, removido FROM anexos`,
		`DROP TABLE anexos`,
		`ALTER TABLE anexos_nova RENAME TO anexos`,
		`CREATE INDEX IF NOT EXISTS anexos_por_tarefa ON anexos (tarefa_id)`,
	} {
		if _, err := tx.ExecContext(ctx, comando); err != nil {
			return err
		}
	}
	linhas, err := tx.QueryContext(ctx, `PRAGMA foreign_key_check`)
	if err != nil {
		return err
	}
	problema := linhas.Next()
	linhas.Close()
	if problema {
		return errors.New("a troca da tabela de anexos quebraria referências")
	}
	if _, err := tx.ExecContext(ctx, `PRAGMA user_version = 3`); err != nil {
		return err
	}
	return tx.Commit()
}

// preencherEscopo liga os eventos gravados antes das colunas de escopo ao
// perfil, projeto, tarefa e agente deles, seguindo o próprio histórico (assim
// até o que já foi removido é ligado). É o único UPDATE feito em eventos: mexe
// só nas colunas derivadas, nunca em dados nem no hash. O que não dá para
// ligar fica sem perfil e não aparece em nenhuma linha do tempo.
func preencherEscopo(db *sql.DB) error {
	tx, err := db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()
	linhas, err := tx.Query(`SELECT id, tipo, dados FROM eventos WHERE perfil_id IS NULL ORDER BY id`)
	if err != nil {
		return err
	}
	type ligacao struct {
		id int64
		e  Escopo
	}
	var ligacoes []ligacao
	perfilDoWorkspace := map[int64]int64{}
	workspaceDoProjeto := map[int64]int64{}
	projetoDaTarefa := map[int64]int64{}
	tarefaDoAgente := map[int64]int64{}
	for linhas.Next() {
		var id int64
		var tipo, conteudo string
		if err := linhas.Scan(&id, &tipo, &conteudo); err != nil {
			linhas.Close()
			return err
		}
		var d struct {
			ID          int64 `json:"id"`
			Perfil      int64 `json:"perfil"`
			PerfilID    int64 `json:"perfil_id"`
			WorkspaceID int64 `json:"workspace_id"`
			ProjetoID   int64 `json:"projeto_id"`
			TarefaID    int64 `json:"tarefa_id"`
			Projeto     any   `json:"projeto"`
			Tarefa      any   `json:"tarefa"`
			Agente      int64 `json:"agente"`
		}
		json.Unmarshal([]byte(conteudo), &d)
		numero := func(v any) int64 {
			if f, ok := v.(float64); ok {
				return int64(f)
			}
			return 0
		}
		var e Escopo
		switch tipo {
		case "perfil.criado":
			e.Perfil = d.ID
		case "perfil.tema", "perfil.contas", "workspace.recolhido":
			e.Perfil = d.Perfil
		case "workspace.criado":
			perfilDoWorkspace[d.ID] = d.PerfilID
			e.Perfil = d.PerfilID
		case "projeto.criado":
			workspaceDoProjeto[d.ID] = d.WorkspaceID
			e.Projeto = d.ID
		case "projeto.removido":
			e.Projeto = numero(d.Projeto)
		case "tarefa.criada":
			projetoDaTarefa[d.ID] = d.ProjetoID
			e.Tarefa = d.ID
		case "tarefa.atualizada", "tarefa.copia", "tarefa.removida":
			e.Tarefa = numero(d.Tarefa)
		case "agente.criado":
			tarefaDoAgente[d.ID] = d.TarefaID
			e.Agente, e.Tarefa = d.ID, d.TarefaID
		case "agente.removido":
			e.Agente = d.Agente
			e.Tarefa = tarefaDoAgente[d.Agente]
		}
		if e.Tarefa != 0 {
			e.Projeto = projetoDaTarefa[e.Tarefa]
		}
		if e.Projeto != 0 {
			e.Perfil = perfilDoWorkspace[workspaceDoProjeto[e.Projeto]]
		}
		ligacoes = append(ligacoes, ligacao{id, e})
	}
	linhas.Close()
	if err := linhas.Err(); err != nil {
		return err
	}
	for _, l := range ligacoes {
		if _, err := tx.Exec(`UPDATE eventos SET perfil_id = ?, projeto_id = ?, tarefa_id = ?, agente_id = ? WHERE id = ?`,
			nulo(l.e.Perfil), nulo(l.e.Projeto), nulo(l.e.Tarefa), nulo(l.e.Agente), l.id); err != nil {
			return err
		}
	}
	if _, err := tx.Exec(`PRAGMA user_version = 2`); err != nil {
		return err
	}
	return tx.Commit()
}

// nulo grava 0 como NULL: "sem perfil" não é o perfil 0.
func nulo(v int64) any {
	if v == 0 {
		return nil
	}
	return v
}

func agora() string { return time.Now().UTC().Format(time.RFC3339Nano) }

// transacao junta os eventos gravados nela, para avisar só depois do commit.
type transacao struct {
	*sql.Tx
	eventos []Evento
}

// registrar acrescenta um evento ao histórico, encadeado ao anterior. O
// escopo entra nos dados (dentro do hash, na chave "_escopo") e nas colunas
// indexadas.
func registrar(ctx context.Context, tx *transacao, tipo string, escopo Escopo, conteudo any) error {
	var anterior string
	err := tx.QueryRowContext(ctx, `SELECT hash FROM eventos ORDER BY id DESC LIMIT 1`).Scan(&anterior)
	if err != nil && !errors.Is(err, sql.ErrNoRows) {
		return err
	}
	bruto, err := comEscopo(conteudo, escopo)
	if err != nil {
		return err
	}
	momento := agora()
	r, err := tx.ExecContext(ctx, `INSERT INTO eventos (momento, tipo, dados, hash_anterior, hash, perfil_id, projeto_id, tarefa_id, agente_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
		momento, tipo, string(bruto), anterior, hashEvento(anterior, momento, tipo, string(bruto)),
		nulo(escopo.Perfil), nulo(escopo.Projeto), nulo(escopo.Tarefa), nulo(escopo.Agente))
	if err != nil {
		return err
	}
	id, _ := r.LastInsertId()
	tx.eventos = append(tx.eventos, Evento{ID: id, Momento: momento, Tipo: tipo, Dados: bruto, Escopo: escopo})
	return nil
}

// comEscopo serializa o conteudo (sempre um objeto) com "_escopo" na frente.
func comEscopo(conteudo any, escopo Escopo) ([]byte, error) {
	bruto, err := json.Marshal(conteudo)
	if err != nil {
		return nil, err
	}
	if len(bruto) < 2 || bruto[0] != '{' {
		return nil, fmt.Errorf("evento sem objeto: %s", bruto)
	}
	e, _ := json.Marshal(escopo)
	resto := bruto[1:]
	if string(resto) != "}" {
		resto = append([]byte{','}, resto...)
	}
	return append(append([]byte(`{"_escopo":`), e...), resto...), nil
}

// Registrar grava um evento avulso (agente iniciou ou terminou, núcleo
// iniciou, anexo), fora de uma mudança das tabelas.
func (b *Banco) Registrar(ctx context.Context, tipo string, escopo Escopo, conteudo any) error {
	return b.emTransacao(ctx, func(tx *transacao) error { return registrar(ctx, tx, tipo, escopo, conteudo) })
}

func hashEvento(anterior, momento, tipo, dados string) string {
	h := sha256.New()
	for _, parte := range []string{anterior, momento, tipo, dados} {
		h.Write([]byte(parte))
		h.Write([]byte{0})
	}
	return hex.EncodeToString(h.Sum(nil))
}

// VerificarHistorico refaz a corrente de hashes e aponta o primeiro evento
// alterado. Nos eventos com "_escopo" confere também as colunas derivadas:
// mudar um evento de perfil por fora é detectado como qualquer outra mudança.
func (b *Banco) VerificarHistorico(ctx context.Context) error {
	linhas, err := b.db.QueryContext(ctx, `SELECT id, momento, tipo, dados, hash_anterior, hash,
		COALESCE(perfil_id, 0), COALESCE(projeto_id, 0), COALESCE(tarefa_id, 0), COALESCE(agente_id, 0) FROM eventos ORDER BY id`)
	if err != nil {
		return err
	}
	defer linhas.Close()
	anterior := ""
	for linhas.Next() {
		var id int64
		var momento, tipo, conteudo, hashAnterior, hash string
		var colunas Escopo
		if err := linhas.Scan(&id, &momento, &tipo, &conteudo, &hashAnterior, &hash, &colunas.Perfil, &colunas.Projeto, &colunas.Tarefa, &colunas.Agente); err != nil {
			return err
		}
		if hashAnterior != anterior || hash != hashEvento(anterior, momento, tipo, conteudo) {
			return fmt.Errorf("histórico alterado a partir do evento %d", id)
		}
		var d struct {
			Escopo *Escopo `json:"_escopo"`
		}
		if json.Unmarshal([]byte(conteudo), &d) == nil && d.Escopo != nil && *d.Escopo != colunas {
			return fmt.Errorf("histórico alterado a partir do evento %d (escopo)", id)
		}
		anterior = hash
	}
	return linhas.Err()
}

// emTransacao roda `f` numa transação; os eventos registrados nela são
// avisados depois do commit.
func (b *Banco) emTransacao(ctx context.Context, f func(tx *transacao) error) error {
	sqltx, err := b.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	tx := &transacao{Tx: sqltx}
	if err := f(tx); err != nil {
		sqltx.Rollback()
		return err
	}
	if err := sqltx.Commit(); err != nil {
		return err
	}
	if b.aoGravar != nil && len(tx.eventos) > 0 {
		b.aoGravar(tx.eventos)
	}
	return nil
}

func traduzir(err error) error {
	if err != nil && strings.Contains(err.Error(), "UNIQUE constraint failed") {
		return ErrJaExiste
	}
	return err
}

// Validações do que vem de fora.

func nomeValido(campo, valor string, maximo int) (string, error) {
	valor = strings.TrimSpace(valor)
	if valor == "" {
		return "", ErrInvalido{campo + " não pode ficar vazio"}
	}
	if utf8.RuneCountInString(valor) > maximo {
		return "", ErrInvalido{fmt.Sprintf("%s pode ter no máximo %d caracteres", campo, maximo)}
	}
	if strings.ContainsFunc(valor, func(r rune) bool { return r < ' ' }) {
		return "", ErrInvalido{campo + " não pode ter quebras de linha nem caracteres de controle"}
	}
	return valor, nil
}

var padraoBranch = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._/-]{0,199}$`)

// BranchValida aceita os nomes comuns de branch e recusa o que o git proíbe
// ou que poderia ser lido como opção de linha de comando.
func BranchValida(nome string) error {
	if !padraoBranch.MatchString(nome) || strings.Contains(nome, "..") || strings.Contains(nome, "//") ||
		strings.HasSuffix(nome, "/") || strings.HasSuffix(nome, ".lock") || strings.HasSuffix(nome, ".") {
		return ErrInvalido{fmt.Sprintf("nome de branch inválido: %q", nome)}
	}
	return nil
}

var (
	TiposProjeto = []string{"git", "pasta"}
	Locais       = []string{"pasta", "copia"}
	Papeis       = []string{"líder", "dev", "revisor", "testador"}
	Temas        = []string{"escuro", "claro", "leitura", "fosco"}
	Colunas      = []string{"backlog", "trabalhando", "aguardando", "revisao", "concluido"}
	Ferramentas  = []string{"claude", "codex", "gemini", "opencode"}
	// Um agente pode ser uma das ferramentas ou um shell comum.
	TiposAgente = append([]string{"shell"}, Ferramentas...)
	// Uma tarefa do quadro ou uma conversa solta (fora do quadro e da reunião).
	TiposTarefa = []string{TipoTarefa, TipoConversa}
	ModosConta  = []string{"sistema", "separada"}
)

func umDe(campo, valor string, opcoes []string) error {
	for _, o := range opcoes {
		if o == valor {
			return nil
		}
	}
	// "valor inválido para" evita errar a concordância ("coluna inválido").
	return ErrInvalido{fmt.Sprintf("valor inválido para %s: %q", campo, valor)}
}

package dados

import (
	"context"
	"crypto/sha256"
	"database/sql"
	"encoding/hex"
	"errors"
	"strconv"
	"strings"
	"time"
)

type Perfil struct {
	ID       int64  `json:"id"`
	Nome     string `json:"nome"`
	Tema     string `json:"tema"`
	CriadoEm string `json:"criado_em"`
	// AvisoCaptura: mostrar o aviso de segredos antes de capturar um terminal.
	AvisoCaptura bool `json:"aviso_captura"`
	// TempoAgentes: a daily, a sprint, a linha do tempo e a apresentação
	// mostram quanto os agentes trabalharam e esperaram. Desligado por padrão
	// (é informação sensível); os tempos continuam gravados nos eventos.
	TempoAgentes bool `json:"tempo_agentes"`
	// Montador: a lousa da reunião e o slide são montados com IA (um pedido
	// ao Claude Code por tarefa, sem terminal) a cada mudança da tarefa.
	// Ligado por padrão; desligado, fica a montagem simples, sem token.
	Montador bool `json:"montador"`
	// MascoteModelo e MascoteNome: o acabamento da abelha (um de
	// ModelosMascote) e o nome que aparece no balão, no resumo e na abelha
	// fixa. AbelhaFixa: a abelha num programa à parte, por cima das janelas.
	MascoteModelo string `json:"mascote_modelo"`
	MascoteNome   string `json:"mascote_nome"`
	AbelhaFixa    bool   `json:"abelha_fixa"`
	// Ditado: o microfone na caixa de mensagem das tarefas. Desligado por
	// padrão; só liga com o modelo de voz baixado.
	Ditado bool `json:"ditado"`
	// Leitura: como a aba Arquivos mostra o texto lido, "tema;letra;largura"
	// (veja LeituraValida). Vazio é o padrão: o tema do app, 16 e estreita.
	Leitura string `json:"leitura"`
	// Os comandos falados à abelha (veja OpcoesVoz). Tudo desligado por padrão.
	OpcoesVoz
}

// OpcoesVoz são os comandos falados à abelha, cada item ligado à parte.
// Comandos: clicar na abelha (ou o atalho) abre o microfone para um comando.
// Abelha: a resposta também é falada, com a voz da abelha; Efeito põe um
// brilho e um eco curto nela. OuvirNome: a abelha fixa fica ouvindo o nome dela
// para abrir o microfone sozinha, com a Sensibilidade (1 a 9) escolhida.
// PerguntaIA: o que não é um comando fixo vai, como pergunta livre, num
// pedido ao Claude Code (usa tokens da conta). Modelo é o Whisper preferido
// (base ou small; vale o outro se só ele estiver baixado) e PausaMs o
// silêncio que encerra um comando falado.
type OpcoesVoz struct {
	Comandos      bool   `json:"voz_comandos"`
	Abelha        bool   `json:"voz_abelha"`
	Efeito        bool   `json:"voz_efeito"`
	OuvirNome     bool   `json:"voz_nome"`
	Sensibilidade int    `json:"voz_sensibilidade"`
	PerguntaIA    bool   `json:"voz_ia"`
	Modelo        string `json:"voz_modelo"`
	PausaMs       int    `json:"voz_pausa"`
}

// Os modelos do Whisper que o perfil pode preferir; o primeiro é o padrão.
var ModelosWhisper = []string{"base", "small"}

// A pausa que encerra um comando falado: padrão e limites, em milissegundos.
const (
	PausaPadrao = 1200
	PausaMinima = 600
	PausaMaxima = 3000
)

// OpcoesVozPadrao: tudo desligado, a sensibilidade do meio, o Whisper base e a pausa padrão.
func OpcoesVozPadrao() OpcoesVoz {
	return OpcoesVoz{Sensibilidade: SensibilidadePadrao, Modelo: ModelosWhisper[0], PausaMs: PausaPadrao}
}

// SensibilidadePadrao é o meio da escala: nem ouve por engano, nem precisa gritar.
const SensibilidadePadrao = 5

// ModelosMascote são os acabamentos que a tela sabe desenhar; o primeiro é o padrão.
var ModelosMascote = []string{"identidade", "antiga", "meio-termo", "favo", "zangao"}

// NomeMascotePadrao é o nome da abelha de um perfil novo.
const NomeMascotePadrao = "Colmeia"

const colunasDoPerfil = `id, nome, tema, criado_em, aviso_captura, tempo_agentes, montador, mascote_modelo, mascote_nome, abelha_fixa, ditado,
	voz_comandos, voz_abelha, voz_efeito, voz_nome, voz_sensibilidade, voz_ia, voz_modelo, voz_pausa, leitura`

func (p *Perfil) campos() []any {
	return []any{&p.ID, &p.Nome, &p.Tema, &p.CriadoEm, &p.AvisoCaptura, &p.TempoAgentes, &p.Montador, &p.MascoteModelo, &p.MascoteNome, &p.AbelhaFixa, &p.Ditado,
		&p.Comandos, &p.Abelha, &p.Efeito, &p.OuvirNome, &p.Sensibilidade, &p.PerguntaIA, &p.Modelo, &p.PausaMs, &p.Leitura}
}

type Conta struct {
	Ferramenta string `json:"ferramenta"`
	Modo       string `json:"modo"`
}

type Workspace struct {
	ID       int64  `json:"id"`
	PerfilID int64  `json:"perfil_id"`
	Nome     string `json:"nome"`
	// Icone muda com a imagem do workspace ("" sem imagem): a tela busca a
	// imagem de novo quando ele muda.
	Icone string `json:"icone"`
	// ConhecimentoAuto: o que os agentes anotam na base de conhecimento vale
	// sem você aprovar.
	ConhecimentoAuto bool `json:"conhecimento_auto"`
}

type Projeto struct {
	ID          int64  `json:"id"`
	WorkspaceID int64  `json:"workspace_id"`
	Workspace   string `json:"workspace"`
	// WorkspaceRecolhido: o workspace está recolhido na barra lateral.
	WorkspaceRecolhido bool `json:"workspace_recolhido"`
	// WorkspaceIcone e WorkspaceConhecimentoAuto: veja Workspace.
	WorkspaceIcone            string `json:"workspace_icone"`
	WorkspaceConhecimentoAuto bool   `json:"workspace_conhecimento_auto"`
	Nome                      string `json:"nome"`
	Caminho                   string `json:"caminho"`
	// Tipo é "git" (repositório) ou "pasta" (pasta de trabalho sem git, sem branches).
	Tipo         string `json:"tipo"`
	BranchPadrao string `json:"branch_padrao"`
}

type Tarefa struct {
	ID        int64  `json:"id"`
	ProjetoID int64  `json:"projeto_id"`
	Titulo    string `json:"titulo"`
	Coluna    string `json:"coluna"`
	Branch    string `json:"branch"`
	// Local é onde os agentes trabalham: "pasta" (a do projeto) ou "copia"
	// (uma cópia isolada, com a branch da tarefa, no caminho Copia).
	Local        string  `json:"local"`
	Copia        string  `json:"copia"`
	Ordem        float64 `json:"ordem"`
	CriadoEm     string  `json:"criado_em"`
	AtualizadoEm string  `json:"atualizado_em"`
	// ColunaAuto: a última mudança de coluna foi do núcleo, não sua.
	ColunaAuto bool `json:"coluna_auto"`
	// ConcluidaEm é quando a tarefa entrou no Concluído (RFC 3339, UTC) e
	// ConcluidaDia o mesmo instante como dia local ("2026-10-21"), para o
	// quadro mostrar só o concluído de hoje. Vazios fora do Concluído.
	ConcluidaEm  string `json:"concluida_em"`
	ConcluidaDia string `json:"concluida_dia"`
	// Tipo é "tarefa" (no quadro) ou "conversa": uma conversa solta num
	// projeto, sem lugar no quadro, na daily nem na sprint. Agentes,
	// mensagens, anexos, lousa e linha do tempo são os mesmos. Uma conversa
	// pode virar tarefa; o contrário não.
	Tipo string `json:"tipo"`
}

// Os tipos de uma tarefa.
const (
	TipoTarefa   = "tarefa"
	TipoConversa = "conversa"
)

// Conversa diz se a tarefa é uma conversa solta.
func (t Tarefa) Conversa() bool { return t.Tipo == TipoConversa }

// Colunas lidas de uma tarefa, na ordem de escanearTarefa.
const colunasTarefa = `id, projeto_id, titulo, coluna, branch, local, copia, ordem, criado_em, atualizado_em, coluna_auto, concluida_em, tipo`

type escaneavel interface{ Scan(...any) error }

func escanearTarefa(l escaneavel, t *Tarefa) error {
	err := l.Scan(&t.ID, &t.ProjetoID, &t.Titulo, &t.Coluna, &t.Branch, &t.Local, &t.Copia, &t.Ordem, &t.CriadoEm, &t.AtualizadoEm, &t.ColunaAuto, &t.ConcluidaEm, &t.Tipo)
	t.ConcluidaDia = diaLocal(t.ConcluidaEm)
	return err
}

// diaLocal é o dia, no fuso do computador, de um instante RFC 3339 ("" se vazio ou inválido).
func diaLocal(momento string) string {
	if momento == "" {
		return ""
	}
	t, err := time.Parse(time.RFC3339Nano, momento)
	if err != nil {
		return ""
	}
	return t.Local().Format("2006-01-02")
}

// Origens de uma mudança: sua (pela tela), automática (regra do núcleo) ou
// do agente a seu pedido (a ferramenta mover_tarefa), que vale como sua.
const (
	OrigemVoce       = "voce"
	OrigemAutomatica = "automatico"
	OrigemAgente     = "agente"
)

// donoDoProjeto devolve o perfil e o nome do projeto, para o escopo e o texto dos eventos.
func donoDoProjeto(ctx context.Context, tx *transacao, projeto int64) (int64, string, error) {
	var perfil int64
	var nome string
	err := tx.QueryRowContext(ctx, `SELECT w.perfil_id, p.nome FROM projetos p JOIN workspaces w ON w.id = p.workspace_id WHERE p.id = ?`, projeto).Scan(&perfil, &nome)
	if errors.Is(err, sql.ErrNoRows) {
		return 0, "", ErrNaoEncontrado
	}
	return perfil, nome, err
}

// Perfis

func (b *Banco) ListarPerfis(ctx context.Context) ([]Perfil, error) {
	linhas, err := b.db.QueryContext(ctx, `SELECT `+colunasDoPerfil+` FROM perfis ORDER BY nome`)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	perfis := []Perfil{}
	for linhas.Next() {
		var p Perfil
		if err := linhas.Scan(p.campos()...); err != nil {
			return nil, err
		}
		perfis = append(perfis, p)
	}
	return perfis, linhas.Err()
}

func (b *Banco) CriarPerfil(ctx context.Context, nome, tema string) (Perfil, error) {
	nome, err := nomeValido("O nome do perfil", nome, 60)
	if err != nil {
		return Perfil{}, err
	}
	if tema == "" {
		tema = "escuro"
	}
	if err := umDe("tema", tema, Temas); err != nil {
		return Perfil{}, err
	}
	p := Perfil{Nome: nome, Tema: tema, CriadoEm: agora(), AvisoCaptura: true, MascoteModelo: ModelosMascote[0], MascoteNome: NomeMascotePadrao,
		OpcoesVoz: OpcoesVozPadrao()}
	err = b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `INSERT INTO perfis (nome, tema, criado_em) VALUES (?, ?, ?)`, p.Nome, p.Tema, p.CriadoEm)
		if err != nil {
			return traduzir(err)
		}
		p.ID, _ = r.LastInsertId()
		return registrar(ctx, tx, "perfil.criado", Escopo{Perfil: p.ID}, p)
	})
	return p, err
}

func (b *Banco) DefinirTema(ctx context.Context, perfil int64, tema string) error {
	if err := umDe("tema", tema, Temas); err != nil {
		return err
	}
	return b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `UPDATE perfis SET tema = ? WHERE id = ?`, tema, perfil)
		if err != nil {
			return err
		}
		if n, _ := r.RowsAffected(); n == 0 {
			return ErrNaoEncontrado
		}
		return registrar(ctx, tx, "perfil.tema", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "tema": tema})
	})
}

// Perfil devolve um perfil pelo id.
func (b *Banco) Perfil(ctx context.Context, id int64) (Perfil, error) {
	var p Perfil
	err := b.db.QueryRowContext(ctx, `SELECT `+colunasDoPerfil+` FROM perfis WHERE id = ?`, id).Scan(p.campos()...)
	if errors.Is(err, sql.ErrNoRows) {
		return p, ErrNaoEncontrado
	}
	return p, err
}

// DefinirAvisoCaptura liga ou desliga o aviso de segredos antes de capturar.
func (b *Banco) DefinirAvisoCaptura(ctx context.Context, perfil int64, mostrar bool) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `UPDATE perfis SET aviso_captura = ? WHERE id = ?`, mostrar, perfil)
		if err != nil {
			return err
		}
		if n, _ := r.RowsAffected(); n == 0 {
			return ErrNaoEncontrado
		}
		return registrar(ctx, tx, "perfil.aviso_captura", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "mostrar": mostrar})
	})
}

// DefinirTempoAgentes liga ou desliga a exibição do tempo dos agentes no
// registro (daily, sprint, linha do tempo e apresentação) deste perfil.
func (b *Banco) DefinirTempoAgentes(ctx context.Context, perfil int64, mostrar bool) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `UPDATE perfis SET tempo_agentes = ? WHERE id = ?`, mostrar, perfil)
		if err != nil {
			return err
		}
		if n, _ := r.RowsAffected(); n == 0 {
			return ErrNaoEncontrado
		}
		return registrar(ctx, tx, "perfil.tempo_agentes", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "mostrar": mostrar})
	})
}

// DefinirMontador liga ou desliga o montador da reunião com IA do perfil.
func (b *Banco) DefinirMontador(ctx context.Context, perfil int64, ligado bool) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `UPDATE perfis SET montador = ? WHERE id = ?`, ligado, perfil)
		if err != nil {
			return err
		}
		if n, _ := r.RowsAffected(); n == 0 {
			return ErrNaoEncontrado
		}
		return registrar(ctx, tx, "perfil.montador", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "ligado": ligado})
	})
}

// DefinirMascote troca o acabamento e o nome da abelha do perfil. O nome é
// curto (cabe no balão) e numa linha só.
func (b *Banco) DefinirMascote(ctx context.Context, perfil int64, modelo, nome string) error {
	if err := umDe("modelo da abelha", modelo, ModelosMascote); err != nil {
		return err
	}
	nome, err := nomeValido("O nome da abelha", nome, 24)
	if err != nil {
		return err
	}
	return b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `UPDATE perfis SET mascote_modelo = ?, mascote_nome = ? WHERE id = ?`, modelo, nome, perfil)
		if err != nil {
			return err
		}
		if n, _ := r.RowsAffected(); n == 0 {
			return ErrNaoEncontrado
		}
		return registrar(ctx, tx, "perfil.mascote", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "modelo": modelo, "nome": nome})
	})
}

// DefinirAbelhaFixa guarda se a abelha fica fixa na área de trabalho. O
// programa da abelha escuta o evento e sai quando ela é desligada.
// LeituraValida confere a preferência de leitura: "tema;letra;largura",
// com o tema app, escuro, claro ou leitura, a letra de 13 a 22 e a largura
// estreita ou larga. Vazio também vale (o padrão).
func LeituraValida(v string) bool {
	if v == "" {
		return true
	}
	partes := strings.Split(v, ";")
	if len(partes) != 3 {
		return false
	}
	switch partes[0] {
	case "app", "escuro", "claro", "leitura":
	default:
		return false
	}
	letra, err := strconv.Atoi(partes[1])
	if err != nil || letra < 13 || letra > 22 {
		return false
	}
	return partes[2] == "estreita" || partes[2] == "larga"
}

// DefinirLeitura grava como a aba Arquivos mostra o texto lido.
func (b *Banco) DefinirLeitura(ctx context.Context, perfil int64, leitura string) error {
	if !LeituraValida(leitura) {
		return ErrInvalido{Motivo: "Preferência de leitura inválida."}
	}
	return b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `UPDATE perfis SET leitura = ? WHERE id = ?`, leitura, perfil)
		if err != nil {
			return err
		}
		if n, _ := r.RowsAffected(); n == 0 {
			return ErrNaoEncontrado
		}
		return registrar(ctx, tx, "perfil.leitura", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "leitura": leitura})
	})
}

func (b *Banco) DefinirAbelhaFixa(ctx context.Context, perfil int64, ligada bool) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `UPDATE perfis SET abelha_fixa = ? WHERE id = ?`, ligada, perfil)
		if err != nil {
			return err
		}
		if n, _ := r.RowsAffected(); n == 0 {
			return ErrNaoEncontrado
		}
		return registrar(ctx, tx, "perfil.abelha_fixa", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "ligada": ligada})
	})
}

// DefinirDitado liga ou desliga o ditado por voz do perfil. Quem confere se
// o modelo está baixado é a API, que conhece o modelo.
func (b *Banco) DefinirDitado(ctx context.Context, perfil int64, ligado bool) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `UPDATE perfis SET ditado = ? WHERE id = ?`, ligado, perfil)
		if err != nil {
			return err
		}
		if n, _ := r.RowsAffected(); n == 0 {
			return ErrNaoEncontrado
		}
		return registrar(ctx, tx, "perfil.ditado", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "ligado": ligado})
	})
}

// DefinirVoz grava as opções dos comandos falados do perfil. Quem confere
// se os modelos estão baixados (e se o nome da abelha já tem gravações) é a
// API; aqui a sensibilidade (1 a 9), o modelo (da lista) e a pausa (0,6 a 3 s).
func (b *Banco) DefinirVoz(ctx context.Context, perfil int64, o OpcoesVoz) error {
	if o.Sensibilidade < 1 || o.Sensibilidade > 9 {
		return ErrInvalido{Motivo: "A sensibilidade vai de 1 a 9."}
	}
	if o.Modelo == "" {
		o.Modelo = ModelosWhisper[0]
	}
	if err := umDe("modelo de voz", o.Modelo, ModelosWhisper); err != nil {
		return err
	}
	if o.PausaMs == 0 {
		o.PausaMs = PausaPadrao
	}
	if o.PausaMs < PausaMinima || o.PausaMs > PausaMaxima {
		return ErrInvalido{Motivo: "A pausa que encerra o comando vai de 0,6 a 3 segundos."}
	}
	return b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `UPDATE perfis SET voz_comandos = ?, voz_abelha = ?, voz_efeito = ?, voz_nome = ?, voz_sensibilidade = ?, voz_ia = ?,
			voz_modelo = ?, voz_pausa = ? WHERE id = ?`,
			o.Comandos, o.Abelha, o.Efeito, o.OuvirNome, o.Sensibilidade, o.PerguntaIA, o.Modelo, o.PausaMs, perfil)
		if err != nil {
			return err
		}
		if n, _ := r.RowsAffected(); n == 0 {
			return ErrNaoEncontrado
		}
		return registrar(ctx, tx, "perfil.voz", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "voz": o})
	})
}

// PerfisComDitado são os perfis com o ditado ligado (para desligar todos
// quando o modelo sai do disco).
func (b *Banco) PerfisComDitado(ctx context.Context) ([]int64, error) {
	linhas, err := b.db.QueryContext(ctx, `SELECT id FROM perfis WHERE ditado = 1 ORDER BY id`)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	var ids []int64
	for linhas.Next() {
		var id int64
		if err := linhas.Scan(&id); err != nil {
			return nil, err
		}
		ids = append(ids, id)
	}
	return ids, linhas.Err()
}

func (b *Banco) existePerfil(ctx context.Context, perfil int64) error {
	var um int
	err := b.db.QueryRowContext(ctx, `SELECT 1 FROM perfis WHERE id = ?`, perfil).Scan(&um)
	if errors.Is(err, sql.ErrNoRows) {
		return ErrNaoEncontrado
	}
	return err
}

// Contas de IA

func (b *Banco) ListarContas(ctx context.Context, perfil int64) ([]Conta, error) {
	if err := b.existePerfil(ctx, perfil); err != nil {
		return nil, err
	}
	linhas, err := b.db.QueryContext(ctx, `SELECT ferramenta, modo FROM contas_ia WHERE perfil_id = ? ORDER BY ferramenta`, perfil)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	contas := []Conta{}
	for linhas.Next() {
		var c Conta
		if err := linhas.Scan(&c.Ferramenta, &c.Modo); err != nil {
			return nil, err
		}
		contas = append(contas, c)
	}
	return contas, linhas.Err()
}

// DefinirContas troca a lista inteira de ferramentas do perfil.
func (b *Banco) DefinirContas(ctx context.Context, perfil int64, contas []Conta) error {
	if err := b.existePerfil(ctx, perfil); err != nil {
		return err
	}
	vistas := map[string]bool{}
	for _, c := range contas {
		if err := umDe("ferramenta", c.Ferramenta, Ferramentas); err != nil {
			return err
		}
		if err := umDe("modo da conta", c.Modo, ModosConta); err != nil {
			return err
		}
		if vistas[c.Ferramenta] {
			return ErrInvalido{"ferramenta repetida: " + c.Ferramenta}
		}
		vistas[c.Ferramenta] = true
	}
	return b.emTransacao(ctx, func(tx *transacao) error {
		if _, err := tx.ExecContext(ctx, `DELETE FROM contas_ia WHERE perfil_id = ?`, perfil); err != nil {
			return err
		}
		for _, c := range contas {
			if _, err := tx.ExecContext(ctx, `INSERT INTO contas_ia (perfil_id, ferramenta, modo) VALUES (?, ?, ?)`, perfil, c.Ferramenta, c.Modo); err != nil {
				return err
			}
		}
		return registrar(ctx, tx, "perfil.contas", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "contas": contas})
	})
}

// Workspaces

func (b *Banco) ListarWorkspaces(ctx context.Context, perfil int64) ([]Workspace, error) {
	if err := b.existePerfil(ctx, perfil); err != nil {
		return nil, err
	}
	linhas, err := b.db.QueryContext(ctx, `SELECT `+colunasWorkspace+` FROM workspaces WHERE perfil_id = ? ORDER BY nome`, perfil)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	lista := []Workspace{}
	for linhas.Next() {
		var w Workspace
		if err := linhas.Scan(&w.ID, &w.PerfilID, &w.Nome, &w.Icone, &w.ConhecimentoAuto); err != nil {
			return nil, err
		}
		lista = append(lista, w)
	}
	return lista, linhas.Err()
}

func (b *Banco) CriarWorkspace(ctx context.Context, perfil int64, nome string) (Workspace, error) {
	nome, err := nomeValido("O nome do workspace", nome, 60)
	if err != nil {
		return Workspace{}, err
	}
	if err := b.existePerfil(ctx, perfil); err != nil {
		return Workspace{}, err
	}
	w := Workspace{PerfilID: perfil, Nome: nome}
	err = b.emTransacao(ctx, func(tx *transacao) error {
		r, err := tx.ExecContext(ctx, `INSERT INTO workspaces (perfil_id, nome) VALUES (?, ?)`, perfil, nome)
		if err != nil {
			return traduzir(err)
		}
		w.ID, _ = r.LastInsertId()
		return registrar(ctx, tx, "workspace.criado", Escopo{Perfil: perfil}, w)
	})
	return w, err
}

const colunasWorkspace = `id, perfil_id, nome, icone_versao, conhecimento_auto`

func (b *Banco) Workspace(ctx context.Context, id int64) (Workspace, error) {
	var w Workspace
	err := b.db.QueryRowContext(ctx, `SELECT `+colunasWorkspace+` FROM workspaces WHERE id = ?`, id).
		Scan(&w.ID, &w.PerfilID, &w.Nome, &w.Icone, &w.ConhecimentoAuto)
	if errors.Is(err, sql.ErrNoRows) {
		return w, ErrNaoEncontrado
	}
	return w, err
}

// MudancaWorkspace traz só o que muda; nil fica como está.
type MudancaWorkspace struct {
	Nome             *string
	ConhecimentoAuto *bool
}

// EditarWorkspace troca o nome ou a aprovação automática da base de conhecimento.
func (b *Banco) EditarWorkspace(ctx context.Context, id int64, m MudancaWorkspace) (Workspace, error) {
	if m.Nome != nil {
		nome, err := nomeValido("O nome do workspace", *m.Nome, 60)
		if err != nil {
			return Workspace{}, err
		}
		m.Nome = &nome
	}
	var w Workspace
	err := b.emTransacao(ctx, func(tx *transacao) error {
		if m.Nome != nil {
			if _, err := tx.ExecContext(ctx, `UPDATE workspaces SET nome = ? WHERE id = ?`, *m.Nome, id); err != nil {
				return traduzir(err)
			}
		}
		if m.ConhecimentoAuto != nil {
			if _, err := tx.ExecContext(ctx, `UPDATE workspaces SET conhecimento_auto = ? WHERE id = ?`, *m.ConhecimentoAuto, id); err != nil {
				return err
			}
		}
		return workspaceMudou(ctx, tx, id, &w)
	})
	return w, err
}

// workspaceMudou relê o workspace e registra o evento com ele inteiro.
func workspaceMudou(ctx context.Context, tx *transacao, id int64, w *Workspace) error {
	err := tx.QueryRowContext(ctx, `SELECT `+colunasWorkspace+` FROM workspaces WHERE id = ?`, id).
		Scan(&w.ID, &w.PerfilID, &w.Nome, &w.Icone, &w.ConhecimentoAuto)
	if errors.Is(err, sql.ErrNoRows) {
		return ErrNaoEncontrado
	}
	if err != nil {
		return err
	}
	return registrar(ctx, tx, "workspace.mudou", Escopo{Perfil: w.PerfilID}, w)
}

// GravarIconeWorkspace guarda a imagem já reduzida (nil tira a imagem).
func (b *Banco) GravarIconeWorkspace(ctx context.Context, id int64, png []byte) (Workspace, error) {
	versao := ""
	if png != nil {
		soma := sha256.Sum256(png)
		versao = hex.EncodeToString(soma[:8])
	}
	var w Workspace
	err := b.emTransacao(ctx, func(tx *transacao) error {
		if _, err := tx.ExecContext(ctx, `UPDATE workspaces SET icone = ?, icone_versao = ? WHERE id = ?`, png, versao, id); err != nil {
			return err
		}
		return workspaceMudou(ctx, tx, id, &w)
	})
	return w, err
}

// IconeWorkspace devolve o PNG da imagem do workspace (nil sem imagem).
func (b *Banco) IconeWorkspace(ctx context.Context, id int64) ([]byte, error) {
	var png []byte
	err := b.db.QueryRowContext(ctx, `SELECT icone FROM workspaces WHERE id = ?`, id).Scan(&png)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, ErrNaoEncontrado
	}
	return png, err
}

// RecolherWorkspace guarda se o workspace fica recolhido na barra lateral.
func (b *Banco) RecolherWorkspace(ctx context.Context, workspace int64, recolhido bool) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		var perfil int64
		err := tx.QueryRowContext(ctx, `SELECT perfil_id FROM workspaces WHERE id = ?`, workspace).Scan(&perfil)
		if errors.Is(err, sql.ErrNoRows) {
			return ErrNaoEncontrado
		}
		if err != nil {
			return err
		}
		if _, err := tx.ExecContext(ctx, `UPDATE workspaces SET recolhido = ? WHERE id = ?`, recolhido, workspace); err != nil {
			return err
		}
		return registrar(ctx, tx, "workspace.recolhido", Escopo{Perfil: perfil}, map[string]any{"perfil": perfil, "workspace": workspace, "recolhido": recolhido})
	})
}

// Projetos

func (b *Banco) ListarProjetos(ctx context.Context, perfil int64) ([]Projeto, error) {
	if err := b.existePerfil(ctx, perfil); err != nil {
		return nil, err
	}
	linhas, err := b.db.QueryContext(ctx, `
		SELECT p.id, p.workspace_id, w.nome, w.recolhido, w.icone_versao, w.conhecimento_auto, p.nome, p.caminho, p.tipo, p.branch_padrao
		FROM projetos p JOIN workspaces w ON w.id = p.workspace_id
		WHERE w.perfil_id = ? ORDER BY w.nome, p.nome`, perfil)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	lista := []Projeto{}
	for linhas.Next() {
		var p Projeto
		if err := linhas.Scan(&p.ID, &p.WorkspaceID, &p.Workspace, &p.WorkspaceRecolhido, &p.WorkspaceIcone, &p.WorkspaceConhecimentoAuto, &p.Nome, &p.Caminho, &p.Tipo, &p.BranchPadrao); err != nil {
			return nil, err
		}
		lista = append(lista, p)
	}
	return lista, linhas.Err()
}

func (b *Banco) Projeto(ctx context.Context, id int64) (Projeto, error) {
	var p Projeto
	err := b.db.QueryRowContext(ctx, `
		SELECT p.id, p.workspace_id, w.nome, w.recolhido, w.icone_versao, w.conhecimento_auto, p.nome, p.caminho, p.tipo, p.branch_padrao
		FROM projetos p JOIN workspaces w ON w.id = p.workspace_id WHERE p.id = ?`, id).
		Scan(&p.ID, &p.WorkspaceID, &p.Workspace, &p.WorkspaceRecolhido, &p.WorkspaceIcone, &p.WorkspaceConhecimentoAuto, &p.Nome, &p.Caminho, &p.Tipo, &p.BranchPadrao)
	if errors.Is(err, sql.ErrNoRows) {
		return p, ErrNaoEncontrado
	}
	return p, err
}

// CriarProjeto grava um projeto já validado (a API confere a pasta e se ela
// é um repositório git). Uma pasta sem git não tem branch padrão.
func (b *Banco) CriarProjeto(ctx context.Context, workspace int64, nome, caminho, tipo, branchPadrao string) (Projeto, error) {
	nome, err := nomeValido("O nome do projeto", nome, 80)
	if err != nil {
		return Projeto{}, err
	}
	if err := umDe("tipo de projeto", tipo, TiposProjeto); err != nil {
		return Projeto{}, err
	}
	if tipo == "git" {
		if err := BranchValida(branchPadrao); err != nil {
			return Projeto{}, err
		}
	} else {
		branchPadrao = ""
	}
	p := Projeto{WorkspaceID: workspace, Nome: nome, Caminho: caminho, Tipo: tipo, BranchPadrao: branchPadrao}
	err = b.emTransacao(ctx, func(tx *transacao) error {
		var perfil int64
		if err := tx.QueryRowContext(ctx, `SELECT nome, perfil_id FROM workspaces WHERE id = ?`, workspace).Scan(&p.Workspace, &perfil); err != nil {
			if errors.Is(err, sql.ErrNoRows) {
				return ErrNaoEncontrado
			}
			return err
		}
		r, err := tx.ExecContext(ctx, `INSERT INTO projetos (workspace_id, nome, caminho, tipo, branch_padrao) VALUES (?, ?, ?, ?, ?)`, workspace, nome, caminho, tipo, branchPadrao)
		if err != nil {
			return traduzir(err)
		}
		p.ID, _ = r.LastInsertId()
		return registrar(ctx, tx, "projeto.criado", Escopo{Perfil: perfil, Projeto: p.ID}, p)
	})
	return p, err
}

// RemoverProjeto tira o projeto (e suas tarefas) da Colmeia. A pasta não é tocada.
func (b *Banco) RemoverProjeto(ctx context.Context, id int64) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		perfil, nome, err := donoDoProjeto(ctx, tx, id)
		if err != nil {
			return err
		}
		if _, err := tx.ExecContext(ctx, `DELETE FROM projetos WHERE id = ?`, id); err != nil {
			return err
		}
		return registrar(ctx, tx, "projeto.removido", Escopo{Perfil: perfil, Projeto: id}, map[string]any{"projeto": id, "projeto_nome": nome})
	})
}

// RemoverWorkspace tira o workspace da Colmeia com os projetos, as tarefas,
// a lousa, a base de conhecimento e as rotinas dele. As pastas não são
// tocadas e o histórico (os eventos) fica: a daily e a sprint continuam
// mostrando o que foi feito. Cada projeto sai com o seu "projeto.removido",
// como se tivesse sido tirado à mão, e o workspace por último.
func (b *Banco) RemoverWorkspace(ctx context.Context, id int64) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		var perfil int64
		var nome string
		err := tx.QueryRowContext(ctx, `SELECT perfil_id, nome FROM workspaces WHERE id = ?`, id).Scan(&perfil, &nome)
		if errors.Is(err, sql.ErrNoRows) {
			return ErrNaoEncontrado
		}
		if err != nil {
			return err
		}
		linhas, err := tx.QueryContext(ctx, `SELECT id, nome FROM projetos WHERE workspace_id = ? ORDER BY id`, id)
		if err != nil {
			return err
		}
		type projeto struct {
			id   int64
			nome string
		}
		var projetos []projeto
		for linhas.Next() {
			var p projeto
			if err := linhas.Scan(&p.id, &p.nome); err != nil {
				linhas.Close()
				return err
			}
			projetos = append(projetos, p)
		}
		linhas.Close()
		if err := linhas.Err(); err != nil {
			return err
		}
		for _, p := range projetos {
			if _, err := tx.ExecContext(ctx, `DELETE FROM projetos WHERE id = ?`, p.id); err != nil {
				return err
			}
			if err := registrar(ctx, tx, "projeto.removido", Escopo{Perfil: perfil, Projeto: p.id}, map[string]any{"projeto": p.id, "projeto_nome": p.nome}); err != nil {
				return err
			}
		}
		if _, err := tx.ExecContext(ctx, `DELETE FROM workspaces WHERE id = ?`, id); err != nil {
			return err
		}
		return registrar(ctx, tx, "workspace.removido", Escopo{Perfil: perfil}, map[string]any{"workspace": id, "nome": nome, "projetos": len(projetos)})
	})
}

// Tarefas

func (b *Banco) ListarTarefas(ctx context.Context, projeto int64) ([]Tarefa, error) {
	if _, err := b.Projeto(ctx, projeto); err != nil {
		return nil, err
	}
	return b.listarTarefas(ctx, `SELECT `+colunasTarefa+` FROM tarefas WHERE projeto_id = ? ORDER BY coluna, ordem`, projeto)
}

// ListarTarefasDoPerfil traz as tarefas de todos os projetos do perfil de uma vez.
func (b *Banco) ListarTarefasDoPerfil(ctx context.Context, perfil int64) ([]Tarefa, error) {
	return b.listarTarefas(ctx, `SELECT `+prefixar("t.", colunasTarefa)+` FROM tarefas t
		JOIN projetos p ON p.id = t.projeto_id JOIN workspaces w ON w.id = p.workspace_id
		WHERE w.perfil_id = ? ORDER BY t.coluna, t.ordem`, perfil)
}

func (b *Banco) listarTarefas(ctx context.Context, consulta string, arg any) ([]Tarefa, error) {
	linhas, err := b.db.QueryContext(ctx, consulta, arg)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	lista := []Tarefa{}
	for linhas.Next() {
		var t Tarefa
		if err := escanearTarefa(linhas, &t); err != nil {
			return nil, err
		}
		lista = append(lista, t)
	}
	return lista, linhas.Err()
}

// prefixar põe o apelido da tabela em cada coluna de uma lista fixa daqui.
func prefixar(apelido, colunas string) string {
	partes := strings.Split(colunas, ", ")
	for i := range partes {
		partes[i] = apelido + partes[i]
	}
	return strings.Join(partes, ", ")
}

// CriarTarefa grava a tarefa. Numa pasta sem git ela não tem branch e os
// agentes trabalham direto na pasta. A cópia isolada é criada pela API, que
// depois grava o caminho com DefinirCopia.
func (b *Banco) CriarTarefa(ctx context.Context, projeto int64, titulo, branch, local string) (Tarefa, error) {
	return b.CriarTarefaDoTipo(ctx, projeto, titulo, branch, local, TipoTarefa)
}

// CriarTarefaDoTipo é CriarTarefa para uma tarefa ou uma conversa solta
// (tipo vazio é tarefa). A conversa nasce no Backlog, sempre na pasta do
// projeto, e num repositório sem branch dada fica na branch padrão dele.
func (b *Banco) CriarTarefaDoTipo(ctx context.Context, projeto int64, titulo, branch, local, tipo string) (Tarefa, error) {
	titulo, err := nomeValido("O título da tarefa", titulo, 200)
	if err != nil {
		return Tarefa{}, err
	}
	if tipo == "" {
		tipo = TipoTarefa
	}
	if err := umDe("tipo da tarefa", tipo, TiposTarefa); err != nil {
		return Tarefa{}, err
	}
	p, err := b.Projeto(ctx, projeto)
	if err != nil {
		return Tarefa{}, err
	}
	if local == "" {
		local = "pasta"
	}
	if tipo == TipoConversa {
		if local != "pasta" {
			return Tarefa{}, ErrInvalido{"uma conversa trabalha na pasta do projeto, sem cópia isolada"}
		}
		if p.Tipo != "pasta" && branch == "" {
			branch = p.BranchPadrao
		}
	}
	if err := umDe("local da tarefa", local, Locais); err != nil {
		return Tarefa{}, err
	}
	if p.Tipo == "pasta" {
		if branch != "" || local != "pasta" {
			return Tarefa{}, ErrInvalido{"uma pasta sem git não tem branches nem cópias isoladas"}
		}
	} else if err := BranchValida(branch); err != nil {
		return Tarefa{}, err
	}
	momento := agora()
	t := Tarefa{ProjetoID: projeto, Titulo: titulo, Coluna: "backlog", Branch: branch, Local: local, CriadoEm: momento, AtualizadoEm: momento, Tipo: tipo}
	err = b.emTransacao(ctx, func(tx *transacao) error {
		dono, _, err := donoDoProjeto(ctx, tx, projeto)
		if err != nil {
			return err
		}
		// A tarefa nova vai para o fim do Backlog.
		if err := tx.QueryRowContext(ctx, `SELECT COALESCE(MAX(ordem), 0) + 1 FROM tarefas WHERE projeto_id = ? AND coluna = 'backlog'`, projeto).Scan(&t.Ordem); err != nil {
			return err
		}
		r, err := tx.ExecContext(ctx, `INSERT INTO tarefas (projeto_id, titulo, coluna, branch, local, ordem, criado_em, atualizado_em, tipo) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
			t.ProjetoID, t.Titulo, t.Coluna, t.Branch, t.Local, t.Ordem, t.CriadoEm, t.AtualizadoEm, t.Tipo)
		if err != nil {
			return err
		}
		t.ID, _ = r.LastInsertId()
		return registrar(ctx, tx, "tarefa.criada", Escopo{Perfil: dono, Projeto: projeto, Tarefa: t.ID}, struct {
			Tarefa
			ProjetoNome string `json:"projeto_nome"`
		}{t, p.Nome})
	})
	return t, err
}

// Mudanca traz só os campos que mudam; nil fica como está. Tipo só vai de
// "conversa" para "tarefa" (a conversa vira tarefa, na coluna em que está).
type Mudanca struct {
	Titulo *string `json:"titulo"`
	Coluna *string `json:"coluna"`
	Branch *string `json:"branch"`
	Tipo   *string `json:"tipo,omitempty"`
}

// AtualizarTarefa aplica a mudança. `origem` diz se veio de você (pela tela)
// ou de uma regra do núcleo; só a mudança automática de coluna pode ser
// desfeita sozinha depois (veja ColunaAuto).
func (b *Banco) AtualizarTarefa(ctx context.Context, id int64, m Mudanca, origem string) (Tarefa, error) {
	if m.Titulo != nil {
		titulo, err := nomeValido("O título da tarefa", *m.Titulo, 200)
		if err != nil {
			return Tarefa{}, err
		}
		m.Titulo = &titulo
	}
	if m.Coluna != nil {
		if err := umDe("coluna", *m.Coluna, Colunas); err != nil {
			return Tarefa{}, err
		}
	}
	if m.Branch != nil && *m.Branch != "" {
		if err := BranchValida(*m.Branch); err != nil {
			return Tarefa{}, err
		}
	}
	if err := umDe("origem", origem, []string{OrigemVoce, OrigemAutomatica, OrigemAgente}); err != nil {
		return Tarefa{}, err
	}
	if m.Tipo != nil {
		if err := umDe("tipo da tarefa", *m.Tipo, TiposTarefa); err != nil {
			return Tarefa{}, err
		}
	}
	var t Tarefa
	err := b.emTransacao(ctx, func(tx *transacao) error {
		err := escanearTarefa(tx.QueryRowContext(ctx, `SELECT `+colunasTarefa+` FROM tarefas WHERE id = ?`, id), &t)
		if errors.Is(err, sql.ErrNoRows) {
			return ErrNaoEncontrado
		}
		if err != nil {
			return err
		}
		perfil, nomeProjeto, err := donoDoProjeto(ctx, tx, t.ProjetoID)
		if err != nil {
			return err
		}
		// Uma conversa não anda sozinha no quadro: ela não está nele.
		if t.Conversa() && origem == OrigemAutomatica && m.Coluna != nil {
			m.Coluna = nil
			if m.Titulo == nil && m.Branch == nil && m.Tipo == nil {
				return nil
			}
		}
		virou := false
		if m.Tipo != nil && *m.Tipo != t.Tipo {
			if *m.Tipo != TipoTarefa {
				return ErrInvalido{"uma tarefa não volta a ser conversa"}
			}
			t.Tipo, virou = TipoTarefa, true
		}
		antes := t.Coluna
		if m.Titulo != nil {
			t.Titulo = *m.Titulo
		}
		if m.Branch != nil && *m.Branch != t.Branch {
			// A branch de uma cópia isolada é a da cópia; a de uma pasta sem git não existe.
			var tipo string
			if err := tx.QueryRowContext(ctx, `SELECT tipo FROM projetos WHERE id = ?`, t.ProjetoID).Scan(&tipo); err != nil {
				return err
			}
			if t.Local == "copia" || (tipo == "pasta") != (*m.Branch == "") {
				return ErrInvalido{"a branch desta tarefa não pode ser trocada"}
			}
			t.Branch = *m.Branch
		}
		if m.Coluna != nil && *m.Coluna != t.Coluna {
			// Mudou de coluna: vai para o fim da coluna de destino.
			t.Coluna = *m.Coluna
			t.ColunaAuto = origem == OrigemAutomatica
			// Entrando no Concluído a tarefa marca a hora; saindo, esquece.
			t.ConcluidaEm = ""
			if t.Coluna == "concluido" {
				t.ConcluidaEm = agora()
			}
			t.ConcluidaDia = diaLocal(t.ConcluidaEm)
			if err := tx.QueryRowContext(ctx, `SELECT COALESCE(MAX(ordem), 0) + 1 FROM tarefas WHERE projeto_id = ? AND coluna = ?`, t.ProjetoID, t.Coluna).Scan(&t.Ordem); err != nil {
				return err
			}
		}
		t.AtualizadoEm = agora()
		if _, err := tx.ExecContext(ctx, `UPDATE tarefas SET titulo = ?, coluna = ?, branch = ?, ordem = ?, atualizado_em = ?, coluna_auto = ?, concluida_em = ?, tipo = ? WHERE id = ?`,
			t.Titulo, t.Coluna, t.Branch, t.Ordem, t.AtualizadoEm, t.ColunaAuto, t.ConcluidaEm, t.Tipo, t.ID); err != nil {
			return err
		}
		// A tarefa inteira vai no evento: a linha do tempo não depende de ela
		// ainda existir, e a tela atualiza o cartão sem pedir de novo. A
		// conversa que vira tarefa tem um evento próprio, com o mesmo conteúdo.
		tipoEvento := "tarefa.atualizada"
		if virou {
			tipoEvento = "tarefa.virou_tarefa"
		}
		return registrar(ctx, tx, tipoEvento, Escopo{Perfil: perfil, Projeto: t.ProjetoID, Tarefa: t.ID}, map[string]any{
			"tarefa": t, "mudanca": m, "coluna_antes": antes, "origem": origem, "projeto_nome": nomeProjeto,
		})
	})
	return t, err
}

// TransferirTarefa leva a tarefa para outro projeto do mesmo perfil, na mesma
// coluna, no fim dela. As notas, a lousa, os anexos, os pedidos e a linha do
// tempo são da tarefa e vão junto. A branch passa a ser `branch`: a API manda
// vazia quando a de antes não existe no destino (ou ele é uma pasta sem git).
// A API também confere antes que a tarefa não tem agentes nem cópia isolada.
func (b *Banco) TransferirTarefa(ctx context.Context, id, projeto int64, branch, origem string) (Tarefa, error) {
	if branch != "" {
		if err := BranchValida(branch); err != nil {
			return Tarefa{}, err
		}
	}
	if err := umDe("origem", origem, []string{OrigemVoce, OrigemAgente}); err != nil {
		return Tarefa{}, err
	}
	var t Tarefa
	err := b.emTransacao(ctx, func(tx *transacao) error {
		err := escanearTarefa(tx.QueryRowContext(ctx, `SELECT `+colunasTarefa+` FROM tarefas WHERE id = ?`, id), &t)
		if errors.Is(err, sql.ErrNoRows) {
			return ErrNaoEncontrado
		}
		if err != nil {
			return err
		}
		if t.ProjetoID == projeto {
			return ErrInvalido{"a tarefa já está nesse projeto"}
		}
		if t.Local == "copia" {
			return ErrInvalido{"uma tarefa com cópia isolada não muda de projeto"}
		}
		perfilDe, nomeDe, err := donoDoProjeto(ctx, tx, t.ProjetoID)
		if err != nil {
			return err
		}
		perfilPara, nomePara, err := donoDoProjeto(ctx, tx, projeto)
		if errors.Is(err, ErrNaoEncontrado) {
			return ErrInvalido{"o projeto de destino não existe"}
		}
		if err != nil {
			return err
		}
		if perfilDe != perfilPara {
			return ErrInvalido{"a tarefa só muda para um projeto do mesmo perfil"}
		}
		var tipo string
		if err := tx.QueryRowContext(ctx, `SELECT tipo FROM projetos WHERE id = ?`, projeto).Scan(&tipo); err != nil {
			return err
		}
		if tipo == "pasta" && branch != "" {
			return ErrInvalido{"uma pasta sem git não tem branches"}
		}
		de := t.ProjetoID
		t.ProjetoID, t.Branch, t.AtualizadoEm = projeto, branch, agora()
		if err := tx.QueryRowContext(ctx, `SELECT COALESCE(MAX(ordem), 0) + 1 FROM tarefas WHERE projeto_id = ? AND coluna = ?`, projeto, t.Coluna).Scan(&t.Ordem); err != nil {
			return err
		}
		if _, err := tx.ExecContext(ctx, `UPDATE tarefas SET projeto_id = ?, branch = ?, ordem = ?, atualizado_em = ? WHERE id = ?`,
			t.ProjetoID, t.Branch, t.Ordem, t.AtualizadoEm, t.ID); err != nil {
			return err
		}
		// O evento fica no projeto de destino: é lá que a tarefa está daqui em diante.
		return registrar(ctx, tx, "tarefa.transferida", Escopo{Perfil: perfilPara, Projeto: projeto, Tarefa: t.ID}, map[string]any{
			"tarefa": t, "de": de, "de_nome": nomeDe, "projeto_nome": nomePara, "origem": origem,
		})
	})
	return t, err
}

// Tarefa devolve a tarefa com o projeto dela e o perfil a que pertence.
func (b *Banco) Tarefa(ctx context.Context, id int64) (Tarefa, Projeto, int64, error) {
	var t Tarefa
	err := escanearTarefa(b.db.QueryRowContext(ctx, `SELECT `+colunasTarefa+` FROM tarefas WHERE id = ?`, id), &t)
	if errors.Is(err, sql.ErrNoRows) {
		return t, Projeto{}, 0, ErrNaoEncontrado
	}
	if err != nil {
		return t, Projeto{}, 0, err
	}
	p, err := b.Projeto(ctx, t.ProjetoID)
	if err != nil {
		return t, p, 0, err
	}
	var perfil int64
	err = b.db.QueryRowContext(ctx, `SELECT perfil_id FROM workspaces WHERE id = ?`, p.WorkspaceID).Scan(&perfil)
	return t, p, perfil, err
}

// DefinirCopia grava onde ficou a cópia isolada da tarefa.
func (b *Banco) DefinirCopia(ctx context.Context, id int64, caminho string) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		if _, err := tx.ExecContext(ctx, `UPDATE tarefas SET copia = ? WHERE id = ?`, caminho, id); err != nil {
			return err
		}
		var t Tarefa
		if err := escanearTarefa(tx.QueryRowContext(ctx, `SELECT `+colunasTarefa+` FROM tarefas WHERE id = ?`, id), &t); err != nil {
			return err
		}
		perfil, _, err := donoDoProjeto(ctx, tx, t.ProjetoID)
		if err != nil {
			return err
		}
		return registrar(ctx, tx, "tarefa.copia", Escopo{Perfil: perfil, Projeto: t.ProjetoID, Tarefa: id}, map[string]any{"tarefa": t, "copia": caminho})
	})
}

// Pasta é onde os agentes da tarefa trabalham.
func (t Tarefa) Pasta(p Projeto) string {
	if t.Local == "copia" && t.Copia != "" {
		return t.Copia
	}
	return p.Caminho
}

func (b *Banco) RemoverTarefa(ctx context.Context, id int64) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		var t Tarefa
		err := escanearTarefa(tx.QueryRowContext(ctx, `SELECT `+colunasTarefa+` FROM tarefas WHERE id = ?`, id), &t)
		if errors.Is(err, sql.ErrNoRows) {
			return ErrNaoEncontrado
		}
		if err != nil {
			return err
		}
		perfil, nomeProjeto, err := donoDoProjeto(ctx, tx, t.ProjetoID)
		if err != nil {
			return err
		}
		if _, err := tx.ExecContext(ctx, `DELETE FROM tarefas WHERE id = ?`, id); err != nil {
			return err
		}
		return registrar(ctx, tx, "tarefa.removida", Escopo{Perfil: perfil, Projeto: t.ProjetoID, Tarefa: id}, map[string]any{
			"tarefa": id, "titulo": t.Titulo, "coluna": t.Coluna, "projeto_id": t.ProjetoID, "projeto_nome": nomeProjeto,
		})
	})
}

// Agentes

type Agente struct {
	ID         int64  `json:"id"`
	TarefaID   int64  `json:"tarefa_id"`
	Ferramenta string `json:"ferramenta"`
	Papel      string `json:"papel"`
	// Sessao é a conversa do Claude Code que o agente retomou, se houver.
	Sessao   string `json:"sessao"`
	CriadoEm string `json:"criado_em"`
}

func (b *Banco) ListarAgentes(ctx context.Context, tarefa int64) ([]Agente, error) {
	linhas, err := b.db.QueryContext(ctx, `SELECT id, tarefa_id, ferramenta, papel, sessao, criado_em FROM agentes WHERE tarefa_id = ? ORDER BY id`, tarefa)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	lista := []Agente{}
	for linhas.Next() {
		var a Agente
		if err := linhas.Scan(&a.ID, &a.TarefaID, &a.Ferramenta, &a.Papel, &a.Sessao, &a.CriadoEm); err != nil {
			return nil, err
		}
		lista = append(lista, a)
	}
	return lista, linhas.Err()
}

// ListarAgentesDoPerfil traz os agentes de todas as tarefas do perfil de uma vez.
func (b *Banco) ListarAgentesDoPerfil(ctx context.Context, perfil int64) ([]Agente, error) {
	linhas, err := b.db.QueryContext(ctx, `
		SELECT a.id, a.tarefa_id, a.ferramenta, a.papel, a.sessao, a.criado_em
		FROM agentes a JOIN tarefas t ON t.id = a.tarefa_id JOIN projetos p ON p.id = t.projeto_id
		JOIN workspaces w ON w.id = p.workspace_id WHERE w.perfil_id = ? ORDER BY a.id`, perfil)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	lista := []Agente{}
	for linhas.Next() {
		var a Agente
		if err := linhas.Scan(&a.ID, &a.TarefaID, &a.Ferramenta, &a.Papel, &a.Sessao, &a.CriadoEm); err != nil {
			return nil, err
		}
		lista = append(lista, a)
	}
	return lista, linhas.Err()
}

// ListarAgentesDoProjeto traz os agentes de todas as tarefas do projeto de uma vez.
func (b *Banco) ListarAgentesDoProjeto(ctx context.Context, projeto int64) ([]Agente, error) {
	if _, err := b.Projeto(ctx, projeto); err != nil {
		return nil, err
	}
	linhas, err := b.db.QueryContext(ctx, `
		SELECT a.id, a.tarefa_id, a.ferramenta, a.papel, a.sessao, a.criado_em
		FROM agentes a JOIN tarefas t ON t.id = a.tarefa_id WHERE t.projeto_id = ? ORDER BY a.id`, projeto)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	lista := []Agente{}
	for linhas.Next() {
		var a Agente
		if err := linhas.Scan(&a.ID, &a.TarefaID, &a.Ferramenta, &a.Papel, &a.Sessao, &a.CriadoEm); err != nil {
			return nil, err
		}
		lista = append(lista, a)
	}
	return lista, linhas.Err()
}

func (b *Banco) Agente(ctx context.Context, id int64) (Agente, error) {
	var a Agente
	err := b.db.QueryRowContext(ctx, `SELECT id, tarefa_id, ferramenta, papel, sessao, criado_em FROM agentes WHERE id = ?`, id).
		Scan(&a.ID, &a.TarefaID, &a.Ferramenta, &a.Papel, &a.Sessao, &a.CriadoEm)
	if errors.Is(err, sql.ErrNoRows) {
		return a, ErrNaoEncontrado
	}
	return a, err
}

// CriarAgente grava o agente; a sessão (já validada pela API) só vale para o Claude Code.
func (b *Banco) CriarAgente(ctx context.Context, tarefa int64, ferramenta, papel, sessao string) (Agente, error) {
	if err := umDe("ferramenta", ferramenta, TiposAgente); err != nil {
		return Agente{}, err
	}
	if err := umDe("papel", papel, Papeis); err != nil {
		return Agente{}, err
	}
	if sessao != "" && ferramenta != "claude" {
		return Agente{}, ErrInvalido{"só o Claude Code retoma uma conversa"}
	}
	a := Agente{TarefaID: tarefa, Ferramenta: ferramenta, Papel: papel, Sessao: sessao, CriadoEm: agora()}
	err := b.emTransacao(ctx, func(tx *transacao) error {
		var projeto int64
		var titulo string
		err := tx.QueryRowContext(ctx, `SELECT projeto_id, titulo FROM tarefas WHERE id = ?`, tarefa).Scan(&projeto, &titulo)
		if errors.Is(err, sql.ErrNoRows) {
			return ErrNaoEncontrado
		}
		if err != nil {
			return err
		}
		perfil, nomeProjeto, err := donoDoProjeto(ctx, tx, projeto)
		if err != nil {
			return err
		}
		r, err := tx.ExecContext(ctx, `INSERT INTO agentes (tarefa_id, ferramenta, papel, sessao, criado_em) VALUES (?, ?, ?, ?, ?)`,
			a.TarefaID, a.Ferramenta, a.Papel, a.Sessao, a.CriadoEm)
		if err != nil {
			if strings.Contains(err.Error(), "FOREIGN KEY") {
				return ErrNaoEncontrado
			}
			return err
		}
		a.ID, _ = r.LastInsertId()
		return registrar(ctx, tx, "agente.criado", Escopo{Perfil: perfil, Projeto: projeto, Tarefa: tarefa, Agente: a.ID}, struct {
			Agente
			Titulo      string `json:"titulo"`
			ProjetoNome string `json:"projeto_nome"`
		}{a, titulo, nomeProjeto})
	})
	return a, err
}

func (b *Banco) RemoverAgente(ctx context.Context, id int64) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		var tarefa, projeto int64
		err := tx.QueryRowContext(ctx, `SELECT a.tarefa_id, t.projeto_id FROM agentes a JOIN tarefas t ON t.id = a.tarefa_id WHERE a.id = ?`, id).Scan(&tarefa, &projeto)
		if errors.Is(err, sql.ErrNoRows) {
			return ErrNaoEncontrado
		}
		if err != nil {
			return err
		}
		perfil, _, err := donoDoProjeto(ctx, tx, projeto)
		if err != nil {
			return err
		}
		if _, err := tx.ExecContext(ctx, `DELETE FROM agentes WHERE id = ?`, id); err != nil {
			return err
		}
		return registrar(ctx, tx, "agente.removido", Escopo{Perfil: perfil, Projeto: projeto, Tarefa: tarefa, Agente: id}, map[string]any{"agente": id, "tarefa": tarefa})
	})
}

// ContextoAgente é o que os eventos de um agente precisam saber dele.
type ContextoAgente struct {
	Agente
	Titulo      string `json:"titulo"`
	ProjetoID   int64  `json:"projeto_id"`
	ProjetoNome string `json:"projeto_nome"`
	Perfil      int64  `json:"-"`
	Coluna      string `json:"-"`
}

// Escopo do agente para os eventos.
func (c ContextoAgente) Escopo() Escopo {
	return Escopo{Perfil: c.Perfil, Projeto: c.ProjetoID, Tarefa: c.TarefaID, Agente: c.ID}
}

// ContextoDoAgente lê o agente com a tarefa, o projeto e o perfil dele.
func (b *Banco) ContextoDoAgente(ctx context.Context, id int64) (ContextoAgente, error) {
	var c ContextoAgente
	err := b.db.QueryRowContext(ctx, `
		SELECT a.id, a.tarefa_id, a.ferramenta, a.papel, a.sessao, a.criado_em, t.titulo, t.coluna, p.id, p.nome, w.perfil_id
		FROM agentes a JOIN tarefas t ON t.id = a.tarefa_id JOIN projetos p ON p.id = t.projeto_id
		JOIN workspaces w ON w.id = p.workspace_id WHERE a.id = ?`, id).
		Scan(&c.ID, &c.TarefaID, &c.Ferramenta, &c.Papel, &c.Sessao, &c.CriadoEm, &c.Titulo, &c.Coluna, &c.ProjetoID, &c.ProjetoNome, &c.Perfil)
	if errors.Is(err, sql.ErrNoRows) {
		return c, ErrNaoEncontrado
	}
	return c, err
}

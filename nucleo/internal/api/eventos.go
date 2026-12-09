package api

import (
	"context"
	"encoding/json"
	"errors"
	"log"
	"net/http"
	"strings"
	"time"

	"github.com/coder/websocket"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/avisos"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/ferramentas"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/terminal"
)

// A tela não manda nada pelo WebSocket de eventos além do fechamento.
const limiteMensagemEventos = 4 << 10

// Mudanças de estado guardadas para o trabalhador antes de serem descartadas.
const filaMudancas = 1024

// hora local curta, para a tela mostrar "desde 14:32" sem lidar com fuso.
func hora(t time.Time) string { return t.Local().Format("15:04") }

func horaDoMomento(momento string) string {
	t, err := time.Parse(time.RFC3339Nano, momento)
	if err != nil {
		return ""
	}
	return hora(t)
}

// dataDoMomento: o dia local, "2026-10-16".
func dataDoMomento(momento string) string {
	t, err := time.Parse(time.RFC3339Nano, momento)
	if err != nil {
		return ""
	}
	return t.Local().Format("2006-01-02")
}

// fimAgente é como um agente terminou, do jeito que a tela mostra. Em é o
// momento completo (RFC 3339, UTC); Data e Hora, o dia e a hora locais, para
// a tela separar o que terminou hoje sem lidar com fuso.
type fimAgente struct {
	Codigo int    `json:"codigo"`
	Erro   bool   `json:"erro"`
	Motivo string `json:"motivo"`
	Em     string `json:"em"`
	Data   string `json:"data"`
	Hora   string `json:"hora"`
	Texto  string `json:"texto"`
}

// classificar decide se o fim de um agente foi erro. Só é erro o que é erro
// de fato: o terminal comum sai com o código do último comando, e Ctrl+C
// (130) é você encerrando.
func classificar(ferramenta string, saida terminal.Saida, pelaColmeia string) (motivo string, erro bool) {
	switch {
	case pelaColmeia != "":
		return pelaColmeia, false
	case ferramenta == "shell", saida.Codigo == 0, saida.Codigo == 130:
		return "terminou", false
	case saida.PorSinal:
		return "interrompido", false
	default:
		return "erro", true
	}
}

func textoDoFim(ferramenta, papel, motivo string, codigo int) string {
	nome := ferramentas.Nome(ferramenta) + " (" + papel + ")"
	switch motivo {
	case "erro":
		return nome + " parou com erro (código " + itoa(codigo) + ")"
	case "interrompido":
		return nome + " foi interrompido"
	case terminal.PeloDesligar:
		return nome + " parou quando o núcleo foi encerrado"
	case terminal.PelaRemocao:
		return nome + " foi parado pela Colmeia"
	}
	if ferramenta == "shell" && codigo != 0 {
		return "Terminal encerrado (código " + itoa(codigo) + ")"
	}
	return nome + " terminou"
}

func itoa(n int) string {
	b, _ := json.Marshal(n)
	return string(b)
}

// Payload gravado em agente.terminou.
type terminouDados struct {
	Agente       int64  `json:"agente"`
	Ferramenta   string `json:"ferramenta"`
	Papel        string `json:"papel"`
	Tarefa       int64  `json:"tarefa"`
	Titulo       string `json:"titulo"`
	ProjetoNome  string `json:"projeto_nome"`
	Codigo       int    `json:"codigo"`
	PorSinal     bool   `json:"por_sinal"`
	Motivo       string `json:"motivo"`
	Erro         bool   `json:"erro"`
	DuracaoS     int64  `json:"duracao_s"`
	TrabalhandoS int64  `json:"trabalhando_s"`
	AguardandoS  int64  `json:"aguardando_s"`
}

func fimDoEvento(e dados.Evento) fimAgente {
	var d terminouDados
	json.Unmarshal(e.Dados, &d)
	return fimAgente{Codigo: d.Codigo, Erro: d.Erro, Motivo: d.Motivo, Em: e.Momento, Data: dataDoMomento(e.Momento), Hora: horaDoMomento(e.Momento),
		Texto: textoDoFim(d.Ferramenta, d.Papel, d.Motivo, d.Codigo)}
}

// Trabalhador das mudanças dos agentes: grava os fins, aplica as regras de
// coluna e publica o estado. Fica fora da leitura dos terminais, que nunca
// espera pelo banco.

type mudancaAgente struct {
	id int64
	m  terminal.Mudanca
}

func (s *Servidor) iniciarTrabalhador() {
	s.mudancas = make(chan mudancaAgente, filaMudancas)
	s.parado = make(chan struct{})
	s.trabalhou = make(chan struct{})
	s.contextos = map[int64]dados.ContextoAgente{}
	s.Agentes.AoMudar = s.aoMudarAgente
	go s.trabalhar()
}

// aoMudarAgente nunca bloqueia a leitura por causa de um estado: se a fila
// encher, o estado se perde (o próximo corrige). O fim espera sua vez.
func (s *Servidor) aoMudarAgente(id int64, m terminal.Mudanca) {
	switch m.Tipo {
	case "estado":
		select {
		case s.mudancas <- mudancaAgente{id, m}:
		default:
			log.Printf("agente %d: estado descartado, fila cheia", id)
		}
	case "terminou":
		select {
		case s.mudancas <- mudancaAgente{id, m}:
		case <-s.parado:
		}
	}
}

func (s *Servidor) trabalhar() {
	defer close(s.trabalhou)
	for {
		select {
		case m := <-s.mudancas:
			s.tratarMudanca(m)
		case <-s.parado:
			for {
				select {
				case m := <-s.mudancas:
					s.tratarMudanca(m)
				default:
					return
				}
			}
		}
	}
}

// Encerrar grava o que ainda falta (o fim dos agentes) antes de o banco fechar.
func (s *Servidor) Encerrar() {
	if s.parado == nil {
		return
	}
	if s.Bancos != nil {
		s.cancelarAprovacoes()
		s.Bancos.FecharTodas()
	}
	close(s.parado)
	<-s.trabalhou
	s.frases.encerrar()
	s.montagens.encerrar()
	s.encerrarRotinas()
	s.muDesenho.Lock()
	if s.Diagramas != nil {
		s.Diagramas.Desenhista.Fechar()
	}
	s.muDesenho.Unlock()
}

func (s *Servidor) guardarContexto(c dados.ContextoAgente) {
	s.muContextos.Lock()
	defer s.muContextos.Unlock()
	s.contextos[c.ID] = c
}

func (s *Servidor) contexto(id int64) (dados.ContextoAgente, bool) {
	s.muContextos.Lock()
	defer s.muContextos.Unlock()
	c, ok := s.contextos[id]
	return c, ok
}

func (s *Servidor) tratarMudanca(mu mudancaAgente) {
	c, ok := s.contexto(mu.id)
	if !ok {
		return
	}
	ctx := context.Background()
	m := mu.m
	switch m.Tipo {
	case "estado":
		if m.Estado == terminal.Aguardando && m.Motivo == terminal.EsperandoResposta {
			s.fecharRespondidos(ctx, c.ID, m.Desde)
		}
		s.Avisos.Publicar(c.Perfil, map[string]any{
			"tipo": "agente.estado", "agente_id": c.ID, "tarefa_id": c.TarefaID,
			"estado": m.Estado, "motivo": m.Motivo, "desde": m.Desde.UTC().Format(time.RFC3339Nano), "desde_hora": hora(m.Desde),
		})
		s.regraDeColuna(ctx, c, m.Estado)
		if m.Estado == terminal.Aguardando && m.Motivo == terminal.EsperandoResposta {
			s.tentarEntregar(c.ID)
			// O agente terminou a vez: o que a reunião mostra da tarefa pode ter mudado.
			s.agendarMontagem(c.Perfil, c.TarefaID, false)
		}
	case "terminou":
		motivo, erro := classificar(c.Ferramenta, m.Saida, m.PelaColmeia)
		d := terminouDados{
			Agente: c.ID, Ferramenta: c.Ferramenta, Papel: c.Papel, Tarefa: c.TarefaID, Titulo: c.Titulo, ProjetoNome: c.ProjetoNome,
			Codigo: m.Saida.Codigo, PorSinal: m.Saida.PorSinal, Motivo: motivo, Erro: erro,
			DuracaoS: int64(m.Duracao.Seconds()), TrabalhandoS: int64(m.Trabalhando.Seconds()), AguardandoS: int64(m.Aguardando.Seconds()),
		}
		if err := s.Banco.Registrar(ctx, "agente.terminou", c.Escopo(), d); err != nil {
			log.Printf("agente %d: gravando o fim: %v", c.ID, err)
		}
		s.regraDoFim(ctx, c, motivo, erro)
		// O token do agente morre com ele; o que ele não respondeu, falhou.
		// (Se ele já foi iniciado de novo, o token e os pedidos são da sessão nova.)
		if !s.Agentes.Ativa(c.ID) {
			s.limparMCP(c.ID)
			s.falharPedidosDoAgente(ctx, c.ID, motivoDaFalha(motivo))
		}
		s.atualizarSeFecharam()
	}
}

// Regras de coluna: a tarefa anda sozinha com os agentes.
//
//	Backlog → Trabalhando      um agente (não o terminal comum) começa (abrirTerminal)
//	Trabalhando ⇄ Aguardando   o agente espera você e volta a trabalhar
//	→ Revisão                  todos os agentes da tarefa terminam bem
//	Revisão → Concluído        um agente com papel revisor termina bem
//
// Terminar bem é sair sem erro e sem ser parado pela Colmeia; o terminal
// comum não conta. Sem revisor, a tarefa fica em Revisão. Mover à mão manda:
// o núcleo só desfaz o Aguardando que ele mesmo pôs (ColunaAuto), não tira
// do Backlog nem do Concluído o que você pôs lá, e não sai de um Aguardando
// seu. Parar o agente pela tela não move nada: a tela pergunta o que fazer.

// regraDeColuna: Trabalhando ⇄ Aguardando, pelo estado do agente.
func (s *Servidor) regraDeColuna(ctx context.Context, c dados.ContextoAgente, estado string) {
	t, _, _, err := s.Banco.Tarefa(ctx, c.TarefaID)
	if err != nil {
		return
	}
	var destino string
	switch {
	case estado == terminal.Aguardando && t.Coluna == "trabalhando":
		destino = "aguardando"
	case estado == terminal.Trabalhando && t.Coluna == "aguardando" && t.ColunaAuto && !s.alguemAguardando(t.ID):
		destino = "trabalhando"
	default:
		return
	}
	s.moverSozinho(ctx, t.ID, destino)
}

// regraDoFim: Revisão e Concluído, quando um agente termina bem.
func (s *Servidor) regraDoFim(ctx context.Context, c dados.ContextoAgente, motivo string, erro bool) {
	if c.Ferramenta == "shell" || motivo != "terminou" || erro || s.Agentes.Ativa(c.ID) {
		return
	}
	t, _, _, err := s.Banco.Tarefa(ctx, c.TarefaID)
	if err != nil {
		return
	}
	var destino string
	switch {
	case t.Coluna == "revisao" && c.Papel == "revisor":
		destino = "concluido"
	case (t.Coluna == "trabalhando" || t.Coluna == "aguardando" && t.ColunaAuto) && s.todosTerminaramBem(ctx, t.ID):
		destino = "revisao"
	default:
		return
	}
	s.moverSozinho(ctx, t.ID, destino)
}

// todosTerminaramBem: nenhum agente da tarefa roda, e o último fim de cada
// um (fora o terminal comum) foi sem erro e sem ser parado pela Colmeia.
func (s *Servidor) todosTerminaramBem(ctx context.Context, tarefa int64) bool {
	agentes, err := s.Banco.ListarAgentes(ctx, tarefa)
	if err != nil {
		return false
	}
	fins, err := s.Banco.UltimosFinsDaTarefa(ctx, tarefa)
	if err != nil {
		return false
	}
	algum := false
	for _, a := range agentes {
		if a.Ferramenta == "shell" {
			continue
		}
		e, ok := fins[a.ID]
		if s.Agentes.Ativa(a.ID) || !ok {
			return false
		}
		var d terminouDados
		if json.Unmarshal(e.Dados, &d) != nil || d.Motivo != "terminou" || d.Erro {
			return false
		}
		algum = true
	}
	return algum
}

func (s *Servidor) moverSozinho(ctx context.Context, tarefa int64, destino string) {
	if _, err := s.Banco.AtualizarTarefa(ctx, tarefa, dados.Mudanca{Coluna: &destino}, dados.OrigemAutomatica); err != nil && !errors.Is(err, dados.ErrNaoEncontrado) {
		log.Printf("tarefa %d: mudança automática de coluna: %v", tarefa, err)
	}
}

// alguemAguardando diz se algum agente rodando na tarefa ainda espera você.
func (s *Servidor) alguemAguardando(tarefa int64) bool {
	for _, sessao := range s.Agentes.Sessoes() {
		if c, ok := s.contexto(sessao.ID); ok && c.TarefaID == tarefa && !sessao.Encerrada() {
			if estado, _, _ := sessao.Estado(); estado == terminal.Aguardando {
				return true
			}
		}
	}
	return false
}

// publicarEventos leva às telas cada evento gravado, já no formato que a tela
// aplica: com o objeto inteiro, para aplicar duas vezes não mudar nada.
func (s *Servidor) publicarEventos(eventos []dados.Evento) {
	for _, e := range eventos {
		if m := s.mensagemDoEvento(e); m != nil {
			m["evento"] = e.ID
			s.Avisos.Publicar(e.Escopo.Perfil, m)
			s.aoGravarParaFrase(e, m)
			s.aoGravarParaMontagem(e)
		}
	}
}

func (s *Servidor) mensagemDoEvento(e dados.Evento) map[string]any {
	ler := func(v any) { json.Unmarshal(e.Dados, v) }
	switch e.Tipo {
	case "projeto.criado":
		var p dados.Projeto
		ler(&p)
		return map[string]any{"tipo": e.Tipo, "projeto": p}
	case "projeto.removido":
		return map[string]any{"tipo": e.Tipo, "projeto_id": e.Escopo.Projeto}
	case "tarefa.criada":
		var t dados.Tarefa
		ler(&t)
		return map[string]any{"tipo": e.Tipo, "tarefa": t, "origem": dados.OrigemVoce}
	case "rotina.criada", "rotina.atualizada", "rotina.removida", "rodada.comecou", "rodada.terminou":
		// As rotinas do workspace: a tela recebe o que foi gravado, inteiro.
		m := map[string]any{}
		ler(&m)
		m["tipo"] = e.Tipo
		return m
	case "tarefa.atualizada", "tarefa.copia", "tarefa.transferida", "tarefa.virou_tarefa":
		// A conversa que virou tarefa chega à tela como uma atualização: o
		// cartão aparece no quadro com o tipo novo.
		var d struct {
			Tarefa dados.Tarefa `json:"tarefa"`
			Origem string       `json:"origem"`
		}
		ler(&d)
		return map[string]any{"tipo": "tarefa.atualizada", "tarefa": d.Tarefa, "origem": cmpOr(d.Origem, dados.OrigemVoce)}
	case "tarefa.removida":
		return map[string]any{"tipo": e.Tipo, "tarefa_id": e.Escopo.Tarefa, "projeto_id": e.Escopo.Projeto}
	case "agente.criado":
		var a dados.Agente
		ler(&a)
		return map[string]any{"tipo": e.Tipo, "agente": agenteComEstado{Agente: a}}
	case "agente.removido":
		return map[string]any{"tipo": e.Tipo, "agente_id": e.Escopo.Agente, "tarefa_id": e.Escopo.Tarefa}
	case "agente.iniciou":
		return map[string]any{"tipo": e.Tipo, "agente_id": e.Escopo.Agente, "tarefa_id": e.Escopo.Tarefa,
			"estado": terminal.Trabalhando, "desde": e.Momento, "desde_hora": horaDoMomento(e.Momento)}
	case "agente.terminou":
		return map[string]any{"tipo": e.Tipo, "agente_id": e.Escopo.Agente, "tarefa_id": e.Escopo.Tarefa, "fim": fimDoEvento(e)}
	case "pagina.publicada", "pagina.removida":
		// A aba Arquivos da tarefa busca a lista de novo.
		return map[string]any{"tipo": "pagina.mudou", "tarefa_id": e.Escopo.Tarefa}
	case "anexo.adicionado":
		var d anexoDados
		ler(&d)
		m := map[string]any{"tipo": e.Tipo, "anexo_id": d.Anexo, "tarefa_id": e.Escopo.Tarefa, "agente_id": e.Escopo.Agente}
		if d.NaLousa {
			m["na_lousa"] = true
		}
		return m
	case "lousa.agente":
		// O evento não tem texto: os elementos (com o texto) são lidos agora.
		var d struct {
			Lousa     int64   `json:"lousa"`
			Elementos []int64 `json:"elementos"`
			Removidos []int64 `json:"removidos"`
		}
		ler(&d)
		elementos, err := s.Banco.ElementosPorID(context.Background(), d.Elementos)
		if err != nil {
			log.Printf("lousa %d: lendo o que o agente acrescentou: %v", d.Lousa, err)
			elementos = []dados.Elemento{}
		}
		m := mensagemLousa(dados.Lousa{ID: d.Lousa, Dono: dados.DonoLousa{TarefaID: e.Escopo.Tarefa}}, elementos, d.Removidos)
		m["agente_id"] = e.Escopo.Agente
		return m
	case "anexo.removido":
		var d anexoDados
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "anexo_id": d.Anexo, "tarefa_id": e.Escopo.Tarefa}
	case "nota.atualizada":
		var d notaDados
		ler(&d)
		m := map[string]any{"tipo": e.Tipo, "tarefa_id": e.Escopo.Tarefa, "nota_tipo": d.Tipo, "periodo": d.Periodo}
		if e.Escopo.Agente != 0 {
			m["agente_id"], m["modo"] = e.Escopo.Agente, d.Modo
		}
		return m
	case "pedido.criado", "pedido.entregue", "pedido.respondido", "pedido.cancelado", "pedido.falhou":
		var d struct {
			Pedido int64 `json:"pedido"`
		}
		ler(&d)
		m := map[string]any{"tipo": e.Tipo, "pedido_id": d.Pedido, "tarefa_id": e.Escopo.Tarefa, "agente_id": e.Escopo.Agente}
		// O pedido inteiro (com o texto, que não está no evento), lido agora.
		if p, err := s.Banco.Pedido(context.Background(), d.Pedido); err == nil {
			m["pedido"] = p
		}
		return m
	case "banco.conexao":
		var d struct {
			Acao      string `json:"acao"`
			ConexaoID int64  `json:"conexao_id"`
		}
		ler(&d)
		return map[string]any{"tipo": "conexao.mudou", "acao": d.Acao, "conexao_id": d.ConexaoID}
	case "banco.consulta", "banco.alteracao":
		// Sem SQL nem resultado: a tela relê o histórico se estiver nele.
		var d struct {
			ConexaoID int64 `json:"conexao_id"`
		}
		ler(&d)
		return map[string]any{"tipo": "banco.consulta", "conexao_id": d.ConexaoID, "tarefa_id": e.Escopo.Tarefa, "agente_id": e.Escopo.Agente}
	case "comando.proposto", "comando.aceito":
		// A tela busca a lista do projeto de novo; a proposta vira aviso.
		var d struct {
			Comando     int64  `json:"comando"`
			Nome        string `json:"nome"`
			ProjetoNome string `json:"projeto_nome"`
			PropostaPor string `json:"proposta_por"`
			Ferramenta  string `json:"ferramenta"`
			Papel       string `json:"papel"`
		}
		ler(&d)
		quem := d.PropostaPor
		if e.Tipo == "comando.proposto" {
			quem = ferramentas.Nome(d.Ferramenta) + " (" + d.Papel + ")"
		}
		return map[string]any{"tipo": e.Tipo, "comando_id": d.Comando, "projeto_id": e.Escopo.Projeto, "projeto_nome": d.ProjetoNome,
			"nome": d.Nome, "quem": quem, "tarefa_id": e.Escopo.Tarefa}
	case "workspace.removido":
		var d struct {
			Workspace int64 `json:"workspace"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "workspace_id": d.Workspace}
	case "workspace.mudou":
		var ws dados.Workspace
		ler(&ws)
		return map[string]any{"tipo": e.Tipo, "workspace": ws}
	case "conhecimento.criado", "conhecimento.sugerido", "conhecimento.editado", "conhecimento.aprovado", "conhecimento.removido":
		// Sem o texto: a aba aberta busca a lista de novo; o selo das
		// sugestões vem contado agora.
		var d struct {
			Workspace int64 `json:"workspace"`
			Projeto   int64 `json:"projeto"`
		}
		ler(&d)
		workspace := d.Workspace
		quantas := 0
		if contagem, err := s.Banco.SugestoesPorWorkspace(context.Background(), e.Escopo.Perfil); err == nil {
			quantas = contagem[workspace]
		}
		return map[string]any{"tipo": "conhecimento.mudou", "acao": strings.TrimPrefix(e.Tipo, "conhecimento."), "workspace_id": workspace,
			"projeto_id": d.Projeto, "sugestoes": quantas}
	case "workspace.recolhido":
		var d struct {
			Workspace int64 `json:"workspace"`
			Recolhido bool  `json:"recolhido"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "workspace_id": d.Workspace, "recolhido": d.Recolhido}
	case "daily.fora":
		// A daily de outras telas busca de novo.
		var d struct {
			Dia  string `json:"dia"`
			Fora bool   `json:"fora"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "tarefa_id": e.Escopo.Tarefa, "dia": d.Dia, "fora": d.Fora}
	case "pauta.mudou", "daily.apresentada":
		// A página da reunião (e a tela cheia) busca de novo.
		var d struct {
			Tipo        string `json:"tipo"`
			Chave       string `json:"chave"`
			Dia         string `json:"dia"`
			Apresentada *bool  `json:"apresentada"`
		}
		ler(&d)
		m := map[string]any{"tipo": e.Tipo, "tarefa_id": e.Escopo.Tarefa, "reuniao": d.Tipo, "chave": d.Chave, "dia": d.Dia}
		if d.Apresentada != nil {
			m["apresentada"] = *d.Apresentada
		}
		return m
	case "sprint.fora":
		// A sprint de outras telas busca de novo.
		var d struct {
			Sprint int64 `json:"sprint"`
			Fora   bool  `json:"fora"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "tarefa_id": e.Escopo.Tarefa, "sprint_id": d.Sprint, "fora": d.Fora}
	case "assunto.texto":
		var d struct {
			Sprint  int64 `json:"sprint"`
			Assunto int64 `json:"assunto"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "perfil_id": e.Escopo.Perfil, "sprint_id": d.Sprint, "assunto_id": d.Assunto}
	case "perfil.tempo_agentes":
		// Só o booleano: as outras telas do perfil escondem ou mostram na hora.
		var d struct {
			Mostrar bool `json:"mostrar"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "perfil_id": e.Escopo.Perfil, "mostrar": d.Mostrar}
	case "perfil.montador":
		var d struct {
			Ligado bool `json:"ligado"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "perfil_id": e.Escopo.Perfil, "ligado": d.Ligado}
	case "perfil.mascote":
		var d struct {
			Modelo string `json:"modelo"`
			Nome   string `json:"nome"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "perfil_id": e.Escopo.Perfil, "modelo": d.Modelo, "nome": d.Nome}
	case "perfil.abelha_fixa":
		var d struct {
			Ligada bool `json:"ligada"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "perfil_id": e.Escopo.Perfil, "ligada": d.Ligada}
	case "perfil.ditado":
		// O download que termina liga o ditado: a janela que pediu fica sabendo.
		var d struct {
			Ligado bool `json:"ligado"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "perfil_id": e.Escopo.Perfil, "ligado": d.Ligado}
	case "perfil.voz":
		// As opções dos comandos falados: a abelha fixa liga ou desliga o ouvir o nome.
		var d struct {
			Voz dados.OpcoesVoz `json:"voz"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "perfil_id": e.Escopo.Perfil, "voz": d.Voz}
	case "navegador.aberto", "navegador.fechado", "navegador.captura", "navegador.recusado":
		var d struct {
			Descricao string `json:"descricao"`
		}
		ler(&d)
		return map[string]any{"tipo": e.Tipo, "tarefa_id": e.Escopo.Tarefa, "agente_id": e.Escopo.Agente, "descricao": d.Descricao}
	}
	return nil
}

func lerDados(e dados.Evento, v any) { json.Unmarshal(e.Dados, v) }

func cmpOr(a, b string) string {
	if a != "" {
		return a
	}
	return b
}

// eventos é o WebSocket que leva à tela, na hora, tudo que muda no perfil.
func (s *Servidor) eventos(w http.ResponseWriter, r *http.Request) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	if _, err := s.Banco.Perfil(r.Context(), id); err != nil {
		responderErro(w, err)
		return
	}
	// A abelha fixa se apresenta na consulta: recebe o mesmo, mas não conta
	// como janela aberta para os pedidos de abrir uma tarefa.
	assinar := s.Avisos.Assinar
	if r.URL.Query().Get("quem") == "abelha" {
		assinar = s.Avisos.AssinarAbelha
	}
	assinatura, err := assinar(id)
	if errors.Is(err, avisos.ErrMuitasAssinaturas) {
		http.Error(w, err.Error(), http.StatusServiceUnavailable)
		return
	}
	defer assinatura.Cancelar()
	// Uma janela que abre ou fecha muda o que a abelha fixa faz (ela se esconde
	// com a janela à vista); a abelha não conta.
	if r.URL.Query().Get("quem") != "abelha" {
		assinatura.Nomear(limitar(r.URL.Query().Get("janela"), 64))
		s.avisarJanelas(id)
		defer s.avisarJanelas(id)
		defer assinatura.Cancelar()
	}
	// Sem InsecureSkipVerify: uma conexão com Origin de outro site é recusada.
	conn, err := websocket.Accept(w, r, nil)
	if err != nil {
		return
	}
	defer conn.CloseNow()
	conn.SetReadLimit(limiteMensagemEventos)
	// A tela não manda comandos por aqui: o que chegar é descartado, e o
	// contexto acaba quando ela fecha a conexão.
	ctx, cancelar := context.WithCancel(r.Context())
	defer cancelar()
	go func() {
		defer cancelar()
		for {
			if _, _, err := conn.Read(ctx); err != nil {
				return
			}
		}
	}()

	ola := map[string]any{"tipo": "ola", "seq": s.Avisos.Seq(), "nucleo": s.Versao, "janelas_visiveis": s.Avisos.Visiveis(id)}
	if s.AvisoHistorico != "" {
		ola["aviso"] = s.AvisoHistorico
	}
	bruto, _ := json.Marshal(ola)
	if conn.Write(ctx, websocket.MessageText, bruto) != nil {
		return
	}
	for {
		m, err := assinatura.Proxima(ctx)
		if err != nil {
			return
		}
		if conn.Write(ctx, websocket.MessageText, m) != nil {
			return
		}
	}
}

// avisarJanelas conta às telas do perfil (a abelha fixa) quantas janelas
// estão à vista.
func (s *Servidor) avisarJanelas(perfil int64) {
	s.Avisos.PublicarAbelha(perfil, map[string]any{"tipo": "tela.janelas", "visiveis": s.Avisos.Visiveis(perfil)})
}

// minimizarJanela: a tela diz que minimizou (ou voltou).
func (s *Servidor) minimizarJanela(w http.ResponseWriter, r *http.Request) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	var pedido struct {
		Janela     string `json:"janela"`
		Minimizada bool   `json:"minimizada"`
	}
	if err := ler(r, &pedido); err != nil {
		responderErro(w, err)
		return
	}
	if s.Avisos.Minimizar(id, pedido.Janela, pedido.Minimizada) {
		s.avisarJanelas(id)
	}
	responderJSON(w, map[string]any{"visiveis": s.Avisos.Visiveis(id)})
}

// limitar corta um texto vindo de fora num tamanho máximo (em bytes).
func limitar(s string, n int) string {
	if len(s) > n {
		return s[:n]
	}
	return s
}

// quadro é o retrato do perfil numa resposta só: projetos, tarefas e agentes,
// com o número da última mensagem de eventos já incluída nele.
func (s *Servidor) quadro(w http.ResponseWriter, r *http.Request) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	// Lido antes das consultas: o que mudar depois chega pelo WebSocket com seq maior.
	seq := s.Avisos.Seq()
	projetos, err := s.Banco.ListarProjetos(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	tarefas, err := s.Banco.ListarTarefasDoPerfil(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	agentes, err := s.Banco.ListarAgentesDoPerfil(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	fins, err := s.Banco.UltimosFins(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	lista := make([]agenteComEstado, 0, len(agentes))
	for _, a := range agentes {
		lista = append(lista, s.comEstado(a, "", fins))
	}
	// Os pedidos abertos e os das últimas 12 horas (o "Respondido · 21:44"
	// continua no cartão depois de reabrir a tela) e as tarefas com o
	// navegador aberto.
	pedidos, err := s.Banco.PedidosRecentesDoPerfil(r.Context(), id, time.Now().Add(-12*time.Hour).UTC().Format(time.RFC3339Nano))
	if err != nil {
		responderErro(w, err)
		return
	}
	sugestoes, err := s.Banco.SugestoesPorWorkspace(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	navegadores := []int64{}
	for _, t := range tarefas {
		if s.Navegadores.Aberto(id, t.ID).Aberto {
			navegadores = append(navegadores, t.ID)
		}
	}
	responderJSON(w, map[string]any{"seq": seq, "projetos": projetos, "tarefas": tarefas, "agentes": lista, "pedidos": pedidos, "navegadores": navegadores,
		"aprovacoes": s.aprovacoesPendentes(id), "uso": s.uso.doPerfil(id), "frases": s.frases.doPerfil(id),
		"sugestoes": sugestoes})
}

// comEstado junta ao agente o que o núcleo sabe dele agora: se roda, em que
// estado está e, se parou, como terminou.
func (s *Servidor) comEstado(a dados.Agente, pasta string, fins map[int64]dados.Evento) agenteComEstado {
	r := agenteComEstado{Agente: a, Pasta: pasta}
	if sessao, ok := s.Agentes.Pegar(a.ID); ok && !sessao.Encerrada() {
		r.Ativo = true
		if estado, motivo, desde := sessao.Estado(); estado != "" {
			r.Estado, r.Motivo, r.Desde, r.DesdeHora = estado, motivo, desde.UTC().Format(time.RFC3339Nano), hora(desde)
		}
		return r
	}
	if e, ok := fins[a.ID]; ok {
		fim := fimDoEvento(e)
		r.UltimoFim = &fim
	}
	return r
}

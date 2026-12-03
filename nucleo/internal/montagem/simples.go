package montagem

import (
	"regexp"
	"strings"
	"unicode"
	"unicode/utf8"
)

// A montagem simples: sem IA, do que a tarefa já tem. A nota da daily, no
// formato da reunião, já vem em frase e itens; cada item vira um cartão, os
// passos numerados viram um cartão só (o fluxo fica junto), cada seção da
// nota (uma linha em negrito ou um título, com os itens embaixo) vira um
// cartão com os itens dela, um por linha, o "Falta" vai
// por último, as imagens entram na seção que mostram e as que sobram, as
// mais novas, entram com a legenda. Sem nota, a
// coluna leva o que aconteceu, para nunca ficar vazia.

var (
	itemDeLista  = regexp.MustCompile(`^\s*(?:[-*•]|\d+[.)])\s+`)
	itemNumerado = regexp.MustCompile(`^\s*\d+[.)]\s+`)
)

// Simples monta do que há na entrada.
func Simples(e Entrada) Montagem {
	m := Montagem{TarefaID: e.TarefaID, Reuniao: e.Reuniao, Periodo: e.Periodo, Origem: OrigemSimples, Base: Base(e), Topico: topicoDoTitulo(e.Titulo)}
	maxCartoes, maxTexto := Limites(e)
	frase, itens, secoes := partesDaNota(e.Nota)
	if frase == "" && len(itens) == 0 && len(secoes) == 0 {
		frase, itens, secoes = partesDaNota(e.Descricao)
	}
	if frase != "" {
		m.Frase = cortar(frase, MaxFrase)
		m.Cartoes = append(m.Cartoes, Cartao{Titulo: "O que mudou", Texto: cortar(frase, MaxTexto)})
	}
	var passos []string
	var falta, testes []Cartao
	for _, it := range itens {
		minusculo := strings.ToLower(semMarcador(it))
		switch {
		case itemNumerado.MatchString(it):
			passos = append(passos, strings.TrimSpace(it))
		case strings.HasPrefix(minusculo, "falta"):
			falta = append(falta, Cartao{Titulo: "Falta", Texto: cortar(semMarcador(it), MaxTexto)})
		// Os títulos de sempre, como o montador usa: a reunião tem o mesmo desenho em toda tarefa.
		case strings.HasPrefix(minusculo, "testad"):
			testes = append(testes, Cartao{Titulo: "Como testei", Texto: cortar(semMarcador(it), MaxTexto)})
		case strings.Contains(minusculo, "acontecia porque"):
			m.Cartoes = append(m.Cartoes, Cartao{Titulo: "Sintoma e causa", Texto: cortar(semMarcador(it), MaxTexto)})
		default:
			texto := semMarcador(it)
			titulo := tituloDoItem(texto)
			// Um item curto é o título inteiro: o cartão fica só com o texto.
			if strings.TrimRight(titulo, ".") == strings.TrimRight(texto, ".") {
				titulo = ""
			}
			m.Cartoes = append(m.Cartoes, Cartao{Titulo: titulo, Texto: cortar(texto, MaxTexto)})
		}
	}
	if len(passos) > 0 {
		m.Cartoes = append(m.Cartoes, Cartao{Titulo: "Como funciona", Texto: cortar(strings.Join(passos, "\n"), MaxTexto)})
	}
	m.Cartoes = append(m.Cartoes, testes...)
	for _, sec := range secoes {
		var linhas []string
		for _, it := range sec.itens {
			if strings.HasPrefix(strings.ToLower(semMarcador(it)), "falta") {
				falta = append(falta, Cartao{Titulo: "Falta", Texto: cortar(semMarcador(it), MaxTexto)})
				continue
			}
			linhas = append(linhas, strings.TrimSpace(semMarkdown(it)))
		}
		if len(linhas) == 0 {
			continue
		}
		m.Cartoes = append(m.Cartoes, Cartao{Titulo: cortar(sec.titulo, MaxTitulo), Texto: cortar(strings.Join(linhas, "\n"), maxTexto)})
	}
	if m.Frase == "" {
		m.Frase = fraseDoEstado(e)
		texto := strings.Join(Resumir(e.Feito), "\n")
		if texto == "" {
			texto = m.Frase
		}
		m.Cartoes = append(m.Cartoes, Cartao{Titulo: "Onde está", Texto: cortar(texto, MaxTexto)})
	}
	// As imagens entram na seção que mostram (pela legenda); as que não
	// casam com nenhuma, as mais novas até o limite, viram cartão.
	LigarImagens(&m, e.Imagens)
	ligadas := map[int64]bool{}
	for _, c := range m.Cartoes {
		for _, id := range c.Imagens {
			ligadas[id] = true
		}
	}
	cartoesDeImagem := 0
	for _, img := range e.Imagens {
		if ligadas[img.ID] {
			continue
		}
		if cartoesDeImagem == MaxImagens {
			break
		}
		cartoesDeImagem++
		legenda := img.Legenda
		if legenda == "" {
			legenda = img.Nome
		}
		m.Cartoes = append(m.Cartoes, Cartao{Titulo: "Como ficou", Imagem: img.ID, Legenda: cortar(legenda, MaxLegenda)})
	}
	m.Cartoes = append(m.Cartoes, falta...)
	if len(m.Cartoes) > maxCartoes {
		// Ficam o resumo, os primeiros itens e o fim (imagens e Falta).
		fim := len(falta)
		for _, c := range m.Cartoes {
			if c.Imagem != 0 {
				fim++
			}
		}
		cabem := maxCartoes - fim
		if cabem < 1 {
			cabem = 1
		}
		m.Cartoes = append(m.Cartoes[:cabem:cabem], m.Cartoes[len(m.Cartoes)-fim:]...)
	}
	return m
}

// secao é uma seção da nota: o título (a linha em negrito ou o título em
// markdown) e as linhas embaixo dele.
type secao struct {
	titulo string
	itens  []string
}

// partesDaNota separa a frase (a primeira linha que não é item nem título),
// os itens soltos e as seções.
func partesDaNota(nota string) (string, []string, []secao) {
	frase := ""
	var itens []string
	var secoes []secao
	for _, linha := range strings.Split(strings.ReplaceAll(nota, "\r\n", "\n"), "\n") {
		linha = strings.TrimRight(linha, " \t")
		if strings.TrimSpace(linha) == "" {
			continue
		}
		if titulo, ok := tituloDeSecao(linha); ok {
			secoes = append(secoes, secao{titulo: titulo})
			continue
		}
		if len(secoes) > 0 {
			sec := &secoes[len(secoes)-1]
			sec.itens = append(sec.itens, strings.TrimSpace(linha))
			continue
		}
		if itemDeLista.MatchString(linha) {
			itens = append(itens, linha)
			continue
		}
		if frase == "" {
			frase = strings.TrimSpace(semMarkdown(linha))
			continue
		}
		// Um parágrafo a mais é tratado como item.
		itens = append(itens, "- "+strings.TrimSpace(linha))
	}
	return frase, itens, secoes
}

// tituloDeSecao: uma linha só em negrito ("**Tributação**") ou um título em
// markdown ("## Tributação").
func tituloDeSecao(linha string) (string, bool) {
	t := strings.TrimSpace(linha)
	if strings.HasPrefix(t, "#") {
		titulo := strings.TrimSpace(strings.TrimLeft(t, "#"))
		return titulo, titulo != ""
	}
	if len(t) > 4 && strings.HasPrefix(t, "**") && strings.HasSuffix(t, "**") && strings.Count(t, "**") == 2 {
		titulo := strings.TrimSpace(strings.Trim(t, "*"))
		titulo = strings.TrimRight(titulo, ":")
		return titulo, titulo != ""
	}
	return "", false
}

func semMarcador(item string) string {
	return strings.TrimSpace(semMarkdown(itemDeLista.ReplaceAllString(item, "")))
}

// semMarkdown tira títulos e negrito de uma linha.
func semMarkdown(linha string) string {
	linha = strings.TrimLeft(linha, "#")
	return strings.ReplaceAll(linha, "**", "")
}

// tituloDoItem: o item até a primeira vírgula, dois-pontos ou ponto, em
// até MaxTitulo ("Correção do desconto do cupom").
func tituloDoItem(texto string) string {
	corte := len(texto)
	for i, r := range texto {
		if r == ',' || r == ':' || r == ';' || (r == '.' && i+1 < len(texto)) {
			corte = i
			break
		}
	}
	titulo := strings.TrimSpace(texto[:corte])
	titulo = strings.TrimRight(titulo, ".")
	if utf8.RuneCountInString(titulo) > MaxTitulo {
		titulo = primeirasPalavras(titulo, 5)
	}
	return cortar(titulo, MaxTitulo)
}

// topicoDoTitulo: o título da tarefa inteiro quando é curto; senão as
// primeiras palavras, sem terminar numa palavra de ligação ("Paginação na
// lista de" vira "Paginação na lista").
func topicoDoTitulo(titulo string) string {
	palavras := strings.FieldsFunc(strings.TrimSpace(titulo), unicode.IsSpace)
	if len(palavras) == 0 {
		return "Tarefa"
	}
	if len(palavras) > 5 {
		palavras = palavras[:5]
	}
	for len(palavras) > 1 && ligacao[strings.ToLower(strings.Trim(palavras[len(palavras)-1], ",.;:"))] {
		palavras = palavras[:len(palavras)-1]
	}
	return cortar(strings.Join(palavras, " "), MaxTopico)
}

// As palavras em que um tópico não termina.
var ligacao = map[string]bool{"de": true, "da": true, "do": true, "das": true, "dos": true, "na": true, "no": true, "nas": true, "nos": true,
	"em": true, "com": true, "por": true, "para": true, "pra": true, "e": true, "ou": true, "a": true, "o": true, "as": true, "os": true,
	"um": true, "uma": true, "que": true, "enquanto": true, "ao": true, "à": true, "sem": true, "sobre": true}

func primeirasPalavras(texto string, n int) string {
	palavras := strings.FieldsFunc(texto, unicode.IsSpace)
	if len(palavras) <= n {
		return strings.Join(palavras, " ")
	}
	return strings.Join(palavras[:n], " ")
}

func fraseDoEstado(e Entrada) string {
	switch e.Estado {
	case "Concluída":
		return "Concluída."
	case "Em revisão":
		return "Pronta para revisão."
	case "Esperando você":
		return "Em andamento, esperando uma resposta."
	case "Parou com erro":
		return "Parou com erro; falta retomar."
	}
	return "Em andamento."
}

func cortar(texto string, maximo int) string {
	texto = strings.TrimSpace(texto)
	if utf8.RuneCountInString(texto) <= maximo {
		return texto
	}
	return strings.TrimSpace(string([]rune(texto)[:maximo-1])) + "…"
}

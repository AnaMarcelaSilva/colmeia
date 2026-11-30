package montagem

import (
	"strings"
	"unicode"

	"golang.org/x/text/unicode/norm"
)

// A ligação de uma imagem à seção que ela mostra, sem passar por você. O
// agente, quando anexa uma captura, escreve na legenda a mudança que ela
// mostra, com as palavras do item da nota ("Filtro por status na lista de
// pedidos"); cada item vira um cartão, e a imagem entra no cartão cujas
// palavras mais se parecem com as da legenda. Na dúvida, não liga: uma
// imagem na seção errada é pior que uma imagem solta na galeria.

// LigarImagens liga aos cartões de texto as imagens que ainda não estão em
// nenhum cartão (nem ligadas, nem como cartão de imagem). O cartão do
// resumo (o primeiro, quando há outros) e o "Falta" ficam de fora: o resumo
// fala de tudo e casaria com qualquer imagem.
func LigarImagens(m *Montagem, imagens []Imagem) {
	usadas := map[int64]bool{}
	for _, c := range m.Cartoes {
		if c.Imagem != 0 {
			usadas[c.Imagem] = true
		}
		for _, id := range c.Imagens {
			usadas[id] = true
		}
	}
	for _, img := range imagens {
		if usadas[img.ID] {
			continue
		}
		i := cartaoDaImagem(m.Cartoes, img)
		if i < 0 || len(m.Cartoes[i].Imagens) >= MaxImagensDoCartao {
			continue
		}
		m.Cartoes[i].Imagens = append(m.Cartoes[i].Imagens, img.ID)
		usadas[img.ID] = true
	}
}

// cartaoDaImagem devolve o cartão que a imagem mostra, ou -1. A legenda
// (ou o nome do arquivo, sem ela) vira palavras; o cartão que tem mais
// delas no título e no texto ganha, se tiver pelo menos metade delas e
// nunca menos de duas. Empate: o que tem mais no título.
func cartaoDaImagem(cartoes []Cartao, img Imagem) int {
	descricao := img.Legenda
	if strings.TrimSpace(descricao) == "" {
		descricao = semExtensao(img.Nome)
	}
	chaves := palavras(descricao)
	if len(chaves) == 0 {
		return -1
	}
	// Metade das palavras, nunca menos de duas; com uma palavra só, ela
	// tem de estar no título ("Navegador: …/pedidos" não liga por "pedidos").
	minimo := max(2, (len(chaves)+1)/2)
	melhor, melhorTotal, melhorTitulo := -1, 0, 0
	textos := 0
	for _, c := range cartoes {
		if c.Imagem == 0 {
			textos++
		}
	}
	for i, c := range cartoes {
		if c.Imagem != 0 || strings.EqualFold(strings.TrimSpace(c.Titulo), "Falta") {
			continue
		}
		if i == 0 && textos > 1 {
			continue
		}
		noTitulo := contem(palavras(c.Titulo), chaves)
		total := contem(palavras(c.Titulo+" "+c.Texto), chaves)
		if total < minimo && !(len(chaves) == 1 && noTitulo == 1) {
			continue
		}
		if total > melhorTotal || (total == melhorTotal && noTitulo > melhorTitulo) {
			melhor, melhorTotal, melhorTitulo = i, total, noTitulo
		}
	}
	return melhor
}

// contem conta quantas chaves aparecem nas palavras.
func contem(palavras, chaves []string) int {
	tem := map[string]bool{}
	for _, p := range palavras {
		tem[p] = true
	}
	n := 0
	for _, c := range chaves {
		if tem[c] {
			n++
		}
	}
	return n
}

// palavras: minúsculas, sem acento, só as palavras que carregam sentido
// (sem artigos e preposições), encurtadas às cinco primeiras letras para
// o plural e a conjugação casarem ("pedidos" e "pedido", "validação" e
// "validar"). Sem repetir.
func palavras(texto string) []string {
	var b strings.Builder
	for _, r := range norm.NFD.String(strings.ToLower(texto)) {
		switch {
		case unicode.Is(unicode.Mn, r):
		case unicode.IsLetter(r) || unicode.IsDigit(r):
			b.WriteRune(r)
		default:
			b.WriteRune(' ')
		}
	}
	vistas := map[string]bool{}
	var lista []string
	for _, p := range strings.Fields(b.String()) {
		if len(p) < 2 || vazias[p] {
			continue
		}
		if r := []rune(p); len(r) > 5 {
			p = string(r[:5])
		}
		if !vistas[p] {
			vistas[p] = true
			lista = append(lista, p)
		}
	}
	return lista
}

// As palavras que não dizem de que mudança a imagem é.
var vazias = map[string]bool{
	"de": true, "da": true, "do": true, "das": true, "dos": true, "na": true, "no": true, "nas": true, "nos": true, "em": true,
	"com": true, "sem": true, "por": true, "para": true, "pra": true, "e": true, "ou": true, "a": true, "o": true, "as": true, "os": true,
	"um": true, "uma": true, "que": true, "ao": true, "aos": true, "se": true, "ja": true, "mais": true, "agora": true, "depois": true,
	"antes": true, "tela": true, "imagem": true, "captura": true, "print": true, "navegador": true, "mostra": true, "mostrando": true,
	"como": true, "ficou": true, "http": true, "https": true, "localhost": true, "www": true,
}

func semExtensao(nome string) string {
	if i := strings.LastIndex(nome, "."); i > 0 {
		nome = nome[:i]
	}
	return strings.NewReplacer("-", " ", "_", " ").Replace(nome)
}

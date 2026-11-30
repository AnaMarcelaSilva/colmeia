package montagem

import "testing"

func cartoesDeExemplo() []Cartao {
	return []Cartao{
		{Titulo: "O que mudou", Texto: "A lista de pedidos ganhou filtro por status e a validação do CNPJ parou de recusar o certo."},
		{Titulo: "Filtro por status", Texto: "Na lista de pedidos, um filtro por status (aberto, pago, cancelado)."},
		{Titulo: "Validação do CNPJ", Texto: "Recusava CNPJs válidos com zero à esquerda; agora aceita."},
		{Titulo: "Falta", Texto: "Falta publicar."},
	}
}

func TestImagemEntraNaSecaoPelaLegenda(t *testing.T) {
	m := Montagem{Cartoes: cartoesDeExemplo()}
	LigarImagens(&m, []Imagem{
		{ID: 1, Legenda: "Filtros por status na lista de pedidos"},
		{ID: 2, Legenda: "Validando o CNPJ com zero à esquerda"},
		{ID: 3, Legenda: "Navegador: http://localhost:5173/pedidos"},
		{ID: 4, Nome: "validacao-cnpj-depois.png"},
	})
	if got := m.Cartoes[1].Imagens; len(got) != 1 || got[0] != 1 {
		t.Errorf("filtro: %v", got)
	}
	if got := m.Cartoes[2].Imagens; len(got) != 2 || got[0] != 2 || got[1] != 4 {
		t.Errorf("validação (legenda e nome do arquivo): %v", got)
	}
	if len(m.Cartoes[0].Imagens) != 0 || len(m.Cartoes[3].Imagens) != 0 {
		t.Errorf("ligou no resumo ou no Falta: %+v", m.Cartoes)
	}
}

func TestImagemJaUsadaOuSemParecencaFicaSolta(t *testing.T) {
	m := Montagem{Cartoes: append(cartoesDeExemplo(), Cartao{Titulo: "Como ficou", Imagem: 1})}
	m.Cartoes[2].Imagens = []int64{2}
	LigarImagens(&m, []Imagem{{ID: 1, Legenda: "Filtro por status"}, {ID: 2, Legenda: "Filtro por status"}, {ID: 5, Legenda: "Tela de login"}, {ID: 6, Legenda: ""}})
	if len(m.Cartoes[1].Imagens) != 0 {
		t.Errorf("ligou de novo uma imagem que já estava num cartão: %v", m.Cartoes[1].Imagens)
	}
	if got := m.Cartoes[2].Imagens; len(got) != 1 {
		t.Errorf("mexeu no que já estava ligado: %v", got)
	}
	// Um cartão só: a imagem de uma mudança não vai para outra.
	um := Montagem{Cartoes: []Cartao{{Titulo: "Filtro por status", Texto: "Na lista de pedidos."}}}
	LigarImagens(&um, []Imagem{{ID: 7, Legenda: "Filtro por status na lista"}, {ID: 8, Legenda: "Cadastro de cliente"}})
	if got := um.Cartoes[0].Imagens; len(got) != 1 || got[0] != 7 {
		t.Errorf("com um cartão só: %v", got)
	}
}

func TestPalavrasSemAcentoNemPlural(t *testing.T) {
	got := palavras("A Validação dos CNPJs, na tela de pedidos!")
	quer := []string{"valid", "cnpjs", "pedid"}
	if len(got) != len(quer) {
		t.Fatalf("%v", got)
	}
	for i := range quer {
		if got[i] != quer[i] {
			t.Errorf("%v", got)
		}
	}
}

func TestSimplesLigaAsImagensENaoAsRepete(t *testing.T) {
	e := Entrada{TarefaID: 1, Titulo: "Pedidos", Estado: "Concluída",
		Nota:    "A lista de pedidos filtra por status.\n- Filtro por status na lista de pedidos, com aberto, pago e cancelado.\n- Validação do CNPJ aceita zero à esquerda.",
		Imagens: []Imagem{{ID: 10, Legenda: "Filtro por status na lista de pedidos"}, {ID: 11, Legenda: "Captura geral"}}}
	m := Simples(e)
	var ligadas, cartoesDeImagem []int64
	for _, c := range m.Cartoes {
		ligadas = append(ligadas, c.Imagens...)
		if c.Imagem != 0 {
			cartoesDeImagem = append(cartoesDeImagem, c.Imagem)
		}
	}
	if len(ligadas) != 1 || ligadas[0] != 10 {
		t.Errorf("ligadas: %v em %+v", ligadas, m.Cartoes)
	}
	if len(cartoesDeImagem) != 1 || cartoesDeImagem[0] != 11 {
		t.Errorf("a ligada virou cartão de imagem também: %v", cartoesDeImagem)
	}
}

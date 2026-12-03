// Package formato guarda o estilo da reunião: como a pessoa escreve a daily e
// a sprint quando escreve à mão, dito de um jeito que o agente consegue
// seguir. É o contrato entre o que os agentes gravam e o que a tela, o slide
// e a lousa da reunião mostram. Lêem daqui o agente da tarefa (as instruções
// e a descrição de complementar_nota no servidor MCP e o pedido da daily que
// o núcleo põe na fila quando a tarefa vai para Revisão ou Concluído), a
// proposta da sprint e o montador da lousa da reunião.
package formato

// MaxNotaDeConclusao: acima disto, a nota de conclusão está relatando em vez
// de resumir (o campo continua aceitando até 4.000).
const MaxNotaDeConclusao = 900

// MaxLinhasDaNota é o tamanho em linhas de uma nota de conclusão.
const MaxLinhasDaNota = 12

// Estilo é como a pessoa escreve para a reunião, nas palavras que ela usa.
// Quem lê é o time de desenvolvimento e a gerência; ela fala a partir do
// texto, por cliente, sistema ou projeto, uma tarefa de cada vez.
const Estilo = "Quem lê é o time de desenvolvimento e a gerência, na daily ou na reunião de sprint. A pessoa fala a partir do que você escreve, por cliente, sistema ou projeto, uma tarefa de cada vez. Escreva como ela escreve.\n" +
	"1. Cada item começa pelo substantivo do que foi feito (Correção, Ajuste, Configuração, Validação, Tela nova, Integração), seguido do que mudou. Quando foi um erro, vem o sintoma que a pessoa via e depois a causa, nessa ordem, e o que passou a valer: \"Correção do desconto do cupom, que era aplicado duas vezes no carrinho\"; \"Dava o erro \"Cupom inválido\" num cupom recém-criado. Acontecia porque a validação comparava a data em outro fuso. Agora usa o fuso da loja.\"\n" +
	"2. O que é novo é dito como novo, com o nome técnico e a tecnologia, porque o time precisa saber o que passou a existir: \"coluna nova tipo_desconto no cupom, para saber se é percentual ou valor fixo\", \"endpoint novo /pedidos/frete na API em Go\", \"tabela nova de faixas de frete\", \"tela nova em React no checkout\", \"campo novo no cadastro do cliente\". Vale para coluna, tabela, endpoint, campo, parâmetro, tela, serviço e integração, e para o que protege o quê e por quê (\"o cupom fica preso ao cliente que o resgatou, então outro cliente não usa o mesmo código\"). O que fica de fora é o que ninguém fala em reunião: nome de arquivo, função, classe, commit, branch, comando, caminho, trecho de código ou SQL.\n" +
	"3. Uma integração ou um fluxo com mais de um passo vai numerado, na ordem em que acontece, um passo por linha, dizendo quem faz o quê: \"1. No checkout, o cliente digita o CEP. 2. A loja pede o frete à API de pedidos com o CEP e o peso do carrinho. 3. A API consulta a tabela de faixas e devolve o preço e o prazo.\"\n" +
	"4. Quando o cliente pediu ou reclamou, o contexto vem antes do que foi feito: \"O cliente contou que os pedidos com cupom paravam no suporte toda segunda\"; \"Pendente do cliente: mandar a lista de CEPs atendidos pela transportadora\".\n" +
	"5. Por último o estado: como foi testado (com que dados, em que ambiente, com quem foi validado), o que falta e de quem depende: \"Testado com três CEPs reais e um inexistente. Falta subir para revisão e decidir com o time o prazo da transportadora.\"\n" +
	"6. Frases curtas e diretas, no presente ou no passado simples, que caibam numa fala de uma respiração. Nada de \"com sucesso\", \"foi implementado\", \"conforme solicitado\", \"de forma\", nem elogio ao próprio trabalho, nem repetir o título da tarefa. Nada de adjetivos vazios.\n" +
	"7. Para o slide, cada tarefa tem um tópico de duas a quatro palavras, o nome da coisa (\"Desconto do cupom\", \"Frete por região\", \"CEP no cadastro\"), e uma frase para quem não é técnico dizendo o que passou a valer para quem usa (\"O cupom de 10% desconta 10% do carrinho, e não mais 10 reais.\").\n" +
	"8. Imagens: a tela depois da mudança quando há uma tela (página no navegador, app com interface), a tela do erro quando a tarefa foi um erro visível, e um diagrama só quando a tarefa é uma integração. Nunca terminal, código, log, teste ou diff. No máximo duas por tarefa.\n" +
	"9. Na daily, conte o que mudou desde a última daily; se a tarefa continua, diga o próximo passo (\"Agora: ligar o frete ao cálculo do pedido\"). Na sprint, conte a tarefa inteira, do começo ao estado de hoje.\n" +
	"10. Antes de entregar, releia: nada que não esteja nos dados (nomes, números e datas iguais aos deles), nenhum nome de arquivo, função ou commit, nenhuma frase que só faça sentido para quem viu o terminal."

// NotaDaily é o formato da nota, para a descrição de complementar_nota.
const NotaDaily = "A nota da daily é o que o usuário lê na reunião, num slide por projeto e na lousa da reunião, sem ver o seu terminal. " +
	"Primeira linha, uma frase para quem não é técnico dizendo o que mudou para quem usa e o que passou a valer. " +
	"Depois, se mudou mais de uma coisa, um item por mudança, cada um numa linha, começando pelo substantivo (Correção, Validação, Tela nova). Até 6 itens. Um fluxo novo com mais de um passo vai numerado. " +
	"Quando a tarefa foi um erro, um item com o sintoma, a causa (acontecia porque) e o que passou a valer (agora). " +
	"O que é novo é dito como novo, com o nome técnico e a tecnologia, porque o time precisa saber o que passou a existir: coluna nova tipo_desconto no cupom, endpoint novo /pedidos/frete na API em Go, tela nova em React no checkout. " +
	"Nunca cite arquivo, função, classe, commit, branch, comando, caminho, trecho de código ou SQL; esses ninguém fala em reunião. " +
	"Perto do fim, um item começando com Testado, dizendo como foi testado. Por último, se faltar algo, um item começando com Falta, dizendo o que falta e de quem depende. " +
	"Não escreva com sucesso, foi implementado, conforme solicitado, nem repita o título da tarefa. " +
	"Até 900 caracteres e 12 linhas ao concluir. Markdown simples, só listas e negrito. " +
	"Quando a mudança é visual (uma tela, um botão, um layout, uma mensagem que aparece para quem usa, numa página no navegador da tarefa ou num app com interface), a nota leva a imagem da tela depois da mudança, ou a do erro corrigido, no máximo duas. " +
	"Se ainda não há captura dessa tela, tire você antes de concluir: abra a tela e use capturar_navegador (página no navegador da tarefa) ou capture o app e anexe com anexar_imagem. " +
	"Na legenda da imagem, escreva a mudança que ela mostra com as mesmas palavras do item da nota (Frete por região no checkout): é a legenda que leva a imagem para a seção certa da reunião, sem o usuário ligar à mão. " +
	"Se não der para abrir a tela (falta ambiente, login ou aparelho), diga isso no item Falta. Mudança sem tela (API, banco, regra interna) não leva imagem. Nunca de terminal, código, log, teste ou diff. " +
	"Não escreva na lousa da tarefa ao concluir, a não ser que o usuário peça um desenho; a lousa da reunião é montada pelo núcleo a partir da nota, a cada vez que ela muda, também com a tarefa em andamento: " +
	"a da daily da nota da daily, a da sprint da nota da sprint " +
	"(ler_quadro_da_reuniao mostra como ficou; escrever_quadro_da_reuniao grava as seções do seu jeito)."

// NotaSprint é o formato da nota da sprint, para a descrição de
// complementar_nota. É dela que sai o quadro da reunião de sprint.
const NotaSprint = "A nota da sprint (tipo sprint) é a lista do que a tarefa fez na sprint inteira; o quadro da reunião de sprint sai dela, item por item, e não da daily. " +
	"Primeira linha, a frase para quem não é técnico. Depois, as seções: cada uma numa linha só em negrito (**Tributação**), com os itens dela embaixo, um por linha, numerados na ordem da sprint, " +
	"cada um com o estado na frente (✅ feito, ➖ decidido não fazer, com quem foi decidido, ⏳ em andamento). Cada seção vira uma seção do quadro, com todos os itens. " +
	"Por último, sem seção, um item começando com Falta. Mantenha a lista completa: ao avançar, atualize o estado do item com escrever_nota (tipo sprint) em vez de acrescentar só o último passo. " +
	"Mesmo estilo da daily: substantivo do que foi feito, o novo dito como novo, sem arquivo, função, commit ou caminho."

// ExemploNotaDaily é uma nota no formato, com um projeto fictício.
const ExemploNotaDaily = "O frete do checkout passa a sair da tabela de faixas por região, com o prazo de entrega.\n" +
	"1. No checkout, o cliente digita o CEP e o campo preenche a cidade.\n" +
	"2. A loja pede o frete ao endpoint novo /pedidos/frete na API em Go, com o CEP e o peso do carrinho.\n" +
	"3. A API consulta a tabela nova de faixas de frete e devolve o preço e o prazo.\n" +
	"- Correção do frete grátis, que sumia com cupom. Acontecia porque o desconto zerava o subtotal antes do cálculo. Agora o frete usa o subtotal sem o cupom.\n" +
	"- Testado com três CEPs reais e um inexistente, que mostra o aviso na tela.\n" +
	"- Falta a lista de CEPs atendidos pela transportadora, que depende do cliente."

// AoTerminar é a frase das instruções gerais do servidor MCP.
const AoTerminar = "Ao terminar o trabalho, antes de encerrar, grave a nota da daily com complementar_nota no formato da reunião (veja a descrição de complementar_nota). "

// PedidoDaily é o pedido que entra no terminal quando a tarefa vai para
// Revisão ou Concluído com a nota vazia; `onde` é "Revisão" ou "Concluído".
func PedidoDaily(onde string) string {
	return "A tarefa foi para " + onde + ". Grave a nota da daily para a reunião, no formato da descrição de complementar_nota. " +
		"A primeira linha diz o que mudou para quem usa, depois um item por mudança começando pelo substantivo (um fluxo novo vai numerado), um item dizendo como foi testado, e por último o que falta e de quem depende, se faltar algo. " +
		"Quando foi um erro, diga o sintoma, a causa e o que passou a valer. O que é novo (coluna, tabela, endpoint, campo, tela) é dito como novo, com o nome técnico e a tecnologia: o time precisa saber o que passou a existir. " +
		"Sem nomes de arquivo, função, commit, branch, caminho ou SQL. " +
		"Se a mudança é visual, a nota precisa da imagem da tela depois da mudança: se ainda não há captura, tire agora, com a legenda nas palavras do item que ela mostra. Mudança sem tela não leva imagem."
}

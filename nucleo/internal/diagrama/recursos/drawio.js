// O visualizador do draw.io desenha o .drawio. As cores que o autor
// escolheu ficam; o estilo padrão (caixa branca, traço e texto pretos)
// ganha a paleta do tema, como no mermaid.
window.desenhar = async function (xml, nomeTema) {
  const t = aplicarTema(nomeTema);
  const alvo = document.getElementById('alvo');
  const div = document.createElement('div');
  div.setAttribute('data-mxgraph', JSON.stringify({ xml: xml, toolbar: '', nav: false, resize: true, lightbox: false, border: 0 }));
  alvo.innerHTML = '';
  // O visualizador mede o lugar antes de desenhar: o cartão precisa de largura.
  alvo.style.display = 'block';
  alvo.appendChild(div);
  try {
    GraphViewer.createViewerForElement(div);
  } catch (e) {
    return { Erro: 'O draw.io não abriu o arquivo: ' + String(e && e.message || e) };
  }
  // O desenho entra quando o visualizador termina: até 5 s.
  for (let n = 0; n < 125 && !alvo.querySelector('svg'); n++) {
    await new Promise(ok => setTimeout(ok, 40));
  }
  if (!alvo.querySelector('svg')) {
    return { Erro: 'O draw.io não desenhou o arquivo (ele está vazio ou com outro formato?)' };
  }
  alvo.style.display = '';
  // As cores novas do draw.io vêm como light-dark(clara, escura): vale a clara.
  const padrao = c => {
    let v = (c || '').replace(/\s/g, '').toLowerCase();
    const m = v.match(/^light-dark\(([^,]+),/);
    return m ? m[1] : v;
  };
  const branco = c => ['#fff', '#ffffff', 'white', 'rgb(255,255,255)'].includes(padrao(c));
  const preto = c => ['#000', '#000000', 'black', 'rgb(0,0,0)'].includes(padrao(c));
  let i = 0;
  // A cor vale pelo style (se houver) ou pelo atributo; a nova vai nos dois.
  const ler = (e, nome) => (e.style && e.style.getPropertyValue(nome)) || e.getAttribute(nome);
  const por = (e, nome, cor) => { e.setAttribute(nome, cor); if (e.style) e.style.setProperty(nome, cor); };
  alvo.querySelectorAll('svg *').forEach(e => {
    const fill = ler(e, 'fill'), stroke = ler(e, 'stroke');
    if (preto(fill) && e.tagName === 'path') {
      // A ponta da seta: cheia e com o traço preto.
      por(e, 'fill', t.linha);
      if (preto(stroke)) por(e, 'stroke', t.linha);
    } else if (preto(stroke)) {
      if (!fill || fill === 'none') {
        por(e, 'stroke', t.linha);
      } else {
        const cor = t.cores[i++ % t.cores.length];
        por(e, 'stroke', cor);
        if (branco(fill)) por(e, 'fill', misturar(t.fundo, cor, t.tinta));
      }
    }
    if (e.tagName === 'text' && (preto(fill) || !fill)) por(e, 'fill', t.texto);
    if (e.style && preto(e.style.color)) e.style.color = t.texto;
  });
  await document.fonts.ready;
  await esperarQuadro();
  return recorte();
};

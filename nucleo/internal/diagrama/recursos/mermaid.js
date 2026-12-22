// O mermaid desenha com as cores do tema; depois, cada caixa ganha uma
// cor da paleta (em ciclo), os grupos ficam tracejados e os cantos arredondados.
let numero = 0;
window.desenhar = async function (texto, nomeTema) {
  const t = aplicarTema(nomeTema);
  const alvo = document.getElementById('alvo');
  const c0 = t.cores[0];
  mermaid.initialize({
    startOnLoad: false, securityLevel: 'strict', theme: 'base', fontFamily: 'JBM, monospace',
    themeVariables: {
      fontFamily: 'JBM, monospace', fontSize: '14px', darkMode: nomeTema === 'escuro', background: t.fundo,
      primaryColor: misturar(t.fundo, c0, t.tinta), primaryBorderColor: c0, primaryTextColor: t.texto,
      secondaryColor: misturar(t.fundo, t.cores[1], t.tinta), secondaryBorderColor: t.cores[1], secondaryTextColor: t.texto,
      tertiaryColor: misturar(t.fundo, t.cores[3], t.tinta), tertiaryBorderColor: t.cores[3], tertiaryTextColor: t.texto,
      lineColor: t.linha, textColor: t.texto, mainBkg: misturar(t.fundo, c0, t.tinta), nodeBorder: c0,
      clusterBkg: misturar(t.fundo, t.cores[2], .04), clusterBorder: t.cores[2], titleColor: t.texto,
      edgeLabelBackground: t.fundo, labelTextColor: t.texto,
      actorBkg: misturar(t.fundo, c0, t.tinta), actorBorder: c0, actorTextColor: t.texto, actorLineColor: t.linha,
      signalColor: t.suave, signalTextColor: t.texto, labelBoxBkgColor: misturar(t.fundo, t.cores[3], t.tinta), labelBoxBorderColor: t.cores[3],
      loopTextColor: t.texto, activationBkgColor: misturar(t.fundo, t.cores[1], t.tinta), activationBorderColor: t.cores[1],
      noteBkgColor: misturar(t.fundo, t.cores[2], t.tinta), noteBorderColor: t.cores[2], noteTextColor: t.texto,
      sequenceNumberColor: t.fundo, attributeBackgroundColorOdd: misturar(t.fundo, t.texto, .03), attributeBackgroundColorEven: t.fundo,
      pie1: t.cores[0], pie2: t.cores[1], pie3: t.cores[2], pie4: t.cores[3], pie5: t.cores[4], pie6: t.cores[5],
      pieStrokeColor: t.fundo, pieOuterStrokeColor: t.borda, pieTitleTextColor: t.texto, pieSectionTextColor: t.fundo, pieLegendTextColor: t.texto,
      gitBranchLabel0: t.texto, git0: t.cores[0], git1: t.cores[1], git2: t.cores[2], git3: t.cores[3],
    },
    flowchart: { curve: 'basis', padding: 16, nodeSpacing: 46, rankSpacing: 56, htmlLabels: true, useMaxWidth: false },
    sequence: { useMaxWidth: false, actorMargin: 60, boxMargin: 10, mirrorActors: false },
    er: { useMaxWidth: false }, class: { useMaxWidth: false }, state: { useMaxWidth: false },
  });
  try {
    await mermaid.parse(texto);
  } catch (e) {
    return { Erro: 'O mermaid não entendeu o diagrama: ' + String(e && e.message || e).split('\n').slice(0, 3).join(' ') };
  }
  const { svg } = await mermaid.render('diagrama' + (++numero), texto);
  alvo.innerHTML = svg;
  const raiz = alvo.querySelector('svg');
  // Cada caixa com uma cor da paleta, em ciclo; os losangos (decisões) em âmbar.
  const caixas = raiz.querySelectorAll('g.node, g.actor-top, g.entityBox');
  let i = 0;
  caixas.forEach(no => {
    const formas = no.querySelectorAll(':scope > rect, :scope > polygon, :scope > circle, :scope > ellipse, :scope > path, :scope > g > rect, :scope > g > path');
    const losango = no.querySelector(':scope > polygon, :scope > g > polygon');
    const cor = losango ? t.cores[2] : t.cores[i++ % t.cores.length];
    formas.forEach(f => {
      f.style.stroke = cor; f.style.strokeWidth = '1.5px';
      f.style.fill = misturar(t.fundo, cor, t.tinta);
      if (f.tagName === 'rect') { f.setAttribute('rx', 8); f.setAttribute('ry', 8); }
    });
    no.querySelectorAll('.nodeLabel, text, span').forEach(r => { r.style.color = t.texto; r.style.fill = t.texto; r.style.fontWeight = '600'; });
  });
  raiz.querySelectorAll('rect.actor').forEach((r, k) => {
    const cor = t.cores[k % t.cores.length];
    r.style.stroke = cor; r.style.fill = misturar(t.fundo, cor, t.tinta); r.setAttribute('rx', 8); r.setAttribute('ry', 8);
  });
  raiz.querySelectorAll('.cluster rect').forEach(r => {
    r.style.strokeDasharray = '6 5'; r.style.strokeWidth = '1.3px'; r.setAttribute('rx', 12); r.setAttribute('ry', 12);
  });
  raiz.querySelectorAll('.cluster-label span, .cluster-label text, .cluster text').forEach(r => { r.style.color = t.cores[2]; r.style.fill = t.cores[2]; r.style.fontSize = '12px'; });
  raiz.querySelectorAll('.edgeLabel, .edgeLabel span, .edgeLabel p').forEach(r => { r.style.color = t.suave; r.style.fontSize = '12px'; r.style.background = t.fundo; });
  raiz.querySelectorAll('.flowchart-link, path.relation, .messageLine0, .messageLine1').forEach(r => { r.style.strokeWidth = '1.4px'; });
  raiz.style.background = 'transparent';
  await document.fonts.ready;
  await esperarQuadro();
  return recorte();
};

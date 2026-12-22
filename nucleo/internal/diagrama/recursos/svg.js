// Um SVG pronto (o que o PlantUML devolve), no cartão do tema.
window.desenhar = async function (svg, nomeTema) {
  aplicarTema(nomeTema);
  const alvo = document.getElementById('alvo');
  alvo.innerHTML = svg;
  const raiz = alvo.querySelector('svg');
  if (!raiz) {
    return { Erro: 'O desenho veio sem imagem' };
  }
  // Os scripts e links de dentro do SVG não rodam: é só para ver.
  raiz.querySelectorAll('script').forEach(e => e.remove());
  raiz.querySelectorAll('*').forEach(e => [...e.attributes].forEach(a => { if (/^on/i.test(a.name)) e.removeAttribute(a.name); }));
  raiz.style.background = 'transparent';
  await document.fonts.ready;
  await esperarQuadro();
  return recorte();
};

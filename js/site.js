/* Colmeia, o site. Tudo aqui melhora a página, mas ela funciona e se lê sem JavaScript. */
const raiz = document.documentElement;
const reduz = window.matchMedia("(prefers-reduced-motion: reduce)");
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const suave = (t) => t * t * (3 - 2 * t);

/* ---------- A abelha-robô da Colmeia em SVG (a mascote do app) ---------- */
let nAbelha = 0;
function abelha() {
  const id = "ab" + nAbelha++;
  const asa = (l) => '<g transform="translate(' + l * 25 + ' -14)"><g class="asa ' + (l < 0 ? "e" : "d") + '"><g transform="translate(' + l * 16 + ' -7) rotate(' + l * 42 + ')">' +
    '<polygon points="0,-17 14.7,-8.5 14.7,8.5 0,17 -14.7,8.5 -14.7,-8.5" fill="url(#' + id + 'a)" stroke="#ae8ff7" stroke-opacity=".9" stroke-width="1.6" stroke-linejoin="round"/>' +
    '<path d="M' + -l * 9 + ' -9 L' + -l * 2 + ' -13" stroke="#fff" stroke-opacity=".75" stroke-width="1.8" stroke-linecap="round"/></g></g></g>';
  return '<svg class="abelha-svg" viewBox="-70 -80 140 145" aria-hidden="true"><defs>' +
    '<radialGradient id="' + id + 'm" cx=".36" cy=".28" r=".85"><stop offset="0" stop-color="#ffe9b0"/><stop offset=".35" stop-color="#f4b544"/><stop offset=".85" stop-color="#d98a1f"/><stop offset="1" stop-color="#b06a14"/></radialGradient>' +
    '<linearGradient id="' + id + 'a" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#e3d8ff" stop-opacity=".85"/><stop offset="1" stop-color="#5b47bd" stop-opacity=".55"/></linearGradient>' +
    '<mask id="' + id + 'k" maskUnits="userSpaceOnUse" x="-70" y="-75" width="140" height="140"><polygon points="-40,6 -23,-24 23,-24 40,6 23,36 -23,36" fill="#fff" stroke="#fff" stroke-width="12" stroke-linejoin="round"/></mask></defs>' +
    '<g class="corpo">' + asa(-1) + asa(1) +
    '<g stroke="#6b6390" stroke-width="3" stroke-linecap="round" fill="none"><path d="M-9 -27 Q-12 -36 -17 -43"/><path d="M9 -27 Q12 -36 17 -43"/></g>' +
    '<circle cx="-17.5" cy="-44.5" r="4.4" fill="#f1b65f"/><circle cx="17.5" cy="-44.5" r="4.4" fill="#f1b65f"/>' +
    '<polygon points="-40,6 -23,-24 23,-24 40,6 23,36 -23,36" fill="url(#' + id + 'm)" stroke="url(#' + id + 'm)" stroke-width="12" stroke-linejoin="round"/>' +
    '<g mask="url(#' + id + 'k)"><rect x="-60" y="17" width="120" height="7" fill="#2a2638"/><rect x="-60" y="29.5" width="120" height="7" fill="#2a2638"/></g>' +
    '<rect x="-26" y="-20" width="52" height="31" rx="10" fill="#141221" stroke="#8f72f6" stroke-width="2"/>' +
    '<g fill="#7fe6f2"><circle cx="-11" cy="-6" r="5"/><circle cx="11" cy="-6" r="5"/><circle cx="-9.6" cy="-7.4" r="1.7" fill="#141221"/><circle cx="12.4" cy="-7.4" r="1.7" fill="#141221"/><circle cx="0" cy="4" r="2"/></g>' +
    "</g></svg>";
}

/* ---------- Tema ---------- */
const botaoTema = document.querySelector(".tema");
function guardado() { try { return localStorage.getItem("colmeia-tema"); } catch (e) { return null; } }
const sistemaEscuro = window.matchMedia("(prefers-color-scheme: dark)");
function aplicarTema(escolha) {
  const t = (escolha || guardado()) === "light" ? "light" : "dark";
  raiz.dataset.theme = t;
  const escuro = t === "dark";
  raiz.dataset.efetivo = escuro ? "escuro" : "claro";
  botaoTema.setAttribute("aria-pressed", String(escuro));
  botaoTema.setAttribute("aria-label", escuro ? "Usar o tema claro" : "Usar o tema escuro");
  document.dispatchEvent(new CustomEvent("colmeia-tema"));
}
botaoTema.addEventListener("click", () => {
  const novo = raiz.dataset.efetivo === "escuro" ? "light" : "dark";
  try { localStorage.setItem("colmeia-tema", novo); } catch (e) { /* vale só nesta visita */ }
  const trocar = () => aplicarTema(novo);
  if (reduz.matches) { trocar(); return; }
  /* A página inteira cruza de uma vez, numa camada só, sem repintar cada elemento. */
  if (typeof document.startViewTransition === "function") { document.startViewTransition(trocar); return; }
  raiz.classList.add("trocando"); setTimeout(() => raiz.classList.remove("trocando"), 350);
  trocar();
});
sistemaEscuro.addEventListener("change", () => { if (!guardado()) aplicarTema(); });
aplicarTema();

/* ---------- Topo e menu ---------- */
const topo = document.getElementById("topo");
const botaoMenu = document.querySelector(".menu"), gaveta = document.getElementById("gaveta");
function menu(abrir) {
  gaveta.hidden = !abrir;
  botaoMenu.setAttribute("aria-expanded", String(abrir));
  botaoMenu.setAttribute("aria-label", abrir ? "Fechar o menu" : "Abrir o menu");
  topo.classList.toggle("rolou", abrir || scrollY > 24);
}
botaoMenu.addEventListener("click", () => { menu(gaveta.hidden); if (!gaveta.hidden) gaveta.querySelector("a").focus(); });
gaveta.addEventListener("click", (e) => { if (e.target.closest("a")) menu(false); });
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !gaveta.hidden) { menu(false); botaoMenu.focus(); } });
document.addEventListener("click", (e) => { if (!gaveta.hidden && !gaveta.contains(e.target) && !botaoMenu.contains(e.target)) menu(false); });

/* ---------- Abertura: a abelha-robô voa em oito entre as letras ---------- */
/* Ela fica entre as duas camadas do nome, então passa atrás de C, L, E e A e na frente de O, M e I. */
const palco = document.getElementById("palco-nome"), nome = document.getElementById("t-nome");
const voadora = document.getElementById("abelha-nome");
voadora.innerHTML = abelha();
const VOLTA = 16; /* segundos por oito */
let caixaNome = null, tempoVoo = 0, ultimo = 0, rodandoVoo = false, aberturaNaTela = true;
function medirNome() {
  const p = palco.getBoundingClientRect(), n = nome.getBoundingClientRect();
  caixaNome = { x: n.left - p.left, y: n.top - p.top, w: n.width, h: n.height, b: voadora.offsetWidth };
}
function pousar(t) {
  const c = caixaNome, a = (t / VOLTA) * Math.PI * 2;
  const x = c.x + c.w * (0.5 + 0.43 * Math.sin(a)), y = c.y + c.h * (0.46 + 0.3 * Math.sin(2 * a));
  const vx = Math.cos(a), escala = 0.9 + 0.12 * Math.cos(2 * a);
  voadora.style.transform = "translate(" + (x - c.b / 2).toFixed(1) + "px," + (y - c.b / 2).toFixed(1) + "px) rotate(" + (vx * 9).toFixed(2) + "deg) scale(" + escala.toFixed(3) + ")";
}
function voarNome(agora) {
  if (!rodandoVoo) return;
  tempoVoo += Math.min(agora - (ultimo || agora), 50) / 1000; ultimo = agora;
  pousar(tempoVoo);
  requestAnimationFrame(voarNome);
}
function ligarVoo() {
  if (rodandoVoo || reduz.matches || document.hidden || !aberturaNaTela) return;
  rodandoVoo = true; ultimo = 0; requestAnimationFrame(voarNome);
}
medirNome();
if (reduz.matches) {
  pousar(VOLTA * 0.06); /* parada perto do M */
} else {
  voadora.classList.add("viva");
  pousar(0);
  if ("IntersectionObserver" in window) {
    new IntersectionObserver((es) => { aberturaNaTela = es[0].isIntersecting; if (aberturaNaTela) ligarVoo(); else rodandoVoo = false; }).observe(palco);
  }
  document.addEventListener("visibilitychange", () => { if (document.hidden) rodandoVoo = false; else ligarVoo(); });
  ligarVoo();
}
requestAnimationFrame(() => voadora.classList.add("pronta"));
window.addEventListener("resize", () => { medirNome(); pousar(tempoVoo); });
if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => { medirNome(); pousar(tempoVoo); });

/* ---------- A vitrine da abertura: as abas com uma tela de verdade em cada uma ---------- */
const listaAbas = document.querySelector(".abas");
if (listaAbas) {
  const abas = Array.from(listaAbas.querySelectorAll('[role="tab"]'));
  const paineis = abas.map((a) => document.getElementById(a.getAttribute("aria-controls")));
  function escolherAba(i, focar) {
    abas.forEach((a, k) => {
      const ativa = k === i;
      a.setAttribute("aria-selected", String(ativa));
      a.tabIndex = ativa ? 0 : -1;
      paineis[k].hidden = !ativa;
      paineis[k].classList.toggle("entra", ativa);
    });
    if (focar) abas[i].focus();
  }
  abas.forEach((a, i) => a.addEventListener("click", () => escolherAba(i, false)));
  listaAbas.addEventListener("keydown", (e) => {
    const atual = abas.findIndex((a) => a.getAttribute("aria-selected") === "true");
    let i = atual;
    if (e.key === "ArrowRight") i = (atual + 1) % abas.length;
    else if (e.key === "ArrowLeft") i = (atual - 1 + abas.length) % abas.length;
    else if (e.key === "Home") i = 0;
    else if (e.key === "End") i = abas.length - 1;
    else return;
    e.preventDefault();
    escolherAba(i, true);
  });
}

/* ---------- A colmeia ao vivo (exemplo) ---------- */
const ROTULO = { trabalhando: "Trabalhando", vez: "Sua vez", revisao: "Revisão", concluido: "Concluído" };
const agentes = [
  { agente: "Claude Code", projeto: "loja-web", titulo: "Nova tela de pedidos", linhas: ["> Crie a tela de pedidos com filtro", "* Read(src/clientes/ListaClientes.tsx)", "* Write(src/pedidos/ListaPedidos.tsx)", "* Tests: 24 passed, 24 total", "? Sigo com o estado vazio da lista?"] },
  { agente: "Codex", projeto: "api-pedidos", titulo: "Limitar requisições por cliente", linhas: ["> Limite de 60 pedidos por minuto", "* editando middleware/limite.go", "* go test ./middleware ok", "* o limite volta a zero a cada minuto", "? Conto por chave da conta ou por IP?"] },
  { agente: "Gemini CLI", projeto: "app-entregas", titulo: "Rastreio do entregador no mapa", linhas: ["> Mostrar o entregador no mapa", "* lendo telas/rastreio.dart", "* a posição atualiza a cada 10 s", "* testes do rastreio passaram", "? Uso a cor do app ou a do mapa?"] },
  null,
  { agente: "OpenCode", projeto: "loja-web", titulo: "Corrigir desconto do cupom" },
  { agente: "Claude Code", projeto: "api-pedidos", titulo: "Webhook de pagamento", linhas: ["> Receber o aviso de pagamento", "* Write(webhook/pagamento.go)", "* rodando go test ./webhook", "* 12 testes passaram", "? Guardo o aviso repetido ou ignoro?"] },
  { agente: "Codex", projeto: "app-entregas", titulo: "Testes do checkout" }
];
const favo = document.getElementById("favo");
const celulas = Array.from(favo.querySelectorAll(".celula"));
const voo = document.createElement("div");
voo.className = "abelha-voo viva"; voo.innerHTML = abelha(); voo.setAttribute("aria-hidden", "true");
favo.appendChild(voo);
const balaoTexto = document.getElementById("balao-texto"), balaoHora = document.getElementById("balao-hora");
const abertaAgente = document.getElementById("aberta-agente"), abertaProjeto = document.getElementById("aberta-projeto");
const linhasTexto = document.getElementById("linhas-texto");
let minuto = 32, onde = 2;

function mudar(i, estado) {
  const c = celulas[i];
  c.dataset.estado = estado;
  const cb = c.querySelector(".estado");
  cb.className = "estado " + estado;
  cb.innerHTML = (estado === "trabalhando" ? "<i></i>" : "") + ROTULO[estado];
}
function posicao(i) {
  const c = celulas[i], r = favo.getBoundingClientRect(), b = c.getBoundingClientRect(), v = voo.getBoundingClientRect();
  return { x: b.left - r.left + b.width / 2 - v.width / 2, y: b.top - r.top - v.height * 0.34 };
}
let xy = null, animacao = null;
function voar(i, imediato) {
  const p = posicao(i);
  if (!xy || imediato || reduz.matches) { voo.style.transform = "translate(" + p.x + "px," + p.y + "px)"; xy = p; return; }
  const meio = { x: (xy.x + p.x) / 2, y: Math.min(xy.y, p.y) - 46 };
  if (animacao) animacao.cancel();
  animacao = voo.animate([
    { transform: "translate(" + xy.x + "px," + xy.y + "px) rotate(0deg)" },
    { transform: "translate(" + meio.x + "px," + meio.y + "px) rotate(" + (p.x > xy.x ? 9 : -9) + "deg)" },
    { transform: "translate(" + p.x + "px," + p.y + "px) rotate(0deg)" }
  ], { duration: 1100, easing: "cubic-bezier(0.3, 0.7, 0.2, 1)", fill: "forwards" });
  const fim = "translate(" + p.x + "px," + p.y + "px)";
  animacao.onfinish = () => { voo.style.transform = fim; animacao.cancel(); };
  xy = p;
}
function anunciar(i) {
  const a = agentes[i];
  balaoTexto.textContent = a.projeto + " espera você";
  balaoHora.textContent = "desde 14:" + String(minuto).padStart(2, "0");
  abertaAgente.textContent = a.agente;
  abertaProjeto.textContent = a.projeto + " · " + a.titulo;
  linhasTexto.textContent = a.linhas.join("\n");
}

/* O favo que se desfaz nas linhas do terminal: as paredes da célula são feitas das letras da saída do agente. */
const desfaz = document.getElementById("desfaz");
const desenho = desfaz.getContext("2d");
const W = 520, H = 300;
let particulas = [], inicioDesfaz = 0, rodandoDesfaz = false;
function prepararCanvas() {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  desfaz.width = W * dpr; desfaz.height = H * dpr;
  desenho.setTransform(dpr, 0, 0, dpr, 0, 0);
}
function montarParticulas(linhas) {
  desenho.font = '17px "Courier Prime", monospace';
  const cw = desenho.measureText("M").width, lh = 33, y0 = 50, x0 = 6;
  const alvos = [];
  linhas.forEach((linha, li) => {
    for (let k = 0; k < linha.length; k++) {
      const ch = linha[k];
      if (ch === " ") continue;
      alvos.push({ ch, x: x0 + k * cw, y: y0 + li * lh, linha: li, destaque: k === 0 || linha[0] === "?" });
    }
  });
  const n = alvos.length, cx = W / 2, cy = H / 2 + 6, rr = 118;
  const cantos = [];
  for (let k = 0; k < 6; k++) { const a = -Math.PI / 2 + (k * Math.PI) / 3; cantos.push([cx + rr * Math.cos(a), cy + rr * Math.sin(a) * 0.92]); }
  particulas = alvos.map((alvo, i) => {
    const s = (i / n) * 6, lado = Math.floor(s), f = s - lado;
    const a = cantos[lado % 6], b = cantos[(lado + 1) % 6];
    return { ...alvo, sx: a[0] + (b[0] - a[0]) * f, sy: a[1] + (b[1] - a[1]) * f, atraso: 0.12 + alvo.linha * 0.07 + Math.random() * 0.22, giro: (Math.random() - 0.5) * 1.6 };
  });
}
const saida = (t) => (t >= 1 ? 1 : 1 - Math.pow(2, -10 * t));
function pintarDesfaz(agora) {
  const t = (agora - inicioDesfaz) / 1000;
  desenho.clearRect(0, 0, W, H);
  desenho.font = '17px "Courier Prime", monospace';
  desenho.textBaseline = "middle";
  let terminou = true;
  for (const p of particulas) {
    const local = clamp((t - 0.45 - p.atraso) / 1.0, 0, 1);
    if (local < 1) terminou = false;
    const e = saida(local);
    const x = p.sx + (p.x - p.sx) * e, y = p.sy + (p.y - p.sy) * e;
    const cor = local < 1 ? "rgba(244, 181, 68," + (0.55 + 0.45 * (1 - e)) + ")" : p.destaque ? "#f4b544" : "#ece6f7";
    desenho.fillStyle = local >= 1 ? cor : e > 0.85 ? (p.destaque ? "#f4b544" : "#ece6f7") : cor;
    if (local > 0 && local < 1) {
      desenho.save(); desenho.translate(x, y); desenho.rotate(p.giro * (1 - e)); desenho.fillText(p.ch, 0, 0); desenho.restore();
    } else desenho.fillText(p.ch, x, y);
  }
  if (!terminou && rodandoDesfaz) requestAnimationFrame(pintarDesfaz); else rodandoDesfaz = false;
}
function desfazer(i) {
  montarParticulas(agentes[i].linhas);
  inicioDesfaz = performance.now();
  if (reduz.matches) { inicioDesfaz -= 10000; rodandoDesfaz = false; pintarDesfaz(performance.now()); return; }
  if (!rodandoDesfaz) { rodandoDesfaz = true; requestAnimationFrame(pintarDesfaz); }
}
prepararCanvas();
document.getElementById("celula-aberta").classList.add("com-canvas");
const fontesProntas = document.fonts && document.fonts.load ? document.fonts.load('15px "Courier Prime"').catch(() => {}) : Promise.resolve();

requestAnimationFrame(() => { voar(onde, true); anunciar(onde); });
window.addEventListener("resize", () => voar(onde, true));

let vez = 0;
function passo() {
  mudar(onde, "trabalhando");
  vez++;
  if (vez % 3 === 0) {
    const rev = celulas[4].dataset.estado === "revisao" ? 4 : 6;
    mudar(rev, rev === 4 ? "concluido" : "revisao");
  }
  const candidatos = [0, 1, 2, 5].filter((i) => i !== onde);
  onde = candidatos[vez % candidatos.length];
  minuto = (minuto + 3 + (vez % 4)) % 60;
  mudar(onde, "vez");
  anunciar(onde);
  voar(onde);
  setTimeout(() => desfazer(onde), reduz.matches ? 0 : 700);
}
let relogio = null, favoNaTela = false, visivel = !document.hidden, jaDesfez = false;
function ligar() {
  if (!favoNaTela || !visivel) return;
  if (!jaDesfez) { jaDesfez = true; fontesProntas.then(() => desfazer(onde)); }
  if (relogio || reduz.matches) return;
  relogio = setInterval(passo, 4600);
}
function desligar() { clearInterval(relogio); relogio = null; }
if ("IntersectionObserver" in window) {
  new IntersectionObserver((es) => { favoNaTela = es[0].isIntersecting; if (favoNaTela) ligar(); else desligar(); }, { threshold: 0.25 }).observe(favo);
} else { favoNaTela = true; ligar(); }
document.addEventListener("visibilitychange", () => { visivel = !document.hidden; if (visivel) ligar(); else desligar(); });

/* ---------- A janela em camadas e as telas em perspectiva ---------- */
const secaoJanela = document.getElementById("janela");
const janela3d = document.getElementById("janela-3d");
const camadas = {};
janela3d.querySelectorAll("[data-camada]").forEach((el) => { camadas[el.dataset.camada] = el; });
const partes = Array.from(document.querySelectorAll("#partes li"));
/* As camadas carregam quando a seção chega perto; o carregamento preguiçoso do navegador não enxerga bem dentro do 3D. */
function carregarCamadas() {
  janela3d.querySelectorAll("img[data-src]").forEach((img) => {
    /* sizes pela largura que a camada tem em foco, o maior tamanho em que ela aparece */
    const w = janela3d.clientWidth, h = janela3d.clientHeight, g = GEOMETRIA[img.parentElement.dataset.camada];
    if (w && g) img.sizes = Math.round(g.largura * w * Math.min(1 / g.largura, (innerHeight * 0.85) / h, 2.4)) + "px";
    img.srcset = img.dataset.srcset; img.src = img.dataset.src; img.removeAttribute("data-src"); img.removeAttribute("data-srcset");
  });
}
if ("IntersectionObserver" in window) {
  const ioCamadas = new IntersectionObserver((es) => { if (es[0].isIntersecting) { ioCamadas.disconnect(); carregarCamadas(); } }, { rootMargin: "900px 0px" });
  ioCamadas.observe(secaoJanela);
} else requestAnimationFrame(carregarCamadas);
/* A janela se abre em camadas e, a cada passo, a camada da vez vem para a frente, reta e grande.
   Cada camada leva a inclinação da janela sozinha, girando em volta do mesmo ponto, para poder se endireitar sem as outras. */
const ordemPartes = ["lateral", "quadro", "terminal", "lousa"];
const sombra = janela3d.querySelector(".janela-sombra");
const listaPartes = document.getElementById("partes");
const fixoJanela = secaoJanela.querySelector(".fixo");
const cabecaJanela = secaoJanela.querySelector(".cabeca");
/* onde fica cada camada na janela (fração da largura) e quanto ela se afasta aberta (x, y, z em fração da largura) */
const GEOMETRIA = {
  lateral: { esquerda: 0, largura: 0.2472, abre: [-0.08, 0, 0.1] },
  quadro: { esquerda: 0.2472, largura: 0.7528, abre: [0.03, -0.02, 0.34] },
  terminal: { esquerda: 0.2472, largura: 0.7528, abre: [0.015, -0.01, 0.2] },
  lousa: { esquerda: 0.2472, largura: 0.7528, abre: [0, 0, 0.04] }
};
/* e: o quanto a janela está aberta; vez: o quanto cada camada já veio para a frente (0 a 1); resto: a opacidade das que não vieram */
function pintarJanela(e, vez, resto, ativa) {
  const w = janela3d.clientWidth, h = janela3d.clientHeight, estreito = innerWidth < 700;
  const rx = e * 52, rz = e * (estreito ? -18 : -26), s0 = 1 - e * (estreito ? 0.3 : 0.16);
  const ox = 0.5 * w, oy = 0.6 * h;
  /* a área livre para a camada da vez: a coluna da cena, entre o topo do site e o fim da tela (ou a lista, quando ela fica embaixo) */
  /* medida no bloco fixo, que sobe junto com a seção no fim: a camada da vez sai com ela */
  const jr = janela3d.getBoundingClientRect(), fr = fixoJanela.getBoundingClientRect();
  /* com a lista embaixo (tela estreita), o título fica em cima da cena: a camada começa abaixo dele */
  const cima = innerWidth <= 1080 ? cabecaJanela.getBoundingClientRect().bottom + 12 : fr.top + 88;
  const baixo = innerWidth <= 1080 ? listaPartes.getBoundingClientRect().top - 14 : fr.top + Math.min(fr.height, innerHeight) - 28;
  const livreW = jr.width, livreH = Math.max(120, baixo - cima);
  const alvoX = jr.width / 2, alvoY = (cima + baixo) / 2 - jr.top;
  /* quanto a camada mais à frente apaga as outras */
  const maior = Math.max(0, ...ordemPartes.map((n) => vez[n] || 0));
  sombra.style.transform = "rotateX(" + rx.toFixed(2) + "deg) rotateZ(" + rz.toFixed(2) + "deg) scale(" + s0.toFixed(3) + ") translateZ(-1px)";
  sombra.style.opacity = String(resto);
  for (const nome of ordemPartes) {
    const g = GEOMETRIA[nome], el = camadas[nome];
    const lw = g.largura * w, esq = g.esquerda * w;
    const k = vez[nome] || 0;
    const sf = Math.min(livreW / lw, livreH / h, 2.4);
    const sc = s0 + (sf - s0) * k;
    const cx = esq + lw / 2, cy = h / 2;
    const tx = k * (alvoX - ox - sf * (cx - ox)), ty = k * (alvoY - oy - sf * (cy - oy));
    const [ax, ay, az] = g.abre, d = e * (1 - k);
    /* a camada é desenhada b vezes maior (o tamanho em foco) e a última parte do transform a devolve ao lugar */
    const b = Math.max(1, Math.min(2.4, w / lw));
    const tam = (lw * b).toFixed(1) + "px," + (h * b).toFixed(1) + "px," + esq.toFixed(1) + "px";
    if (el.dataset.tam !== tam) {
      el.dataset.tam = tam;
      el.style.width = (lw * b).toFixed(1) + "px"; el.style.height = (h * b).toFixed(1) + "px"; el.style.left = esq.toFixed(1) + "px";
      el.style.setProperty("--b", b.toFixed(3));
    }
    const qx = ox - esq, qy = oy, volta = 1 / b;
    el.style.transformOrigin = qx.toFixed(1) + "px " + qy.toFixed(1) + "px";
    el.style.transform = "translate(" + tx.toFixed(1) + "px," + ty.toFixed(1) + "px) rotateX(" + (rx * (1 - k)).toFixed(2) + "deg) rotateZ(" + (rz * (1 - k)).toFixed(2) + "deg) scale(" + sc.toFixed(3) +
      ") translate3d(" + (ax * w * d).toFixed(1) + "px," + (ay * w * d).toFixed(1) + "px," + (az * w * d).toFixed(1) + "px)" +
      " translate(" + (qx * (volta - 1)).toFixed(2) + "px," + (qy * (volta - 1)).toFixed(2) + "px) scale(" + volta.toFixed(4) + ")";
    el.style.zIndex = k > 0.001 ? String(5 + Math.round(k * 10)) : "";
    el.classList.toggle("em-foco", k > 0.5);
    /* as outras apagam na medida em que a da vez chega; a que está vindo ou voltando fica acesa */
    const apaga = (1 - 0.72 * Math.max(0, maior - k)) * (k > 0.001 ? 1 : resto);
    el.style.opacity = String(apaga.toFixed(3));
  }
  partes.forEach((li) => li.classList.toggle("ativa", ativa === "todas" || li.dataset.parte === ativa));
}
/* curva sem tranco: começa e termina com velocidade zero e aceleração zero */
const macia = (t) => t * t * t * (t * (t * 6 - 15) + 10);
/* A rolagem: a janela abre, as quatro partes vêm uma por vez e a lousa fica, inteira, levando para a próxima seção.
   Cada parte tem um centro no caminho; ela chega antes dele e sai depois, cruzando com a próxima, para nunca parar seco.
   O progresso mostrado persegue o da rolagem com um pouco de inércia, o que tira os degraus da roda do mouse. */
let pAlvo = 0, pMostrado = -1, ultimoP = 0, seguindo = false;
function progressoJanela() {
  const r = secaoJanela.getBoundingClientRect();
  const total = r.height - innerHeight;
  return total <= 0 ? null : clamp(-r.top / total, 0, 1);
}
function desenharJanela(p) {
  const e = macia(clamp(p / 0.12, 0, 1));
  const passo = ((p - 0.08) / 0.84) * 4;
  const vez = {};
  let ativa = null, melhor = 0;
  ordemPartes.forEach((nome, i) => {
    const c = i + 0.5, dist = passo - c;
    /* chega em 0,55 de passo, fica cheia só um instante perto do centro e sai cruzando com a próxima */
    let k = macia(clamp(1 - (Math.abs(dist) - 0.1) / 0.55, 0, 1));
    if (nome === "lousa" && dist > 0) k = 1;
    vez[nome] = k;
    if (k > melhor) { melhor = k; ativa = nome; }
  });
  const resto = 1 - macia(clamp((passo - 3.55) / 0.4, 0, 1));
  pintarJanela(e, vez, resto, melhor > 0.02 ? ativa : null);
}
function seguir(agora) {
  const dt = Math.min(0.05, (agora - ultimoP) / 1000 || 0.016); ultimoP = agora;
  pMostrado += (pAlvo - pMostrado) * (1 - Math.exp(-dt / 0.11));
  if (Math.abs(pAlvo - pMostrado) < 0.0004) pMostrado = pAlvo;
  desenharJanela(pMostrado);
  if (pMostrado !== pAlvo && janelaNaTela) requestAnimationFrame(seguir); else seguindo = false;
}
function atualizarJanela() {
  const p = progressoJanela();
  if (p === null) { pintarJanela(0, {}, 1, "todas"); return; }
  pAlvo = p;
  /* chegando de longe (link, recarga) pula direto, sem atravessar a seção inteira */
  if (pMostrado < 0 || Math.abs(pAlvo - pMostrado) > 0.25) { pMostrado = pAlvo; desenharJanela(p); return; }
  if (!seguindo) { seguindo = true; ultimoP = performance.now(); requestAnimationFrame(seguir); }
}
const planos = Array.from(document.querySelectorAll(".plano"));
const planosVisiveis = new Set();
function atualizarPlanos() {
  const meio = innerHeight / 2;
  planosVisiveis.forEach((pl) => {
    const r = pl.getBoundingClientRect();
    const d = clamp((r.top + r.height / 2 - meio) / innerHeight, -1, 1);
    /* perto do meio da tela ela fica reta de verdade: qualquer inclinação reamostra a imagem e o texto borra */
    const fora = Math.max(0, Math.abs(d) - 0.14) / 0.86;
    if (fora === 0) { if (pl.style.transform !== "none") pl.style.transform = "none"; return; }
    const f = Math.sign(d) * Math.pow(suave(fora), 0.9);
    pl.style.transform = "rotateX(" + (f * 26).toFixed(2) + "deg) rotateY(" + (f * -9).toFixed(2) + "deg) scale(" + (1 - Math.abs(f) * 0.08).toFixed(3) + ")";
  });
}
let janelaNaTela = false, quadroPedido = false;
function quadro() {
  quadroPedido = false;
  topo.classList.toggle("rolou", scrollY > 24 || !gaveta.hidden);
  if (reduz.matches) return;
  if (janelaNaTela) atualizarJanela();
  if (planosVisiveis.size) atualizarPlanos();
}
function pedirQuadro() { if (!quadroPedido) { quadroPedido = true; requestAnimationFrame(quadro); } }
addEventListener("scroll", pedirQuadro, { passive: true });
addEventListener("resize", pedirQuadro);
if (reduz.matches) {
  pintarJanela(0, {}, 1, "todas");
} else if ("IntersectionObserver" in window) {
  new IntersectionObserver((es) => { janelaNaTela = es[0].isIntersecting; pedirQuadro(); }, { rootMargin: "100px" }).observe(secaoJanela);
  const io = new IntersectionObserver((es) => { es.forEach((e) => { if (e.isIntersecting) planosVisiveis.add(e.target); else planosVisiveis.delete(e.target); }); pedirQuadro(); }, { rootMargin: "80px" });
  planos.forEach((pl) => io.observe(pl));
} else { janelaNaTela = true; planos.forEach((pl) => planosVisiveis.add(pl)); }
quadro();

/* ---------- Visualizador: a tela abre por cima, no tamanho real, com a página desfocada atrás ---------- */
const visor = document.createElement("dialog");
visor.className = "visor";
visor.setAttribute("aria-label", "Tela ampliada");
visor.innerHTML = '<figure><img alt="" decoding="async"><figcaption></figcaption></figure>' +
  '<button type="button" class="visor-fechar" aria-label="Fechar"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>';
document.body.appendChild(visor);
const imgVisor = visor.querySelector("img"), legendaVisor = visor.querySelector("figcaption");
let voltaFoco = null;
function abrirVisor(link) {
  const img = link.querySelector("img");
  /* o recorte da página é só um pedaço; o visualizador abre a tela inteira */
  imgVisor.srcset = link.dataset.cheia || ""; imgVisor.sizes = "min(1440px, 94vw)"; imgVisor.src = link.href;
  imgVisor.alt = img.alt; legendaVisor.textContent = img.alt;
  voltaFoco = link;
  raiz.classList.add("visor-aberto");
  visor.showModal();
}
function fecharVisor() { if (visor.open) visor.close(); }
visor.addEventListener("close", () => { raiz.classList.remove("visor-aberto"); if (voltaFoco) voltaFoco.focus({ preventScroll: true }); });
/* clicar fora da imagem ou no botão fecha; Esc o próprio dialog já fecha */
visor.addEventListener("click", (e) => { if (e.target === visor || e.target.closest(".visor-fechar")) fecharVisor(); });
if (typeof visor.showModal === "function") {
  document.querySelectorAll("a[data-cheia]").forEach((a) => a.addEventListener("click", (e) => {
    if (e.ctrlKey || e.metaKey || e.shiftKey || e.button !== 0) return;
    e.preventDefault(); abrirVisor(a);
  }));
}

/* ---------- Vídeo: toca só enquanto aparece e nunca sozinho para quem pede menos movimento ---------- */
const filme = document.getElementById("filme"), pausa = document.getElementById("pausa");
let parado = reduz.matches;
const I_PAUSA = '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="5" width="4" height="14" rx="1"/><rect x="14" y="5" width="4" height="14" rx="1"/></svg>';
const I_TOCAR = '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5.5v13a1 1 0 0 0 1.5.86l10.5-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5z"/></svg>';
function rotular() {
  const tocando = !filme.paused;
  pausa.innerHTML = (tocando ? I_PAUSA : I_TOCAR) + "<span>" + (tocando ? "Pausar o vídeo" : "Ver o vídeo") + "</span>";
  pausa.setAttribute("aria-pressed", String(!tocando));
}
function tocar() { const p = filme.play(); if (p && p.catch) p.catch(rotular); }
filme.addEventListener("play", rotular); filme.addEventListener("pause", rotular);
pausa.addEventListener("click", () => { if (filme.paused) { parado = false; tocar(); } else { parado = true; filme.pause(); } });
/* Tela cheia: o quadro do vídeo com os controles; no iPhone só o próprio vídeo sabe abrir. */
const cheia = document.getElementById("cheia"), quadroFilme = filme.closest(".filme");
cheia.addEventListener("click", () => {
  if (document.fullscreenElement) { document.exitFullscreen(); return; }
  if (quadroFilme.requestFullscreen) { quadroFilme.requestFullscreen().catch(() => {}); if (filme.paused) { parado = false; tocar(); } }
  else if (filme.webkitEnterFullscreen) { filme.webkitEnterFullscreen(); }
  else { cheia.hidden = true; }
});
if (!document.fullscreenEnabled && !filme.webkitEnterFullscreen) cheia.hidden = true;
/* A barra: quanto do vídeo já passou, com a abelha na ponta. Clicar, arrastar ou usar as setas leva para outro ponto. */
const trilha = document.getElementById("trilha"), feita = document.getElementById("trilha-feita"), abelhaTrilha = document.getElementById("trilha-abelha");
abelhaTrilha.innerHTML = abelha();
const duracao = () => (isFinite(filme.duration) && filme.duration > 0 ? filme.duration : 54);
let andando = false;
function marcar() {
  const t = filme.currentTime, d = duracao(), f = clamp(t / d, 0, 1);
  feita.style.transform = "scaleX(" + f.toFixed(4) + ")";
  abelhaTrilha.style.transform = "translateX(" + (f * trilha.clientWidth).toFixed(1) + "px)";
  trilha.setAttribute("aria-valuemax", String(Math.round(d)));
  trilha.setAttribute("aria-valuenow", String(Math.round(t)));
  trilha.setAttribute("aria-valuetext", Math.round(t) + " de " + Math.round(d) + " segundos");
}
function andar() { marcar(); if (andando) requestAnimationFrame(andar); }
filme.addEventListener("play", () => { abelhaTrilha.classList.add("viva"); if (!andando) { andando = true; requestAnimationFrame(andar); } });
filme.addEventListener("pause", () => { abelhaTrilha.classList.remove("viva"); andando = false; marcar(); });
filme.addEventListener("seeked", marcar); filme.addEventListener("loadedmetadata", marcar);
addEventListener("resize", marcar);
function irPara(t) {
  if (filme.readyState === 0) { filme.preload = "metadata"; filme.load(); filme.addEventListener("loadedmetadata", () => { filme.currentTime = clamp(t, 0, duracao()); }, { once: true }); return; }
  filme.currentTime = clamp(t, 0, duracao()); marcar();
}
function pelaPosicao(ev) { const r = trilha.getBoundingClientRect(); irPara(((ev.clientX - r.left) / r.width) * duracao()); }
trilha.addEventListener("pointerdown", (ev) => { trilha.setPointerCapture(ev.pointerId); pelaPosicao(ev); });
trilha.addEventListener("pointermove", (ev) => { if (trilha.hasPointerCapture(ev.pointerId)) pelaPosicao(ev); });
trilha.addEventListener("keydown", (ev) => {
  const passos = { ArrowRight: 5, ArrowUp: 5, ArrowLeft: -5, ArrowDown: -5 };
  if (ev.key in passos) irPara(filme.currentTime + passos[ev.key]);
  else if (ev.key === "Home") irPara(0);
  else if (ev.key === "End") irPara(duracao() - 0.5);
  else return;
  ev.preventDefault();
});
marcar();
rotular();
if ("IntersectionObserver" in window) {
  new IntersectionObserver((es) => { if (es[0].isIntersecting && !parado) tocar(); else if (!es[0].isIntersecting) filme.pause(); }, { threshold: 0.45 }).observe(filme);
}

/* ---------- Copiar comandos ---------- */
const aviso = document.getElementById("aviso");
document.getElementById("sistemas").addEventListener("click", (e) => {
  const b = e.target.closest("button[data-copiar]"); if (!b) return;
  const pre = document.getElementById(b.dataset.copiar);
  const ok = () => { b.textContent = "Copiado"; aviso.textContent = "Comando copiado."; setTimeout(() => { b.textContent = "Copiar"; }, 1800); };
  const falha = () => { const r = document.createRange(); r.selectNodeContents(pre); const s = getSelection(); s.removeAllRanges(); s.addRange(r); aviso.textContent = "Selecionado. Use Ctrl+C para copiar."; };
  try { navigator.clipboard.writeText(pre.textContent).then(ok, falha); } catch (err) { falha(); }
});

/* ---------------- Seletor de temas: o quadro grande troca e o aviso oferece voltar ---------------- */
(() => {
  const seletor = document.getElementById("seletor-temas");
  if (!seletor) return;
  const nomes = { escuro: "Escuro", fosco: "Fosco", claro: "Claro", leitura: "Leitura" };
  const grande = document.getElementById("tema-grande");
  const link = document.getElementById("tema-grande-link");
  const aviso = document.getElementById("aviso-tema");
  const avisoTexto = document.getElementById("aviso-tema-texto");
  const voltar = document.getElementById("voltar-tema");
  let atual = "escuro";
  let anterior = null;
  let tempo = 0;
  const aplicar = (tema, avisar) => {
    if (tema === atual) return;
    anterior = atual;
    atual = tema;
    seletor.querySelectorAll(".cartao-tema").forEach((c) => {
      const usa = c.dataset.tema === tema;
      c.classList.toggle("em-uso", usa);
      const entrada = c.querySelector("input");
      entrada.checked = usa;
      c.querySelector(".rotulo").textContent = usa ? "Em uso" : "Usar";
    });
    const base = `img/v2-tema-${tema}`;
    grande.classList.add("trocando");
    const nova = new Image();
    nova.src = `${base}.webp`;
    const trocar = () => {
      grande.srcset = `${base}.webp 1440w, ${base}-2x.webp 2880w`;
      grande.src = `${base}.webp`;
      grande.alt = `O quadro no tema ${nomes[tema]}`;
      grande.classList.remove("trocando");
    };
    (nova.decode ? nova.decode() : Promise.resolve()).then(trocar, trocar);
    link.href = `${base}.webp`;
    link.dataset.cheia = `${base}.webp 1440w, ${base}-2x.webp 2880w`;
    if (avisar) {
      avisoTexto.innerHTML = `Agora no tema <b>${nomes[tema]}</b>`;
      aviso.classList.add("visivel");
      clearTimeout(tempo);
      tempo = setTimeout(() => aviso.classList.remove("visivel"), 5000);
    }
  };
  seletor.addEventListener("change", (e) => {
    if (e.target.name === "tema-app") aplicar(e.target.value, true);
  });
  seletor.querySelectorAll(".tema-previa").forEach((p) => p.addEventListener("click", () => aplicar(p.closest(".cartao-tema").dataset.tema, true)));
  voltar.addEventListener("click", () => {
    if (anterior) aplicar(anterior, false);
    aviso.classList.remove("visivel");
  });
})();

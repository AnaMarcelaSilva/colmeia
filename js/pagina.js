/* Só o botão de tema, para as páginas de texto. */
const raiz = document.documentElement;
const botao = document.querySelector(".tema");
const sistema = window.matchMedia("(prefers-color-scheme: dark)");
function guardado() { try { return localStorage.getItem("colmeia-tema"); } catch (e) { return null; } }
function aplicar(escolha) {
  const t = (escolha || guardado()) === "light" ? "light" : "dark";
  raiz.dataset.theme = t;
  const escuro = t === "dark";
  raiz.dataset.efetivo = escuro ? "escuro" : "claro";
  botao.setAttribute("aria-pressed", String(escuro));
  botao.setAttribute("aria-label", escuro ? "Usar o tema claro" : "Usar o tema escuro");
}
botao.addEventListener("click", () => {
  const novo = raiz.dataset.efetivo === "escuro" ? "light" : "dark";
  try { localStorage.setItem("colmeia-tema", novo); } catch (e) { /* vale só nesta visita */ }
  if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) { raiz.classList.add("trocando"); setTimeout(() => raiz.classList.remove("trocando"), 500); }
  aplicar(novo);
});
sistema.addEventListener("change", () => { if (!guardado()) aplicar(); });
aplicar();

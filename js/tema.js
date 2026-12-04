/* Aplica o tema guardado antes da primeira pintura, para não piscar. */
(function () {
  var raiz = document.documentElement, t = null;
  raiz.classList.add("js");
  try { t = localStorage.getItem("colmeia-tema"); } catch (e) { t = null; }
  // O escuro é o padrão, mesmo com o sistema no claro; o claro só por escolha.
  if (t !== "light") t = "dark";
  raiz.setAttribute("data-theme", t);
  var escuro = t === "dark";
  raiz.setAttribute("data-efetivo", escuro ? "escuro" : "claro");
})();

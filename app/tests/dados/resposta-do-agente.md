Pronto. O cupom agora para no **subtotal** do carrinho, e o `aplicarCupom` devolve a sobra.

Rode isto na pasta do projeto:

```bash
cd ~/projetos/loja-web && npm install
npm test -- desconto --coverage --reporter=verbose --testPathPattern="carrinho|cupom|pagamento" --maxWorkers=2
```

A função ficou assim:

```ts
export function aplicarCupom(subtotal: number, cupom: Cupom) {
  const desconto = Math.min(cupom.valor, subtotal);

  if (desconto === 0) {
    return { total: subtotal, sobra: cupom.valor };
  }
	return { total: subtotal - desconto };
}
```

1. Num item de lista:

   ```sql
   SELECT id, total FROM pedidos;
   ```

Mensagem para o cliente:

> Oi, tudo bem? Corrigimos o cupom que deixava o total **negativo**. Pode testar de novo na página do carrinho, por favor?
>
> Qualquer coisa, me chame.

| Caso | Antes | Depois |
|---|---|---|
| Cupom maior | negativo | zero |

Sem linguagem:

```
linha um
```

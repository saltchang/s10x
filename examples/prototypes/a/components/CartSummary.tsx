import { useState } from "react";
import Button from "../../components/Button";
import Input from "../../components/Input";
import { money, PRODUCTS, type Cart } from "../data";

export default function CartSummary({ cart }: { cart: Cart }) {
  const [name, setName] = useState("");
  const [ordered, setOrdered] = useState(false);
  const lines = PRODUCTS.filter((p) => cart[p.id]);
  const total = lines.reduce((sum, p) => sum + p.price * cart[p.id], 0);
  return (
    <section data-pz="CartSummary" style={{ display: "grid", gap: 12, maxWidth: 400 }}>
      {lines.length ? (
        <ul>
          {lines.map((p) => (
            <li key={p.id}>
              {p.name} × {cart[p.id]}
            </li>
          ))}
        </ul>
      ) : (
        <p>Your cart is empty.</p>
      )}
      <strong>Total {money(total)}</strong>
      <Input pz="name" label="Name" value={name} onChange={(e) => setName(e.target.value)} />
      <Button pz="checkout" disabled={!lines.length} onClick={() => setOrdered(true)}>
        Checkout
      </Button>
      {ordered && <p role="status">Thank you, {name || "guest"}!</p>}
    </section>
  );
}

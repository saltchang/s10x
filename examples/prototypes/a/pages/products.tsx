import "../page.css";
import { useState } from "react";
import ProductCard from "../components/ProductCard";
import ShopHeader from "../components/ShopHeader";
import { PRODUCTS, readCart, saveCart } from "../data";

export default function Products() {
  const [cart, setCart] = useState(readCart);
  const add = (id: string) => {
    const next = { ...cart, [id]: (cart[id] ?? 0) + 1 };
    saveCart(next);
    setCart(next);
  };
  return (
    <>
      <ShopHeader title="Products" />
      <div className="grid">
        {PRODUCTS.map((p) => (
          <ProductCard key={p.id} product={p} count={cart[p.id] ?? 0} onAdd={() => add(p.id)} />
        ))}
      </div>
    </>
  );
}

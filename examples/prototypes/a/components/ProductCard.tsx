import Button from "../../components/Button";
import { money, type PRODUCTS } from "../data";

type Props = { product: (typeof PRODUCTS)[number]; count: number; onAdd: () => void };

export default function ProductCard({ product, count, onAdd }: Props) {
  return (
    <article data-pz="ProductCard" style={{ padding: 16, border: "1px solid #d5d9df", borderRadius: 8 }}>
      <h2>{product.name}</h2>
      <p>
        {money(product.price)}, {count} in the cart
      </p>
      <Button pz="add" onClick={onAdd}>
        Add
      </Button>
    </article>
  );
}

import "../page.css";
import CartSummary from "../components/CartSummary";
import ShopHeader from "../components/ShopHeader";
import { readCart } from "../data";

export default function CartPage() {
  return (
    <>
      <ShopHeader title="Cart" />
      <CartSummary cart={readCart()} />
    </>
  );
}

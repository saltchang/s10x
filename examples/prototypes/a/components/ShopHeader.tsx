export default function ShopHeader({ title }: { title: string }) {
  return (
    <header data-pz="ShopHeader" style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
      <h1>{title}</h1>
      <nav>
        <a href="products.html">Products</a> <a href="cart.html">Cart</a>
      </nav>
    </header>
  );
}

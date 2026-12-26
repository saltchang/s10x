export default function OrderResult() {
  return (
    <section data-pz="OrderResult">
      <h1>Order placed</h1>
      <p>Thank you, {sessionStorage.getItem("b.name") ?? "guest"}!</p>
      <a href="order.html">Order again</a>
    </section>
  );
}

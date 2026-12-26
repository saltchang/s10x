import { useState } from "react";
import Button from "../../components/Button";
import Input from "../../components/Input";

export default function OrderForm({ failed }: { failed: boolean }) {
  const [name, setName] = useState(failed ? "Sam" : (sessionStorage.getItem("b.name") ?? ""));
  return (
    <form
      data-pz="OrderForm"
      action="done.html"
      onSubmit={() => sessionStorage.setItem("b.name", name)}
      style={{ display: "grid", gap: 12, maxWidth: 400 }}
    >
      {failed && <p role="alert">The payment failed. Try again.</p>}
      <Input pz="name" label="Name" required value={name} onChange={(e) => setName(e.target.value)} />
      <Button pz="order">Order one teapot</Button>
    </form>
  );
}

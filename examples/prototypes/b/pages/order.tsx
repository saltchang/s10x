import OrderForm from "../components/OrderForm";

export default function Order() {
  return <OrderForm failed={new URLSearchParams(location.search).get("state") === "error"} />;
}

import OrderTable from "../components/OrderTable";
import { ORDERS, state } from "../data";

// A pipe gets one order per line, without lines and colours, so that other programs can read it.
export default function List() {
  if (state === "pipe") return <div>{ORDERS.map((o) => `${o.id} ${o.status} ${o.count} ${o.item}\n`)}</div>;
  return (
    <>
      <OrderTable orders={ORDERS} />
      <div>
        <span className="fg-green">✓</span> {ORDERS.length} orders. To see one order, run `shop order 1042`. To ship every packed order at once, run `shop ship --all`. 要一次寄出所有訂單，請執行最後一個指令。
      </div>
    </>
  );
}

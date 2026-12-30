import { COLOURS, type Order } from "../data";
import { pad } from "../terminal";

type Props = { orders: Order[]; selected: number; width: number; height: number };

export default function OrderRows({ orders, selected, width, height }: Props) {
  // The selected order stays in sight.
  const first = Math.max(0, selected - height + 1);
  return (
    <div data-pz="OrderRows">
      {orders.length === 0 && <div className="fg-bright-black"> No orders. 沒有訂單。</div>}
      {orders.slice(first, first + height).map((order, i) => (
        <div key={order.id} className={first + i === selected ? "inverse" : ""}>
          {` ${order.id}  `}
          <span className={first + i === selected ? "" : COLOURS[order.status]}>{pad(order.status, 9)}</span>
          {pad(order.item, width - 16)}
        </div>
      ))}
    </div>
  );
}

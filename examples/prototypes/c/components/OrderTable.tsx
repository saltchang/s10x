import { COLOURS, type Order } from "../data";
import { pad } from "../terminal";

export default function OrderTable({ orders }: { orders: Order[] }) {
  const line = (left: string, middle: string, right: string) => <div>{left + [6, 14, 10, 9].map((n) => "─".repeat(n)).join(middle) + right}</div>;
  return (
    <div data-pz="OrderTable">
      {line("┌", "┬", "┐")}
      <div>
        │<span className="bold"> Order</span>│<span className="bold">{pad(" Item", 14)}</span>│<span className="bold">{pad(" Customer", 10)}</span>│<span className="bold">{pad(" Status", 9)}</span>│
      </div>
      {line("├", "┼", "┤")}
      {orders.map((o) => (
        <div key={o.id}>
          │ {o.id} │{pad(` ${o.item}`, 14)}│{pad(` ${o.customer}`, 10)}│<span className={COLOURS[o.status]}>{pad(` ${o.status}`, 9)}</span>│
        </div>
      ))}
      {line("└", "┴", "┘")}
    </div>
  );
}

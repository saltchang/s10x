import { COLOURS, type Order } from "../data";

export default function OrderDetail({ order }: { order?: Order }) {
  return (
    <div data-pz="OrderDetail">
      {order && (
        <>
          <div className="bold">{` ${order.item} × ${order.count}`}</div>
          <div>{` Customer  ${order.customer}`}</div>
          <div>
            {" Status    "}
            <span className={COLOURS[order.status]}>● {order.status}</span>
          </div>
        </>
      )}
    </div>
  );
}

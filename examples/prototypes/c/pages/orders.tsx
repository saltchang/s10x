import { useEffect, useState } from "react";
import Box from "../components/Box";
import KeyHelp from "../components/KeyHelp";
import OrderDetail from "../components/OrderDetail";
import OrderRows from "../components/OrderRows";
import ShipDialog from "../components/ShipDialog";
import { ORDERS, state } from "../data";
import { useSize } from "../terminal";

export default function Orders() {
  const { cols, rows } = useSize();
  const [all, setAll] = useState(ORDERS);
  const [selected, setSelected] = useState(0);
  const [filter, setFilter] = useState("");
  const [active, setActive] = useState("list");
  const [asking, setAsking] = useState(state === "ship");
  const orders = all.filter((o) => `${o.item} ${o.customer} ${o.status}`.toLowerCase().includes(filter));
  const order = orders[selected];

  useEffect(() => {
    const onKey = ({ key }: KeyboardEvent) => {
      if (key === "Escape") asking ? setAsking(false) : search("");
      else if (key === "Enter" && asking) {
        setAll(all.map((o) => (o === order ? { ...o, status: "shipped" } : o)));
        setAsking(false);
      } else if (asking) return;
      else if (key === "Enter") setAsking(!!order);
      else if (key === "ArrowDown") setSelected(Math.min(orders.length - 1, selected + 1));
      else if (key === "ArrowUp") setSelected(Math.max(0, selected - 1));
      else if (key === "Tab") setActive(active === "list" ? "detail" : "list");
      else if (key === "Backspace") search(filter.slice(0, -1));
      else if (/^[a-z]$/.test(key)) search(filter + key);
    };
    const search = (text: string) => {
      setFilter(text);
      setSelected(0);
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  });

  // The detail is beside the list when there is room, and under it otherwise.
  const wide = cols >= 120;
  // A box needs two rows for its lines, also on the smallest screen.
  const list = wide ? { width: cols - 50, height: rows - 1 } : { width: cols, height: Math.max(2, rows - 6) };
  const detail = wide ? { left: list.width, top: 0, width: 50, height: rows - 1 } : { left: 0, top: list.height, width: cols, height: 5 };
  return (
    <>
      <Box pz="list" title={`Orders 訂單 (${orders.length})`} active={active === "list"} left={0} top={0} {...list}>
        <OrderRows orders={orders} selected={selected} width={list.width - 2} height={list.height - 2} />
      </Box>
      <Box pz="detail" title="Detail 明細" active={active === "detail"} {...detail}>
        <OrderDetail order={order} />
      </Box>
      <KeyHelp filter={filter} cols={cols} top={rows - 1} />
      {asking && order && <ShipDialog order={order} cols={cols} rows={rows} />}
    </>
  );
}

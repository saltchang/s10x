import type { Order } from "../data";
import Box from "./Box";

type Props = { order: Order; cols: number; rows: number };

export default function ShipDialog({ order, cols, rows }: Props) {
  return (
    <div data-pz="ShipDialog">
      <Box pz="ship" title="Ship 出貨" active left={Math.max(0, Math.floor(cols / 2) - 20)} top={Math.max(0, Math.floor(rows / 2) - 3)} width={40} height={6}>
        {`\n Ship order ${order.id}, ${order.item}?\n\n`}
        <span className="bg-green fg-black"> Enter ship </span> <span className="inverse"> Esc back </span>
      </Box>
    </div>
  );
}

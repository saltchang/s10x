export type Order = { id: string; item: string; customer: string; count: number; status: "paid" | "packed" | "shipped" };

const ITEMS = ["Green tea", "烏龍茶", "まっちゃ", "유자차", "茶壺（大）", "Tea cup", "ティーカップ"];
const CUSTOMERS = ["Alex", "小美", "Sam", "ひかり", "Robin"];
const STATUSES = ["paid", "packed", "shipped"] as const;

export const state = new URLSearchParams(location.search).get("state");

export const ORDERS: Order[] = Array.from({ length: state === "empty" ? 0 : 26 }, (_, i) => ({
  id: String(1042 + i),
  item: ITEMS[i % ITEMS.length],
  customer: CUSTOMERS[i % CUSTOMERS.length],
  count: (i % 4) + 1,
  status: STATUSES[i % STATUSES.length],
}));

export const COLOURS = { paid: "fg-yellow", packed: "fg-blue", shipped: "fg-green" };

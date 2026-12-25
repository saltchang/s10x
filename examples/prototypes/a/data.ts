export type Cart = Record<string, number>;

export const PRODUCTS = [
  { id: "tea", name: "Green tea", price: 8 },
  { id: "cup", name: "Tea cup", price: 12 },
  { id: "pot", name: "Teapot", price: 30 },
];

const query = new URLSearchParams(location.search);

export function readCart(): Cart {
  switch (query.get("state")) {
    case "empty":
      return {};
    case "full":
      return { tea: 12, cup: 6, pot: 2 };
    default:
      return JSON.parse(sessionStorage.getItem("a.cart") ?? "{}");
  }
}

export function saveCart(cart: Cart) {
  sessionStorage.setItem("a.cart", JSON.stringify(cart));
}

export const money = (amount: number) => `${query.get("currency") === "EUR" ? "€" : "$"}${amount}`;

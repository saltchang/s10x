import "./Button.css";
import type { ButtonHTMLAttributes } from "react";

type Props = ButtonHTMLAttributes<HTMLButtonElement> & { pz?: string };

export default function Button({ pz, ...props }: Props) {
  return <button className="button" data-pz={pz ? `Button.${pz}` : "Button"} {...props} />;
}

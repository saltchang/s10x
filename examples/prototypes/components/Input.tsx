import type { InputHTMLAttributes } from "react";

type Props = InputHTMLAttributes<HTMLInputElement> & { pz?: string; label: string };

export default function Input({ pz, label, ...props }: Props) {
  return (
    <label data-pz={pz ? `Input.${pz}` : "Input"} style={{ display: "grid", gap: 4 }}>
      {label}
      <input {...props} style={{ padding: 8, font: "inherit" }} />
    </label>
  );
}

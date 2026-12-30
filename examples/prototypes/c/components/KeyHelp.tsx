import { at } from "../terminal";

type Props = { filter: string; cols: number; top: number };

export default function KeyHelp({ filter, cols, top }: Props) {
  return (
    <div data-pz="KeyHelp" className="pane" style={at(0, top, cols, 1)}>
      {[["↑↓", "select"], ["Tab", "switch"], ["Enter", "ship"], ["Esc", "clear"]].map(([key, action]) => (
        <span key={key}>
          <span className="bold"> {key}</span> {action}
        </span>
      ))}
      {`  Filter: ${filter}`}
      <span className="inverse"> </span>
    </div>
  );
}

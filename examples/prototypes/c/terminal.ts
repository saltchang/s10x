import { useEffect, useState } from "react";

// A cell is 10 × 20 px.
const read = () => ({ cols: Math.floor(innerWidth / 10), rows: Math.floor(innerHeight / 20) });

/** The size of the terminal, also after it changes. */
export function useSize() {
  const [size, setSize] = useState(read);
  useEffect(() => {
    const update = () => setSize(read());
    addEventListener("resize", update);
    return () => removeEventListener("resize", update);
  }, []);
  return size;
}

/** The style of a pane. */
export const at = (left: number, top: number, width: number, height: number) => ({
  left: `${left}ch`,
  top: `${top}lh`,
  width: `${width}ch`,
  height: `${height}lh`,
});

// Chinese, Japanese and Korean characters and full-width punctuation take two cells.
const WIDE = /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\uff01-\uff60]/;

/** Fills a text with spaces up to this many cells. */
export function pad(text: string, cells: number) {
  const width = [...text].reduce((sum, c) => sum + (WIDE.test(c) ? 2 : 1), 0);
  return text + " ".repeat(Math.max(0, cells - width));
}

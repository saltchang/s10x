// How many cells each character takes in a terminal. The preview and the text export share it, so that both give the same columns.

// The East Asian characters that are always wide, and emoji. An ambiguous character, such as a box line or …, takes one cell, as terminals do by default.
const WIDE = /[\u1100-\u115f\u2e80-\u303e\u3041-\ua4cf\ua960-\ua97f\uac00-\ud7a3\uf900-\ufaff\ufe10-\ufe19\ufe30-\ufe6f\uff01-\uff60\uffe0-\uffe6\u{20000}-\u{3fffd}]|\p{Emoji_Presentation}/u;
const characters = new Intl.Segmenter();

export function cells(text: string) {
  return Array.from(characters.segment(text), ({ segment }) => ({ text: segment, width: WIDE.test(segment) ? 2 : 1 }));
}

type Press = { keyCode: number; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean };

const HELD = [16, 17, 18, 91, 92];

/** Nothing while only Ctrl, Alt or Maj are down. Same rule as `keys_ok` in `src-tauri/src/model.rs`.
    `altGr`: the keys type a character, such as @ or €. */
export function shortcutOf(e: Press, altGr: boolean): { keys: string } | { problem: string } | null {
  if (HELD.includes(e.keyCode)) return null;
  if (altGr) return { problem: "Ces touches servent à taper un caractère." };
  // Not `code`, which names the keys as on an American keyboard: Windows goes by the letter.
  const c = e.keyCode;
  const f = c >= 112 && c <= 135;
  const key = f ? `F${c - 111}` : c >= 65 && c <= 90 ? `Key${String.fromCharCode(c)}` : c >= 48 && c <= 57 ? `Digit${c - 48}` : "";
  const held = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean);
  if (!key || e.metaKey || !(held.length >= 2 || (f && !held.length)))
    return { problem: "Deux touches parmi Ctrl, Alt et Maj avec une lettre ou un chiffre, ou bien F1 à F24 seule." };
  return { keys: [...held, key].join("+") };
}

export const keysText = (keys: string) => keys.replace(/Key|Digit/, "").replace("Shift", "Maj").replaceAll("+", " + ");

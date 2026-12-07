//! "Open this section in the Arrangement" from elsewhere (a click on the Live timeline). The
//! Arrangement takes the request when it mounts or while it is open, selects the section and
//! clears the request.

let pending: number | null = null;
const listeners = new Set<() => void>();

export function requestSectionFocus(index: number): void {
  pending = index;
  for (const l of listeners) l();
}

/** The section asked for, once: reading it clears the request. */
export function takeSectionFocus(): number | null {
  const p = pending;
  pending = null;
  return p;
}

export function onSectionFocus(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

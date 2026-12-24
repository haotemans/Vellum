export type Reference = { slot: number; id: string; title: string; thumbnail?: string | null };

// A new work replaces its target. Moving an existing work swaps occupied slots.
export function placeReference(items: Reference[], incoming: Reference): Reference[] {
  const existing = items.find(a => a.id === incoming.id);
  if (existing?.slot === incoming.slot) return items;
  const target = items.find(a => a.slot === incoming.slot);
  const next = items.filter(a => a.slot !== incoming.slot && a.id !== incoming.id);
  if (target && existing) next.push({ ...target, slot: existing.slot });
  next.push(incoming);
  return next.sort((a,b) => a.slot - b.slot);
}

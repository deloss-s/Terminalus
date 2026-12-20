/** The user's own order of groups and hosts. What was never moved goes by name. */
import type { Host } from "./api.ts";

const byName = (a: string, b: string) => a.localeCompare(b, undefined, { numeric: true });

/** "" is the hosts without a group: last, unless it was moved. */
export function sortGroups(names: string[], order: string[]): string[] {
  const rank = (name: string) => {
    const i = order.indexOf(name);
    return i >= 0 ? i : order.length + (name ? 0 : 1);
  };
  return [...new Set(names)].sort((a, b) => rank(a) - rank(b) || byName(a, b));
}

export function sortHosts(hosts: Host[], groups: string[], order: string[]): Host[] {
  const rank = new Map(order.map((id, i) => [id, i]));
  const at = (h: Host) => rank.get(h.id) ?? order.length;
  return [...hosts].sort(
    (a, b) => groups.indexOf(a.group) - groups.indexOf(b.group) || at(a) - at(b) || byName(a.label, b.label),
  );
}

/** Moves `item` next to `target`. */
export function moved(list: string[], item: string, target: string, after: boolean): string[] {
  if (item === target) return list;
  const rest = list.filter((x) => x !== item);
  const i = rest.indexOf(target);
  return i < 0 ? list : rest.toSpliced(after ? i + 1 : i, 0, item);
}

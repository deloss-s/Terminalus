export type Target = { username: string; address: string; port: number };

/** Parses "user@host", "user@host:2222", "ssh user@host -p 2222" and "[::1]:22". */
export function parseTarget(text: string): Target | null {
  let rest = text.trim().replace(/^ssh\s+/, "");
  let port = 22;
  rest = rest.replace(/\s*-p\s*(\d+)\s*/, (_, p) => ((port = Number(p)), " ")).trim();
  const m = /^([^\s@]+)@(?:\[([0-9a-fA-F:]+)\]|([^\s@:]+))(?::(\d+))?$/.exec(rest);
  if (!m) return null;
  if (m[4]) port = Number(m[4]);
  if (port < 1 || port > 65535) return null;
  return { username: m[1], address: m[2] ?? m[3], port };
}

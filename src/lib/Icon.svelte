<script lang="ts">
  const paths = {
    hosts: "M4 4h16v6H4zM4 14h16v6H4zM8 7h.01M8 17h.01",
    keys: "M14.5 9.5a4 4 0 1 0-3.6 4L13 15.5h2.500V18H18v2.500h3V17l-6.700-6.700M9 8.500h.01",
    known: "M12 3 5 6v5c0 4.500 3 8 7 10 4-2 7-5.500 7-10V6zM9 12l2.200 2.200L15.500 10",
    plus: "M12 5v14M5 12h14",
    close: "m6 6 12 12M18 6 6 18",
    edit: "M4 20h4L19 9l-4-4L4 16zM13 7l4 4",
    copy: "M9 9h11v11H9zM5 15H4V4h11v1",
    trash: "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13",
    search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14M16 16l4.500 4.500",
    minus: "M5 12h14",
    paste: "M8 5H5v16h14V5h-3M9 3h6v4H9z",
    folder: "M3 6h6l2 2h10v11H3z",
    file: "M6 3h8l4 4v14H6zM14 3v4h4",
    up: "M12 20V5M6 11l6-6 6 6",
    upload: "M12 16V4M7 9l5-5 5 5M4 20h16",
    download: "M12 4v12M7 11l5 5 5-5M4 20h16",
    refresh: "M20 11a8 8 0 1 0-2 6M20 4v7h-7",
    terminal: "M4 5h16v14H4zM7 9l3 3-3 3M12 15h4",
    grid: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
    list: "M4 6h16M4 12h16M4 18h16",
  };
  let { name, size = 20 }: { name: keyof typeof paths; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name]} />
</svg>
